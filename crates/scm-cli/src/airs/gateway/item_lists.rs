//! What the actions of `scm airs gateway` share that change a list which belongs to one item: the workspaces and the
//! models of an integration, and the MCP servers of a guardrail.
//!
//! The service answers to a change with a receipt, and it can drop or overwrite what a request does not have. So a
//! change first reads all that is there, says what would be different, and reads it again right before it sends its
//! one request and after that.

use std::cell::RefCell;
use std::rc::Rc;

use clap::ArgMatches;
use scm_sdk::error::DiagnosticPathSegment;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{Gateway, HOST, paged};
use crate::airs::{is_refused, show_with_rows};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, Undone, explain};
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::resource::{
    More, Resource, Workspace, hide_suspects, is_same, is_same_or_more, read_by_page,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// How many changes a question or an error names. A dry run names all.
const MOST_NAMED: usize = 20;
/// The most on one page of what an MCP server has.
const MOST: u32 = 500;

/// What has such a list.
pub(super) struct Holder {
    /// What one is called, and what a command calls all.
    pub(super) one: &'static str,
    pub(super) name: &'static str,
    pub(super) resource: fn() -> Resource<Gateway>,
    /// Whether it belongs to a workspace, so that the commands have `--workspace`.
    pub(super) is_in_workspace: bool,
}

/// The item that a command is about, and the way to it.
pub(super) struct Site<'a> {
    pub(super) program: Program,
    pub(super) matches: &'a ArgMatches,
    pub(super) connection: &'a Connection,
    pub(super) gateway: Gateway,
    pub(super) id: String,
    /// The one that `gateway` acts in, if the item belongs to one.
    pub(super) workspace: Option<Workspace>,
    /// The item as it was found. It is not looked for again after a question.
    pub(super) item: Value,
}

/// One workspace, one model or one MCP server.
#[derive(Clone)]
pub(super) struct Entry {
    /// What tells it from the others.
    pub(super) key: String,
    /// What to call it in a sentence.
    pub(super) label: String,
    pub(super) item: Value,
    /// The service may give a new one more than it was asked for.
    pub(super) is_new: bool,
    /// A field that was sent, although the service did not show it before and may never do so.
    pub(super) unseen: Option<&'static str>,
}

/// A list with all of its entries.
#[derive(Clone)]
pub(super) struct State {
    /// The fields beside the entries.
    pub(super) answer: Value,
    pub(super) entries: Vec<Entry>,
}

/// One of the lists that an item has.
pub(super) trait List {
    const HOLDER: Holder;
    /// The command that shows it.
    const COMMAND: &'static str;
    /// The field with the entries, and the one beside them that a change sets too. Without that one, the list is all
    /// there is to show.
    const ENTRIES: &'static str;
    const SETTING: Option<&'static str>;
    /// The fields of an entry that a change sets, or that it changes by that. They are compared before and after it.
    const FIELDS: &'static [&'static str];
    const COLUMNS: &'static [Column];
    const ENTRY_COLUMNS: &'static [Column];

    async fn read(site: &Site<'_>) -> Result<State, Error>;

    /// A field without what the service only reports, or changes by itself.
    fn comparable(field: &str, value: &Value) -> Value;

    /// The same for a field that is to be `wanted` and was `old`: with what the service changes by itself, if the
    /// change asks for another value of it.
    fn comparable_to(field: &str, _old: &Value, _wanted: &Value, value: &Value) -> Value {
        Self::comparable(field, value)
    }

    /// What an entry has, or the setting beside them, that `scm` does not know and no change can send, by the name
    /// of the field.
    fn unknown(_item: &Value) -> Map<String, Value> {
        Map::new()
    }

    /// What there is to know about a list besides, when it is shown.
    fn notes(_: &State) -> Vec<String> {
        Vec::new()
    }

    /// What to say if the service gave the setting beside the entries a value that nobody asked for, and that is no
    /// fault. `wanted` is what it was to be after the change.
    fn by_itself(_wanted: &Value, _now: &Value) -> Option<String> {
        None
    }

    /// The whole answer without its secrets.
    fn hide(program: Program, matches: &ArgMatches, answer: Value) -> Value;
}

/// One thing that a change does.
#[derive(Clone)]
pub(super) struct Step {
    /// Goes on after "would".
    pub(super) text: String,
    /// Whether somebody could miss what is gone then.
    pub(super) takes_away: bool,
}

/// What a change does, settled before anything is sent.
pub(super) struct Plan {
    pub(super) changes: Vec<Step>,
    /// What there is to know besides.
    pub(super) notes: Vec<String>,
    pub(super) body: Value,
    pub(super) after: State,
}

pub(super) trait Change {
    type List: List;
    /// What it does, and what it has done. The name of the item goes on after it.
    const VERB: &'static str;
    const DONE: &'static str;

    async fn settle(&self, site: &Site<'_>, before: &State) -> Result<Plan, Error>;

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()>;
}

impl State {
    /// Fails unless `answer` has all the entries that it announces: one that nobody sees could be lost.
    pub(super) fn new(answer: Value, entries: Vec<Entry>, field: &str) -> Result<Self, Error> {
        let mut keys: Vec<&str> = entries.iter().map(|entry| &*entry.key).collect();
        keys.sort_unstable();
        keys.dedup();
        let received = keys.len();
        let total = &answer["total"];
        if !total.is_null() && total.as_f64() != Some(received as f64) {
            return Err(Error::Operational(format!(
                "the service did not send the {field} that it announces ({received} of {total}), so the list is not \
                 complete"
            )));
        }
        if answer["has_more"] == true || received != entries.len() {
            return Err(Error::Operational(format!(
                "the service sent {received} {field} and has more, or sent one twice, so the list is not complete"
            )));
        }
        Ok(Self { answer, entries })
    }

    /// A real tenant did not, for models and for workspaces.
    pub(super) fn says_how_many(&self) -> bool {
        !self.answer["total"].is_null()
    }

    pub(super) fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    /// Puts an entry in the place of the one with the same key, or at the end.
    pub(super) fn put(&mut self, entry: Entry) {
        match self.entries.iter_mut().find(|old| old.key == entry.key) {
            Some(old) => *old = entry,
            None => self.entries.push(entry),
        }
    }

    /// The answer with the entries as they are here.
    fn whole<L: List>(&self) -> Value {
        let mut answer = self.answer.clone();
        let entries = self.entries.iter().map(|entry| entry.item.clone());
        answer[L::ENTRIES] = entries.collect();
        if self.says_how_many() {
            answer["total"] = self.entries.len().into();
        }
        answer
    }

    /// Each way in which `now` is not like this. `old` is what was there before anything was asked for.
    fn differences<L: List>(&self, now: &Self, old: &Self) -> Vec<String> {
        let mut found = Vec::new();
        for entry in &self.entries {
            let Some(other) = now.entry(&entry.key) else {
                found.push(format!("{} is not there", entry.label));
                continue;
            };
            let old = old.entry(&entry.key).map_or(&Value::Null, |old| &old.item);
            for field in L::FIELDS {
                let of = |item: &Value| {
                    L::comparable_to(field, &old[*field], &entry.item[*field], &item[*field])
                };
                let (wanted, there) = (of(&entry.item), of(&other.item));
                let is_unseen = entry.unseen == Some(*field) && there.is_null();
                let is_added = entry.is_new && wanted.is_null();
                if !is_unseen
                    && !is_added
                    && !is_same_or_more(Some(&wanted), Some(&there), entry.is_new)
                {
                    found.push(format!("`{field}` of {} is different", entry.label));
                }
            }
            let lost = lost::<L>(&entry.item, &other.item);
            found.extend(lost.map(|field| format!("`{field}` of {} is different", entry.label)));
        }
        let others = now.entries.iter();
        let others = others.filter(|other| self.entry(&other.key).is_none());
        found.extend(others.map(|other| format!("{} is there too", other.label)));
        let Some(name) = L::SETTING else {
            return found;
        };
        let setting = |state: &Self| {
            let of = |state: &Self| state.answer[name].clone();
            L::comparable_to(name, &of(old), &of(self), &of(state))
        };
        if !is_same(Some(&setting(self)), Some(&setting(now))) {
            found.push(format!("`{name}` is different"));
        }
        let lost = lost::<L>(&self.answer[name], &now.answer[name]);
        found.extend(lost.map(|field| format!("`{name}.{field}` is different")));
        found
    }

    /// What was sent for `after`, and is not to be seen here.
    fn unseen(&self, after: &Self) -> Vec<String> {
        let sent = after.entries.iter();
        let sent = sent.filter_map(|entry| {
            let field = entry.unseen?;
            let is_there = self
                .entry(&entry.key)
                .is_some_and(|there| !there.item[field].is_null());
            (!is_there).then(|| format!("`{field}` of {}", entry.label))
        });
        sent.collect()
    }

    /// What the service did besides to get from `after` to this, if that is no fault.
    pub(super) fn by_itself<L: List>(&self, after: &Self) -> Option<String> {
        let name = L::SETTING?;
        L::by_itself(&after.answer[name], &self.answer[name])
    }

    pub(super) fn show<L: List>(
        &self,
        program: Program,
        matches: &ArgMatches,
    ) -> Result<(), Error> {
        let answer = L::hide(program, matches, self.whole::<L>());
        if L::SETTING.is_none() {
            let entries = answer[L::ENTRIES].as_array();
            let output = Output::new(&Globals::from_matches(matches));
            return output.list(
                L::ENTRY_COLUMNS,
                entries.map(Vec::as_slice).unwrap_or_default(),
            );
        }
        let entries = format!("/{}", L::ENTRIES);
        show_with_rows(matches, &answer, L::COLUMNS, &entries, L::ENTRY_COLUMNS)
    }
}

/// Each field of `item` that no change can send, and that `now` does not have like that.
fn lost<L: List>(item: &Value, now: &Value) -> impl Iterator<Item = String> {
    let now = L::unknown(now);
    let known = L::unknown(item).into_iter();
    known.filter_map(move |(field, value)| {
        (!is_same(Some(&value), now.get(&field))).then_some(field)
    })
}

/// What a file says, with no field beside the entries and the setting that a change could not set.
pub(super) fn check_file<L: List>(file: &Value, key: &str) -> Result<(), Error> {
    let wrong = |what: String| Err(Error::Operational(what));
    let form = format!(
        "it has the form of what `{} --output json` shows",
        L::COMMAND
    );
    let (entries, setting) = (L::ENTRIES, L::SETTING.unwrap_or_default());
    let empty = Map::new();
    let fields = file.as_object().unwrap_or(&empty);
    let reported = ["total", "object", "has_more", entries, setting];
    if let Some(field) = fields.keys().find(|field| !reported.contains(&&***field)) {
        return wrong(format!("scm does not know `{field}` in the file: {form}"));
    }
    if fields.get(entries).is_none() && fields.get(setting).is_none() {
        return wrong(format!("the file needs `{entries}` or `{setting}`: {form}"));
    }
    let list = fields.get(entries).map(|list| list.as_array());
    let Some(list) = list.unwrap_or(Some(&Vec::new())).cloned() else {
        return wrong(format!("`{entries}` in the file is not a list"));
    };
    let has_key = |entry: &Value| {
        entry[key]
            .as_str()
            .is_some_and(|key| !key.trim().is_empty())
    };
    if !list.iter().all(has_key) {
        return wrong(format!(
            "each entry of `{entries}` needs its `{key}` as text"
        ));
    }
    Ok(())
}

/// The fields that `given` has for something that is `current` now. What the service only reports can be there, also
/// hidden: the file may be what the list showed.
pub(super) fn settable(
    label: &str,
    given: &Value,
    current: &Value,
    fields: &[&str],
    reported: &[&str],
) -> Result<Map<String, Value>, Error> {
    let mut changes = Map::new();
    let Some(given) = given.as_object() else {
        return Err(Error::Operational(format!(
            "{label} is no object in the file"
        )));
    };
    let shown = hide_suspects(current);
    for (field, value) in given {
        let is_there = || {
            [current, &shown]
                .iter()
                .any(|now| now.get(field) == Some(value))
        };
        if fields.contains(&&**field) {
            changes.insert(field.clone(), value.clone());
        } else if !reported.contains(&&**field) && !is_there() {
            return Err(Error::Operational(format!(
                "scm cannot set `{field}` of {label}"
            )));
        }
    }
    Ok(changes)
}

/// The same error with what it is about.
pub(super) fn about(label: &str, error: Error) -> Error {
    match error {
        Error::Operational(why) => Error::Operational(format!("{label}: {why}")),
        other => other,
    }
}

/// What went wrong with a request that only reads.
pub(super) fn unread(error: &scm_sdk::Error) -> Error {
    Error::Operational(explain(error))
}

/// Whether the SDK could not read an answer because of this field, which is then missing or null.
pub(super) fn is_unread_at(error: &scm_sdk::Error, field: &str) -> bool {
    let path = error.diagnostic().map(|diagnostic| diagnostic.path());
    let first = path.and_then(|path| path.first());
    matches!(first, Some(DiagnosticPathSegment::Field(name)) if name == field)
}

/// The whole of a list that comes in pages: the first answer, with the entries of all pages in `data`. `call` gets the
/// size of a page and its number, from zero. The answers need not say how many there are.
pub(super) async fn all_pages<T: Serialize>(
    gateway: &Gateway,
    call: impl AsyncFn(Gateway, u32, u64) -> SdkResult<T> + 'static,
) -> Result<Value, Error> {
    let first = Rc::new(RefCell::new(Value::Null));
    let kept = Rc::clone(&first);
    let page = async move |gateway: Gateway, size, page| -> SdkResult<(Vec<Value>, More)> {
        let unreadable = || SdkError::new(ErrorKind::Decode);
        let answer = call(gateway, size, page).await?;
        let mut answer = serde_json::to_value(answer).map_err(|_| unreadable())?;
        let Value::Array(items) = answer["data"].take() else {
            return Err(unreadable());
        };
        let has_more = answer["has_more"].as_bool();
        let more = match &answer["total"] {
            Value::Null => {
                has_more.map_or(
                    More::Unknown,
                    |has_more| {
                        if has_more { More::Yes } else { More::No }
                    },
                )
            }
            total => {
                let total = serde_json::from_value(total.clone()).map_err(|_| unreadable())?;
                paged(total, has_more == Some(true), (page, size), items.len())?
            }
        };
        if page == 0 {
            *kept.borrow_mut() = answer;
        }
        Ok((items, more))
    };
    // No entry has an ID that is its own, so one comes twice if all of it does.
    let (items, _) = read_by_page(gateway.clone(), MOST, "", None, page).await?;
    let mut answer = first.take();
    // The pages were compared with it.
    if !answer["total"].is_null() {
        answer["total"] = items.len().into();
    }
    if let Some(fields) = answer.as_object_mut() {
        fields.remove("has_more");
        fields.insert("data".into(), items.into());
    }
    Ok(answer)
}

/// The item that was typed, and what to call it in a sentence.
pub(super) async fn find<'a>(
    holder: &Holder,
    program: Program,
    matches: &'a ArgMatches,
    connection: &'a Connection,
) -> Result<(Site<'a>, String), Error> {
    let typed = matches.get_one::<String>("item").map(String::as_str);
    let typed = typed.unwrap_or_default();
    let resource = (holder.resource)();
    let workspace = if holder.is_in_workspace {
        let found = resource.find_workspace(program, matches, connection);
        Some(found.await?)
    } else {
        None
    };
    let item = resource.find(program, matches, connection, workspace.as_ref(), typed);
    let item = item.await?;
    let text = |field: &str| item[field].as_str().unwrap_or_default().to_owned();
    let (name, id) = (text("name"), text("id"));
    let label = format!("the {} {name} (ID {id})", holder.one);
    let site = at(program, matches, connection, id, workspace, item)?;
    Ok((site, label))
}

pub(super) fn at<'a>(
    program: Program,
    matches: &'a ArgMatches,
    connection: &'a Connection,
    id: String,
    workspace: Option<Workspace>,
    item: Value,
) -> Result<Site<'a>, Error> {
    let gateway = Gateway::connect(connection.client(HOST)?)?;
    let gateway = match &workspace {
        Some(workspace) => gateway.in_workspace(&workspace.value)?,
        None => gateway,
    };
    Ok(Site {
        program,
        matches,
        connection,
        gateway,
        id,
        workspace,
        item,
    })
}

pub(super) fn refuse_no_item(matches: &ArgMatches) -> Result<(), Error> {
    let typed = matches.get_one::<String>("item");
    if typed.is_none_or(|typed| typed.trim().is_empty()) {
        return Err(Error::Usage("the item needs a value".into()));
    }
    Ok(())
}

pub(super) fn unfinished() -> Error {
    Error::Operational("the command did not finish".into())
}

/// Runs the command that shows a list.
pub(super) fn list<L: List>(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    refuse_no_item(matches)?;
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut state = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let (site, _) = find(&L::HOLDER, program, matches, &connection).await?;
        state = Some(L::read(&site).await?);
        Ok(())
    })?;
    let state = state.ok_or_else(unfinished)?;
    let output = Output::new(&globals);
    for note in L::notes(&state) {
        output.status(&note);
    }
    state.show::<L>(program, matches)
}

/// Runs a command that changes a list. `read` gives what the user wants, from a file too.
pub(super) fn change<C: Change>(
    program: Program,
    matches: &ArgMatches,
    read: impl FnOnce() -> Result<C, Error>,
) -> Result<(), Error> {
    refuse_no_item(matches)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // First: somebody may select another tenant while a file is read or a question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let wanted = read()?;
    let mut settled = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let (site, label) = find(&C::List::HOLDER, program, matches, &connection).await?;
        let (before, mut plan) = settle(&wanted, &site).await.map_err(unchanged)?;
        // The question may not name all, so what somebody could miss comes first.
        plan.changes.sort_by_key(|step| !step.takes_away);
        settled = Some((site.id, site.workspace, site.item, label, before, plan));
        Ok(())
    })?;
    let (id, workspace, item, label, before, plan) = settled.ok_or_else(unfinished)?;
    let is_dry = matches.get_flag("dry-run");
    if plan.changes.is_empty() {
        output.status(&format!("{label} is like that already; nothing changed"));
        return before.show::<C::List>(program, matches);
    }
    if is_dry {
        output.status(&format!("dry run: would {} {label}", C::VERB));
        for change in &plan.changes {
            output.status(&format!("would {}", change.text));
        }
    }
    for note in &plan.notes {
        output.status(note);
    }
    if is_dry {
        output.status("dry run: nothing changed");
        return plan.after.show::<C::List>(program, matches);
    }
    if plan.changes.iter().any(|step| step.takes_away) {
        let mut question = format!("{} {label}: {}?", C::VERB, asked(&plan.changes));
        question[..1].make_ascii_uppercase();
        confirm(&question, matches.get_flag("force"))?;
    }
    let mut now = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let site = at(program, matches, &connection, id, workspace, item)?;
        let made = make::<C>(&site, &before, plan.body, &plan.after).await;
        now = Some(made.map_err(|undone| undone.error)?);
        Ok(())
    })?;
    let now = now.ok_or_else(unfinished)?;
    let changes = texts(&plan.changes).join("; ");
    output.status(&format!("{} {label}: {changes}", C::DONE));
    if let Some(what) = now.by_itself::<C::List>(&plan.after) {
        output.status(&what);
    }
    for what in now.unseen(&plan.after) {
        output.status(&format!(
            "the service does not show {what}, so scm could not check whether it took that"
        ));
    }
    now.show::<C::List>(program, matches)
}

pub(super) async fn settle<C: Change>(wanted: &C, site: &Site<'_>) -> Result<(State, Plan), Error> {
    let before = C::List::read(site).await?;
    let plan = wanted.settle(site, &before).await?;
    Ok((before, plan))
}

/// Sends the change if all is still as it was, and returns what is there then.
pub(super) async fn make<C: Change>(
    site: &Site<'_>,
    before: &State,
    body: Value,
    after: &State,
) -> Result<State, Undone> {
    let holder = C::List::HOLDER;
    let command = format!("airs gateway {} {}", holder.name, C::List::COMMAND);
    let look = format!("look at it with `{}`", site.program.spell(&command));
    let now = C::List::read(site).await;
    let now = now.map_err(|error| Undone::surely(unchanged(error)))?;
    let others = before.differences::<C::List>(&now, before);
    if !others.is_empty() {
        return Err(Undone::surely(Error::Operational(format!(
            "somebody else changed the {} in the meantime: {}; {look}; nothing changed",
            holder.one,
            named(&others)
        ))));
    }
    if let Err(error) = C::send(&site.gateway, &site.id, body).await {
        return Err(if is_refused(&error) {
            Undone::surely(error.into())
        } else {
            let lost = Error::may_have_acted(&explain(&error));
            Undone::perhaps(lost.with_advice(&format!("{look} before you try again")))
        });
    }
    let took = "the service took the change, but";
    let now = C::List::read(site).await.map_err(|error| {
        let error = match error {
            Error::Operational(why) => why,
            other => return Undone::perhaps(other),
        };
        Undone::perhaps(Error::Operational(format!(
            "{took} what is there now could not be read: {error}; {look}"
        )))
    })?;
    let mut after = after.clone();
    if let Some(name) = C::List::SETTING
        && now.by_itself::<C::List>(&after).is_some()
    {
        after.answer[name] = now.answer[name].clone();
    }
    let wrong = after.differences::<C::List>(&now, before);
    if !wrong.is_empty() {
        return Err(Undone::perhaps(Error::Operational(format!(
            "{took} not all is as it should be: {}; {look}",
            named(&wrong)
        ))));
    }
    Ok(now)
}

pub(super) fn unchanged(error: Error) -> Error {
    match error {
        Error::Operational(why) => Error::Operational(format!("{why}; nothing changed")),
        other => other,
    }
}

pub(super) fn texts(steps: &[Step]) -> Vec<String> {
    steps.iter().map(|step| step.text.clone()).collect()
}

/// The changes for a question. What is taken away comes first in `steps`, and if some of that has no room, it says so.
pub(super) fn asked(steps: &[Step]) -> String {
    let named = named(&texts(steps));
    let hidden = steps.iter().skip(MOST_NAMED);
    match hidden.clone().filter(|step| step.takes_away).count() {
        _ if hidden.len() == 0 => named,
        0 => format!("{named}, which `--dry-run` shows"),
        losses => format!("{named} (taken away: {losses}), which `--dry-run` shows"),
    }
}

/// The first of many, and how many more there are.
fn named(texts: &[String]) -> String {
    let shown = texts[..texts.len().min(MOST_NAMED)].join("; ");
    match texts.len().saturating_sub(MOST_NAMED) {
        0 => shown,
        more => format!("{shown}; and {more} more"),
    }
}
