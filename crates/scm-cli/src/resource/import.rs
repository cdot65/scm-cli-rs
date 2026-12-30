//! `import`: creates and updates items from a file.
//!
//! The whole file is checked before anything is sent. Then the items go in the order of the file, and
//! one that fails does not stop the others, unless the next would fail in the same way, as when
//! signing in fails. The report on standard output has every item, whatever happened.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde_json::{Value, json};

use super::api::{Found, Link};
use super::describe::Container;
use super::file;
use super::item;
use super::page::Want;
use super::run::{Call, Needs, SendError};
use crate::error::Error;
use crate::flags::{FAIL, SKIP};
use crate::output::Column;

const REPORT: &[Column] = &[
    Column::new("Item", "/item"),
    Column::new("Result", "/result"),
    Column::new("Detail", "/detail"),
];

/// The same with `--retarget`.
const RETARGETED: &[Column] = &[
    Column::new("Item", "/item"),
    Column::new("From", "/from"),
    Column::new("To", "/to"),
    Column::new("Result", "/result"),
    Column::new("Detail", "/detail"),
];

pub(super) fn columns(is_retargeted: bool) -> &'static [Column] {
    if is_retargeted { RETARGETED } else { REPORT }
}

const FAILED: &str = "failed";
/// It is there, and `--if-exists skip` leaves it as it is.
const SKIPPED: &str = "skipped";

/// The items that are there already, by container.
type Known = BTreeMap<Option<Container>, Vec<Value>>;

pub(super) fn run(call: &Call<'_>) -> Result<(), Error> {
    let items = read(call)?;
    let mut file = check(call, items)?;
    let result = if call.spec.identity.is_none() {
        // The singleton can ask first, and then its change is made in a second try.
        let item = &file.items[0];
        file.report =
            RefCell::new(vec![call.changing(async |link| {
                Ok(change_the_one(call, link, item).await?)
            })?]);
        Ok(())
    } else {
        call.settle_workspaces(&mut file.items)?;
        call.online(async |link| {
            let looked = look(call, link, &file).await?;
            refuse_there(&looked.refused)?;
            change(call, link, &file, &looked).await;
            Ok(())
        })
    };
    let has_started = !file.report.borrow().is_empty() || file.items.is_empty();
    if !has_started {
        // Nothing was sent, and the error says why.
        return result;
    }
    let report = file.rows(call);
    // Also when something failed: only this says what was changed.
    call.output
        .list(columns(call.target().is_some()), &report)?;
    if call.spec.identity.is_none() {
        return result;
    }
    if call.dry_run() {
        let place = call.whole_place("in");
        call.output
            .status(&format!("dry run: nothing changed{place}"));
    } else {
        // Not that something went into it: the report may say that nothing did.
        let place = call.whole_place("for");
        if !place.is_empty() {
            call.output.status(&format!("this import was{place}"));
        }
    }
    call.tell_unknown_rulebases(&file.items);
    call.tell_order();
    result?;
    match file.end().problem(file.items.len()) {
        Some(problem) => Err(Error::Operational(problem)),
        None => Ok(()),
    }
}

/// What [`look`] found.
pub(super) struct Looked {
    known: Known,
    /// The items of the file, with an ID in the place of each name of another item.
    items: Vec<Value>,
    /// What `--if-exists fail` finds there already, for [`refuse_there`]. Then nothing may be changed.
    pub(super) refused: Vec<String>,
}

/// A file that was checked, and what became of its items so far.
pub(super) struct File {
    pub(super) items: Vec<Value>,
    /// What the file says of where each lives, before the check puts it into the target.
    origins: Vec<Vec<Container>>,
    /// A row for each item that was tried.
    report: RefCell<Vec<Value>>,
}

/// How many items of a file failed, and how many were not tried after that.
#[derive(Clone, Copy)]
pub(super) struct End {
    failed: usize,
    unfinished: usize,
}

impl End {
    /// What to say if not all of the `count` items are as in the file.
    pub(super) fn problem(self, count: usize) -> Option<String> {
        let Self { failed, unfinished } = self;
        if failed == 0 && unfinished == 0 {
            return None;
        }
        let mut message = format!("{failed} of {count} items failed");
        if unfinished > 0 {
            message.push_str(&format!(", and {unfinished} were not tried after that"));
        }
        Some(message)
    }
}

impl File {
    pub(super) fn end(&self) -> End {
        let report = self.report.borrow();
        End {
            failed: report.iter().filter(|row| row["result"] == FAILED).count(),
            unfinished: self.items.len() - report.len(),
        }
    }

    /// For another try.
    pub(super) fn forget_report(&mut self) {
        self.report.get_mut().clear();
    }

    /// The rows of the report, one for each item, also for those that were not tried.
    pub(super) fn rows(&self, call: &Call<'_>) -> Vec<Value> {
        let mut report = self.report.borrow().clone();
        for item in &self.items[report.len()..] {
            report.push(row(call, item, "not tried", None));
        }
        if let Some(target) = call.target() {
            for (row, origin) in report.iter_mut().zip(&self.origins) {
                let origin: Vec<String> = origin.iter().map(Container::label).collect();
                row["from"] = (!origin.is_empty()).then(|| origin.join(", ")).into();
                row["to"] = target.label().into();
            }
        }
        report
    }
}

/// Reads the file that the flag names. Its secrets are known from then on.
pub(super) fn read(call: &Call<'_>) -> Result<Vec<Value>, Error> {
    // Clap requires the file.
    let path = call.path().map_or("-".as_ref(), |path| path.as_path());
    let items = if call.spec.identity.is_none() {
        vec![file::read_one(path)?]
    } else {
        file::read_all(path)?
    };
    // All of them before any check, because an error may be about another item.
    for item in &items {
        call.learn_given(item)?;
    }
    Ok(items)
}

/// Checks what can be checked without the service.
pub(super) fn check(call: &Call<'_>, items: Vec<Value>) -> Result<File, Error> {
    let origins = items.iter().map(|item| call.homes(item)).collect();
    let items = if call.spec.identity.is_none() {
        for item in &items {
            call.check_file(item, Needs::Nothing)?;
        }
        items
    } else {
        check_all(call, items)?
    };
    Ok(File {
        items,
        origins,
        report: RefCell::default(),
    })
}

/// A singleton is there already, so its file only changes it. Returns the row of the report.
async fn change_the_one(call: &Call<'_>, link: &Link, item: &Value) -> Result<Value, SendError> {
    if call.if_exists_is(SKIP) {
        return Ok(json!({"item": call.spec.names.one, "result": SKIPPED, "detail": null}));
    }
    let found = call.find(link).await.map_err(this_one)?;
    let (result, detail) = update(call, link, &found, item).await?;
    Ok(json!({"item": call.spec.names.one, "result": result, "detail": detail}))
}

/// Prepares every item, or says what is wrong with each that cannot be imported.
fn check_all(call: &Call<'_>, items: Vec<Value>) -> Result<Vec<Value>, Error> {
    let mut problems = Vec::new();
    let mut checked: Vec<Value> = Vec::new();
    let mut seen: BTreeMap<_, Vec<Option<String>>> = BTreeMap::new();
    for (index, mut item) in items.into_iter().enumerate() {
        call.forget_old_id(&mut item);
        call.leave_out_empty_containers(&mut item);
        let result = call.check_file(&item, Needs::Nothing).and_then(|()| {
            call.settle_container(&mut item)?;
            let has_name = call.name_of(&item).is_some_and(|name| !name.is_empty());
            let needs_name = call
                .spec
                .identity
                .is_some_and(|identity| identity.name_pointer().is_some());
            if needs_name && !has_name {
                return Err(Error::Operational("it has no name".into()));
            }
            if let Some(key) = key(call, &item) {
                // Items of the same name are still told apart by their IDs.
                let id = call.id_of(&item);
                let others = seen.entry((container(call, &item), key)).or_default();
                if !others.is_empty() && (id.is_none() || others.contains(&None)) {
                    let why = if call.target().is_some() {
                        "with `--retarget` both would be the same item"
                    } else if call.spec.id_changes() {
                        "an ID in a file does not tell them apart, because it changes"
                    } else {
                        "not both have an ID"
                    };
                    return Err(Error::Operational(format!(
                        "another item in the file has the same name, and {why}"
                    )));
                }
                if others.contains(&id) {
                    return Err(Error::Operational("it is in the file twice".into()));
                }
                others.push(id);
            }
            Ok(())
        });
        match result {
            Ok(()) => checked.push(item),
            Err(error) => problems.push(format!("item {}: {error}", index + 1)),
        }
    }
    refuse_file(problems)?;
    Ok(checked)
}

/// Fails if there are `problems`, each about one item, before anything is sent.
fn refuse_file(problems: Vec<String>) -> Result<(), Error> {
    refuse_all("the file is not right", problems)
}

/// Fails if `--if-exists fail` found something, which is [`Looked::refused`].
pub(crate) fn refuse_there(there: &[String]) -> Result<(), Error> {
    let why = "`--if-exists fail` is given and something is there already";
    refuse_all(why, there.to_vec())
}

fn refuse_all(why: &str, mut problems: Vec<String>) -> Result<(), Error> {
    if problems.is_empty() {
        return Ok(());
    }
    let count = problems.len();
    problems.truncate(20);
    if count > problems.len() {
        problems.push(format!("and {} more", count - problems.len()));
    }
    Err(Error::Operational(format!(
        "nothing was imported, because {why}: {}",
        problems.join("; ")
    )))
}

/// Reads each container that the items name, and checks them against what is there. This comes before the first
/// change, so a list that cannot be read changes nothing.
pub(super) async fn look(call: &Call<'_>, link: &Link, file: &File) -> Result<Looked, Error> {
    let items = &file.items;
    if call.spec.identity.is_none() {
        // The change itself reads the one that is there.
        let there = call.if_exists_is(FAIL);
        let there = there.then(|| format!("the {}", call.spec.names.one));
        return Ok(Looked {
            known: Known::new(),
            items: items.clone(),
            refused: there.into_iter().collect(),
        });
    }
    let mut known = Known::new();
    for item in items {
        let container = container(call, item);
        if let Entry::Vacant(place) = known.entry(container) {
            let container = place.key().as_ref();
            let mut listed = call.read(link, Want::all(container.cloned())).await?.items;
            listed.retain(|item| call.lives_in(item, container));
            if call.spec.deleted_text.is_some() {
                // A new one can have its name.
                listed.retain(|item| !call.is_deleted(item));
            }
            place.insert(listed);
        }
    }
    if let Some(why) = call.no_new_here() {
        // One with the ID of another item is refused for that.
        let new = items.iter().enumerate();
        let new = new.filter(|(_, item)| already(call, &known, item).is_none());
        let new = new.map(|(index, _)| format!("item {}: it is new, and {why}", index + 1));
        refuse_file(new.collect())?;
    }
    if call.shows_no_items().is_some() {
        let problems = items.iter().enumerate().filter_map(|(index, item)| {
            let error = refuse_no_item(call, &known, item).err()?;
            Some(format!("item {}: {error}", index + 1))
        });
        refuse_file(problems.collect())?;
    }
    if call.if_exists_is(FAIL) {
        let refused: Vec<String> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let there = already(call, &known, item)?;
                Some(format!("item {}: {}", index + 1, call.label(there)))
            })
            .collect();
        if !refused.is_empty() {
            return Ok(Looked {
                known,
                items: items.clone(),
                refused,
            });
        }
    }
    let items = with_ids(call, link, items, &known).await?;
    let mut planned = all_there(call, &known);
    let checked = items.iter().enumerate().filter_map(|(index, item)| {
        let error = check_among(call, &mut planned, item).err()?;
        Some(format!("item {}: {error}", index + 1))
    });
    refuse_file(checked.collect())?;
    Ok(Looked {
        known,
        items,
        refused: Vec::new(),
    })
}

/// The item in its container that has the name or the ID of `item`.
fn already<'a>(call: &Call<'_>, known: &'a Known, item: &Value) -> Option<&'a Value> {
    let (key_of_item, id) = (key(call, item), call.id_of(item));
    let mut there = known.get(&container(call, item)).into_iter().flatten();
    there.find(|known| {
        (key_of_item.is_some() && key(call, known) == key_of_item)
            || (id.is_some() && call.id_of(known) == id)
    })
}

/// Fails if `item` is [no item](super::Resource::only_shown_are_no_items), as in an older export, or could change an
/// entry that is none. If one shares its name with an item that is there, only the ID says which is meant.
fn refuse_no_item(call: &Call<'_>, known: &Known, item: &Value) -> Result<(), Error> {
    call.refuse_only_shown(item)?;
    let (name, id) = (key(call, item), call.id_of(item));
    let has_id = |known: &Value| id.is_some() && call.id_of(known) == id;
    let has_name = |known: &Value| key(call, known) == name;
    let there = known.get(&container(call, item)).into_iter().flatten();
    let mut same: Vec<&Value> = there
        .filter(|known| has_id(known) || has_name(known))
        .collect();
    if same.iter().any(|known| has_id(known) && has_name(known)) {
        same.retain(|known| has_id(known));
    }
    same.into_iter()
        .try_for_each(|known| call.refuse_only_shown(known))
}

/// Every item that is there, for the check among all.
fn all_there(call: &Call<'_>, known: &Known) -> Vec<Value> {
    match call.spec.check_among_all {
        Some(_) => known.get(&None).cloned().unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Creates and updates the items, or in a dry run finds out what it would do, and puts a row for each into the report.
/// It stops after a failure that every other item would have too.
pub(super) async fn change(call: &Call<'_>, link: &Link, file: &File, looked: &Looked) {
    let Looked { known, items, .. } = looked;
    if call.spec.identity.is_none() {
        for item in items {
            let changed = change_the_one(call, link, item).await;
            let row = changed.unwrap_or_else(|failed| {
                let detail = failed.error.to_string();
                json!({"item": call.spec.names.one, "result": FAILED, "detail": detail})
            });
            file.report.borrow_mut().push(row);
        }
        return;
    }
    let mut names: BTreeMap<_, usize> = BTreeMap::new();
    for item in items {
        *names
            .entry((container(call, item), key(call, item)))
            .or_default() += 1;
    }
    // With what this import does to them.
    let mut all = all_there(call, known);
    for item in items {
        let container = container(call, item);
        let there = known.get(&container).map_or(&[][..], Vec::as_slice);
        let key = key(call, item);
        let is_shared = key.is_some() && names.get(&(container, key)).is_some_and(|n| *n > 1);
        // Again, because one that this item needs may have failed.
        let mut after = all.clone();
        let imported = match check_among(call, &mut after, item) {
            Ok(()) => import_one(call, link, item, there, is_shared).await,
            Err(error) => Err(this_one(error)),
        };
        match imported {
            Ok((result, detail)) => {
                all = after;
                file.report
                    .borrow_mut()
                    .push(row(call, item, result, detail));
            }
            Err(failed) => {
                let detail = Some(failed.error.to_string());
                file.report
                    .borrow_mut()
                    .push(row(call, item, FAILED, detail));
                if failed.is_general {
                    break;
                }
            }
        }
    }
}

/// The items with an ID for each item of another resource that a list in them names.
async fn with_ids(
    call: &Call<'_>,
    link: &Link,
    items: &[Value],
    known: &Known,
) -> Result<Vec<Value>, Error> {
    let mut items = items.to_vec();
    for (index, item) in items.iter_mut().enumerate() {
        let (name, id) = (key(call, item), call.id_of(item));
        let there = known.get(&container(call, item));
        let there = there.into_iter().flatten();
        let mut same: Vec<&Value> = there.filter(|known| key(call, known) == name).collect();
        if same.len() > 1 {
            same.retain(|known| call.id_of(known) == id);
        }
        if call.if_exists_is(SKIP) && !same.is_empty() {
            continue;
        }
        let before = same.first().map_or(&Value::Null, |before| *before);
        let settled = call.settle_lists(link, before, item).await;
        settled.map_err(|error| match error {
            Error::Operational(why) => {
                Error::Operational(format!("nothing was imported: item {}: {why}", index + 1))
            }
            other => other,
        })?;
    }
    Ok(items)
}

/// Does the check of [`Resource::check_among_all`](super::Resource::check_among_all) for `item`, and puts the item
/// into `all` as it is after the import. [`import_one`] refuses one that is only shown.
fn check_among(call: &Call<'_>, all: &mut Vec<Value>, item: &Value) -> Result<(), Error> {
    let Some((at, check)) = call.spec.check_among_all else {
        return Ok(());
    };
    let (name, id) = (key(call, item), call.id_of(item));
    let same = |known: &&Value| key(call, known) == name;
    let is_shared = all.iter().filter(same).count() > 1;
    let place = all
        .iter()
        .position(|known| same(&known) && (!is_shared || call.id_of(known) == id));
    let before = place.map(|place| &all[place]);
    if before.is_some_and(|before| call.if_exists_is(SKIP) || call.only_shown(before).is_some()) {
        return Ok(());
    }
    let mut after = before.cloned().unwrap_or_else(|| json!({}));
    item::merge(&mut after, item);
    if before.is_none_or(|before| before.pointer(at) != after.pointer(at)) {
        check(all, before, &after)?;
    }
    match place {
        Some(place) => all[place] = after,
        None => all.push(after),
    }
    Ok(())
}

/// What happened to an item, and what else to say of it.
type Outcome = (&'static str, Option<String>);

/// Creates or updates one item, and says which. `is_shared` says that others in the file have the same
/// name.
async fn import_one(
    call: &Call<'_>,
    link: &Link,
    item: &Value,
    there: &[Value],
    is_shared: bool,
) -> Result<Outcome, SendError> {
    let key_of_item = key(call, item);
    let id = call.id_of(item);
    let mut same: Vec<&Value> = there
        .iter()
        .filter(|known| key_of_item.is_some() && key(call, known) == key_of_item)
        .collect();
    if same.len() > 1 || is_shared {
        same.retain(|known| id.is_some() && call.id_of(known) == id);
        if same.is_empty() {
            return Err(refuse(if call.target().is_some() {
                "several items there have this name, and with `--retarget` the ID in the file does not count"
            } else if call.spec.id_changes() {
                "several items have this name, and its ID in a file does not say which, because it changes"
            } else {
                "several items have this name, and none of those that are there has the ID in the file"
            }));
        }
        if same.len() > 1 {
            return Err(refuse(
                "several items have this name, and they have no ID to tell them apart",
            ));
        }
    }
    let Some(&found) = same.first() else {
        let has_name = call.name_of(item).is_some();
        if id.is_some() && !has_name {
            return Err(refuse(
                "no item has this ID; to create a new one, remove the ID from the file",
            ));
        }
        if has_name && id.is_some() && there.iter().any(|known| call.id_of(known) == id) {
            return Err(refuse(
                "its ID belongs to an item of another name; to give that one a new name, use `update`",
            ));
        }
        if !call.spec.shown_once("create").is_empty() {
            return Err(refuse(
                "it is new, and the service shows its secret only once; make it with `create` and \
                 `--secret-output`",
            ));
        }
        let body = call.settled_new(link, item).await.map_err(this_one)?;
        call.tell_new_name(&body);
        call.tell_run();
        if call.dry_run() {
            call.tell_test();
            call.has_changed.set(true);
            return Ok(("would create", call.saved_note(&body)));
        }
        call.tell_test();
        return match call.create_new(link, &body).await {
            Ok(created) => {
                call.has_changed.set(true);
                call.learn(&created);
                call.tell_made_secrets("create", &created, |pointer| item::is_set(&body, pointer));
                call.after_create(link, &body, &created).await?;
                let notes = [call.new_name(&created), call.saved_note(&body)];
                Ok(("created", joined(notes)))
            }
            Err(failure) => Err(SendError {
                is_general: failure.is_general(),
                error: call.lost_new(failure),
            }),
        };
    };
    if call.if_exists_is(SKIP) {
        // It may be gone soon, and `skipped` would say that it is there.
        call.refuse_deleted(found).map_err(this_one)?;
        return Ok((SKIPPED, None));
    }
    let version_given = call.spec.version.filter(|at| item::is_set(item, at));
    if !call.spec.change_needs_whole && call.change(found, item).map_err(this_one)?.is_none() {
        call.refuse_draft(found).map_err(this_one)?;
        return Ok(("unchanged", None));
    }
    call.refuse_made_by_service(found).map_err(this_one)?;
    let Some(id) = call.id_of(found) else {
        return Err(refuse("the service sent this item without its ID"));
    };
    // The list may leave fields out, and it was read before the other changes.
    let current = if call.api.offers().get {
        match call.read_one(link, &id).await {
            Ok(Some(mut current)) => {
                call.keep_container(&mut current, found);
                current
            }
            Ok(None) => return Err(refuse("somebody else deleted it in the meantime")),
            Err(failure) => {
                return Err(SendError {
                    is_general: failure.is_general(),
                    error: failure.into(),
                });
            }
        }
    } else {
        found.clone()
    };
    if let Some(at) = version_given
        && item.pointer(at) != current.pointer(at)
        && call.change(&current, item).map_err(this_one)?.is_some()
    {
        return Err(refuse(
            "somebody else changed it after the file was written; export it again first",
        ));
    }
    let found = Found {
        id,
        item: current,
        updated_by: String::new(),
        other_id: None,
        is_whole: true,
    };
    update(call, link, &found, item).await
}

async fn update(
    call: &Call<'_>,
    link: &Link,
    found: &Found,
    changes: &Value,
) -> Result<Outcome, SendError> {
    call.refuse_fixed(&found.item, changes).map_err(this_one)?;
    let Some(mut change) = call.change(&found.item, changes).map_err(this_one)? else {
        call.refuse_draft(&found.item).map_err(this_one)?;
        return Ok(("unchanged", None));
    };
    let prepared = call.prepare_change(link, &found.item, &mut change);
    prepared.map_err(|failure| this_one(failure.into()))?;
    call.fit_change(&mut change).map_err(this_one)?;
    call.note_change();
    let difference = call.difference_note(&found.item, &change);
    let agreed = call.agree(&found.item, &change, difference.as_deref());
    agreed.map_err(this_one)?;
    if call.dry_run() {
        call.has_changed.set(true);
        let notes = [difference, call.saved_note(&change.result)];
        return Ok(("would update", joined(notes)));
    }
    let answer = call.send(link, found, &change).await?;
    call.after_receipt(link, found, &change).await?;
    let notes = [
        call.new_id(&answer),
        difference,
        call.saved_note(&change.result),
    ];
    Ok(("updated", joined(notes)))
}

fn joined(notes: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let notes: Vec<String> = notes.into_iter().flatten().collect();
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// What makes two items the same: the name if items have one, or else the ID.
fn key(call: &Call<'_>, item: &Value) -> Option<String> {
    let has_name = call
        .spec
        .identity
        .is_some_and(|identity| identity.name_pointer().is_some());
    if has_name {
        call.name_of(item)
    } else {
        call.id_of(item)
    }
}

/// Where an item lives. One that names several containers was checked to name the one of the flags.
fn container(call: &Call<'_>, item: &Value) -> Option<Container> {
    let own = || call.containers_of(item).into_iter().next();
    call.container().or_else(own)
}

fn row(call: &Call<'_>, item: &Value, result: &str, detail: Option<String>) -> Value {
    json!({
        "item": call.name_of(item).or_else(|| call.id_of(item)),
        "result": result,
        "detail": detail,
    })
}

fn refuse(why: &str) -> SendError {
    this_one(Error::Operational(why.into()))
}

/// An error that says nothing about the other items.
fn this_one(error: Error) -> SendError {
    SendError {
        is_general: false,
        error,
    }
}
