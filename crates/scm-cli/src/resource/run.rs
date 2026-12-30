//! Runs the verbs of a resource.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use clap::parser::ValueSource;
use clap::{Arg, ArgMatches};
use scm_sdk::ErrorKind;
use serde_json::{Map, Number, Value};
use time::OffsetDateTime;

use super::api::{Answer, Api, Calls, Failure, Found, Link, Page, Paging, Shape};
use super::ask::Asked;
use super::describe::{
    Container, ContainerKind, Field, IdForm, Identity, Kind, Shows, ToldBy, WhenUnchanged,
    WorkspaceForm, settle_number, spell, spell_all,
};
use super::item::{PLAIN, is_plain};
use super::page::{self, Key, Listed, Want};
use super::secrets::{Rule, shows_mask};
use super::workspace::{self, Workspace};
use super::{
    ItemList, PREFER_THE_NAME, PUBLISHED, PUBLISHED_AT, Spec, command, file, guess, import, item,
};
use crate::airs::is_refused;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, Undone};
use crate::flags;
use crate::output::{self, Column, Output};
use crate::prompt::confirm;
use crate::redact::{self, HIDDEN, PRIVATE};
use crate::runtime;
use crate::secret::Secret;
use crate::shell;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::terminal;

/// What tells the items of a list apart. A name does not have to be unique, even where it is all that the API
/// gives.
pub(super) fn key_of(identity: Identity) -> Key {
    match identity.form {
        // Such an ID says no more than a name.
        Some(_) if identity.id_is_shared => Key::Name(identity.key),
        Some(_) => Key::Id(identity.key, identity.told_apart_by),
        None => Key::Name(identity.key),
    }
}

/// Where an export has the rulebase of a rule. The vendor's specification has no such field.
const RULEBASE: &str = "/rulebase";

/// How many matches an error lists.
const MOST_MATCHES: usize = 20;

pub(super) fn run(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
) -> Result<(), Error> {
    // Clap requires a verb.
    let Some((verb, matches)) = matches.subcommand() else {
        return Ok(());
    };
    let mut call = Call::new(program, spec, api, matches);
    let mut lists = spec.item_lists.iter();
    let item_list = lists.find(|list| list.command.get_name() == verb);
    call.only_reads = matches!(verb, "list" | "get") || item_list.is_some();
    call.always_lists = verb == "import";
    call.has_both_rulebases.set(
        !matches!(verb, "create" | "import")
            && call
                .container()
                .is_some_and(|it| it.kind == ContainerKind::Snippet),
    );
    let result = match verb {
        "list" => call.list(),
        "get" => call.get(),
        "create" => call.create(),
        "update" => call.update(),
        "replace" => call.replace(),
        "delete" => call.delete(),
        "export" => call.export(),
        "import" => import::run(&call),
        action => match item_list {
            Some(list) => call.list_of_item(list),
            None => call.act(action),
        },
    };
    // Also if something failed after the change.
    if let Some(note) = spec.done_note.filter(|_| call.has_changed.get()) {
        call.output.status(note);
    }
    result.map_err(|error| error.in_place(&call.whole_place("in")))
}

/// See [`Resource::on_items`](super::Resource::on_items).
pub(super) fn on_items<C: 'static, T>(
    program: Program,
    spec: &Spec,
    calls: &Calls<C, String>,
    matches: &ArgMatches,
    id: Option<&str>,
    work: impl AsyncFnOnce(C, Vec<Value>) -> Result<T, Error>,
) -> Result<T, Error> {
    let call = Call::new(program, spec, calls, matches);
    call.online(async |link| {
        let items = if let Some(id) = id {
            vec![call.find_item(link, id).await?.item]
        } else if call.has_item() {
            vec![call.find(link).await?.item]
        } else {
            let want = Want {
                days: call.days(),
                ..Want::all(None)
            };
            call.read(link, want).await?.items
        };
        work(calls.connect(link)?, items).await
    })
}

/// See [`Resource::find`](super::Resource::find).
pub(super) async fn find<C: 'static>(
    program: Program,
    spec: &Spec,
    calls: &Calls<C, String>,
    matches: &ArgMatches,
    connection: &Connection,
    within: Option<&Workspace>,
    typed: &str,
) -> Result<Value, Error> {
    let mut call = Call::new(program, spec, calls, matches);
    if let Some(within) = within {
        call.workspace = OnceCell::from(within.clone());
    }
    let link = call.link(connection).await?;
    Ok(call.find_item(&link, typed).await?.item)
}

/// See [`Resource::find_workspace`](super::Resource::find_workspace).
pub(super) async fn find_workspace(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    connection: &Connection,
) -> Result<Workspace, Error> {
    let call = Call::new(program, spec, api, matches);
    call.own_link(connection).await?;
    let found = call.workspace.into_inner();
    found.ok_or_else(|| Error::Operational("it is not known which workspace to act in".into()))
}

/// See [`Resource::workspace_called`](super::Resource::workspace_called).
pub(super) async fn workspace_called(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    connection: &Connection,
    typed: &str,
    form: WorkspaceForm,
) -> Result<Workspace, Error> {
    let call = Call::new(program, spec, api, matches);
    workspace::find(&call, connection, typed, form).await
}

/// See [`Resource::changed`](super::Resource::changed).
pub(super) fn changed(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    current: &Value,
    changes: &Value,
) -> Result<Option<Value>, Error> {
    let call = Call::new(program, spec, api, matches);
    let Some(mut change) = call.change(current, changes)? else {
        return Ok(None);
    };
    // `change` takes a mask in the changes for something that the user typed. These come from the service.
    call.refuse_masks(&change.body)?;
    call.fit_change(&mut change)?;
    call.note_change();
    Ok(Some(change.body))
}

/// See [`Resource::show`](super::Resource::show).
pub(super) fn show(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    item: &Value,
) -> Result<(), Error> {
    let call = Call::new(program, spec, api, matches);
    call.learn(item);
    call.show(item)
}

/// See [`Resource::hide`](super::Resource::hide).
pub(super) fn hide(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    item: &Value,
) -> Value {
    let call = Call::new(program, spec, api, matches);
    call.learn(item);
    call.hide(item)
}

/// See [`Resource::learn_given`](super::Resource::learn_given).
pub(super) fn learn_given(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    item: &Value,
) -> Result<(), Error> {
    Call::new(program, spec, api, matches).learn_given(item)
}

/// See [`Resource::check_given`](super::Resource::check_given).
pub(super) fn check_given(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    item: &Value,
    is_whole: bool,
) -> Result<(), Error> {
    let needs = if is_whole {
        Needs::Everything
    } else {
        Needs::Nothing
    };
    Call::new(program, spec, api, matches).check_file(item, needs)
}

/// See [`Resource::all`](super::Resource::all).
pub(super) async fn all(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    connection: &Connection,
    within: Option<&Workspace>,
) -> Result<Vec<Value>, Error> {
    let mut call = Call::new(program, spec, api, matches);
    if let Some(within) = within {
        call.workspace = OnceCell::from(within.clone());
    }
    let link = call.own_link(connection).await?;
    Ok(call.read(&link, Want::all(None)).await?.items)
}

/// See [`Resource::settled_new`](super::Resource::settled_new).
pub(super) async fn settled_new(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    connection: &Connection,
    item: &Value,
) -> Result<Value, Error> {
    let call = Call::new(program, spec, api, matches);
    let link = call.own_link(connection).await?;
    call.settled_new(&link, item).await
}

/// See [`Resource::create_settled`](super::Resource::create_settled).
pub(super) async fn create_settled(
    program: Program,
    spec: &Spec,
    api: &dyn Api,
    matches: &ArgMatches,
    connection: &Connection,
    body: Value,
) -> Result<Value, (Undone, Option<String>)> {
    let call = Call::new(program, spec, api, matches);
    let link = call.own_link(connection).await;
    let link = link.map_err(|error| (Undone::surely(error), None))?;
    let created = call.create_new(&link, &body).await;
    let created = created.map_err(|failure| {
        let may_have_acted = match &failure {
            Failure::Sdk(error) => !is_refused(error),
            Failure::Body | Failure::Missing => false,
            Failure::Own(_) => true,
        };
        let error = failure.into();
        (
            Undone {
                error,
                may_have_acted,
            },
            None,
        )
    })?;
    call.learn(&created);
    let made = call.after_create(&link, &body, &created).await;
    made.map_err(|failed| {
        // What came in the place of an ID may be a secret.
        let form = call.spec.identity.and_then(|identity| identity.form);
        let id = call.id_of(&created);
        let id = id.filter(|id| form.is_none_or(|form| form.fits(id)));
        (Undone::perhaps(failed.into()), id)
    })
}

/// Fails if the address after a flag has a secret in it, or is one as `is_secret` says. `advice` is where to put it.
pub(crate) fn refuse_secret_address(
    flag: &str,
    address: &str,
    is_secret: impl FnOnce() -> bool,
    advice: &str,
) -> Result<(), Error> {
    let what = if redact::address(address) != address {
        "a user name, a password, a query or a fragment"
    } else if is_secret() {
        "what looks like a key in its path"
    } else {
        return Ok(());
    };
    Err(Error::Usage(format!(
        "`--{flag}` takes no address with {what}, because that can be a secret and other users can see a command \
         line; {advice}"
    )))
}

/// One run of a command.
pub(super) struct Call<'a> {
    program: Program,
    pub(super) spec: &'a Spec,
    pub(super) api: &'a dyn Api,
    pub(super) matches: &'a ArgMatches,
    globals: Globals,
    pub(super) output: Output,
    /// Read once and first: somebody may select another tenant while a question is open or a file is
    /// read. An error counts only when the tenant is needed.
    tenant: Result<Tenant, Error>,
    /// The workspace that it acts in, after `--workspace` was looked up. Without the flag it is there from
    /// the start if the API has a word for the default one.
    workspace: OnceCell<Workspace>,
    /// The error for each name in a field of workspaces that could be the slug of one that the item has and the
    /// gateway does not list. See [`refuse_unlisted`](Self::refuse_unlisted).
    unlisted: RefCell<HashMap<String, String>>,
    /// What the calls take for the parent of the items, after it was looked up.
    parent: OnceCell<String>,
    /// What to know before a change was said.
    has_noted: Cell<bool>,
    /// The same for what the service contacts.
    has_told_test: Cell<bool>,
    /// The same for what the service runs.
    has_told_run: Cell<bool>,
    /// The command is about rules of a snippet that are there already, so no message says in which rulebase it acts.
    /// See [`rulebase_of`](Self::rulebase_of).
    has_both_rulebases: Cell<bool>,
    /// See [`agree`](Self::agree).
    pub(super) asked: OnceCell<Asked>,
    /// As in a dry run nothing is changed, but a question is kept for later. See [`Import`](super::Import).
    pub(super) only_looks: Cell<bool>,
    /// The service made a change, or a dry run found one to make.
    pub(super) has_changed: Cell<bool>,
    /// The command is known to change nothing.
    pub(super) only_reads: bool,
    /// The command reads the list whatever the user gives it, so an ID is no way around it.
    always_lists: bool,
    /// Where all items are kept after they were read once, if several are looked for.
    pub(super) all: Option<&'a OnceCell<Vec<Value>>>,
}

impl<'a> Call<'a> {
    fn new(program: Program, spec: &'a Spec, api: &'a dyn Api, matches: &'a ArgMatches) -> Self {
        let globals = Globals::from_matches(matches);
        let tenant = Tenant::for_command(program, &globals);
        Self::for_tenant(program, spec, api, matches, globals, tenant)
    }

    /// The same if the tenant was read already.
    pub(super) fn for_tenant(
        program: Program,
        spec: &'a Spec,
        api: &'a dyn Api,
        matches: &'a ArgMatches,
        globals: Globals,
        tenant: Result<Tenant, Error>,
    ) -> Self {
        let is_typed = matches!(matches.try_get_one::<String>("workspace"), Ok(Some(_)));
        let form = spec.workspace.filter(|_| !is_typed);
        let workspace = form.and_then(Workspace::without_the_flag);
        Self {
            program,
            spec,
            api,
            matches,
            output: Output::new(&globals),
            tenant,
            globals,
            workspace: workspace.map_or_else(OnceCell::new, OnceCell::from),
            unlisted: RefCell::default(),
            parent: OnceCell::new(),
            has_noted: Cell::new(false),
            has_both_rulebases: Cell::new(false),
            has_told_test: Cell::new(false),
            has_told_run: Cell::new(false),
            asked: OnceCell::new(),
            only_looks: Cell::new(false),
            has_changed: Cell::new(false),
            only_reads: false,
            always_lists: false,
            all: None,
        }
    }

    /// The same run, for finding an item of another resource. Only what was typed for this one is in the
    /// matches. A workspace that was looked up is known there too.
    pub(super) fn of<'b>(&self, spec: &'b Spec, api: &'b dyn Api) -> Call<'b>
    where
        'a: 'b,
    {
        Call {
            program: self.program,
            spec,
            api,
            matches: self.matches,
            output: Output::new(&self.globals),
            tenant: self.tenant.clone(),
            globals: self.globals.clone(),
            workspace: self.workspace.clone(),
            unlisted: RefCell::default(),
            parent: OnceCell::new(),
            has_noted: Cell::new(false),
            has_both_rulebases: Cell::new(false),
            has_told_test: Cell::new(false),
            has_told_run: Cell::new(false),
            asked: OnceCell::new(),
            only_looks: Cell::new(false),
            has_changed: Cell::new(false),
            only_reads: self.only_reads,
            always_lists: self.always_lists,
            all: None,
        }
    }

    fn list(&self) -> Result<(), Error> {
        self.refuse_empty(self.spec.filters.iter())?;
        self.refuse_key_twice()?;
        self.refuse_no_time()?;
        let name = self.text("name");
        let search = self.search();
        let columns = self.columns(false);
        let passes = |found: &Value| {
            let named = name.is_none_or(|name| self.name_of(found).as_deref() == Some(name));
            let mut own = self.spec.own_filters.iter();
            let fits = own.all(|(flag, pointer)| {
                let wanted = self.text(flag);
                wanted.is_none_or(|wanted| item::text(found, pointer).as_deref() == Some(wanted))
            });
            named
                && fits
                && search
                    .as_ref()
                    .is_none_or(|text| self.shows_text(found, &columns, text))
        };
        let mut own = self.spec.own_filters.iter();
        let filters =
            name.is_some() || search.is_some() || own.any(|(flag, _)| self.text(flag).is_some());
        // Clap knows only the flags that the command has.
        let paging = self.api.offers().list;
        let offset = match paging {
            Some(Paging::Offset { .. }) => self.matches.get_one::<u64>("offset").copied(),
            _ => None,
        };
        let cursor = match paging {
            Some(Paging::Cursor { .. }) => self.text("cursor").map(str::to_owned),
            _ => None,
        };
        let want = || Want {
            container: self.container(),
            name: name.map(str::to_owned),
            typed: Some(self.matches),
            days: self.days(),
            offset: offset.unwrap_or(0),
            cursor: cursor.clone(),
            limit: self.limit(),
            filter: filters.then_some(&passes),
            is_no_id: false,
        };
        let mut listed = self.online(async |link| self.read(link, want()).await)?;
        // After an offset, an empty list says nothing of the region.
        let has_nothing = listed.items.is_empty()
            && !listed.cut_off
            && self.limit() != Some(0)
            && offset.unwrap_or(0) == 0;
        let is_empty = listed.items.is_empty() && !filters && !listed.cut_off;
        let shown = listed.items.iter();
        let only_shown = shown.filter(|item| self.only_shown(item).is_some()).count();
        self.tell_published(&mut listed.items);
        self.show_list(&columns, listed)?;
        if let Some((that, them)) = self.only_shown_in_words(only_shown)
            && self.shows_no_items().is_some()
        {
            self.output
                .status(&format!("the list has {that}, and scm only shows {them}"));
        }
        if let Some(note) = self.spec.empty_note.filter(|_| is_empty) {
            self.output.status(note);
        }
        if has_nothing && let Some(region) = self.region_of_tenant()? {
            let many = self.spec.names.many();
            let what = if filters {
                format!("none of the {many} in the region {region} fits")
            } else {
                format!("the service sent no {many} for the region {region}")
            };
            self.output
                .status(&format!("{what}; a wrong region can look like this"));
        }
        if let Some(rulebase) = self.rulebase() {
            let what = if self.has_both_rulebases.get() {
                "the rules of both rulebases, because the service does not separate them in a snippet".into()
            } else {
                format!("the rulebase {rulebase}")
            };
            self.output.status(&format!(
                "the list has {what}, in the order in which the service sent it"
            ));
        }
        Ok(())
    }

    /// What was typed after `--search`, for [`shows_text`](Self::shows_text).
    fn search(&self) -> Option<String> {
        self.text("search").map(str::to_lowercase)
    }

    /// Whether one of `columns` has `text`, which is in lower case. That is what the user sees: a secret must not be
    /// found by guessing at it.
    fn shows_text(&self, found: &Value, columns: &[Column], text: &str) -> bool {
        self.learn(found);
        let shown = output::hidden(&self.hide(found));
        columns.iter().any(|column| match column.time(&shown) {
            Some(time) => time.to_lowercase().contains(text),
            None => column
                .value(&shown)
                .is_some_and(|value| has_text(value, text)),
        })
    }

    /// Lists what belongs to one item.
    fn list_of_item(&self, list: &ItemList) -> Result<(), Error> {
        self.refuse_empty(list.command.get_arguments())?;
        self.check_item()?;
        let action = list.command.get_name();
        let search = self.search();
        let (columns, listed) = self.online(async |link| {
            let found = self.find(link).await?;
            let entries = (list.entries)(&found.item, self.matches)?;
            debug_assert!(entries.key.starts_with('/'), "a key is a JSON Pointer");
            let key = Key::Id(entries.key, entries.told_apart_by);
            let call = |query, position| self.api.list_of(link, action, &found, query, position);
            let passes = |entry: &Value| {
                let text = search.as_ref();
                text.is_none_or(|text| self.shows_text(entry, entries.columns, text))
            };
            let filters = self.spec.skips_in_item_lists || search.is_some();
            let want = Want {
                typed: Some(self.matches),
                days: self.days(),
                offset: self.matches.get_one("offset").copied().unwrap_or(0),
                limit: self.limit(),
                // With a filter, the offset counts what passes, from the first item on.
                filter: filters.then_some(&passes),
                ..Want::all(None)
            };
            let listed = page::read(list.paging, &call, Some(key), want).await?;
            for item in &listed.items {
                self.learn(item);
            }
            if let Some(note) = self.spec.parent_note.and_then(|note| note(&found.item)) {
                self.output.status(note);
            }
            Ok((entries.columns, listed))
        })?;
        self.show_list(columns, listed)
    }

    /// Fails if one of these flags of a list was given no text. An API may take it for no filter and answer
    /// with every item.
    fn refuse_empty<'f>(&self, filters: impl Iterator<Item = &'f Arg>) -> Result<(), Error> {
        for filter in filters {
            let id = filter.get_id().as_str();
            let mut values = self.matches.get_raw(id).into_iter().flatten();
            if values.any(|value| value.is_empty()) {
                return Err(Error::Usage(format!("`--{id}` needs a value")));
            }
        }
        Ok(())
    }

    /// Fails if a filter was given two values for one key. No item can have both.
    fn refuse_key_twice(&self) -> Result<(), Error> {
        for filter in &self.spec.filters {
            let id = filter.get_id().as_str();
            let pairs = self.matches.try_get_many::<flags::Pair>(id);
            let pairs = pairs.ok().flatten().into_iter().flatten();
            let mut keys = HashSet::new();
            if !pairs.map(|pair| &pair.key).all(|key| keys.insert(key)) {
                return Err(Error::Usage(format!("`--{id}` takes each key only once")));
            }
        }
        Ok(())
    }

    /// Fails if `--start` is after `--end`. The service may answer with an empty list, as if there were nothing.
    fn refuse_no_time(&self) -> Result<(), Error> {
        let time = |flag| {
            let time = self.matches.try_get_one::<OffsetDateTime>(flag);
            time.ok().flatten()
        };
        if self.spec.has_start_and_end
            && let (Some(start), Some(end)) = (time("start"), time("end"))
            && start > end
        {
            return Err(Error::Usage("`--start` is later than `--end`".into()));
        }
        Ok(())
    }

    /// The window of the command, if it has one.
    fn days(&self) -> Option<u32> {
        let days = self.matches.try_get_one("days");
        days.ok().flatten().copied()
    }

    /// How many items to list, or nothing for all of them.
    fn limit(&self) -> Option<u64> {
        let limit = self.matches.get_one("limit").copied();
        limit.filter(|_| !self.is_on("all"))
    }

    fn show_list(&self, columns: &[Column], listed: Listed) -> Result<(), Error> {
        let items: Vec<Value> = listed.items.iter().map(|item| self.hide(item)).collect();
        self.output.list(columns, &items)?;
        if listed.cut_off {
            let mut message = format!(
                "showing {} items; there may be more, which `--all` shows",
                items.len()
            );
            if let Some(cursor) = listed.cursor {
                let flag = shell::flag("--cursor", &cursor);
                message.push_str(&format!("; the next ones start at `{flag}`"));
                let mut again = Vec::new();
                let mut filters = self.spec.filters.iter().map(|flag| flag.get_id().as_str());
                let is_typed = |id| self.matches.value_source(id) == Some(ValueSource::CommandLine);
                if self.spec.cursor_needs_filters && filters.any(is_typed) {
                    again.push("the same filters");
                }
                if self.wants_published() {
                    again.push("`--published`");
                }
                if !again.is_empty() {
                    message.push_str(&format!(" with {}", again.join(" and ")));
                }
            }
            self.output.status(&message);
        }
        Ok(())
    }

    fn get(&self) -> Result<(), Error> {
        self.check_item()?;
        let mut found = self.online(async |link| {
            let found = self.find(link).await?;
            self.whole(link, found).await
        })?;
        self.tell_published(std::slice::from_mut(&mut found.item));
        if let Some(deleted) = self.deleted(&found.item) {
            self.output.status(&deleted);
        }
        if let Some(note) = self.only_shown_note(&found.item)
            && self.shows_no_items().is_some()
        {
            self.output.status(&note);
        }
        if let Some(note) = self.spec.get_note.and_then(|note| note(&found.item)) {
            self.output.status(&note);
        }
        self.show(&found.item)
    }

    /// Whether `list` or `get` was asked for what is published. Clap knows the flag nowhere else.
    fn wants_published(&self) -> bool {
        matches!(self.matches.try_get_one::<bool>(PUBLISHED), Ok(Some(true)))
    }

    /// Says it in a message, and in each item for JSON. Tables look the same in both versions.
    fn tell_published(&self, items: &mut [Value]) {
        if self.wants_published() {
            for item in items {
                item::set(item, PUBLISHED_AT, true.into());
            }
            self.output
                .status("this is what is published, and not the draft");
        }
    }

    fn create(&self) -> Result<(), Error> {
        if let Some(why) = self.no_new_here() {
            return Err(Error::Usage(why.into()));
        }
        let who = self.who("create")?;
        let mut item = match self.matches.get_one::<PathBuf>("file") {
            Some(path) => {
                let mut item = file::read_one(path)?;
                self.leave_out_empty_containers(&mut item);
                self.learn_given(&item)?;
                self.check_file(&item, Needs::Everything)?;
                item
            }
            None => {
                let item = self.typed_fields(true)?;
                self.check(&item, Needs::Everything)?;
                self.refuse_encrypted(&item)?;
                item
            }
        };
        self.settle_container(&mut item)?;
        self.settle_workspaces(std::slice::from_mut(&mut item))?;
        let mut body = self.new_body(&item);
        self.settle_new(&mut body, &item)?;
        if let Some(pointer) = self.given_id() {
            item::set(&mut body, pointer, item.pointer(pointer).cloned().into());
        }
        self.prepare(&mut body, None)?;
        self.sign("create", &who, &mut body);
        if let Some(lookup) = &self.spec.lookup {
            lookup.fill(self, &mut body)?;
        }
        // The type may insist on the ID of the parent, which is not known before it is found, or on what the
        // client knows.
        let has_references = !self.spec.references.is_empty();
        let needs_link = self.spec.parent_at.is_some() || self.api.prepares() || has_references;
        if !needs_link {
            self.fit(Shape::Create, &mut body, &Value::Null)?;
        }
        // Not from the file, which may have the ID of the item that it was copied from.
        let what = self.planned("create", &body)?;
        if self.dry_run() {
            // A command that would fail for want of a tenant or its region should say so now.
            self.tenant()?;
            self.region_of_tenant()?;
            let checks = self.api.checks_new();
            let has_scope = self.text("workspace").is_some() || self.spec.parent.is_some();
            if checks || needs_link || has_scope || self.spec.check_among_all.is_some() {
                // The same for a workspace or a parent that is not there.
                self.online(async |link| {
                    self.settle_references(link, &mut body).await?;
                    if needs_link {
                        self.api.prepare(link, &mut body, None)?;
                        self.fit(Shape::Create, &mut body, &Value::Null)?;
                    }
                    if checks {
                        self.api.check_new(link, body.clone()).await?;
                    }
                    self.check_among_all(link, None, &body).await
                })?;
            }
            let place = self.place("in");
            self.tell_new_name(&body);
            self.tell_test();
            self.tell_run();
            self.has_changed.set(true);
            self.output.status(&format!(
                "dry run: would create {what}{place}; nothing changed"
            ));
            self.tell_saved(&body);
            self.tell_order();
            return self.show(&body);
        }
        let once = self.secret_file("create")?;
        let (created, item) = self.online(async |link| {
            self.settle_references(link, &mut body).await?;
            if needs_link {
                self.api.prepare(link, &mut body, None)?;
                self.fit(Shape::Create, &mut body, &Value::Null)?;
            }
            self.check_among_all(link, None, &body).await?;
            self.tell_new_name(&body);
            self.tell_test();
            self.tell_run();
            let created = self.create_new(link, &body).await;
            let created = created.map_err(|failure| match &once {
                None => self.lost_new(failure),
                _ => lost_with(&once, failure),
            })?;
            self.has_changed.set(true);
            self.learn(&created);
            if let Some(once) = once {
                let mut item = body.clone();
                item::merge(&mut item, &created);
                let done = format!(
                    "the service created {}{}",
                    self.label(&item),
                    self.place("in")
                );
                self.save_secret(once, &created, &done)?;
            }
            let item = self.after_create(link, &body, &created).await?;
            Ok((created, item))
        })?;
        self.check_can_be_found(&created)?;
        self.check_is_as_planned(&body, &created)?;
        self.output
            .status(&format!("created {what}{}", self.place("in")));
        if let Some(name) = self.new_name(&created) {
            self.output.status(&name);
        }
        self.tell_saved(&body);
        self.tell_order();
        self.tell_made_secrets("create", &created, |pointer| item::is_set(&body, pointer));
        self.show(&item)
    }

    /// Why nothing new can go into the rulebase that was typed, if that is so. See
    /// [`Resource::no_new_in_post`](super::Resource::no_new_in_post).
    pub(super) fn no_new_here(&self) -> Option<&'static str> {
        self.spec
            .no_new_in_post
            .filter(|_| self.rulebase() == Some("post"))
    }

    /// Says what `create` or `import` did to the order. See [`Resource::order_note`](super::Resource::order_note).
    pub(super) fn tell_order(&self) {
        if let Some(note) = self.spec.order_note {
            self.output.status(note);
        }
    }

    /// Puts the form that [`Resource::workspaces_at`](super::Resource::workspaces_at) wants in the place of each
    /// workspace that `items` name in another way. Without such a one, this asks for nothing.
    pub(super) fn settle_workspaces(&self, items: &mut [Value]) -> Result<(), Error> {
        let Some((at, form)) = self.spec.workspaces_at else {
            return Ok(());
        };
        let of = |item: &Value| -> Vec<String> {
            let named = item.pointer(at).and_then(Value::as_array);
            let named = named.into_iter().flatten().filter_map(Value::as_str);
            named.map(str::to_owned).collect()
        };
        let named: BTreeSet<String> = items.iter().flat_map(of).collect();
        let (ids, names): (Vec<_>, Vec<_>) =
            named.into_iter().partition(|name| IdForm::Uuid.fits(name));
        let needs_slugs = form == WorkspaceForm::Slug && !ids.is_empty();
        let mut known = HashMap::new();
        if needs_slugs || !names.is_empty() {
            known = self.connected(async |connection| {
                let mut known = HashMap::new();
                if needs_slugs {
                    let slugs = workspace::slugs(self, connection).await?;
                    known.extend(ids.into_iter().filter_map(|id| {
                        let slug = slugs.get(&id.to_ascii_lowercase())?.clone();
                        Some((id, slug))
                    }));
                }
                for name in names {
                    let about = |error| match error {
                        Error::Operational(why) => {
                            Error::Operational(format!("`{}`: `{name}`: {why}", spell(at)))
                        }
                        other => other,
                    };
                    let found = workspace::look_up(self, connection, &name, form).await;
                    let found = match found.map_err(about)?.map_err(about) {
                        Err(error) if form == WorkspaceForm::Slug => {
                            let mut unlisted = self.unlisted.borrow_mut();
                            unlisted.insert(name, error.to_string());
                            continue;
                        }
                        found => found?,
                    };
                    self.output.status(&format!("`{name}` is {}", found.label));
                    known.insert(name, found.value);
                }
                Ok(known)
            })?;
        }
        for item in items {
            let Some(entries) = item.pointer_mut(at).and_then(Value::as_array_mut) else {
                continue;
            };
            let mut seen: Vec<Value> = Vec::new();
            for entry in entries.drain(..) {
                let settled = match entry.as_str() {
                    Some(name) => match known.get(name) {
                        Some(value) => value.as_str().into(),
                        // In the one form that can be compared with what the service shows.
                        None if IdForm::Uuid.fits(name) => name.to_ascii_lowercase().into(),
                        None => entry,
                    },
                    None => entry,
                };
                if !seen.contains(&settled) {
                    seen.push(settled);
                }
            }
            *entries = seen;
        }
        Ok(())
    }

    /// Fails if `given` has a workspace that the gateway does not list, unless `current` shows that very slug, in
    /// the field or in its `workspaces`: what is there can stay.
    fn refuse_unlisted(&self, current: &Value, given: &Value) -> Result<(), Error> {
        let Some((at, _)) = self.spec.workspaces_at else {
            return Ok(());
        };
        let entries = |item: &Value| item.pointer(at).map(item::texts).unwrap_or_default();
        let mut shown = entries(current);
        let served = current["workspaces"].as_array().into_iter().flatten();
        shown.extend(served.filter_map(|one| item::text(one, "/slug")));
        let unlisted = self.unlisted.borrow();
        let mut given = entries(given).into_iter();
        let why = given.find_map(|name| unlisted.get(&name).filter(|_| !shown.contains(&name)));
        why.map_or(Ok(()), |why| Err(Error::Operational(why.clone())))
    }

    /// What the description says of how a change changes `current`, and what goes with the object of another kind.
    pub(super) fn difference_note(&self, current: &Value, change: &Change) -> Option<String> {
        let own = self.spec.difference_note;
        let own = own.and_then(|note| note(current, &change.result));
        let lost = self.lost_with_kind(current, &change.result);
        let unknown = self.lost_unknown_kinds(current, &change.result);
        let notes: Vec<String> = own.into_iter().chain(lost).chain(unknown).collect();
        (!notes.is_empty()).then(|| notes.join("; "))
    }

    /// Names what the object of another kind had beside its own field. See [`Field::in_object`].
    fn lost_with_kind(&self, current: &Value, result: &Value) -> Option<String> {
        self.spec.fields.iter().find_map(|field| {
            let object = field.group.and(field.object)?;
            if item::is_set(result, object) {
                return None;
            }
            let mut had = current.pointer(object)?.clone();
            item::remove(&mut had, field.pointer.strip_prefix(object)?);
            let had = had
                .as_object()?
                .iter()
                .filter(|(_, value)| !value.is_null());
            let names: Vec<&str> = had.map(|(name, _)| name.as_str()).collect();
            (!names.is_empty()).then(|| {
                format!(
                    "changing the kind removes `{}` with {} in it",
                    spell(object),
                    spell_all(names, "and")
                )
            })
        })
    }

    /// Names the kinds that only the service knows and that another one takes the place of.
    fn lost_unknown_kinds(&self, current: &Value, result: &Value) -> Option<String> {
        let mut lost = Vec::new();
        for (group, at) in self.spec.kind_groups() {
            let mut kinds = kinds_of(current, at);
            kinds.retain(|kind| !self.is_known_kind(group, kind) && !item::is_set(result, kind));
            lost.extend(kinds.iter().map(|kind| spell(kind)));
        }
        let names: Vec<&str> = lost.iter().map(String::as_str).collect();
        (!names.is_empty()).then(|| {
            format!(
                "the change removes {}, which scm does not know",
                spell_all(names, "and")
            )
        })
    }

    /// See [`Resource::check_among_all`](super::Resource::check_among_all).
    async fn check_among_all(
        &self,
        link: &Link,
        before: Option<&Value>,
        after: &Value,
    ) -> Result<(), Error> {
        let Some((at, check)) = self.spec.check_among_all else {
            return Ok(());
        };
        if before.is_some_and(|before| before.pointer(at) == after.pointer(at)) {
            return Ok(());
        }
        let all = self.read(link, Want::all(None)).await?.items;
        check(&all, before, after)
    }

    /// The body that creates `item`, completed and checked.
    pub(super) async fn settled_new(&self, link: &Link, item: &Value) -> Result<Value, Error> {
        self.check(item, Needs::Everything)?;
        let mut body = self.new_body(item);
        self.settle_new(&mut body, item)?;
        self.prepare(&mut body, None)?;
        self.settle_references(link, &mut body).await?;
        self.api.prepare(link, &mut body, None)?;
        self.fit(Shape::Create, &mut body, &Value::Null)?;
        Ok(body)
    }

    /// Finds the items of other resources that a new one names.
    async fn settle_references(&self, link: &Link, body: &mut Value) -> Result<(), Error> {
        for reference in self.spec.references.iter().filter(|one| !one.is_list) {
            reference.settle(self, link, body).await?;
        }
        self.settle_lists(link, &Value::Null, body).await
    }

    /// The same for the lists in `given`, what a user gave for an item that is `before` there. See
    /// [`Resource::refers_to_several`](super::Resource::refers_to_several).
    pub(super) async fn settle_lists(
        &self,
        link: &Link,
        before: &Value,
        given: &mut Value,
    ) -> Result<(), Error> {
        for reference in self.spec.references.iter().filter(|one| one.is_list) {
            reference.settle_list(self, link, before, given).await?;
        }
        Ok(())
    }

    /// Where a new item has the ID that the user gives it.
    fn given_id(&self) -> Option<&'static str> {
        let identity = self.spec.identity.filter(|identity| identity.id_is_given);
        identity.map(|identity| identity.key)
    }

    /// The error for a failed `create`, with how to look for what it may have made.
    pub(super) fn lost_new(&self, failure: Failure) -> Error {
        let own = self.spec.finds_new.then_some(LOOK_FIRST);
        let advice = self.spec.if_lost("create").or(own);
        let error = Error::from(failure);
        match advice {
            Some(advice) => error.with_advice(advice),
            None => error,
        }
    }

    /// Without a list and a `get`, nothing but the answer to `create` ever tells the ID, or that there is
    /// an item at all.
    fn check_can_be_found(&self, created: &Value) -> Result<(), Error> {
        let offers = self.api.offers();
        let Some(identity) = self.spec.identity.filter(|id| id.form.is_some()) else {
            return Ok(());
        };
        let has_id = item::text(created, identity.key).is_some_and(|id| !id.trim().is_empty());
        if has_id || offers.list.is_some() || offers.get {
            return Ok(());
        }
        Err(Error::may_have_acted(&format!(
            "the service sent no ID for the {}",
            self.spec.names.one
        )))
    }

    /// The plan of `create` tells from the body what the item does. The service may have answered with
    /// another item, such as one that was there already.
    fn check_is_as_planned(&self, sent: &Value, created: &Value) -> Result<(), Error> {
        if !self.spec.plans.iter().any(|(name, _)| *name == "create") {
            return Ok(());
        }
        let is_same = |sent: &Value, got: &Value| match (sent.as_str(), got.as_str()) {
            (Some(sent), Some(got)) if IdForm::Uuid.fits(sent) => sent.eq_ignore_ascii_case(got),
            _ => sent == got,
        };
        let mut fields = sent.as_object().into_iter().flatten();
        let other = fields.find(|(name, sent)| {
            let got = created.get(name.as_str());
            let is_late = self.spec.known_later.contains(&name.as_str());
            got.is_some_and(|got| !is_same(sent, got) && !(is_late && got.is_null()))
        });
        let Some((name, _)) = other else {
            return Ok(());
        };
        // What came in the place of an ID may be a secret.
        let form = self.spec.identity.and_then(|identity| identity.form);
        let has_id = form.is_none_or(|form| self.id_of(created).is_some_and(|id| form.fits(&id)));
        Err(Error::may_have_acted(&if has_id {
            let label = self.label(created);
            format!("the service answered with {label}, whose `{name}` is not what was sent")
        } else {
            let one = self.spec.names.one;
            format!("the service sent no ID for the {one}, and its `{name}` is not what was sent")
        }))
    }

    fn update(&self) -> Result<(), Error> {
        let who = self.who("update")?;
        let path = self.matches.try_get_one::<PathBuf>("file").ok().flatten();
        let singles = self.typed_singles()?;
        let mut given = match path {
            Some(path) => self.changes_in(path)?,
            None => self.typed_changes(!singles.is_empty())?,
        };
        self.check_item()?;
        self.settle_workspaces(std::slice::from_mut(&mut given))?;
        let (changed, shown) = self.changing(async |link| {
            let found = self.find(link).await?;
            let found = self.whole(link, found).await?;
            let label = self.label(&found.item);
            self.refuse_other(&found.item, &given)?;
            self.refuse_fixed(&found.item, &given)?;
            let mut given = given.clone();
            // First, because the advice of the next error is of no use for such an item.
            self.refuse_made_by_service(&found.item)?;
            if let Some(check) = self.spec.check_flags.filter(|_| path.is_none()) {
                check(&found.item, &given)?;
            }
            self.settle_lists(link, &found.item, &mut given).await?;
            let singles = self.find_singles(link, &found.item, &singles).await?;
            let notes = self.settle_singles(&singles, &found.item, &mut given)?;
            let change = self.change(&found.item, &given)?;
            for note in notes {
                self.output.status(&note);
            }
            let Some(mut change) = change else {
                self.refuse_draft(&found.item)?;
                return Ok((Outcome::Same(label), found.item));
            };
            self.sign("update", &who, &mut change.body);
            self.sign("update", &who, &mut change.result);
            self.prepare_change(link, &found.item, &mut change)?;
            self.fit_change(&mut change)?;
            self.check_among_all(link, Some(&found.item), &change.result)
                .await?;
            self.note_change();
            let note = self.difference_note(&found.item, &change);
            self.agree(&found.item, &change, note.as_deref())?;
            if let Some(note) = note.filter(|_| !self.has_asked()) {
                self.output.status(&note);
            }
            if self.dry_run() {
                self.has_changed.set(true);
                return Ok((Outcome::Dry(label), change.result));
            }
            let answer = self.send(link, &found, &change).await?;
            let now = self.after_receipt(link, &found, &change).await?;
            let (shown, new_id) = self.after_change(now.as_ref().unwrap_or(&answer), change);
            Ok((Outcome::Done(label, new_id), shown))
        })?;
        let place = self.place("in");
        let is_same = matches!(changed, Outcome::Same(_));
        self.output.status(&match changed {
            Outcome::Same(label) => {
                format!("no change needed for {label}{place}; nothing changed")
            }
            Outcome::Dry(label) => format!("dry run: would update {label}{place}; nothing changed"),
            Outcome::Done(label, new_id) => format!("updated {label}{place}{new_id}"),
        });
        if !is_same {
            self.tell_saved(&shown);
        }
        self.show(&shown)
    }

    /// The changes of the flags for whole fields. They can be none if `has_more`.
    fn typed_changes(&self, has_more: bool) -> Result<Value, Error> {
        let changes = self.typed_fields(false)?;
        if !has_more && changes.as_object().is_none_or(Map::is_empty) {
            return Err(Error::Usage(
                "nothing to change; give at least one field".into(),
            ));
        }
        self.check(&changes, Needs::Nothing)?;
        self.refuse_encrypted(&changes)?;
        self.refuse_blank(&changes, &Value::Null)?;
        Ok(changes)
    }

    /// The changes in a file, which may also have what is never sent.
    fn changes_in(&self, path: &Path) -> Result<Value, Error> {
        let mut changes = file::read_one(path)?;
        self.forget_old_id(&mut changes);
        self.learn_given(&changes)?;
        self.check_file(&changes, Needs::Nothing)?;
        let body = self.new_body(&changes);
        if body.as_object().is_none_or(Map::is_empty) {
            return Err(Error::Operational(
                "nothing in the file can be changed; it needs at least one field that can".into(),
            ));
        }
        Ok(changes)
    }

    fn replace(&self) -> Result<(), Error> {
        // Clap requires the file.
        let path = self.matches.get_one::<PathBuf>("file");
        let mut definition = file::read_one(path.map_or("-".as_ref(), PathBuf::as_path))?;
        self.forget_old_id(&mut definition);
        self.leave_out_empty_containers(&mut definition);
        self.learn_given(&definition)?;
        self.check_file(&definition, Needs::WhatCanChange)?;
        self.check_item()?;
        let (label, shown) = self.changing(async |link| {
            let found = self.find(link).await?;
            let found = self.whole(link, found).await?;
            let label = self.label(&found.item) + &self.place("in");
            let mut definition = definition.clone();
            self.settle_lists(link, &found.item, &mut definition)
                .await?;
            let mut change = self.replacement(&found.item, &definition)?;
            self.api.prepare(link, &mut change.body, None)?;
            self.fit(Shape::Replace, &mut change.body, &change.result)?;
            self.check_among_all(link, Some(&found.item), &change.result)
                .await?;
            self.note_change();
            let note = self.difference_note(&found.item, &change);
            self.agree(&found.item, &change, note.as_deref())?;
            if let Some(note) = note.filter(|_| !self.has_asked()) {
                self.output.status(&note);
            }
            if self.dry_run() {
                self.has_changed.set(true);
                return Ok((label, change.result));
            }
            let answer = self.send_whole(link, &found, &change).await?;
            let now = self.after_receipt(link, &found, &change).await?;
            let (shown, new_id) = self.after_change(now.as_ref().unwrap_or(&answer), change);
            Ok((label + &new_id, shown))
        })?;
        self.output.status(&if self.dry_run() {
            format!("dry run: would replace {label}; nothing changed")
        } else {
            format!("replaced {label}")
        });
        self.tell_saved(&shown);
        self.show(&shown)
    }

    fn delete(&self) -> Result<(), Error> {
        let who = self.who("delete")?;
        self.check_item()?;
        let force = self.matches.get_flag("force");
        let (mut found, warning) = self.online(async |link| {
            let found = self.find(link).await?;
            self.refuse_deleted(&found.item)?;
            self.refuse_made_by_service(&found.item)?;
            if self.spec.deleted_by_name {
                self.refuse_shared_name(link, &found.item).await?;
            }
            let warning = if force && !self.dry_run() {
                Value::Null
            } else if let Some(warning) = self.spec.delete_warning_among_all {
                let all = self.read(link, Want::all(None)).await?.items;
                warning(&all, &found.item)?.into()
            } else {
                self.api.delete_warning(link, &found).await?
            };
            Ok((found, warning))
        })?;
        let label = self.label(&found.item) + &self.place("in");
        let warned = match warning.as_str() {
            // What it says is about the item, not about the workspace.
            Some(warning) => {
                format!(
                    "{}, {warning}{}",
                    self.label(&found.item),
                    self.place_apart()
                )
            }
            None => label.clone(),
        };
        let warned = warned + &in_name_of(&who);
        found.updated_by = who.unwrap_or_default();
        let requested = self.spec.deletion_requested;
        let archives = self.spec.deleted_text.is_some();
        let marks = self.spec.deleted_mark.is_some() && !archives;
        let requested = requested.or(marks.then_some("the service may still show it by its ID"));
        if self.dry_run() {
            let delete = if requested.is_some() {
                "request the deletion of"
            } else if archives {
                "archive"
            } else {
                "delete"
            };
            self.has_changed.set(true);
            self.output.status(&format!(
                "dry run: would {delete} {warned}; nothing changed"
            ));
            return Ok(());
        }
        // No request can be in flight here, so a signal at the question ends the program at once.
        // That is why the deletion signs in again.
        confirm(&format!("Delete {warned}?"), force)?;
        self.online(async |link| {
            self.api.delete(link, &found).await?;
            self.has_changed.set(true);
            self.output.status(&match requested {
                Some(how_to_tell) => format!("requested the deletion of {label}; {how_to_tell}"),
                None if archives => {
                    format!("archived {label}; the service still shows it by its ID")
                }
                None => format!("deleted {label}"),
            });
            match self.api.delete_note(link, &found).await {
                Ok(Value::String(note)) => self.output.status(&note),
                Ok(_) => {}
                // The item is deleted all the same.
                Err(failure) => self.output.status(&format!(
                    "what is there now is not known: {}",
                    Error::from(failure)
                )),
            }
            Ok(())
        })
    }

    /// What `command` will do to `item`, after the name of the command.
    fn planned(&self, command: &str, item: &Value) -> Result<String, Error> {
        let mut plans = self.spec.plans.iter();
        match plans.find(|(name, _)| *name == command) {
            Some((_, plan)) => plan(item, self.matches),
            // A new rule goes into the rulebase that was typed.
            None if command == "create" => Ok(self.label_in(item, self.rulebase())),
            None => Ok(self.label(item)),
        }
    }

    /// What the answer to an action shows about it.
    fn done(&self, action: &str, item: &Value) -> String {
        let mut requested = self.spec.only_requested.iter();
        let label = self.label(item) + &self.place("in");
        match requested.find(|(name, _)| *name == action) {
            Some((_, how_to_tell)) => {
                let words = action.replace('-', " ");
                format!("asked the service to {words} {label}; {how_to_tell}")
            }
            None => format!("`{action}` is done for {label}"),
        }
    }

    /// The whole item for an action that sends it again, if a change that names no field could be sent.
    async fn sendable(&self, link: &Link, found: Found) -> Result<Found, Error> {
        let found = self.whole(link, found).await?;
        let mut body = Value::Object(Map::new());
        self.prepare(&mut body, Some(&found.item))?;
        self.refuse_masks(&body)?;
        self.api.prepare(link, &mut body, Some(&found.item))?;
        Ok(found)
    }

    fn act(&self, action: &str) -> Result<(), Error> {
        let sends_item = self.spec.sends_item.contains(&action);
        let who = self.who(action)?;
        self.check_item()?;
        let is_on = |flag| {
            let given = self.matches.try_get_one::<bool>(flag);
            given.ok().flatten().copied()
        };
        let act = async |link: &Link, found: &Found, once: Option<Once>| {
            let mut found = Found {
                updated_by: who.clone().unwrap_or_default(),
                ..found.clone()
            };
            if sends_item {
                // Somebody may have changed it during the question.
                found.is_whole = false;
                found = self.sendable(link, found).await?;
            }
            let found = &found;
            let answer = self.api.act(link, action, found, self.matches).await;
            let answer = answer.map_err(|failure| lost_with(&once, failure))?;
            // One without a dry run only reads.
            self.has_changed.set(is_on("dry-run").is_some());
            for item in each(&answer) {
                self.learn(item);
            }
            let has_secret = once.is_some();
            if let Some(once) = once {
                let done = self.done(action, &found.item);
                self.save_secret(once, &answer, &done)?;
            }
            let mut notes = self.spec.action_notes.iter();
            let note = notes.find(|(name, _)| *name == action);
            if let Some(note) = note.and_then(|(_, note)| note(&answer)) {
                self.output.status(&note);
            }
            if has_secret && sends_item {
                // The call could not look itself, because a failure there would lose the secret.
                let change = Change {
                    body: Value::Null,
                    result: found.item.clone(),
                };
                self.after_receipt(link, found, &change).await?;
            }
            Ok(answer)
        };
        let places = self.spec.places.iter();
        let place =
            places
                .filter(|place| place.action == action)
                .find(|place| match place.names_another {
                    true => self.text(place.flag).is_some(),
                    false => is_on(place.flag) == Some(true),
                });
        if let Some(place) = place.filter(|place| self.text(place.flag) == self.text("item")) {
            return Err(self.names_itself(place.flag));
        }
        let find = async |link: &Link| {
            let mut found = self.find(link).await?;
            self.refuse_made_by_service(&found.item)?;
            let mut to = String::new();
            if let Some(place) = place {
                to = place.words.to_owned();
                if place.names_another {
                    let other = self.find_another(link, place.flag, &found).await?;
                    let mut checks = self.spec.other_checks.iter();
                    if let Some((_, check)) = checks.find(|(name, _)| *name == action) {
                        check(&other.item)?;
                    }
                    if self.has_both_rulebases.get() {
                        self.output.status(
                            "scm cannot see whether both rules are in one rulebase, and nobody knows what the \
                             service does if they are not",
                        );
                    }
                    to = format!("{to} {}", self.label(&other.item));
                    found.other_id = Some(other.id);
                }
            }
            if sends_item {
                found = self.sendable(link, found).await?;
            }
            Ok((found, to))
        };
        let words = action.replace('-', " ");
        let plan = |item: &Value| {
            let planned = self.planned(action, item)?;
            if sends_item {
                self.note_change();
            }
            Ok::<_, Error>(planned)
        };
        let is_dry = is_on("dry-run") == Some(true);
        let force = is_on("force");
        let (found, to, answer) = if is_dry || force.is_some() {
            let (found, to) = self.online(async |link| find(link).await)?;
            let planned = plan(&found.item)? + &after(" ", &to) + &self.place_apart();
            let planned = planned + &in_name_of(&who);
            if is_dry {
                self.has_changed.set(true);
                self.output.status(&format!(
                    "dry run: would {words} {planned}; nothing changed"
                ));
                return Ok(());
            }
            let mut question = format!("{words} {planned}?");
            question[..1].make_ascii_uppercase();
            confirm(&question, force == Some(true))?;
            let once = self.secret_file(action)?;
            let answer = self.online(async |link| act(link, &found, once).await)?;
            (found, to, answer)
        } else {
            let once = self.secret_file(action)?;
            self.online(async |link| {
                let (found, to) = find(link).await?;
                let planned = plan(&found.item)?;
                if !to.is_empty() {
                    let place = self.place_apart();
                    self.output
                        .status(&format!("about to {words} {planned} {to}{place}"));
                }
                let answer = act(link, &found, once).await?;
                Ok((found, to, answer))
            })?
        };
        let done = self.done(action, &found.item) + &after(", ", &to);
        let mut actions = self.spec.actions.iter();
        let shows = actions
            .find(|(command, _)| command.get_name() == action)
            .map_or(Shows::Item, |(_, shows)| *shows);
        let columns = self.columns_of(shows);
        match (shows, &answer) {
            (Shows::Items | Shows::Other(_), Value::Array(items)) => {
                self.output.status(&done);
                let items: Vec<Value> = items.iter().map(|item| self.hide(item)).collect();
                self.output.list(&columns, &items)
            }
            (Shows::Item | Shows::Other(_), Value::Object(fields)) if !fields.is_empty() => {
                self.output.status(&done);
                self.tell_made_secrets(action, &answer, |pointer| {
                    // The service made none that the item has had before.
                    found.item.pointer(pointer) == answer.pointer(pointer)
                });
                self.output.item(&columns, &self.hide(&answer))
            }
            (Shows::Item | Shows::Other(_), Value::Null | Value::Object(_)) => {
                self.output.status(&done);
                Ok(())
            }
            _ => Err(Error::Operational(format!(
                "{done}, but the service answered with something that scm does not expect and \
                 cannot show"
            ))),
        }
    }

    fn export(&self) -> Result<(), Error> {
        let one = self.spec.identity.is_none() || self.has_item();
        if self.has_item() {
            self.check_item()?;
        } else {
            self.require_container()?;
        }
        let to = self.matches.get_one::<PathBuf>("to-file");
        let target = file::Target::new(to.map(PathBuf::as_path), self.matches.get_flag("force"))?;
        let mut deleted = 0;
        let (items, others, of_service, only_shown) = self.online(async |link| {
            if one {
                let found = self.find(link).await?;
                let found = self.whole(link, found).await?;
                self.refuse_made_by_service(&found.item)?;
                if self.spec.deleted_text.is_some()
                    && let Some(why) = self.deleted(&found.item)
                {
                    return Err(Error::Operational(format!("nothing was exported: {why}")));
                }
                return Ok((vec![found.item], 0, 0, 0));
            }
            let container = self.container();
            let mut own = self.read(link, Want::all(container.clone())).await?.items;
            if self.spec.deleted_text.is_some() {
                let count = own.len();
                own.retain(|item| !self.is_deleted(item));
                deleted = count - own.len();
            }
            let count = own.len();
            own.retain(|item| self.only_shown(item).is_none());
            let only_shown = count - own.len();
            let count = own.len();
            own.retain(|item| self.made_by_service(item).is_none());
            let of_service = count - own.len();
            own.retain(|item| self.lives_in(item, container.as_ref()));
            let others = count - of_service - own.len();
            if !self.spec.short_list {
                return Ok((own, others, of_service, only_shown));
            }
            let mut whole = Vec::new();
            for item in own {
                let id = self.id_of(&item).unwrap_or_default();
                // Without a word, an export without it would look complete.
                let mut read = self.read_whole(link, &id).await?.ok_or_else(|| {
                    Error::Operational(format!(
                        "the service lists {}, but does not find it now, so nothing was exported; try \
                         again, in case somebody deleted it in the meantime",
                        self.label(&item)
                    ))
                })?;
                self.keep_container(&mut read, &item);
                whole.push(read);
            }
            Ok((whole, others, of_service, only_shown))
        })?;
        if let Some(check) = self.spec.check_export {
            items.iter().try_for_each(check)?;
        }
        // What `import` would say about the file, apart from the secrets, which have a message of their own.
        let mut problems = Vec::new();
        let mut lacks_rulebase = false;
        // A secret of one item can be a text in another, so what the file will have is what counts.
        let hidden = items.iter().map(|item| {
            let mut item = item.clone();
            self.leave_out_folder(&mut item);
            for pointer in self.unknown(&item) {
                item::remove(&mut item, &pointer);
            }
            if let Some(settle) = self.spec.settle_export {
                settle(&mut item);
            }
            if let Some(rulebase) = self.rulebase_of(&item) {
                item::set(&mut item, RULEBASE, rulebase.into());
            } else if self.spec.has_rulebase {
                lacks_rulebase = true;
            }
            let checked = self.check(&item, Needs::Nothing);
            if let Err(why) = checked.and_then(|()| self.refuse_if_new(&item)) {
                problems.push(format!("{}: {why}", self.label(&item)));
            }
            output::hidden(&self.hide(&item))
        });
        let hidden: Vec<Value> = hidden.collect();
        let secrets = hidden.iter().filter(|item| item::has_hidden(item)).count();
        let data = match hidden.as_slice() {
            [item] if one => item.clone(),
            _ => Value::from(hidden),
        };
        target.write(&data, self.globals.format)?;
        if to.is_some() {
            self.output.status(&format!(
                "exported {}{}",
                self.count(items.len()),
                self.whole_place("from")
            ));
        }
        if lacks_rulebase {
            self.output.status(if one {
                "the export names no rulebase, because the service does not say it for a rule of a snippet; `import` \
                 puts a new one into that of `--rulebase`"
            } else {
                "the export has the rules of both rulebases and does not say which is in which, because the service does \
                 not separate them in a snippet; sort them before an import elsewhere, because `import` puts every new \
                 one into that of `--rulebase`"
            });
        }
        if others > 0 {
            self.output.status(&format!(
                "left out {} that the container inherits; export them from where they are",
                self.count(others)
            ));
        }
        if deleted > 0 {
            let are = if deleted == 1 { "is" } else { "are" };
            self.output.status(&format!(
                "left out {} that {are} marked as deleted",
                self.count(deleted)
            ));
        }
        if of_service > 0 {
            self.output.status(&format!(
                "left out {} that {}, so scm takes {}",
                self.count(of_service),
                if of_service == 1 {
                    "has no ID or names no folder, snippet or device"
                } else {
                    "have no ID or name no folder, snippet or device"
                },
                if of_service == 1 {
                    "it for one that the service made itself"
                } else {
                    "them for ones that the service made itself"
                }
            ));
        }
        if let Some((that, them)) = self.only_shown_in_words(only_shown) {
            self.output
                .status(&format!("left out {that}: scm only shows {them} here"));
        }
        if secrets > 0 {
            self.output.status(&format!(
                "{} had a secret, which is `{HIDDEN}` in the export; `import` takes the file only after you put \
                 in the secret or remove the field",
                self.count(secrets)
            ));
        }
        if let Some(first) = problems.first() {
            let more = match problems.len() - 1 {
                0 => String::new(),
                more => format!("; and {more} more"),
            };
            self.output.status(&format!(
                "`import` does not take this file as it is, because of {first}{more}"
            ));
        }
        if let Some(note) = self.spec.export_note {
            self.output.status(note);
        }
        Ok(())
    }

    // Who makes the change.

    /// Who makes the change, if `command` tells the service: what was typed, or else the tenant's client ID.
    fn who(&self, command: &str) -> Result<Option<String>, Error> {
        if self.spec.updated_by(command).is_none() {
            return Ok(None);
        }
        match self.text("updated-by") {
            Some(typed) if is_plain(typed) => Ok(Some(typed.into())),
            Some(_) => Err(Error::Usage(format!("`--updated-by` {PLAIN}"))),
            None => Ok(Some(self.tenant()?.client_id().into())),
        }
    }

    /// Puts that into the body of `command`.
    fn sign(&self, command: &str, who: &Option<String>, body: &mut Value) {
        if let (Some(Some(pointer)), Some(who)) = (self.spec.updated_by(command), who) {
            item::set(body, pointer, who.as_str().into());
        }
    }

    pub(super) fn is_deleted(&self, item: &Value) -> bool {
        let mark = self.spec.deleted_mark.and_then(|at| item.pointer(at));
        mark.is_some_and(|mark| match self.spec.deleted_text {
            Some(text) => mark == text,
            None => *mark == Value::Bool(true),
        })
    }

    /// Says that the service has marked `item` as deleted, if it has.
    pub(super) fn deleted(&self, item: &Value) -> Option<String> {
        self.is_deleted(item)
            .then(|| format!("{} is marked as deleted", self.label(item)))
    }

    /// Nobody says what the service does with a change to such an item.
    pub(super) fn refuse_deleted(&self, item: &Value) -> Result<(), Error> {
        self.deleted(item).map_or(Ok(()), |deleted| {
            Err(Error::Operational(format!("nothing changed: {deleted}")))
        })
    }

    /// Why `item` is taken for one that the service made itself, if it is. Only items in containers are.
    fn made_by_service(&self, item: &Value) -> Option<&'static str> {
        if self.spec.containers.is_empty() {
            None
        } else if self.homes(item).is_empty() {
            Some("names no folder, snippet or device")
        } else {
            self.lacks_id(item).then_some("has no ID")
        }
    }

    /// Whether `item` should have an ID and has none, or a blank one.
    fn lacks_id(&self, item: &Value) -> bool {
        let has_ids = self.spec.identity.is_some_and(|id| id.form.is_some());
        has_ids && self.id_of(item).is_none_or(|id| id.trim().is_empty())
    }

    /// What `item` is, if it is one that is [only shown](super::Resource::only_shows).
    pub(super) fn only_shown(&self, item: &Value) -> Option<&'static str> {
        let what = self.spec.only_shows.filter(|what| (what.is)(item));
        what.map(|what| what.one)
    }

    /// The same as a message.
    fn only_shown_note(&self, item: &Value) -> Option<String> {
        let what = self.only_shown(item)?;
        let label = self.label(item);
        Some(format!("{label} is {what}, and scm only shows it here"))
    }

    /// How many of them there are and what they are, and the word for them. Nothing if there are none.
    fn only_shown_in_words(&self, count: usize) -> Option<(String, &'static str)> {
        let shown = self.spec.only_shows.filter(|_| count > 0)?;
        let (what, them) = match count {
            1 => (format!("is {}", shown.one), "it"),
            _ => (format!("are {}", shown.several), "them"),
        };
        let count = match (shown.no_items, count) {
            (None, _) => self.count(count),
            (_, 1) => "1 entry".into(),
            _ => format!("{count} entries"),
        };
        Some((format!("{count} that {what}"), them))
    }

    /// What help says of them, if they are [no items](super::Resource::only_shown_are_no_items).
    pub(super) fn shows_no_items(&self) -> Option<&'static str> {
        self.spec.only_shows?.no_items
    }

    pub(super) fn refuse_only_shown(&self, item: &Value) -> Result<(), Error> {
        let note = self.only_shown_note(item);
        note.map_or(Ok(()), |note| Err(Error::Operational(note)))
    }

    /// Nobody can say what a change to such an item would reach. The same goes for one that is only shown.
    pub(super) fn refuse_made_by_service(&self, item: &Value) -> Result<(), Error> {
        self.refuse_only_shown(item)?;
        let Some(why) = self.made_by_service(item) else {
            return Ok(());
        };
        Err(Error::Operational(format!(
            "{} {why}, so scm takes it for one that the service made itself, and only shows it",
            // Without a container nobody can look whether it is in the rulebase.
            self.label_in(
                item,
                self.rulebase_of(item)
                    .filter(|_| !self.homes(item).is_empty())
            )
        )))
    }

    /// Fails if `found` has no name or another item has the same, for a call that takes only the name.
    async fn refuse_shared_name(&self, link: &Link, found: &Value) -> Result<(), Error> {
        let name = self.name_of(found);
        if name.as_ref().is_none_or(String::is_empty) {
            // A service may take that for any name.
            return Err(Error::Operational(format!(
                "nothing was deleted: the {} has no name, and the service deletes by name",
                self.spec.names.one
            )));
        }
        if name.as_deref() == self.text("item") {
            // Then every page was read for it already.
            return Ok(());
        }
        let is_same = |item: &Value| self.name_of(item) == name;
        let want = Want {
            filter: Some(&is_same),
            ..Want::all(None)
        };
        match self.read(link, want).await?.items.len() {
            0 | 1 => Ok(()),
            count => Err(Error::Operational(format!(
                "nothing was deleted: {} have that name, and the service deletes by name, so it could \
                 delete another one",
                self.count(count)
            ))),
        }
    }

    // Secrets that are shown once.

    /// Creates the file for the secrets in the answer to `command`, if the service shows them only there.
    fn secret_file(&self, command: &str) -> Result<Option<Once>, Error> {
        let pointers = self.spec.shown_once(command);
        if pointers.is_empty() {
            return Ok(None);
        }
        let left = self.spec.if_lost(command);
        Ok(Some(Once {
            file: file::SecretFile::new(self.matches, left)?,
            pointers,
            optional: self.spec.shown_if_sent(command),
            beside: self.spec.saved_beside(command),
            left,
        }))
    }

    /// Writes the secrets in `answer` to their file: one as it is, and several as JSON. `done` says what the
    /// service did.
    fn save_secret(&self, once: Once, answer: &Value, done: &str) -> Result<(), Error> {
        let of_answer = |pointer: &&'static str| {
            let secret = item::text(answer, pointer);
            let secret = secret.filter(|secret| !secret.is_empty() && !is_mask(secret));
            secret.ok_or(*pointer).map(|secret| (*pointer, secret))
        };
        let found = once.pointers.iter().map(of_answer);
        let (found, missing): (Vec<_>, Vec<_>) = found.partition(Result::is_ok);
        let found: Vec<_> = found.into_iter().flatten().collect();
        let missing = missing.into_iter().filter_map(Result::err);
        let why_not = |pointer: &&'static str| {
            let mut optional = once.optional.iter();
            optional.find(|(at, _)| at == pointer).map(|(_, why)| *why)
        };
        let (absent, missing): (Vec<_>, Vec<_>) =
            missing.partition(|pointer| why_not(pointer).is_some());
        let not_sent = format!(
            "the service did not send {}",
            spell_all(missing.iter().copied(), "or")
        );
        let content = match found.as_slice() {
            [] => Err(Error::Operational(not_sent.clone())),
            [(_, secret)] if once.pointers.len() == 1 => Ok(secret.clone()),
            _ => {
                let mut content = Value::Object(Map::new());
                let beside = once.beside.iter();
                let beside = beside.filter_map(|at| Some((*at, item::text(answer, at)?)));
                for (pointer, text) in beside.chain(found.iter().cloned()) {
                    item::set(&mut content, pointer, text.into());
                }
                Ok(format!("{content:#}\n"))
            }
        };
        let path = once.file.save(content, done)?;
        let path = path.display();
        if !missing.is_empty() {
            let left = once.left.map(|left| format!("; {left}"));
            return Err(Error::Operational(format!(
                "{done}, but {not_sent}, which it shows only once; what it sent is in {path}{}",
                left.unwrap_or_default()
            )));
        }
        let secrets = spell_all(found.iter().map(|(pointer, _)| *pointer), "and");
        self.output.status(&if found.len() == 1 {
            format!("the secret {secrets}, which the service shows only once, is in {path}")
        } else {
            format!("the secrets {secrets}, which the service shows only once, are in {path}")
        });
        for pointer in absent {
            self.output.status(&format!(
                "the service did not send `{}`: {}",
                spell(pointer),
                why_not(&pointer).unwrap_or_default()
            ));
        }
        Ok(())
    }

    // What was typed.

    fn text(&self, id: &str) -> Option<&str> {
        let value = self.matches.try_get_one::<String>(id).ok().flatten();
        value.map(String::as_str)
    }

    pub(super) fn path(&self) -> Option<&PathBuf> {
        self.matches.try_get_one("file").ok().flatten()
    }

    pub(super) fn dry_run(&self) -> bool {
        self.only_looks.get() || self.matches.get_flag("dry-run")
    }

    fn has_item(&self) -> bool {
        self.text("item").is_some()
    }

    /// The container that the flags name.
    pub(super) fn container(&self) -> Option<Container> {
        self.spec.containers.iter().find_map(|kind| {
            let name = self.text(kind.key())?.to_owned();
            Some(Container { kind: *kind, name })
        })
    }

    /// The rulebase that was typed, if the items are rules that have one.
    fn rulebase(&self) -> Option<&str> {
        self.text("rulebase").filter(|_| self.spec.has_rulebase)
    }

    /// The rulebase of a rule that is there: the one that was typed, or nothing if nobody knows. For a snippet, the
    /// service gives one list of both, whatever it is asked for, and no field says which rule is in which (a real
    /// tenant, 2026-12-26). In a folder it keeps them apart.
    fn rulebase_of(&self, item: &Value) -> Option<&str> {
        let homes = self.homes(item);
        let is_in_snippet = homes.iter().any(|home| home.kind == ContainerKind::Snippet);
        self.rulebase()
            .filter(|_| !is_in_snippet || item::text(item, RULEBASE).is_some())
    }

    /// Says once that the rule that was found may be in the other rulebase, if nobody knows. No message names one
    /// from then on.
    fn tell_unknown_rulebase(&self, found: &Value) {
        let Some(rulebase) = self
            .rulebase()
            .filter(|_| self.rulebase_of(found).is_none())
        else {
            return;
        };
        self.has_both_rulebases.set(true);
        self.output.status(&format!(
            "the service does not say in which rulebase a rule of a snippet is, so this one may be in another than \
             {rulebase}"
        ));
    }

    /// The same for an `import` of `items`, which finds rules that are there by their names.
    pub(super) fn tell_unknown_rulebases(&self, items: &[Value]) {
        let to_snippet = |item: &Value| {
            let container = self.container();
            let mut homes = container.into_iter().chain(self.homes(item));
            homes.any(|home| home.kind == ContainerKind::Snippet)
        };
        if let Some(rulebase) = self.rulebase()
            && items.iter().any(to_snippet)
        {
            self.output.status(&format!(
                "in a snippet, the service does not say in which rulebase a rule is, so one that was there already \
                 may be in another than {rulebase}"
            ));
        }
    }

    /// The container that every item of an `import` goes into, whatever the file says.
    pub(super) fn target(&self) -> Option<Container> {
        let is_on = matches!(self.matches.try_get_one("retarget"), Ok(Some(true)));
        is_on.then(|| self.container()).flatten()
    }

    /// Whether `--if-exists` has this value. Without the flag, `import` changes what is there.
    pub(super) fn if_exists_is(&self, value: &str) -> bool {
        self.text(flags::IF_EXISTS) == Some(value)
    }

    pub(super) fn require_container(&self) -> Result<(), Error> {
        if self.spec.containers.is_empty() || self.container().is_some() {
            return Ok(());
        }
        Err(Error::Usage(format!(
            "{} is required",
            command::container_flags(self.spec)
        )))
    }

    /// Without a container, the item can only be an ID.
    fn check_item(&self) -> Result<(), Error> {
        if self.spec.containers.is_empty() || self.container().is_some() {
            return Ok(());
        }
        let form = self.spec.identity.and_then(|identity| identity.form);
        if form.is_some_and(|form| form.fits(self.text("item").unwrap_or_default()))
            && self.api.offers().get
        {
            return Ok(());
        }
        Err(Error::Usage(format!(
            "{} is required to find an item by its name; only an ID is enough by itself",
            command::container_flags(self.spec)
        )))
    }

    /// An item with only the fields that were given as flags. Asks for a required secret when
    /// `creating`.
    fn typed_fields(&self, creating: bool) -> Result<Value, Error> {
        // First, before anything can fail.
        let stdin = |field: &&Field| self.is_on(&field.stdin_flag());
        let secrets = || {
            let fields = self.spec.fields.iter();
            fields.filter(|field| {
                matches!(field.kind, Kind::Secret(_)) && (creating || !field.only_on_create)
            })
        };
        if secrets().filter(stdin).count() > 1 {
            return Err(Error::Usage(
                "only one secret can come from standard input; use a file for the others".into(),
            ));
        }
        let mut item = Value::Object(Map::new());
        for field in secrets() {
            let secret = if stdin(&field) {
                Secret::from_stdin()?
            } else if let Some(path) = self.matches.get_one::<PathBuf>(&field.file_flag()) {
                Secret::from_file(path)?
            } else {
                continue;
            };
            item::set(&mut item, &field.pointer, secret.expose().into());
        }
        let name = self
            .spec
            .identity
            .and_then(|identity| identity.name_pointer());
        if let (Some(pointer), Some(name)) = (name, self.text("name")) {
            item::set(&mut item, pointer, name.into());
        }
        for field in &self.spec.fields {
            if field.only_on_create && !creating {
                continue;
            }
            let value = match field.kind {
                Kind::Secret(_) | Kind::ReadOnly | Kind::InFile => None,
                Kind::FromFile(read) => match self.matches.get_one::<PathBuf>(field.flag) {
                    Some(path) => Some(read(path).map_err(|error| {
                        Error::Operational(format!("`--{}`: {error}", field.flag))
                    })?),
                    None => None,
                },
                Kind::Text | Kind::Choice(_) => self.text(field.flag).map(Value::from),
                Kind::Boolean => self.text(field.flag).map(|text| (text == "true").into()),
                Kind::Integer => self.matches.get_one::<i64>(field.flag).map(|n| (*n).into()),
                Kind::Number => self
                    .matches
                    .get_one::<Number>(field.flag)
                    .map(|number| number.clone().into()),
                Kind::Texts => self
                    .matches
                    .get_many::<String>(field.flag)
                    .map(|texts| texts.cloned().collect::<Vec<_>>().into()),
            };
            if let (Kind::Texts, Some(names)) = (&field.kind, &value) {
                self.refuse_odd_names(field, field.flag, &item::texts(names))?;
            }
            if let Some(value) = value {
                self.refuse_secret_address(field, &value)?;
                item::set(&mut item, &field.pointer, value);
            }
        }
        if creating {
            // Last, so that nobody types a secret for a command that cannot work.
            self.require_container()?;
            for field in secrets().filter(|field| field.required && field.group.is_none()) {
                if !item::is_set(&item, &field.pointer) {
                    let mut label = field.flag.replace('-', " ");
                    label[..1].make_ascii_uppercase();
                    let secret = Secret::from_prompt(&label)?;
                    item::set(&mut item, &field.pointer, secret.expose().into());
                }
            }
        }
        let mut fields = self.spec.fields.iter();
        if fields.any(|field| matches!(field.kind, Kind::FromFile(_))) {
            // Such a file can have secrets in it too, and masks.
            self.learn_given(&item)?;
            self.check_file(&item, Needs::Nothing)?;
        }
        Ok(item)
    }

    /// Fails if `flag` has a name that `field` takes from no flag.
    pub(super) fn refuse_odd_names(
        &self,
        field: &Field,
        flag: &str,
        names: &[String],
    ) -> Result<(), Error> {
        if !field.without_commas {
            return Ok(());
        }
        if names.iter().any(|name| name.contains(',')) {
            return Err(Error::Usage(format!(
                "`--{flag}` takes one name each time, without a comma; repeat the flag for more, and put a name \
                 with a comma in a file"
            )));
        }
        if !names.iter().all(|name| is_plain(name)) {
            return Err(Error::Usage(format!("`--{flag}` {PLAIN}")));
        }
        Ok(())
    }

    /// Fails if a flag has an address that is a secret or has one in it, which other users of the machine could
    /// see.
    fn refuse_secret_address(&self, field: &Field, value: &Value) -> Result<(), Error> {
        let pointer = field.pointer.as_str();
        let mut item = Value::Object(Map::new());
        item::set(&mut item, pointer, value.clone());
        let is_secret = || {
            let mut rules = self.secrets().filter(|rule| rule.pointer == pointer);
            rules.any(|rule| !rule.find(&item).is_empty())
        };
        let advice = "give it in a file or on standard input, with `--file`";
        // Each of a list, without the names that may stand between them.
        let addresses = self.addresses(&item);
        let addresses = addresses.iter().filter_map(|at| item.pointer(at));
        let mut texts = addresses.flat_map(item::texts);
        texts.try_for_each(|text| refuse_secret_address(field.flag, &text, is_secret, advice))
    }

    fn is_on(&self, flag: &str) -> bool {
        self.matches.get_flag(flag)
    }

    // Requests.

    fn tenant(&self) -> Result<&Tenant, Error> {
        self.tenant.as_ref().map_err(Clone::clone)
    }

    /// Runs `work` with a client for the tenant, in the workspace and for the parent that were typed.
    pub(super) fn online<T>(
        &self,
        work: impl AsyncFnOnce(&Link) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.connected(async |connection| {
            let link = self.link(connection).await?;
            work(&link).await
        })
    }

    /// Runs `work` with a connection for the tenant.
    pub(super) fn connected<T>(
        &self,
        work: impl AsyncFnOnce(&Connection) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let tenant = self.tenant()?;
        let mut result = None;
        runtime::block_on(|session| async {
            let connection = Connection::new(tenant, session)?;
            result = Some(work(&connection).await?);
            Ok(())
        })?;
        result.ok_or_else(|| Error::Operational("the command did not finish".into()))
    }

    /// The region that was typed or that of the tenant, for a service that needs one with each request.
    pub(super) fn region_of_tenant(&self) -> Result<Option<String>, Error> {
        if !self.spec.has_region_of_tenant {
            return Ok(None);
        }
        let region = self.tenant()?.region(self.program, self.text("region"))?;
        Ok(Some(region))
    }

    async fn link(&self, connection: &Connection) -> Result<Link, Error> {
        let mut link = self.own_link(connection).await?;
        if let Some(parent) = &self.spec.parent
            && let Some(typed) = self.text(parent.flag)
        {
            let known = match self.parent.get() {
                Some(known) => known.clone(),
                None => {
                    let found = parent.find(self, connection, typed).await?;
                    self.parent.get_or_init(|| found).clone()
                }
            };
            link.scopes.insert(parent.flag.into(), known);
        }
        Ok(link)
    }

    /// The same without the parent.
    pub(super) async fn own_link(&self, connection: &Connection) -> Result<Link, Error> {
        let mut scopes = HashMap::new();
        for flag in &self.spec.scopes {
            let id = flag.get_id().as_str();
            let typed = self.text(id).map(str::to_owned);
            let is_on = matches!(self.matches.try_get_one::<bool>(id), Ok(Some(true)));
            if let Some(value) = typed.or_else(|| is_on.then(String::new)) {
                scopes.insert(id.to_owned(), value);
            }
        }
        if let Some(region) = self.region_of_tenant()? {
            scopes.insert("region".into(), region);
        }
        if let Some(form) = self.spec.workspace {
            if let (None, Some(typed)) = (self.workspace.get(), self.text("workspace")) {
                let found = workspace::find(self, connection, typed, form).await?;
                self.workspace.get_or_init(|| found);
            }
            // Without a value, the calls are not told.
            let known = self.workspace.get();
            if let Some(known) = known.filter(|known| !known.value.is_empty()) {
                scopes.insert("workspace".into(), known.value.clone());
            }
        }
        let mut filters = self.spec.filters.iter();
        if filters.any(|filter| filter.get_id() == flags::IN_WORKSPACE)
            && let Some(typed) = self.text(flags::IN_WORKSPACE)
        {
            let found = workspace::find(self, connection, typed, WorkspaceForm::Uuid).await?;
            scopes.insert(flags::IN_WORKSPACE.into(), found.value);
        }
        if self.spec.test.is_some()
            && matches!(self.matches.try_get_one::<bool>("validate"), Ok(Some(true)))
        {
            scopes.insert("validate".into(), String::new());
        }
        if self.spec.draft.is_some() && self.is_draft() {
            scopes.insert("draft".into(), String::new());
        }
        if self.wants_published() {
            scopes.insert(PUBLISHED.into(), String::new());
        }
        let is_told = self.spec.workspace == Some(WorkspaceForm::ScopeName(ToldBy::Transport));
        let scope = self.workspace.get().filter(|_| is_told);
        let scope = scope.map_or("", |scope| scope.value.as_str());
        let service = self.spec.service;
        let client = match self.spec.largest_answer {
            Some(bytes) => connection.client_for_answers_of(service, bytes)?,
            None => connection.client_in_workspace(service, scope)?,
        };
        Ok(Link { client, scopes })
    }

    /// The same as [`read`](Self::read), from `all` if that has the list already.
    async fn read_once(
        &self,
        link: &Link,
        all: &OnceCell<Vec<Value>>,
        want: Want<'_>,
    ) -> Result<Vec<Value>, Error> {
        let filter = want.filter;
        let items = match all.get() {
            Some(items) => items,
            None => {
                let want = Want {
                    name: None,
                    filter: None,
                    ..want
                };
                let items = self.read(link, want).await?.items;
                all.get_or_init(|| items)
            }
        };
        let fits = |item: &&Value| filter.is_none_or(|filter| filter(item));
        Ok(items.iter().filter(fits).cloned().collect())
    }

    /// Reads a list and makes its secrets known.
    pub(super) async fn read(&self, link: &Link, want: Want<'_>) -> Result<Listed, Error> {
        let key = self.spec.identity.map(key_of);
        let paging = self.api.offers().list.unwrap_or(Paging::Whole);
        // The error of a request that failed says enough by itself, unless only the answer is not as promised.
        let has_answer = Rc::new(Cell::new(false));
        let call = |query, position| -> Answer<Page> {
            let answer = self.api.list(link, query, position);
            let has_answer = has_answer.clone();
            Box::pin(async move {
                let answer = answer.await;
                has_answer.set(match &answer {
                    Err(Failure::Sdk(error)) => error.kind() == ErrorKind::Decode,
                    answer => answer.is_ok(),
                });
                answer
            })
        };
        let is_no_id = want.is_no_id;
        let listed = page::read(paging, &call, key, want).await;
        let one = self.spec.names.one;
        let mut listed = listed.map_err(|error| match error {
            Error::Operational(why)
                if self.spec.id_is_enough && has_answer.get() && !self.always_lists =>
            {
                Error::Operational(if is_no_id {
                    format!("there is no {one} with that ID, and whether one has it as its name is not known: {why}")
                } else {
                    format!("{why}; a command with the ID of one {one} works without the list")
                })
            }
            other => other,
        })?;
        if let Some(rulebase) = self.rulebase() {
            // Then nobody knows which rules the list has.
            if listed
                .items
                .iter()
                .any(|item| self.is_of_other_rulebase(item))
            {
                return Err(Error::Operational(format!(
                    "the list of the rulebase {rulebase} has a rule that says that it is in another one, so scm \
                     does nothing with it"
                )));
            }
        }
        for item in &mut listed.items {
            self.learn(item);
            for pointer in &self.spec.not_in_list {
                item::remove(item, pointer);
            }
        }
        Ok(listed)
    }

    /// Whether `item` says itself that it is in another rulebase than the one that was typed.
    fn is_of_other_rulebase(&self, item: &Value) -> bool {
        match (self.rulebase(), item::text(item, RULEBASE)) {
            (Some(rulebase), Some(own)) => !own.eq_ignore_ascii_case(rulebase),
            _ => false,
        }
    }

    /// Reads one item by what the API's calls take, or returns nothing if there is none.
    pub(super) async fn read_one(&self, link: &Link, id: &str) -> Result<Option<Value>, Failure> {
        match self.api.get(link, id).await {
            Ok(item) => {
                self.learn(&item);
                if self.is_of_other_rulebase(&item) {
                    let what = self.label_in(&item, None);
                    let typed = self.rulebase().unwrap_or_default();
                    return Err(Failure::Own(Error::Operational(format!(
                        "{what} says that it is in another rulebase than {typed}, so nothing was done"
                    ))));
                }
                // What is changed or deleted next is the item in the answer.
                if let Some(identity) = self.spec.identity {
                    let form = identity.form.unwrap_or(IdForm::Any);
                    let problem = match item::text(&item, identity.key) {
                        Some(own) if form.is_same(&own, id) => return Ok(Some(item)),
                        Some(_) => "the service answered with another item than the one asked for",
                        None => {
                            "the service answered without saying which item it is, so nothing can \
                             be done with it"
                        }
                    };
                    return Err(Failure::Own(Error::Operational(problem.into())));
                }
                Ok(Some(item))
            }
            Err(failure) if failure.status() == Some(404) => Ok(None),
            // With a version in the request, that can be what the service refuses.
            Err(failure)
                if failure.status() == Some(400)
                    && self.spec.bad_request_is_missing
                    && !link.scopes.contains_key(PUBLISHED) =>
            {
                Ok(None)
            }
            Err(failure) => Err(failure),
        }
    }

    /// The item as `get` returns it, which may have more fields than in the list.
    pub(super) async fn read_whole(&self, link: &Link, id: &str) -> Result<Option<Value>, Error> {
        Ok(self.read_one(link, id).await?)
    }

    async fn whole(&self, link: &Link, found: Found) -> Result<Found, Error> {
        if found.is_whole || !self.api.offers().get {
            return Ok(found);
        }
        match self.read_whole(link, &found.id).await? {
            Some(mut item) => {
                self.keep_container(&mut item, &found.item);
                Ok(Found {
                    item,
                    is_whole: true,
                    ..found
                })
            }
            None => Err(self.missing(&[])),
        }
    }

    /// Lets `item` live where the same one in a list does, if it does not say it itself. For the folders of Prisma
    /// Access, a real tenant (2026-12-26) answered for the ID of an IPsec tunnel, an IKE gateway or a crypto profile
    /// without the folder, and only the list had it.
    pub(super) fn keep_container(&self, item: &mut Value, listed: &Value) {
        if self.homes(item).is_empty() && !self.homes(listed).is_empty() {
            for kind in self.spec.containers {
                if let Some(name) = listed.pointer(kind.pointer()) {
                    item::set(item, kind.pointer(), name.clone());
                }
            }
        }
    }

    /// The same for an item that was read by its ID, with a look at the list of `container`.
    async fn find_container(
        &self,
        link: &Link,
        item: &mut Value,
        container: Option<&Container>,
    ) -> Result<(), Error> {
        let (Some(container), Some(name), Some(id)) =
            (container, self.name_of(item), self.id_of(item))
        else {
            return Ok(());
        };
        if !self.homes(item).is_empty() {
            return Ok(());
        }
        let form = self.spec.identity.and_then(|identity| identity.form);
        let form = form.unwrap_or(IdForm::Any);
        let is_it = |one: &Value| self.id_of(one).is_some_and(|own| form.is_same(&own, &id));
        let want = Want {
            name: Some(name),
            filter: Some(&is_it),
            ..Want::all(Some(container.clone()))
        };
        if let Some(listed) = self.read(link, want).await?.items.first() {
            self.keep_container(item, listed);
        }
        Ok(())
    }

    /// Finds the one item that was typed.
    pub(super) async fn find(&self, link: &Link) -> Result<Found, Error> {
        let typed = self.text("item").unwrap_or_default();
        self.find_item(link, typed).await
    }

    /// Finds the second item of an action, which `flag` names, where the first one lives.
    async fn find_another(&self, link: &Link, flag: &str, first: &Found) -> Result<Found, Error> {
        let typed = self.text(flag).unwrap_or_default();
        let home = || self.homes(&first.item).into_iter().next();
        let container = self.container().or_else(home);
        let other = self.find_in(link, typed, container, true).await;
        let other = other.and_then(|other| {
            self.refuse_made_by_service(&other.item)?;
            Ok(other)
        });
        let other = other.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("`--{flag}`: {why}")),
            other => other,
        })?;
        let form = self.spec.identity.and_then(|identity| identity.form);
        if form.unwrap_or(IdForm::Any).is_same(&other.id, &first.id) {
            return Err(self.names_itself(flag));
        }
        Ok(other)
    }

    fn names_itself(&self, flag: &str) -> Error {
        let one = self.spec.names.one;
        Error::Usage(format!(
            "`--{flag}` names the same {one} as the command; it takes another one"
        ))
    }

    /// Finds one item by its ID or name. Every page is read before a name counts as
    /// unique or missing, and a word that is the ID of one item and the name of another is an error.
    pub(super) async fn find_item(&self, link: &Link, typed: &str) -> Result<Found, Error> {
        self.find_in(link, typed, self.container(), false).await
    }

    /// The same in `container`. `is_second` says that it is the second item of an action.
    async fn find_in(
        &self,
        link: &Link,
        typed: &str,
        container: Option<Container>,
        is_second: bool,
    ) -> Result<Found, Error> {
        let missing = |elsewhere: &[Container]| {
            let container = container.as_ref();
            self.missing_in(elsewhere, container, is_second)
        };
        let Some(identity) = self.spec.identity else {
            let item = self.read_one(link, "").await?.ok_or_else(|| {
                Error::Operational(format!("the tenant has no {}", self.spec.names.one))
            })?;
            return Ok(Found {
                id: String::new(),
                item,
                updated_by: String::new(),
                other_id: None,
                is_whole: true,
            });
        };
        let has_get = self.api.offers().get;
        let mut items = Vec::new();
        let mut is_whole = false;
        let mut elsewhere: Vec<Value> = Vec::new();

        let is_key = identity.name.is_none();
        let form = identity.form.unwrap_or(IdForm::Any);
        if is_key && identity.slug.is_none() && !form.fits(typed) {
            // The SDK would only say that the request is not valid.
            return Err(missing(&[]));
        }
        let fits = |item: &Value| {
            item::text(item, identity.key).is_some_and(|id| form.is_same(&id, typed))
                || self.is_called(item, typed)
        };
        let mut of_rulebase = None;
        let only_id = !self.spec.containers.is_empty() && container.is_none();
        // An ID of any form would mean a request for every name, so the list answers for both.
        let direct = has_get && (is_key || only_id || (form != IdForm::Any && form.fits(typed)));
        if direct && let Some(mut item) = self.read_one(link, typed).await? {
            self.find_container(link, &mut item, container.as_ref())
                .await?;
            if self.lives_in(&item, container.as_ref()) {
                if let Some(rulebase) = self.rulebase() {
                    of_rulebase = self
                        .list_of_rulebase(link, rulebase, &item, container.as_ref(), &fits)
                        .await?;
                }
                items.push(item);
                is_whole = true;
            } else {
                elsewhere.push(item);
            }
        }
        let has_it = is_whole && self.spec.id_is_enough;
        if !(direct && (is_key || only_id || has_it)) {
            let list_has_id = !direct && form.fits(typed);
            let want = Want {
                // A list of one name would not have the item with that ID or slug.
                name: (!list_has_id && identity.slug.is_none()).then(|| typed.to_owned()),
                filter: Some(&fits),
                is_no_id: direct && !is_whole && elsewhere.is_empty(),
                ..Want::all(container.clone())
            };
            let listed = match of_rulebase {
                Some(listed) => listed,
                None => match self.all {
                    Some(all) => self.read_once(link, all, want).await?,
                    None => self.read(link, want).await?.items,
                },
            };
            for item in listed {
                if !self.lives_in(&item, container.as_ref()) {
                    elsewhere.push(item);
                } else {
                    // Two without an ID are not the same item.
                    let key = key_of(identity).of(&item);
                    let is_same =
                        |known: &Value| key.is_some() && key_of(identity).of(known) == key;
                    if !items.iter().any(is_same) {
                        items.push(item);
                    }
                }
            }
        }
        // The name of an archived item can belong to a new one. An ID still means the archived one.
        let is_meant = |item: &Value| {
            !self.is_deleted(item)
                || item::text(item, identity.key).is_some_and(|id| form.is_same(&id, typed))
        };
        if self.spec.deleted_text.is_some() && items.iter().any(is_meant) {
            items.retain(is_meant);
        }
        match items.len() {
            0 => {
                // To name the container of one that the service made itself would not help.
                let can_help =
                    |item: &&Value| self.only_reads || self.refuse_made_by_service(item).is_ok();
                let mut homes: Vec<Container> = Vec::new();
                for home in elsewhere
                    .iter()
                    .filter(can_help)
                    .flat_map(|item| self.homes(item))
                {
                    if !homes.contains(&home) {
                        homes.push(home);
                    }
                }
                if let (true, Some(item)) = (homes.is_empty(), elsewhere.first()) {
                    self.refuse_made_by_service(item)?;
                }
                if link.scopes.contains_key(PUBLISHED) {
                    let looked =
                        Box::pin(self.missing_in_published(link, typed, container.clone()));
                    return Err(looked.await);
                }
                Err(missing(&homes))
            }
            1 => {
                let item = items.remove(0);
                if !is_second {
                    self.tell_unknown_rulebase(&item);
                }
                if self.lacks_id(&item) && !self.spec.containers.is_empty() {
                    if !self.only_reads {
                        self.refuse_made_by_service(&item)?;
                    }
                    // Nothing can read it again, so what the list has is all there is.
                    return Ok(Found {
                        id: String::new(),
                        item,
                        updated_by: String::new(),
                        other_id: None,
                        is_whole: true,
                    });
                }
                let id = item::text(&item, identity.key).ok_or_else(|| {
                    Error::Operational(
                        "the service sent an item without its ID, so nothing can be done with it"
                            .into(),
                    )
                })?;
                Ok(Found {
                    id,
                    item,
                    updated_by: String::new(),
                    other_id: None,
                    is_whole,
                })
            }
            // Their labels would all be the same.
            count if items.iter().all(|item| key_of(identity).of(item).is_none()) => {
                Err(Error::Operational(format!(
                    "{} have that name, and they have no ID to tell them apart; `list --name` shows them",
                    self.count(count)
                )))
            }
            // Their labels would all be the same here too.
            count if identity.name.is_none() && !identity.told_apart_by.is_empty() => {
                let labels = items.iter().take(MOST_MATCHES).map(|item| {
                    let fields = identity.told_apart_by.iter().map(|pointer| {
                        let text = item::text(item, pointer).unwrap_or_default();
                        format!("{} {}", spell(pointer), terminal::cut(redact::text(&text)))
                    });
                    fields.collect::<Vec<_>>().join(", ")
                });
                Err(Error::Operational(format!(
                    "more than one {} has that ID, {count} in all; `--help` says what to do then: {}",
                    self.spec.names.one,
                    labels.collect::<Vec<_>>().join("; ")
                )))
            }
            _ => {
                let by = if identity.told_apart_by.is_empty() {
                    "an ID"
                } else {
                    "a name or an ID"
                };
                Err(several(by, items.iter().map(|item| self.label(item))))
            }
        }
    }

    /// The error for an item that is not published. It says that the draft has it only if a look there finds it.
    async fn missing_in_published(
        &self,
        link: &Link,
        typed: &str,
        container: Option<Container>,
    ) -> Error {
        let mut draft = Link {
            client: link.client.clone(),
            scopes: link.scopes.clone(),
        };
        draft.scopes.remove(PUBLISHED);
        let one = self.spec.names.one;
        let without = "`get` without `--published` shows it";
        match self.find_in(&draft, typed, container.clone(), false).await {
            Ok(found) if found.id == typed => {
                Error::Operational(format!("this {one} is only in the draft; {without}"))
            }
            // The published version may have it under another name.
            Ok(found) => Error::Operational(format!(
                "only the draft has the {one} with that name; {without}. If it was published under another name, \
                 its ID {} finds it with `--published`",
                found.id
            )),
            Err(_) => self.missing_in(&[], container.as_ref(), false),
        }
    }

    /// The list of the rulebase where `item` lives, of which only what `fits`, or nothing if the item lives nowhere,
    /// which `get` says.
    /// A service that finds a rule by its ID does not say in which rulebase it is. So this fails if the list does not
    /// have it.
    async fn list_of_rulebase(
        &self,
        link: &Link,
        rulebase: &str,
        item: &Value,
        container: Option<&Container>,
        fits: &dyn Fn(&Value) -> bool,
    ) -> Result<Option<Vec<Value>>, Error> {
        let home = || self.homes(item).into_iter().next();
        let Some(container) = container.cloned().or_else(home) else {
            // Every change is refused for the same reason.
            if self.only_reads && item::text(item, RULEBASE).is_none() {
                self.output.status(&format!(
                    "{} names no folder, snippet or device, so scm could not check that it is in the rulebase \
                     {rulebase}",
                    self.label_in(item, None)
                ));
            }
            return Ok(None);
        };
        let want = Want {
            filter: Some(fits),
            ..Want::all(Some(container))
        };
        let listed = self.read(link, want).await?.items;
        let form = self.spec.identity.and_then(|identity| identity.form);
        let form = form.unwrap_or(IdForm::Any);
        let id = self.id_of(item).unwrap_or_default();
        let is_it = |one: &Value| self.id_of(one).is_some_and(|own| form.is_same(&own, &id));
        if listed.iter().any(is_it) {
            return Ok(Some(listed));
        }
        Err(Error::Operational(format!(
            "{} is not in the list of the rulebase {rulebase}, so nothing was done; look for it in the other rulebase",
            self.label_in(item, None)
        )))
    }

    /// `elsewhere` is where the items live that would fit, but are not in the container given.
    pub(super) fn missing(&self, elsewhere: &[Container]) -> Error {
        self.missing_in(elsewhere, self.container().as_ref(), false)
    }

    /// The same for one that was looked for in `container`.
    fn missing_in(
        &self,
        elsewhere: &[Container],
        container: Option<&Container>,
        is_second: bool,
    ) -> Error {
        let one = self.spec.names.one;
        let by = match self.spec.identity {
            Some(Identity { form: None, .. }) => "name",
            Some(Identity { name: None, .. }) => "ID",
            _ if container.is_none() && !self.spec.containers.is_empty() => "ID",
            Some(Identity { slug: Some(_), .. }) => "name, ID or slug",
            _ => "name or ID",
        };
        Error::Operational(if !elsewhere.is_empty() {
            let mut places = elsewhere.iter().map(Container::in_words);
            let last = places.next_back().unwrap_or_default();
            let others: Vec<String> = places.collect();
            let places = if others.is_empty() {
                last
            } else {
                format!("{} and {last}", others.join(", "))
            };
            if is_second {
                let place = self.whole_place("in");
                return Error::Operational(format!(
                    "no {one} with that {by} lives in the same container{place}; there is one in {places}"
                ));
            }
            let within = self
                .rulebase()
                .filter(|_| !self.has_both_rulebases.get())
                .map(|rulebase| format!("the rulebase {rulebase} of "));
            let within = within.unwrap_or_default();
            format!(
                "no {one} with that {by} lives in {within}the container given; there is one in {places}, so name \
                 that container to act on it"
            )
        } else {
            let limit = self.spec.finding_limit();
            let changes = self.spec.id_changes();
            let changes = changes.then(|| format!("the {PREFER_THE_NAME}"));
            let container = self.container().map(|container| {
                format!(
                    "check `--{}` too, because the service may say the same if there is no such {0}",
                    container.kind.key()
                )
            });
            let more = limit.into_iter().chain(changes).chain(container);
            let more: String = more.map(|more| format!("; {more}")).collect();
            let place = self.rulebase_in("in").unwrap_or_default();
            // Without a tenant or a region no request was made, and so nothing is missing.
            let region = self.region_of_tenant().ok().flatten();
            let region = region.map(|region| {
                format!(" in the region {region}; a wrong region can look like this")
            });
            let region = region.unwrap_or_default();
            let version = if self.wants_published() {
                " in what is published"
            } else {
                ""
            };
            format!("there is no {one} with that {by}{version}{place}{region}{more}")
        })
    }

    // Changes.

    /// What the changes in `given`, which may also have what is never sent, make of `current`, or nothing if it
    /// is like that already. Only the changes were checked: what the service itself has in the item is not for
    /// the user to repair.
    pub(super) fn change(&self, current: &Value, given: &Value) -> Result<Option<Change>, Error> {
        let changes = &self.new_body(given);
        self.refuse_deleted(current)?;
        self.refuse_made_by_service(current)?;
        self.refuse_unlisted(current, given)?;
        self.refuse_blank(changes, current)?;
        let mut result = current.clone();
        for field in &self.spec.fields {
            if field.group.is_some() && item::is_set(changes, field.place()) {
                self.drop_others(&mut result, field);
            }
        }
        item::merge(&mut result, changes);
        self.settle_kinds(current, &mut result, changes)?;
        self.keep_encrypted(current, &mut result, changes)?;
        for field in self.spec.fields.iter().filter(|field| field.required) {
            let is_missing = match field.object {
                // The file may have only another part of the object, which was enough if the item had this one.
                Some(object) => item::is_set(changes, object),
                // A null in the file took out what the item had. As for `replace`, that can be right for a secret.
                None => {
                    field.group.is_none()
                        && !field.only_on_create
                        && !matches!(field.kind, Kind::Secret(_))
                        && item::is_set(current, &field.pointer)
                }
            };
            if is_missing && !item::is_set(&result, &field.pointer) {
                return Err(Error::Operational(format!(
                    "`{}` is required",
                    spell(&field.pointer)
                )));
            }
            // A null in the file took out the only one that the item had.
            if let Some(group) = field.group
                && self.count_set(current, group) > 0
                && self.count_set(&result, group) == 0
            {
                return Err(self.needs_one_of(group, "exactly"));
            }
        }
        let mut before = current.clone();
        let fields = self.spec.fields.iter();
        for field in fields.filter(|field| matches!(field.kind, Kind::Number)) {
            for item in [&mut before, &mut result] {
                if let Some(value) = item.pointer_mut(&field.pointer) {
                    settle_number(value);
                }
            }
        }
        if let Some(settle) = self.spec.settle {
            settle(&mut before, &mut result, given)?;
        }
        if result == before {
            return Ok(None);
        }
        let mut body = result.clone();
        self.strip_change(&mut body);
        if self.api.offers().update {
            self.keep_changes(&mut body, &before);
        }
        let is_whole = !self.api.offers().update;
        if is_whole {
            self.drop_nulls_beside_one(&mut body);
        }
        // What only the service sets is not sent, so it is not lost either.
        let mut current = current.clone();
        self.strip(&mut current);
        let current = &current;
        // First, because it may add what the item has, and that can be a mask as well.
        self.prepare(&mut body, (!is_whole).then_some(&before))?;
        for rule in self.secrets() {
            if rule.when_unchanged == WhenUnchanged::LeaveOut {
                for pointer in rule.find(&body) {
                    if changes.pointer(&pointer).is_none() {
                        item::remove(&mut body, &pointer);
                    }
                }
            } else if let Some(lost) = self.lost_secret(current, &body, changes, rule, is_whole) {
                return Err(self.needs_secret(&lost));
            }
        }
        for pattern in self.undeclared_patterns([current, &body]) {
            let rule = Rule::always(&pattern, WhenUnchanged::SendBack);
            if loses_secret(current, &body, changes, rule, is_whole) {
                return Err(self.needs_secret(&pattern));
            }
        }
        for field in &self.spec.fields {
            if let (Kind::InFile, Some(or)) = (&field.kind, field.or)
                && changes.pointer(&field.pointer).is_some()
            {
                item::remove(&mut result, or);
            }
        }
        for pointer in self.addresses(&body) {
            // Its mask can be encoded. One that the user gave was checked already.
            let address = body.pointer(&pointer).and_then(Value::as_str);
            if changes.pointer(&pointer).is_none()
                && address.is_some_and(|address| redact::is_hidden_address(address, shows_mask))
            {
                return Err(self.needs_secret(&item::pattern(&body, &pointer)));
            }
        }
        self.foresee_status(&mut result);
        Ok(Some(Change { body, result }))
    }

    /// What the description does with a body before it is sent. `current` is given if `body` has only
    /// changes.
    pub(super) fn prepare(&self, body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
        if let Some(prepare) = self.spec.prepare {
            prepare(body, current)?;
        }
        match self.spec.draft.as_ref().filter(|_| !self.is_draft()) {
            Some(draft) => (draft.can_run)(body),
            None => Ok(()),
        }
    }

    /// What the description corrects in the body of a new item.
    pub(super) fn settle_new(&self, body: &mut Value, given: &Value) -> Result<(), Error> {
        self.refuse_unlisted(&Value::Null, given)?;
        self.settle_kinds(&Value::Null, body, given)?;
        match self.spec.settle {
            Some(settle) => settle(&mut Value::Null, body, given),
            None => Ok(()),
        }
    }

    fn is_draft(&self) -> bool {
        matches!(self.matches.try_get_one::<bool>("draft"), Ok(Some(true)))
    }

    /// Fails if `item`, in which nothing is to change, is only a draft, and that is not what was asked for.
    pub(super) fn refuse_draft(&self, item: &Value) -> Result<(), Error> {
        match self.spec.draft.as_ref().filter(|_| !self.is_draft()) {
            Some(draft) if item["status"] == "DRAFT" => Err(Error::Operational(format!(
                "nothing differs, but the {} is still a DRAFT; {}, and `--draft` accepts it as it is",
                self.spec.names.one, draft.run_again
            ))),
            _ => Ok(()),
        }
    }

    /// Puts the status that a change leads to into `result`, or none if a run decides it.
    fn foresee_status(&self, result: &mut Value) {
        if self.spec.draft.is_none() {
            return;
        }
        if self.is_draft() {
            item::set(result, "/status", "DRAFT".into());
        } else {
            item::remove(result, "/status");
        }
    }

    /// Says once what the service runs when it saves something, before it is asked to.
    pub(super) fn tell_run(&self) {
        let Some(draft) = &self.spec.draft else {
            return;
        };
        if self.has_told_run.replace(true) {
            return;
        }
        let verb = match (self.dry_run(), self.is_draft()) {
            (false, false) => "runs",
            (false, true) => "does not run",
            (true, false) => "would run",
            (true, true) => "would not run",
        };
        let why = if self.is_draft() {
            ", because of `--draft`"
        } else {
            ""
        };
        let runs = draft.runs;
        self.output
            .status(&format!("the service {verb} {runs}{why}"));
    }

    /// Leaves only what differs from `current` in `body`, and adds the version. An object with a change in
    /// it stays whole, because an API may replace it.
    fn keep_changes(&self, body: &mut Value, current: &Value) {
        let mut before = current.clone();
        self.strip_change(&mut before);
        if let (Value::Object(fields), Value::Object(before)) = (&mut *body, before) {
            for key in before.keys() {
                // Another field of its group took its place.
                fields.entry(key).or_insert(Value::Null);
            }
            fields.retain(|key, value| before.get(key) != Some(value));
        }
        if let Some(pointer) = self.spec.version
            && let Some(version) = current.pointer(pointer)
        {
            item::set(body, pointer, version.clone());
        }
    }

    /// Fails if a file is for another item than `current`, for another version of it, or for another container.
    fn refuse_other(&self, current: &Value, given: &Value) -> Result<(), Error> {
        let own = self.containers_of(current);
        let mut named = self.containers_of(given).into_iter();
        if let Some(other) = named.find(|named| !own.contains(named)) {
            return Err(Error::Operational(format!(
                "the definition has another `{}` than the item: an item cannot move to another \
                 container",
                other.kind.key()
            )));
        }
        let key = self.spec.identity.map(|identity| identity.key);
        let same = [
            key.map(|key| (key, "it is for another item")),
            self.spec.version.map(|version| (version, CHANGED)),
        ];
        for (pointer, why) in same.into_iter().flatten() {
            let now = current.pointer(pointer);
            if item::is_set(given, pointer) && now.is_some() && given.pointer(pointer) != now {
                return Err(Error::Operational(format!(
                    "the definition has another `{}` than the item: {why}",
                    spell(pointer)
                )));
            }
        }
        Ok(())
    }

    /// What replaces `current` by `definition`.
    fn replacement(&self, current: &Value, definition: &Value) -> Result<Change, Error> {
        self.refuse_deleted(current)?;
        self.refuse_made_by_service(current)?;
        self.refuse_fixed(current, definition)?;
        self.refuse_blank(definition, current)?;
        let mut result = definition.clone();
        self.drop_nulls_beside_one(&mut result);
        for pointer in self.kept() {
            if let Some(now) = current.pointer(pointer) {
                item::set(&mut result, pointer, now.clone());
            }
        }
        for field in self.spec.fields.iter().filter(|field| field.must_stay) {
            match current.pointer(&field.pointer) {
                Some(now) => item::set(&mut result, &field.pointer, now.clone()),
                None => item::remove(&mut result, &field.pointer),
            }
        }
        self.refuse_other(current, definition)?;
        for container in self.containers_of(current) {
            item::set(&mut result, container.kind.pointer(), container.name.into());
        }
        self.leave_out_folder(&mut result);
        let key = self.spec.identity.map(|identity| identity.key);
        for pointer in key.into_iter().chain(self.spec.version) {
            if let Some(now) = current.pointer(pointer).filter(|now| !now.is_null())
                && !item::is_set(definition, pointer)
            {
                item::set(&mut result, pointer, now.clone());
            }
        }
        self.settle_kinds(current, &mut result, definition)?;
        self.keep_encrypted(current, &mut result, definition)?;
        if let Some(settle) = self.spec.settle {
            settle(&mut current.clone(), &mut result, definition)?;
        }
        let mut body = result.clone();
        self.strip_change(&mut body);
        let undeclared = self.undeclared_patterns([current, &body]);
        let undeclared = undeclared.iter();
        let undeclared = undeclared.map(|pattern| Rule::always(pattern, WhenUnchanged::SendBack));
        for rule in self.secrets().chain(undeclared) {
            if let Some(lost) = self.lost_secret(current, &body, definition, rule, true) {
                return Err(Error::Operational(format!(
                    "the definition has no `{}`, a secret that the item would lose; put it in, or \
                     set it to null to remove it",
                    spell(&lost)
                )));
            }
        }
        self.prepare(&mut body, None)?;
        self.foresee_status(&mut result);
        Ok(Change { body, result })
    }

    /// Fails if a file gives another value to what only `create` can set. `current` has to be the
    /// whole item.
    pub(super) fn refuse_fixed(&self, current: &Value, given: &Value) -> Result<(), Error> {
        let fields = self.spec.fields.iter().filter(|field| field.only_on_create);
        let fields = fields.map(|field| field.pointer.as_str());
        for pointer in fields.chain(self.fixed_name()) {
            let now = current.pointer(pointer).unwrap_or(&Value::Null);
            if given.pointer(pointer).is_some_and(|value| value != now) {
                return Err(Error::Operational(format!(
                    "`{}` is not what the item has, and only `create` can set it; give the value \
                     that the item has, or remove the field",
                    spell(pointer)
                )));
            }
        }
        Ok(())
    }

    /// What the item keeps although a change does not send it: what only `create` can set. A secret is
    /// not among it, because nobody says whether the item keeps that.
    fn kept(&self) -> impl Iterator<Item = &str> {
        let fields = self.spec.fields.iter().filter(|field| {
            let is_secret = matches!(field.kind, Kind::Secret(_));
            field.only_on_create && !is_secret
        });
        let fields = fields.map(|field| field.pointer.as_str());
        fields.chain(self.fixed_name())
    }

    fn fixed_name(&self) -> Option<&'static str> {
        let identity = self.spec.identity.filter(|id| id.has_fixed_name)?;
        identity.name_pointer()
    }

    /// Sends a change with the call that the API has for it.
    pub(super) async fn send(
        &self,
        link: &Link,
        found: &Found,
        change: &Change,
    ) -> Result<Value, SendError> {
        if !self.api.offers().update {
            return self.send_whole(link, found, change).await;
        }
        let answer = self.api.update(link, found, change.body.clone()).await;
        self.sent(answer)
    }

    async fn send_whole(
        &self,
        link: &Link,
        found: &Found,
        change: &Change,
    ) -> Result<Value, SendError> {
        let answer = self.api.replace(link, found, change.body.clone()).await;
        self.sent(answer)
    }

    /// Says once what the description wants known before a change.
    pub(super) fn note_change(&self) {
        if let Some(note) = self.spec.change_note
            && !self.has_noted.replace(true)
        {
            self.output.status(note);
        }
        self.tell_test();
        self.tell_run();
    }

    /// Says before a new item is made that it will have another name. See
    /// [`Resource::names_new_itself`](super::Resource::names_new_itself).
    pub(super) fn tell_new_name(&self, body: &Value) {
        if self.spec.names_new {
            let one = self.spec.names.one;
            self.output.status(&format!(
                "the service does not keep the name `{}`: it gives a new {one} one of its own, and another `import` of \
                 the same file would create one more",
                self.name_of(body).unwrap_or_default()
            ));
        }
    }

    /// Which name the service gave to a new item.
    pub(super) fn new_name(&self, created: &Value) -> Option<String> {
        let name = self.id_of(created).filter(|_| self.spec.names_new)?;
        Some(format!("the service named it `{name}`"))
    }

    /// Says once whether the service will contact a system of the customer to test what it saves.
    pub(super) fn tell_test(&self) {
        let Some(test) = self.spec.test.filter(|_| !self.has_told_test.replace(true)) else {
            return;
        };
        let (whom, what) = (test.whom, test.what);
        self.output
            .status(&match (self.is_on("validate"), self.dry_run()) {
                (true, true) => format!("the service would contact {whom} and send it {what}"),
                (true, false) => format!("the service contacts {whom} and sends it {what}"),
                (false, true) => {
                    format!(
                        "the service would not contact {whom}, because `--validate` is not given"
                    )
                }
                (false, false) => return,
            });
    }

    /// What the description wants known of an item as it is after a change.
    pub(super) fn saved_note(&self, item: &Value) -> Option<String> {
        self.spec.saved_note.and_then(|note| note(item))
    }

    fn tell_saved(&self, item: &Value) {
        if let Some(note) = self.saved_note(item) {
            self.output.status(&note);
        }
    }

    /// Takes the ID out of a definition if it may be that of an earlier form of the item.
    pub(super) fn forget_old_id(&self, definition: &mut Value) {
        if let Some(identity) = self.spec.identity.filter(|id| id.id_changes) {
            item::remove(definition, identity.key);
        }
    }

    /// What `answer` says of an ID that is another one now.
    pub(super) fn new_id(&self, answer: &Value) -> Option<String> {
        self.spec.id_changes().then(|| match self.id_of(answer) {
            Some(id) => format!("its ID is now {id}"),
            None => "the service did not say its new ID".into(),
        })
    }

    /// The item after a change, without an ID that it no longer has, and what to add to the message.
    fn after_change(&self, answer: &Value, change: Change) -> (Value, String) {
        let mut result = change.result;
        self.forget_old_id(&mut result);
        let new_id = self.new_id(answer).map(|new_id| format!("; {new_id}"));
        (
            answer_or(answer, &result).clone(),
            new_id.unwrap_or_default(),
        )
    }

    /// What the client adds to what [`send`](Self::send) sends.
    pub(super) fn prepare_change(
        &self,
        link: &Link,
        current: &Value,
        change: &mut Change,
    ) -> Result<(), Failure> {
        let current = self.api.offers().update.then_some(current);
        self.api.prepare(link, &mut change.body, current)
    }

    /// The same as [`fit`](Self::fit) for what [`send`](Self::send) sends.
    pub(super) fn fit_change(&self, change: &mut Change) -> Result<(), Error> {
        let shape = if self.api.offers().update {
            Shape::Update
        } else {
            Shape::Replace
        };
        self.fit(shape, &mut change.body, &change.result)
    }

    /// Fails if the SDK's type for the call does not take `body`, so that a dry run refuses what the
    /// call would. `result` is the whole item after a change. The body gets the IDs that the type wants, so
    /// the parent has to be known.
    pub(super) fn fit(&self, shape: Shape, body: &mut Value, result: &Value) -> Result<(), Error> {
        let fits = |body: &Value| {
            let mut types = self.api.types().iter();
            types.any(|(of, probe)| *of == shape && probe(&body.to_string()).is_ok())
        };
        let parent = self.spec.parent_at.zip(self.parent.get());
        let parent = parent.map(|(pointer, id)| (pointer, Value::from(id.as_str())));
        if shape == Shape::Create
            && let Some((pointer, id)) = &parent
        {
            item::set(body, pointer, id.clone());
        }
        if fits(body) {
            return Ok(());
        }
        // Some of the SDK's types insist on the ID, and take it out themselves.
        let own = match self.spec.identity {
            Some(Identity {
                key, form: Some(_), ..
            }) if shape == Shape::Replace => result.pointer(key).map(|id| (key, id.clone())),
            _ => None,
        };
        // A type may not know the one that it does not insist on, so it gets no more than it needs.
        for ids in [[&parent, &None], [&own, &None], [&parent, &own]] {
            let mut with = body.clone();
            for (pointer, id) in ids.into_iter().flatten() {
                item::set(&mut with, pointer, id.clone());
            }
            if fits(&with) {
                *body = with;
                return Ok(());
            }
        }
        Err(Failure::Body.into())
    }

    fn sent(&self, answer: Result<Value, Failure>) -> Result<Value, SendError> {
        match answer {
            Ok(answer) => {
                self.has_changed.set(true);
                self.learn(&answer);
                Ok(answer)
            }
            Err(failure) => Err(SendError {
                is_general: failure.is_general(),
                error: match (failure.status(), self.spec.version) {
                    (Some(412), _) | (Some(409), Some(_)) => {
                        Error::Operational(format!("nothing changed: {CHANGED}"))
                    }
                    _ => {
                        let error = Error::from(failure);
                        match &self.spec.asks {
                            Some(ask) => error.with_advice(ask.advice),
                            None => error,
                        }
                    }
                },
            }),
        }
    }

    /// Removes the other fields of the group that `field` is in. One that the service itself shows as null stays,
    /// because to take it away is no change.
    fn drop_others(&self, item: &mut Value, field: &Field) {
        for other in &self.spec.fields {
            let is_other = other.group == field.group && other.flag != field.flag;
            if is_other && item::is_set(item, other.place()) {
                item::remove(item, other.place());
            }
        }
    }

    /// Removes each field that is null beside another one of its group, because an API that takes one of them may
    /// refuse the null.
    fn drop_nulls_beside_one(&self, item: &mut Value) {
        for field in &self.spec.fields {
            if let Some(group) = field.group
                && !item::is_set(item, field.place())
                && self.count_set(item, group) > 0
            {
                item::remove(item, field.place());
            }
        }
        for (_, at) in self.spec.kind_groups() {
            if kinds_of(item, at).is_empty() {
                continue;
            }
            for kind in item::find(item, &format!("{at}/*")) {
                if !item::is_set(item, &kind) {
                    item::remove(item, &kind);
                }
            }
        }
    }

    /// For each object whose key says what the item is, see [`Spec::kind_groups`]. A kind in `given` that the
    /// description does not name is an error, unless `before` has it. If `given` has one, no other stays in `after`,
    /// also none that only the service knows. An object without a kind, or
    /// anything else in its place, is an error if the change makes it so.
    fn settle_kinds(&self, before: &Value, after: &mut Value, given: &Value) -> Result<(), Error> {
        for (group, at) in self.spec.kind_groups() {
            let there = kinds_of(before, at);
            let wanted = kinds_of(given, at);
            let mut new = wanted.iter().filter(|kind| !there.contains(kind));
            if let Some(unknown) = new.clone().find(|kind| !self.is_known_kind(group, kind)) {
                let needs = self.needs_one_of(group, "exactly");
                return Err(Error::Operational(format!(
                    "`{}` is not known; {needs}",
                    spell(unknown)
                )));
            }
            // Beside one that only the service knows, or else the check of the form had refused it.
            if wanted.len() > 1 && new.next().is_some() {
                let kinds = spell_all(wanted.iter().map(String::as_str), "and");
                return Err(Error::Operational(format!(
                    "it has {kinds}, but can have only one of them"
                )));
            }
            for kind in item::find(after, &format!("{at}/*")) {
                let stays = if item::is_set(after, &kind) {
                    wanted.is_empty() || wanted.contains(&kind)
                } else {
                    // A null that the service itself shows is no change.
                    before.pointer(&kind).is_some_and(Value::is_null)
                };
                if !stays {
                    item::remove(after, &kind);
                }
            }
            let is_required = self.members(group).any(|field| field.required);
            let is_lost = is_required && !there.is_empty();
            let is_emptied = after
                .pointer(at)
                .is_some_and(|kinds| !kinds.is_null() && before.pointer(at) != Some(kinds));
            if kinds_of(after, at).is_empty() && (is_lost || is_emptied) {
                return Err(self.needs_one_of(group, "exactly"));
            }
        }
        Ok(())
    }

    fn is_known_kind(&self, group: &str, kind: &str) -> bool {
        self.members(group).any(|field| field.place() == kind)
    }

    /// Whether `item` has a kind of `group` that the description does not name.
    fn has_unknown_kind(&self, item: &Value, group: &str) -> bool {
        let mut groups = self.spec.kind_groups().into_iter();
        let at = groups.find(|(name, _)| *name == group).map(|(_, at)| at);
        let kinds = at.map(|at| kinds_of(item, at)).unwrap_or_default();
        kinds.iter().any(|kind| !self.is_known_kind(group, kind))
    }

    fn members(&self, group: &str) -> impl Iterator<Item = &Field> {
        let fields = self.spec.fields.iter();
        fields.filter(move |field| field.group == Some(group))
    }

    /// How many fields of a group `item` has.
    fn count_set(&self, item: &Value, group: &str) -> usize {
        self.members(group)
            .filter(|field| item::is_set(item, field.place()))
            .count()
    }

    /// Puts the encrypted secrets that `current` has into `result` where `given` says nothing of them. See
    /// [`WhenUnchanged::SendBackEncrypted`]. What is left out is asked for later, as any other secret.
    fn keep_encrypted(
        &self,
        current: &Value,
        result: &mut Value,
        given: &Value,
    ) -> Result<(), Error> {
        for rule in self.secrets() {
            let WhenUnchanged::SendBackEncrypted(goes_to) = rule.when_unchanged else {
                continue;
            };
            let (holders, key) = rule.pointer.rsplit_once('/').unwrap_or_default();
            'holders: for holder in item::find(result, holders) {
                let pointer = format!("{holder}/{key}");
                if !result.pointer(&holder).is_some_and(Value::is_object)
                    || given.pointer(&pointer).is_some()
                    || self.gave_way(&pointer, result)
                {
                    continue;
                }
                let mut place = (current, &*result, &*pointer);
                // An entry of a list goes by its name in every list on the way.
                while entry_of(place.1, place.2).is_some() {
                    let Some(entry) = same_entry(place.0, place.1, place.2) else {
                        continue 'holders;
                    };
                    place = entry;
                }
                let stored = place.0.pointer(place.2).and_then(Value::as_str);
                let Some(stored) = stored.filter(|stored| is_encrypted(stored)) else {
                    continue;
                };
                if has_new(place.0, place.1, goes_to) {
                    let settings: Vec<String> = goes_to.iter().map(|to| spell(to)).collect();
                    return Err(Error::Operational(format!(
                        "this change has another address, connection or protection than `{}` was given for (in `{}`), \
                         and scm sends no stored secret there; {}",
                        spell(rule.pointer),
                        settings.join("`, `"),
                        self.how_to_give(rule.pointer)
                    )));
                }
                let stored = stored.into();
                if let Some(Value::Object(fields)) = result.pointer_mut(&holder) {
                    fields.insert(item::unescape(key), stored);
                }
            }
        }
        Ok(())
    }

    /// Fails if the user gives the encrypted form of a secret: nobody knows whether another item takes it for the same
    /// secret, and what this one has goes back without it.
    fn refuse_encrypted(&self, given: &Value) -> Result<(), Error> {
        let rules = self.secrets().filter(|rule| rule.sends_back_encrypted());
        for pointer in rules.flat_map(|rule| rule.find(given)) {
            let texts = given.pointer(&pointer).map(item::texts);
            if texts.is_some_and(|texts| texts.iter().any(|text| is_encrypted(text))) {
                return Err(Error::Operational(format!(
                    "`{}` begins with `{ENCRYPTED}`, as the service shows a secret that it has encrypted; give the \
                     secret itself, or leave it out to keep the one that the item has",
                    spell(&item::pattern(given, &pointer))
                )));
            }
        }
        Ok(())
    }

    /// Where `body` loses a secret of `rule`, as [`loses_secret`] says. Below `**`, that is looked at for each name
    /// apart, because what is in a list can be at another place in it now.
    fn lost_secret(
        &self,
        current: &Value,
        body: &Value,
        given: &Value,
        rule: Rule<'_>,
        is_whole: bool,
    ) -> Option<String> {
        if rule.leaves_losses_to_description() {
            let mut sent = rule.find(body).into_iter();
            let masked = sent.find(|pointer| {
                let text = item::text(body, pointer);
                given.pointer(pointer).is_none() && text.is_some_and(|text| shows_mask(&text))
            });
            return masked.map(|pointer| item::pattern(body, &pointer));
        }
        let has_none = |rule: Rule<'_>| {
            let there = rule.find(current).into_iter();
            let mut there = there.filter_map(|pointer| current.pointer(&pointer));
            self.spec.shows_secrets && there.all(Value::is_null)
        };
        let is_lost = |pointer: &str| {
            !self.gave_way(pointer, body)
                && !has_none(rule.at(pointer))
                && loses_secret(current, body, given, rule.at(pointer), is_whole)
        };
        if !rule.pointer.ends_with("/**") {
            // An export has an empty text where the service shows one in place of a secret, and that is no word on it.
            // A header can be empty.
            let must_be_told = rule.must_be_told() && !rule.has_free_names();
            let mut sent = rule.find(body).into_iter();
            let is_empty = sent.any(|pointer| body.pointer(&pointer) == Some(&"".into()));
            let is_lost = must_be_told && is_empty || is_lost(rule.pointer);
            return is_lost.then(|| rule.pointer.to_owned());
        }
        let mut patterns = BTreeSet::new();
        for item in [current, body] {
            // These have a rule of their own.
            let kept = self.secrets().filter(|rule| rule.sends_back_encrypted());
            let kept: Vec<String> = kept
                .flat_map(|rule| item::find(item, rule.pointer))
                .collect();
            for pointer in rule.find(item) {
                if kept.contains(&pointer) {
                    continue;
                }
                let pattern = item::pattern(item, &pointer);
                // What is in a list can also lack the object that had the secret.
                let first = pattern.find("/*/").map_or(pattern.len(), |list| list + 3);
                let ends = pattern[first..].match_indices('/');
                let holders = ends.map(|(end, _)| &pattern[..first + end]);
                let holders = holders.filter(|holder| !holder.ends_with("/*"));
                patterns.extend(holders.map(str::to_owned));
                patterns.insert(pattern);
            }
        }
        patterns.into_iter().find(|pattern| is_lost(pattern))
    }

    /// Whether `item` has no secret at `pointer` because it has another field of the same group, such as keys in the
    /// place of a password. An empty list says nothing: the service may show one beside a password that it leaves out.
    fn gave_way(&self, pointer: &str, item: &Value) -> bool {
        let mut fields = self.spec.fields.iter();
        let field = fields.find(|field| field.pointer == pointer);
        let Some(group) = field.and_then(|field| field.group) else {
            return false;
        };
        let has = |other: &Field| {
            let value = item.pointer(other.place()).filter(|value| !value.is_null());
            value.is_some_and(|value| value.as_array().is_none_or(|list| !list.is_empty()))
        };
        item.pointer(pointer).is_none()
            && self
                .members(group)
                .any(|other| other.pointer != pointer && has(other))
    }

    /// `how` is `exactly` or `at most`.
    fn needs_one_of(&self, group: &str, how: &str) -> Error {
        let names = self.members(group);
        let names: Vec<String> = names
            .map(|field| format!("`{}`", spell(field.place())))
            .collect();
        Error::Operational(format!("it needs {how} one of {}", names.join(", ")))
    }

    /// Removes what a call takes in another way or not at all.
    fn strip(&self, body: &mut Value) {
        self.leave_out_folder(body);
        if let Some(Identity {
            key, form: Some(_), ..
        }) = self.spec.identity
        {
            item::remove(body, key);
        }
        if self.spec.has_rulebase {
            item::remove(body, RULEBASE);
        }
        for field in &self.spec.fields {
            if matches!(field.kind, Kind::ReadOnly) {
                item::remove(body, &field.pointer);
                if let Some(pointer) = field.or {
                    item::remove(body, pointer);
                }
            }
        }
    }

    /// Removes what a change does not take. Check first with [`refuse_fixed`](Self::refuse_fixed) that
    /// nobody wants to change it.
    fn strip_change(&self, body: &mut Value) {
        self.strip(body);
        for pointer in self.kept() {
            item::remove(body, pointer);
        }
    }

    /// The body that creates `item`, which may have been exported.
    pub(super) fn new_body(&self, item: &Value) -> Value {
        let mut body = item.clone();
        self.strip(&mut body);
        if let Some(version) = self.spec.version {
            item::remove(&mut body, version);
        }
        self.drop_nulls_beside_one(&mut body);
        body
    }

    /// Every secret that the description names, with and without a flag.
    fn secrets(&self) -> impl Iterator<Item = Rule<'_>> {
        let fields = self
            .spec
            .fields
            .iter()
            .filter_map(|field| match field.kind {
                Kind::Secret(when_unchanged) => Some(Rule::always(&field.pointer, when_unchanged)),
                _ => None,
            });
        fields.chain(self.spec.secrets.iter().copied())
    }

    /// Where `item` has a secret that the description does not name as one of the item: one that is
    /// shown once, or a text whose name looks like that of a secret.
    fn undeclared(&self, item: &Value) -> Vec<String> {
        let public = self.spec.public.iter();
        // Only a text there, and nothing below it.
        let public: Vec<String> = public
            .flat_map(|pattern| item::find(item, pattern))
            .collect();
        let declared = self.secrets().flat_map(|rule| rule.find(item));
        let declared: Vec<String> = declared.collect();
        let once = self.spec.shown_once.iter();
        let mut found = guess::find(item);
        found.extend(once.flat_map(|(_, pointer)| item::find(item, pointer)));
        found.sort();
        found.dedup();
        found.retain(|pointer| {
            !public.contains(pointer)
                && !declared.iter().any(|declared| {
                    let rest = pointer.strip_prefix(declared.as_str());
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
        });
        found
    }

    /// The pointer of each field, and of each part of one, that the description does not know, if it wants those
    /// hidden.
    fn unknown(&self, item: &Value) -> Vec<String> {
        let mut found = Vec::new();
        let mut look = |holder: &str, known: &[&str]| {
            let fields = item.pointer(holder).and_then(Value::as_object);
            let names = fields.into_iter().flat_map(Map::keys);
            let names = names.map(|name| name.replace('~', "~0").replace('/', "~1"));
            let unknown = names.filter(|name| !known.contains(&name.as_str()));
            found.extend(unknown.map(|name| format!("{holder}/{name}")));
        };
        for (at, known) in &self.spec.known_parts {
            if item.pointer(at).is_some_and(Value::is_array) {
                for holder in item::find(item, &format!("{at}/*")) {
                    look(&holder, known);
                }
            } else {
                look(at, known);
            }
        }
        if !self.spec.hides_unknown {
            return found;
        }
        let own = self.spec.identity.iter();
        let own = own.flat_map(|identity| [Some(identity.key), identity.name_pointer()]);
        let fields = self.spec.fields.iter().map(|field| field.pointer.as_str());
        let secrets = self.spec.secrets.iter().map(|rule| rule.pointer);
        let others = self.spec.fields.iter().filter_map(|field| field.or);
        let known = own.flatten().chain(fields).chain(others).chain(secrets);
        let known: Vec<&str> = known.map(|pointer| &pointer[1..]).collect();
        look("", &known);
        found
    }

    /// What [`undeclared`](Self::undeclared) finds in several forms of an item, without what the service sets itself.
    fn undeclared_patterns(&self, items: [&Value; 2]) -> Vec<String> {
        let patterns = items.into_iter().flat_map(|item| {
            // No call takes an unknown field, so a change cannot give it back.
            let unknown = self.unknown(item);
            let is_known = move |pointer: &String| {
                let mut unknown = unknown.iter();
                !unknown.any(|field| {
                    let rest = pointer.strip_prefix(field.as_str());
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
            };
            let found = self.undeclared(item).into_iter().filter(is_known);
            found.map(|pointer| item::pattern(item, &pointer))
        });
        let mut patterns: Vec<String> = patterns.collect();
        patterns.sort();
        patterns.dedup();
        patterns.retain(|pattern| {
            let mut fields = self.spec.fields.iter();
            !fields.any(|field| matches!(field.kind, Kind::ReadOnly) && field.pointer == *pattern)
        });
        patterns
    }

    /// The pointer of every secret in `item`.
    pub(super) fn all_secrets(&self, item: &Value) -> Vec<String> {
        let declared = self.secrets();
        let mut found: Vec<String> = declared.flat_map(|rule| rule.find(item)).collect();
        found.extend(self.undeclared(item));
        found
    }

    /// The pointer of every address in `item` that can have a secret in it.
    fn addresses(&self, item: &Value) -> Vec<String> {
        let find = |pattern: &&str| item::find(item, pattern);
        let is_name = |pointer: &String| {
            let text = item.pointer(pointer).and_then(Value::as_str);
            text.is_some_and(redact::is_name)
        };
        let either = self.spec.addresses_or_names.iter().flat_map(find);
        let addresses = self.spec.addresses.iter().flat_map(find);
        addresses
            .chain(either.filter(|pointer| !is_name(pointer)))
            .collect()
    }

    /// Fails if a secret in `body`, in which everything comes from the service, is only a mask.
    fn refuse_masks(&self, body: &Value) -> Result<(), Error> {
        let is_masked = |pointer: &String| {
            let texts = body.pointer(pointer).map(item::texts);
            texts.unwrap_or_default().iter().any(|text| has_mask(text))
        };
        let mut secrets = self.all_secrets(body).into_iter();
        secrets.find(is_masked).map_or(Ok(()), |pointer| {
            Err(self.needs_secret(&item::pattern(body, &pointer)))
        })
    }

    fn needs_secret(&self, pattern: &str) -> Error {
        Error::Operational(format!(
            "this change would lose `{}`, a secret that the service does not give back or that the \
             file leaves out; {}",
            spell(pattern),
            self.how_to_give(pattern)
        ))
    }

    fn how_to_give(&self, pattern: &str) -> String {
        let offers = self.api.offers();
        let mut fields = self.spec.fields.iter();
        match fields.find(|field| field.pointer == pattern) {
            Some(field) => format!(
                "give it again with `--{}` or `--{}`, or in the file",
                field.stdin_flag(),
                field.file_flag()
            ),
            None => {
                let can_import = command::can_import(self.spec, offers) && !self.spec.no_export;
                let with = match (can_import, offers.replace) {
                    (true, true) => "`import` or `replace`",
                    (true, false) => "`import`",
                    (false, true) => "`replace`",
                    (false, false) => "",
                };
                if with.is_empty() {
                    "no command of scm can give it, so this item cannot be changed here".into()
                } else if pattern.ends_with("/*")
                    && !self.secrets().any(|rule| rule.pointer == pattern)
                {
                    // An entry of a list, where null would be one more entry.
                    format!("use {with} with a file that has the whole list")
                } else {
                    format!("use {with} with a file that has it, or has null where there is none")
                }
            }
        }
    }

    /// Says so if the answer to `command` has a secret that the service made itself, because nothing
    /// shows it. One that is shown once is in its file.
    pub(super) fn tell_made_secrets(
        &self,
        command: &str,
        answer: &Value,
        is_known: impl Fn(&str) -> bool,
    ) {
        let saved = self.spec.shown_once(command);
        let is_saved = |pointer: &String| saved.contains(&pointer.as_str());
        let mut made: Vec<String> = Vec::new();
        for pointer in self.all_secrets(answer) {
            let text = item::text(answer, &pointer).unwrap_or_default();
            if !text.is_empty() && !is_mask(&text) && !is_known(&pointer) && !is_saved(&pointer) {
                made.push(spell(&item::pattern(answer, &pointer)));
            }
        }
        made.dedup();
        for name in made {
            self.output.status(&format!(
                "the service made `{name}` itself, a secret that scm hides"
            ));
        }
    }

    /// Says what is wrong with an item.
    pub(super) fn check(&self, item: &Value, needs: Needs) -> Result<(), Error> {
        let wrong = |what: String| Err(Error::Operational(what));
        let needs_name = match needs {
            Needs::Everything => true,
            Needs::WhatCanChange => self.fixed_name().is_none(),
            Needs::Nothing => false,
        };
        let hidden_address = |pointer: &String| {
            let address = item.pointer(pointer).and_then(Value::as_str);
            address.is_some_and(|address| redact::is_hidden_address(address, |_| false))
        };
        let addresses = self.addresses(item);
        if item::has_hidden(item) || addresses.iter().any(hidden_address) {
            let mut secrets = self.all_secrets(item).into_iter();
            let field = secrets
                .find(|pointer| item.pointer(pointer).is_some_and(item::has_hidden))
                .or_else(|| addresses.into_iter().find(hidden_address))
                .map(|pointer| format!("`{}`", spell(&item::pattern(item, &pointer))));
            return wrong(format!(
                "{} is `{HIDDEN}`, which is what scm shows in place of a secret; put in the secret, \
                 or remove the field",
                field.unwrap_or_else(|| "a value".into())
            ));
        }
        if needs_name
            && let Some(pointer) = self
                .spec
                .identity
                .and_then(|identity| identity.name_pointer())
            && item::text(item, pointer).is_none_or(|name| name.is_empty())
        {
            return wrong(format!("`{}` is required", spell(pointer)));
        }
        if needs == Needs::Everything
            && let Some(pointer) = self.given_id()
        {
            let given = item.pointer(pointer).filter(|id| !id.is_null());
            let problem = match given.map(Value::as_str) {
                None => "is required",
                Some(None) => "must be text; put it in quotes",
                Some(Some(id)) if !is_plain(id) => PLAIN,
                Some(Some(_)) => "",
            };
            if !problem.is_empty() {
                return wrong(format!("`{}` {problem}", spell(pointer)));
            }
        }
        if needs == Needs::Everything && self.containers_of(item).len() > 1 {
            return wrong("it names more than one container, but a new item has only one".into());
        }
        for field in &self.spec.fields {
            let is_needed = field.required
                && match needs {
                    Needs::Everything => true,
                    Needs::WhatCanChange => !field.only_on_create,
                    Needs::Nothing => false,
                };
            if let Some(value) = item
                .pointer(&field.pointer)
                .filter(|value| !value.is_null())
            {
                if let Some(problem) = field.problem(value) {
                    return wrong(format!("`{}` {problem}", spell(&field.pointer)));
                }
                if field.never_returned && value == PRIVATE {
                    return wrong(format!(
                        "`{}` is `{PRIVATE}`, which is what scm shows in place of the text; put in the text",
                        spell(&field.pointer)
                    ));
                }
                if needs == Needs::Everything
                    && field.required
                    && matches!(field.kind, Kind::Secret(_))
                    && value == ""
                {
                    // A flag for a secret takes no empty one either.
                    return wrong(format!("`{}` must not be empty", spell(&field.pointer)));
                }
            } else if is_needed
                && self.is_missing(item, field)
                // Some services keep a secret that is left out.
                && (needs == Needs::Everything || !matches!(field.kind, Kind::Secret(_)))
            {
                return wrong(format!("`{}` is required", spell(&field.pointer)));
            }
            if let Some(group) = field.group {
                let set = self.count_set(item, group);
                // One that is not known is refused later by its name, unless the service has it.
                if set > 1 || (is_needed && set == 0 && !self.has_unknown_kind(item, group)) {
                    let how = if field.required { "exactly" } else { "at most" };
                    return Err(self.needs_one_of(group, how));
                }
            }
        }
        if needs == Needs::Everything
            && let Some(name) = self.name_of(item)
            && !is_plain(&name)
        {
            let pointer = self.spec.identity.and_then(|id| id.name_pointer());
            return wrong(format!("`{}` {PLAIN}", spell(pointer.unwrap_or_default())));
        }
        if needs != Needs::Everything {
            // The item may have the same already, which `change` and `replacement` know.
            return Ok(());
        }
        self.refuse_blank(item, &Value::Null)
    }

    /// Says which required field `import` would miss, or find blank, if it had to make `item`. What
    /// [`Resource::check_among_all`](super::Resource::check_among_all) is about can be right, such as the parent of
    /// the folder at the top. Secrets have messages of their own, and what the service never sends is missing in every
    /// item.
    fn refuse_if_new(&self, item: &Value) -> Result<(), Error> {
        if self.spec.identity.is_none() {
            return Ok(());
        }
        let among_all = self.spec.check_among_all.map(|(at, _)| at);
        let missing = self.spec.fields.iter().find(|field| {
            field.required
                && !field.never_returned
                && !matches!(field.kind, Kind::Secret(_))
                && among_all != Some(field.pointer.as_str())
                && self.is_missing(item, field)
        });
        let mut right = Value::Null;
        if let Some(at) = among_all {
            item::set(&mut right, at, item.pointer(at).cloned().into());
        }
        let checked = match missing {
            Some(field) => Err(Error::Operational(format!(
                "`{}` is required",
                spell(&field.pointer)
            ))),
            None => self.refuse_blank(item, &right),
        };
        checked.map_err(|why| Error::Operational(format!("for a new item, {why}")))
    }

    /// Whether `item` lacks a required field. One in an object is only needed with the object, and one of several is
    /// counted with the others.
    fn is_missing(&self, item: &Value, field: &Field) -> bool {
        !item::is_set(item, &field.pointer)
            && match field.object {
                Some(object) => item::is_set(item, object),
                None => field.group.is_none(),
            }
    }

    /// Fails if a required text in `given` is blank, unless `current` has the same.
    fn refuse_blank(&self, given: &Value, current: &Value) -> Result<(), Error> {
        let mut fields = self.spec.fields.iter().filter(|field| {
            let value = given.pointer(&field.pointer);
            let fits = |text: &str| {
                if field.multiline {
                    let is_wrong = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
                    !text.trim().is_empty() && !text.contains(is_wrong)
                } else {
                    is_plain(text)
                }
            };
            field.required
                && matches!(field.kind, Kind::Text)
                && value
                    .and_then(Value::as_str)
                    .is_some_and(|text| !fits(text))
                && value != current.pointer(&field.pointer)
        });
        fields.next().map_or(Ok(()), |field| {
            let needs = if field.multiline {
                "must not be empty or have control characters other than line breaks and tabs"
            } else {
                PLAIN
            };
            let field = spell(&field.pointer);
            Err(Error::Operational(format!("`{field}` {needs}")))
        })
    }

    /// The same for an item from a file, which can have what no flag gives: a mask that a service
    /// showed in place of a secret, and a name that YAML reads as a number, so that `1.10` is `1.1`.
    pub(super) fn check_file(&self, item: &Value, needs: Needs) -> Result<(), Error> {
        self.check(item, needs)?;
        self.refuse_encrypted(item)?;
        if let (Some(rulebase), Some(own)) = (self.rulebase(), item.pointer(RULEBASE))
            && !own.is_null()
            && own != rulebase
        {
            return Err(Error::Operational(format!(
                "it names another rulebase than `--rulebase {rulebase}`; a rule in a file goes only into its own"
            )));
        }
        let wrong = |pointer: &str, what: &str| {
            let field = spell(&item::pattern(item, pointer));
            Err(Error::Operational(format!("`{field}` {what}")))
        };
        // What is not sent, such as a field that only the service sets, does no harm.
        let body = self.new_body(item);
        let is_masked = |pointer: &String| {
            let texts = body.pointer(pointer).map(item::texts).unwrap_or_default();
            texts.iter().any(|text| has_mask(text))
        };
        let is_masked_address = |pointer: &String| {
            let address = body.pointer(pointer).and_then(Value::as_str);
            address.is_some_and(|address| redact::is_hidden_address(address, has_mask))
        };
        let secrets = self.all_secrets(&body).into_iter().filter(is_masked);
        let addresses = self.addresses(&body).into_iter().filter(is_masked_address);
        if let Some(pointer) = secrets.chain(addresses).next() {
            return wrong(
                &pointer,
                "has a mask, as a service shows in place of a secret; put in the secret, or \
                 remove the field",
            );
        }
        let set = |pointer: &str| item.pointer(pointer).filter(|value| !value.is_null());
        let name = self.spec.identity.and_then(|id| id.name_pointer());
        let containers = self.spec.containers.iter().map(|kind| kind.pointer());
        for pointer in containers.chain(name) {
            if set(pointer).is_some_and(|value| !value.is_string()) {
                return wrong(pointer, "must be text; put it in quotes");
            }
        }
        if let Some(Identity {
            key, form: Some(_), ..
        }) = self.spec.identity
            && set(key).is_some_and(|id| !(id.is_string() || id.is_u64()))
        {
            return wrong(key, "must be text or a whole number; put it in quotes");
        }
        Ok(())
    }

    /// Takes `{}` out of the place of a container in a file. It names none, and the service may send a rule like that.
    pub(super) fn leave_out_empty_containers(&self, item: &mut Value) {
        for kind in self.spec.containers {
            let place = item.pointer(kind.pointer()).and_then(Value::as_object);
            if place.is_some_and(Map::is_empty) {
                item::remove(item, kind.pointer());
            }
        }
    }

    /// Puts an item of a file into `target`. The ID in the file is that of the item in the old container, and so
    /// is the version if the file names another one.
    fn retarget(&self, item: &mut Value, target: Container) {
        let is_moved = self.homes(item).iter().any(|home| *home != target);
        for kind in self.spec.containers {
            item::remove(item, kind.pointer());
        }
        item::set(item, target.kind.pointer(), target.name.into());
        if let Some(Identity {
            key, form: Some(_), ..
        }) = self.spec.identity
        {
            item::remove(item, key);
        }
        if let Some(version) = self.spec.version.filter(|_| is_moved) {
            item::remove(item, version);
        }
    }

    /// Makes sure that `item` names its container, and the same one as the flags.
    pub(super) fn settle_container(&self, item: &mut Value) -> Result<(), Error> {
        if self.spec.containers.is_empty() {
            return Ok(());
        }
        if let Some(target) = self.target() {
            self.retarget(item, target);
            return Ok(());
        }
        let set: Vec<Container> = self.containers_of(item);
        let wrong = |what: String| Err(Error::Operational(what));
        if self.container().is_none() && self.has_folder_of_snippet(item) {
            // The service lists an item of a snippet like that, but a user may have meant the folder.
            return wrong(
                "it names a snippet and a folder; give `--snippet` to put it in the snippet, which reaches every \
                 folder that uses it, or remove one of the two"
                    .into(),
            );
        }
        match (set.as_slice(), self.container()) {
            ([own], None) if !own.name.is_empty() => Ok(()),
            // The service may name two of them, and then its list of each has the item.
            (own, Some(given)) if own.contains(&given) => Ok(()),
            ([], Some(given)) => {
                item::set(item, given.kind.pointer(), given.name.into());
                Ok(())
            }
            ([] | [_], None) => wrong(format!(
                "it does not say where it lives; give {}",
                command::container_flags(self.spec)
            )),
            (_, Some(_)) => wrong(format!(
                "it names another container than the command; {} to use the one given",
                if self.matches.try_contains_id("retarget").is_ok() {
                    "add `--retarget`"
                } else {
                    "remove that field"
                }
            )),
            _ => wrong(format!(
                "it names more than one container; say which with {}",
                command::container_flags(self.spec)
            )),
        }
    }

    /// Whether `item` names a snippet and the folder that the snippet is attached to, as the service does in a
    /// list. The item lives in the snippet alone: a change reaches every folder that uses the snippet.
    fn has_folder_of_snippet(&self, item: &Value) -> bool {
        let names = |kind: ContainerKind| {
            let name = item::text(item, kind.pointer());
            self.spec.containers.contains(&kind) && name.is_some_and(|name| !name.trim().is_empty())
        };
        names(ContainerKind::Snippet) && names(ContainerKind::Folder)
    }

    /// Takes that folder out.
    fn leave_out_folder(&self, item: &mut Value) {
        if self.has_folder_of_snippet(item) {
            item::remove(item, ContainerKind::Folder.pointer());
        }
    }

    /// The containers that an item names, without the folder that only came with a snippet.
    pub(super) fn containers_of(&self, item: &Value) -> Vec<Container> {
        let has_folder_of_snippet = self.has_folder_of_snippet(item);
        let kinds = self.spec.containers.iter();
        kinds
            .filter(|kind| !(has_folder_of_snippet && **kind == ContainerKind::Folder))
            .filter_map(|kind| {
                Some(Container {
                    kind: *kind,
                    name: item::text(item, kind.pointer())?,
                })
            })
            .collect()
    }

    /// The containers that an item lives in. A blank one is none.
    pub(super) fn homes(&self, item: &Value) -> Vec<Container> {
        let mut homes = self.containers_of(item);
        homes.retain(|home| !home.name.trim().is_empty());
        homes
    }

    /// Whether an item lives in `container` itself. A list also has what the container inherits. An
    /// item that does not say where it lives counts as being there, so that it is shown;
    /// [`refuse_made_by_service`](Self::refuse_made_by_service) keeps every change away from it.
    pub(super) fn lives_in(&self, item: &Value, container: Option<&Container>) -> bool {
        let Some(container) = container else {
            return true;
        };
        let own = self.homes(item);
        own.is_empty() || own.contains(container)
    }

    // What is shown.

    /// Makes the secrets of an item from the service known, so that nothing shows them.
    pub(super) fn learn(&self, item: &Value) {
        let learn = |pointer: &String, has_free_name: bool| {
            let texts = item.pointer(pointer).map(item::texts).unwrap_or_default();
            for text in texts.iter().filter(|text| !is_mask(text)) {
                if has_free_name {
                    redact::learn_basic(text);
                }
                if has_free_name && !guess::is_for_signing_in(pointer) {
                    // Any header can have an address in it, and that of a target is in many fields.
                    if text.starts_with("https://") || text.starts_with("http://") {
                        redact::learn_address(text, guess::is_secret_in_query);
                        continue;
                    }
                    let parts = std::iter::once(&**text).chain(redact::long_words(text));
                    for part in parts.filter(|part| !guess::is_ordinary(pointer, part)) {
                        let _ = redact::learn(part);
                    }
                    continue;
                }
                if has_free_name && guess::is_ordinary(pointer, text) {
                    continue;
                }
                // Not as a `Secret`, which has a longest length: that is a rule for what the user
                // gives. One that is too short to be hidden everywhere is still hidden in its place.
                let _ = redact::learn(text);
                if has_free_name {
                    // A header has a word such as `Bearer` before its secret.
                    redact::learn_words(text);
                }
            }
        };
        for rule in self.secrets() {
            for pointer in rule.find(item) {
                learn(&pointer, rule.has_free_names());
            }
        }
        for pointer in self.undeclared(item) {
            learn(&pointer, false);
        }
        for pointer in self.addresses(item) {
            if let Some(address) = item.pointer(&pointer).and_then(Value::as_str) {
                redact::learn_address(address, guess::is_secret_in_query);
            }
        }
    }

    /// The same for an item from the user, whose secrets have to follow the rules for secrets. What
    /// only looks like one does not have to.
    pub(super) fn learn_given(&self, item: &Value) -> Result<(), Error> {
        self.learn(item);
        // Under a free name there can be anything, such as a `*` for `Accept`.
        for rule in self.secrets().filter(|rule| !rule.has_free_names()) {
            for pointer in rule.find(item) {
                match item.pointer(&pointer) {
                    // A mask is no secret, and `check_file` refuses it with the name of its field.
                    Some(Value::String(text)) if !text.is_empty() && !has_mask(text) => {
                        Secret::new(text.clone())?;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// The item without its secrets.
    pub(super) fn hide(&self, item: &Value) -> Value {
        let mut hidden = item.clone();
        for pointer in self.all_secrets(item).into_iter().chain(self.unknown(item)) {
            match hidden.pointer_mut(&pointer) {
                Some(Value::Null) | None => {}
                Some(Value::String(text)) if text.is_empty() => {}
                Some(secret) => *secret = HIDDEN.into(),
            }
        }
        for pointer in self.addresses(item) {
            match hidden.pointer_mut(&pointer) {
                Some(Value::Null) | None => {}
                Some(Value::String(address)) => *address = redact::address(address),
                Some(other) => *other = HIDDEN.into(),
            }
        }
        for field in self.spec.fields.iter().filter(|field| field.never_returned) {
            if item::is_set(&hidden, &field.pointer) {
                item::set(&mut hidden, &field.pointer, PRIVATE.into());
            }
        }
        hidden
    }

    fn show(&self, item: &Value) -> Result<(), Error> {
        let mut columns = self.columns(true);
        for field in self.spec.fields.iter().filter(|field| field.only_if_there) {
            if item.pointer(&field.pointer).is_none() {
                columns.retain(|column| !column.is_at(&field.pointer));
            }
        }
        self.output.item(&columns, &self.hide(item))
    }

    fn columns_of(&self, shows: Shows) -> Vec<Column> {
        match shows {
            Shows::Item => self.columns(true),
            Shows::Items => self.columns(false),
            Shows::Other(columns) => columns.to_vec(),
        }
    }

    fn columns(&self, whole: bool) -> Vec<Column> {
        let mut columns = Vec::new();
        if let Some(identity) = self.spec.identity {
            if let Some(name) = identity.name_pointer()
                && !self.spec.has_name_field()
            {
                columns.push(Column::new("Name", name));
            }
            if identity.form.is_some() {
                columns.push(Column::new("ID", identity.key));
            }
        }
        for kind in self.spec.containers {
            let mut heading = kind.key().to_owned();
            heading[..1].make_ascii_uppercase();
            columns.push(Column::owned(heading, kind.pointer().into(), None));
        }
        let fields = self
            .spec
            .fields
            .iter()
            .filter(|field| (whole || field.in_list) && !field.only_in_json);
        columns.extend(fields.map(|field| {
            let column = Column::owned(field.heading_text(), field.pointer.clone(), field.or);
            column.with_time(field.is_time)
        }));
        columns
    }

    pub(super) fn name_of(&self, item: &Value) -> Option<String> {
        let identity = self.spec.identity?;
        item::text(item, identity.name_pointer()?)
    }

    /// Whether `word` is the name of the item, or its slug if it has one.
    pub(super) fn is_called(&self, item: &Value, word: &str) -> bool {
        let slug = self.spec.identity.and_then(|identity| identity.slug);
        self.name_of(item).as_deref() == Some(word)
            || slug.is_some_and(|slug| item::text(item, slug).as_deref() == Some(word))
    }

    pub(super) fn id_of(&self, item: &Value) -> Option<String> {
        item::text(item, self.spec.identity?.key)
    }

    /// An item in a sentence, such as `the address web-01 (ID 7) in the folder Texas`, and for a rule also its
    /// rulebase if that is known: `in the rulebase pre of the folder Texas`.
    pub(super) fn label(&self, item: &Value) -> String {
        self.label_in(item, self.rulebase_of(item))
    }

    fn label_in(&self, item: &Value, rulebase: Option<&str>) -> String {
        let mut label = format!("the {}", self.spec.names.one);
        if let Some(name) = self.name_of(item).filter(|_| !self.spec.name_is_private) {
            label.push_str(&format!(" {name}"));
        }
        if let Some(identity) = self.spec.identity
            && identity.form.is_some()
            && let Some(id) = self.id_of(item).filter(|id| !id.trim().is_empty())
        {
            label.push_str(&if identity.name.is_some() {
                format!(" (ID {id})")
            } else {
                format!(" {id}")
            });
        }
        if let Some(rulebase) = rulebase {
            label.push_str(&format!(" in the rulebase {rulebase}"));
        }
        for container in self.homes(item) {
            let word = if rulebase.is_some() { "of" } else { "in" };
            label.push_str(&format!(" {word} {}", container.in_words()));
        }
        label
    }

    /// The rulebase for the end of a sentence without a [`label`](Self::label), such as ` in the rulebase pre`.
    fn rulebase_in(&self, word: &str) -> Option<String> {
        let rulebase = self.rulebase().filter(|_| !self.has_both_rulebases.get())?;
        Some(format!(" {word} the rulebase {rulebase}"))
    }

    /// The workspace and the rulebase for the end of such a sentence.
    pub(super) fn whole_place(&self, word: &str) -> String {
        self.place(word) + &self.rulebase_in(word).unwrap_or_default()
    }

    /// The workspace that the command acts in, for the end of a sentence about a change, such as ` in the
    /// default workspace`. Nothing if there is none, or if it is not looked up yet.
    pub(super) fn place(&self, word: &str) -> String {
        let known = self.spec.workspace.and(self.workspace.get());
        let place = known.map(|known| format!(" {word} {}", known.label));
        place.unwrap_or_default()
    }

    /// The same after a clause that is not only the name of the item.
    fn place_apart(&self) -> String {
        self.place("in").replacen(' ', ", ", 1)
    }

    fn count(&self, count: usize) -> String {
        match count {
            1 => format!("1 {}", self.spec.names.one),
            _ => format!("{count} {}", self.spec.names.many()),
        }
    }
}

/// The error for a word that is right for more than one item, which `labels` name.
pub(super) fn several(by: &str, labels: impl ExactSizeIterator<Item = String>) -> Error {
    let count = labels.len();
    let mut labels: Vec<String> = labels.take(MOST_MATCHES).collect();
    if count > MOST_MATCHES {
        labels.push(format!("{} more", count - MOST_MATCHES));
    }
    Error::Operational(format!(
        "{count} items match, so give {by} that only one of them has: {}",
        labels.join("; ")
    ))
}

/// For an item that may have been made. A second one could get the same name.
pub(super) const LOOK_FIRST: &str = "look with `list --name` before you try again";

pub(super) const CHANGED: &str =
    "somebody else changed the item in the meantime; look at it again first";

/// Secrets that the service shows only once: the file for them, and where they are in the answer.
struct Once {
    file: file::SecretFile,
    pointers: Vec<&'static str>,
    /// Those of them that need not come, and why.
    optional: Vec<(&'static str, &'static str)>,
    /// What goes to the file with several of them.
    beside: Vec<&'static str>,
    /// What is there without them.
    left: Option<&'static str>,
}

/// The error for a failed request that would have given a secret.
fn lost_with(once: &Option<Once>, failure: Failure) -> Error {
    let error = Error::from(failure);
    match once {
        Some(once) => once.file.lost(error),
        None => error,
    }
}

/// The end of a sentence about a change.
fn in_name_of(who: &Option<String>) -> String {
    let who = who.as_ref();
    who.map(|who| format!(", in the name of {who}"))
        .unwrap_or_default()
}

enum Outcome {
    Same(String),
    Dry(String),
    /// The second says the new ID, if there is one.
    Done(String, String),
}

/// Which required fields an item must have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Needs {
    Everything,
    /// For a replacement. The item keeps what only `create` can set, and whether it keeps a secret that
    /// is left out depends on the service.
    WhatCanChange,
    /// It is only a part.
    Nothing,
}

/// What goes to the API, and what the item looks like after that.
pub(super) struct Change {
    pub(super) body: Value,
    pub(super) result: Value,
}

/// Why a change was not made.
pub(super) struct SendError {
    /// Another change would most likely fail in the same way.
    pub(super) is_general: bool,
    pub(super) error: Error,
}

impl From<SendError> for Error {
    fn from(failed: SendError) -> Self {
        failed.error
    }
}

/// Whether sending `body` would lose a secret of `rule` that the service does not keep by itself.
/// `given` is the part that the user gave, in which null removes a secret. What holds the secret may be
/// gone on purpose. If the body is not `is_whole`, the service keeps the fields that are not in it.
fn loses_secret(
    current: &Value,
    body: &Value,
    given: &Value,
    rule: Rule<'_>,
    is_whole: bool,
) -> bool {
    let when_unchanged = rule.when_unchanged;
    if when_unchanged == WhenUnchanged::LeaveOut {
        return false;
    }
    let is_untold = |pointer: &str| {
        // The service gives a mask, or this is one that it was not said to give.
        let text = item::text(body, pointer).unwrap_or_default();
        match when_unchanged {
            // Nobody can give one, so it is the one that the item has.
            WhenUnchanged::SendBackEncrypted(_) => !is_encrypted(&text),
            _ => rule.must_be_told() || has_mask(&text),
        }
    };
    let mut sent = rule.find(body).into_iter();
    if sent.any(|pointer| given.pointer(&pointer).is_none() && is_untold(&pointer)) {
        return true;
    }
    let (holders, key) = rule.pointer.rsplit_once('/').unwrap_or_default();
    let had: Vec<String> = rule
        .find(current)
        .into_iter()
        .filter(|pointer| item::is_set(current, pointer))
        .collect();
    if key == "*" {
        return had.iter().any(|pointer| {
            let holder = pointer.rsplit_once('/').map_or("", |(holder, _)| holder);
            // As below, a call can want what was set to null left out. A list is only ever given as a whole, and a
            // place in it is no name, so one that is shorter now is no loss.
            body.pointer(pointer).is_none()
                && !current.pointer(holder).is_some_and(Value::is_array)
                && !given.pointer(pointer).is_some_and(Value::is_null)
                && body.pointer(holder).is_some_and(is_container)
        });
    }
    // What had no secret before can stay without one, wherever it is in its list now. The whole entry of the list
    // has to be the same: a part of it, such as an empty object, can be in another entry too.
    let mut without: Vec<&Value> = item::find(current, holders)
        .iter()
        .filter(|holder| !item::is_set(current, &format!("{holder}/{key}")))
        .filter_map(|holder| current.pointer(entry_of(current, holder)?))
        .collect();
    item::find(body, holders).into_iter().any(|holder| {
        let pointer = format!("{holder}/{key}");
        let Some(value) = body.pointer(&holder).filter(|value| value.is_object()) else {
            return false;
        };
        let is_there = value.pointer(&format!("/{key}")).is_some();
        if is_there || rule.is_public_in(value, key) || (holder.is_empty() && !is_whole) {
            return false;
        }
        if rule.must_be_told() {
            return true;
        }
        let Some(entry) = entry_of(body, &holder) else {
            // A call can want what was set to null left out.
            return had.contains(&pointer) && given.pointer(&pointer).is_none();
        };
        let entry = body.pointer(entry);
        match without.iter().position(|known| Some(*known) == entry) {
            Some(index) => {
                without.swap_remove(index);
                false
            }
            None => !had.is_empty(),
        }
    })
}

/// `current` and `result`, or what each has in the outermost list on the way to `pointer` in `result` as the entry with
/// the same name, and the rest of the pointer. Nothing if there is no such entry, or more than one, because a place in a
/// list says nothing.
fn same_entry<'a>(
    current: &'a Value,
    result: &'a Value,
    pointer: &'a str,
) -> Option<(&'a Value, &'a Value, &'a str)> {
    let Some(entry) = entry_of(result, pointer) else {
        return Some((current, result, pointer));
    };
    let (list, _) = entry.rsplit_once('/')?;
    let after = result.pointer(entry)?;
    let name = after.get("name").filter(|name| !name.is_null())?;
    let only = |item: &'a Value| {
        let entries = item.pointer(list)?.as_array()?;
        let mut same = entries.iter().filter(|entry| entry["name"] == *name);
        same.next().filter(|_| same.next().is_none())
    };
    only(result)?;
    Some((only(current)?, after, &pointer[entry.len()..]))
}

/// Whether something in `after` has other values at `pointers` than everything in `before`. Those that differ only in
/// their last part, such as the address and the port of each server, count together. What is missing is null.
fn has_new(before: &Value, after: &Value, pointers: &[&'static str]) -> bool {
    let split = |pointer: &'static str| pointer.rsplit_once('/').unwrap_or_default();
    pointers.iter().any(|pointer| {
        let (holders, _) = split(pointer);
        let all = |item: &Value| -> Vec<Vec<Value>> {
            let found = item::find(item, holders).into_iter();
            let found = found.filter_map(|holder| item.pointer(&holder));
            let values = |holder: &Value| {
                let same = pointers.iter().map(|pointer| split(pointer));
                let same = same.filter(|(other, _)| *other == holders);
                same.map(|(_, key)| holder[key].clone()).collect()
            };
            found.map(values).collect()
        };
        let before = all(before);
        all(after).iter().any(|values| !before.contains(values))
    })
}

fn is_container(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// The entry of the outermost list that `pointer` goes through, if there is one. Its position there does not say
/// which entry it is.
fn entry_of<'a>(item: &Value, pointer: &'a str) -> Option<&'a str> {
    let mut ends = pointer.match_indices('/').map(|(index, _)| index);
    ends.find(|end| item.pointer(&pointer[..*end]).is_some_and(Value::is_array))?;
    Some(&pointer[..ends.next().unwrap_or(pointer.len())])
}

/// An answer that no description covers, without what looks like a secret by its name. From now on, no output has
/// these texts.
pub(crate) fn hide_suspects(answer: &Value) -> Value {
    for pointer in guess::find(answer) {
        let text = answer.pointer(&pointer).and_then(Value::as_str);
        if let Some(text) = text.filter(|text| !is_mask(text)) {
            let _ = redact::learn(text);
        }
    }
    hide_suspects_in_place(answer)
}

/// The same for what a stranger wrote. These texts are hidden only in their place: otherwise the stranger could
/// choose what the rest of the output does not show, such as the name of another item.
pub(crate) fn hide_suspects_in_place(answer: &Value) -> Value {
    let mut hidden = answer.clone();
    for pointer in guess::find(answer) {
        if let Some(text) = hidden.pointer_mut(&pointer) {
            *text = HIDDEN.into();
        }
    }
    hidden
}

/// The field of the first text in `value` that has a mask and looks like a secret by its name.
pub(crate) fn masked_suspect(value: &Value) -> Option<String> {
    let mut suspects = guess::find(value).into_iter();
    let masked = suspects.find(|pointer| {
        let text = value.pointer(pointer).and_then(Value::as_str);
        text.is_some_and(has_mask)
    });
    masked.map(|pointer| spell(&item::pattern(value, &pointer)))
}

/// A message of a service, without what may be a secret in the addresses in it.
pub(crate) fn hide_in_addresses(message: &str) -> String {
    redact::addresses_in(message, guess::is_secret_in_query)
}

/// Whether a service shows this in place of a secret.
pub(crate) fn is_mask(text: &str) -> bool {
    let is_marked = text.to_ascii_lowercase().contains(HIDDEN);
    !text.is_empty() && (is_marked || text.chars().all(|c| "*•".contains(c)))
}

/// How a secret begins that Strata Cloud Manager has encrypted.
const ENCRYPTED: &str = "-AQ==";

/// Whether the service shows this in place of a secret that it has encrypted.
pub(crate) fn is_encrypted(text: &str) -> bool {
    text.starts_with(ENCRYPTED) && !has_mask(text)
}

/// Whether a part of `text` is masked, as in `sk-****1234`. Such a text is never sent back.
pub(crate) fn has_mask(text: &str) -> bool {
    is_mask(text) || text.contains("***") || text.contains("•••")
}

/// The item in the answer to a change. Some APIs answer with nothing, and then it is what was sent.
pub(super) fn answer_or<'a>(answer: &'a Value, sent: &'a Value) -> &'a Value {
    match answer {
        Value::Object(fields) if !fields.is_empty() => answer,
        _ => sent,
    }
}

/// The pointers of the kinds that `item` has in the object at `at`. A null is none, and only an object has any.
fn kinds_of(item: &Value, at: &str) -> Vec<String> {
    if !item.pointer(at).is_some_and(Value::is_object) {
        return Vec::new();
    }
    let mut kinds = item::find(item, &format!("{at}/*"));
    kinds.retain(|kind| item::is_set(item, kind));
    kinds
}

/// `text` with `before` in front of it, or nothing if there is none.
fn after(before: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("{before}{text}")
}

/// The items in the answer to an action, which may be a list.
fn each(answer: &Value) -> &[Value] {
    match answer {
        Value::Array(list) => list,
        one => std::slice::from_ref(one),
    }
}

fn has_text(value: &Value, text: &str) -> bool {
    match value {
        Value::Null => false,
        Value::String(value) => value.to_lowercase().contains(text),
        Value::Array(list) => list.iter().any(|value| has_text(value, text)),
        Value::Object(fields) => fields.values().any(|value| has_text(value, text)),
        other => other.to_string().contains(text),
    }
}
