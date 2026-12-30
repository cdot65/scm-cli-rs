//! Everyday commands, made from a description of each resource (ADR 0005, ADR 0006).
//!
//! A [`Resource`] says what a resource is called, how its items are identified, which fields have a
//! flag, and which SDK call lists, reads, creates, changes and deletes them. The calls decide the
//! verbs, so a command without something behind it cannot be described:
//!
//! | Calls | Verbs |
//! |---|---|
//! | a `list` call | `list`, `get` |
//! | [`get`](Resource::get) | `get` |
//! | [`create`](Resource::create) | `create` |
//! | [`replace`](Resource::replace), which takes a whole item | `update`, `replace` |
//! | [`update`](Resource::update), which takes only the changes | `update` |
//! | [`delete`](Resource::delete) | `delete` |
//! | [`action`](Resource::action), [`item_list_by_offset`](Resource::item_list_by_offset) | a verb of its own |
//! | [`hand_written`](Resource::hand_written) | a command that runs its own code |
//! | a `list` call, `create`, and `replace` or `update` | `export`, `import` |
//!
//! What would mislead is left out with [`without_get`](Resource::without_get) and
//! [`without_export`](Resource::without_export). Items with a [`parent`](Resource::parent) have no `export`
//! and no `import`.
//!
//! ```
//! use scm_cli::resource::{Area, Field, IdForm, Identity, Names, Resource};
//! use scm_cli::tenant::Service;
//! use scm_sdk::{Client, RawRequest, data::JsonValue};
//!
//! let labels = Resource::new(
//!     Names { name: "labels", one: "label", about: "Labels" },
//!     Identity::id(IdForm::Uuid, "/id").named("/name"),
//!     Service::Strata,
//!     Ok::<Client, _>,
//! )
//! .fields([Field::text("description", "What the label is for").in_list()])
//! .list(async |client, _| {
//!     client.send_json::<Vec<JsonValue>>(RawRequest::read("/labels"), None).await
//! });
//! let setup = Area::new("setup", "Setup").resource(labels);
//! assert!(setup.command().find_subcommand("labels").is_some());
//! ```

mod api;
mod ask;
mod bundle;
mod check;
mod command;
mod describe;
mod file;
pub(crate) mod guess;
mod import;
mod item;
mod lookup;
mod one_by_one;
mod page;
mod parent;
mod receipt;
mod reference;
mod run;
mod secrets;
mod workspace;

use std::cell::OnceCell;

use clap::{Arg, ArgMatches, Command};
use scm_sdk::{Client, Result as SdkResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use api::{Api, Calls, Paging, Shape};
use ask::Ask;
use lookup::Lookup;
use parent::Parent;
use reference::Reference;
use secrets::Rule;

pub use api::{CursorPage, Failure, FirstPage, Found, Key, More, Query, Rulebase};
pub(crate) use bundle::{Import, Importer, columns as import_columns};
#[cfg(test)]
pub(crate) use check::checked_by;
pub use describe::{
    Container, ContainerKind, Entries, Field, IdForm, Identity, Names, Need, Shows, ToldBy,
    WhenUnchanged, WorkspaceForm,
};
pub(crate) use import::refuse_there;

pub(crate) use command::with_note;
pub(crate) use describe::{MOST_DIGITS, spell_all};
pub(crate) use file::{
    NewFile, SecretFile, Target, object_in, read as read_input, read_all as read_definitions,
    read_bytes, read_one as read_definition,
};
pub(crate) use item::{has_hidden, is_plain, keep_texts, merge};
pub(crate) use receipt::{is_same, is_same_or_more};
pub(crate) use run::{
    has_mask, hide_in_addresses, hide_suspects, hide_suspects_in_place, is_encrypted, is_mask,
    masked_suspect, refuse_secret_address,
};
pub(crate) use workspace::{WITHOUT_THE_FLAG, Workspace};

use crate::cli::{is_available, not_available, not_available_yet, placeholder};
use crate::connection::Connection;
use crate::error::{Error, Undone};
use crate::flags;
use crate::shortcut::Program;
use crate::tenant::Service;

/// What a description says besides its calls.
struct Spec {
    names: Names,
    /// None for a singleton.
    identity: Option<Identity>,
    service: Service,
    fields: Vec<Field>,
    /// Secrets that no flag sets.
    secrets: Vec<Rule<'static>>,
    /// Addresses that can have a secret in them. The pointer may have `*` in it.
    addresses: Vec<&'static str>,
    /// The same for texts that can also be a name.
    addresses_or_names: Vec<&'static str>,
    /// What looks like a secret by its name and is none. The pointer may have `*` in it.
    public: Vec<&'static str>,
    /// The commands whose answer has a secret that is not shown again, and where it is there.
    shown_once: Vec<(&'static str, &'static str)>,
    /// See [`Resource::shown_if_sent`]. Each is in `shown_once` too.
    shown_if_sent: Vec<(&'static str, &'static str, &'static str)>,
    /// What goes to the file beside several such secrets, by the name of the command.
    saved_beside: Vec<(&'static str, &'static str)>,
    /// What is left if such a secret is lost, or if nobody knows whether `create` worked, by the name of the
    /// command.
    if_lost: Vec<(&'static str, &'static str)>,
    /// Where `create` finds a secret that it was not given.
    lookup: Option<Box<Lookup>>,
    /// Where an item has the ID of an item of another resource.
    references: Vec<Reference>,
    /// Secrets that the service never shows, and where it shows what tells one from another.
    fingerprints: Vec<(&'static str, &'static str)>,
    containers: &'static [ContainerKind],
    /// The flags besides the containers that say where a command acts.
    scopes: Vec<Arg>,
    /// `--region` has the region of the registered tenant as its default.
    has_region_of_tenant: bool,
    /// The items are rules, which live in one of two rulebases. See [`Resource::rulebase`].
    has_rulebase: bool,
    /// See [`Resource::order_note`].
    order_note: Option<&'static str>,
    /// See [`Resource::no_new_in_post`].
    no_new_in_post: Option<&'static str>,
    /// What the calls take for `--workspace`, if it is one of them.
    workspace: Option<WorkspaceForm>,
    /// The item of another resource that the items belong to.
    parent: Option<Box<Parent>>,
    /// Where the body of a request has the ID of the parent.
    parent_at: Option<&'static str>,
    version: Option<&'static str>,
    /// What the help of the resource and that of `list` say at their end.
    help_note: Option<&'static str>,
    /// See [`Resource::empty_note`].
    empty_note: Option<&'static str>,
    /// What the help of `create` says at its end.
    create_note: Option<&'static str>,
    /// What the help of `update` says at its end.
    update_note: Option<&'static str>,
    /// `create` takes nothing but a file.
    create_needs_file: bool,
    /// `update` can take its changes from a file.
    update_from_file: bool,
    /// What the help of `delete` says at its end.
    delete_help: Option<&'static str>,
    get_help: Option<&'static str>,
    /// See [`Resource::get_note`].
    get_note: Option<fn(&Value) -> Option<String>>,
    /// What the user should know before a change.
    change_note: Option<&'static str>,
    /// See [`Resource::change_help`].
    change_help: Option<&'static str>,
    /// See [`Resource::done_note`].
    done_note: Option<&'static str>,
    export_note: Option<&'static str>,
    /// See [`Resource::check_export`].
    check_export: Option<CheckItem>,
    /// See [`Resource::settle_export`].
    settle_export: Option<fn(&mut Value)>,
    /// See [`Resource::settle_after`].
    settle_after: Option<SettleAfter>,
    /// See [`Resource::hides_unknown_fields`].
    hides_unknown: bool,
    /// See [`Resource::hides_unknown_parts`].
    known_parts: Vec<(String, Vec<&'static str>)>,
    /// See [`Resource::id_needs_no_list`].
    id_is_enough: bool,
    /// What is taken out of the items of a list.
    not_in_list: Vec<&'static str>,
    /// Which items a name or a slug finds, if not all of them.
    finds_only: Option<&'static str>,
    actions: Vec<(Command, Shows)>,
    /// The actions whose answer does not say that anything has happened, and how to find out.
    only_requested: Vec<(&'static str, &'static str)>,
    /// The actions that send the whole item again, as a change does.
    sends_item: Vec<&'static str>,
    /// See [`Resource::says_where`] and [`Resource::names_another`].
    places: Vec<PlaceFlag>,
    /// See [`Resource::checks_another`].
    other_checks: Vec<(&'static str, CheckItem)>,
    /// What to say after an action, from its answer.
    action_notes: Vec<(&'static str, Note)>,
    /// The actions that list what belongs to one item.
    item_lists: Vec<ItemList>,
    /// `scm` applies the `--offset` of these lists itself.
    skips_in_item_lists: bool,
    /// The flags of `list` that the API filters by.
    filters: Vec<Arg>,
    /// The flag of a filter that `scm` applies itself, and where an item has its value.
    own_filters: Vec<(&'static str, &'static str)>,
    /// See [`Resource::cursor_needs_filters`].
    cursor_needs_filters: bool,
    /// The flag `--days` of `list`.
    days: Option<Arg>,
    /// `list` has `--start` and `--end`.
    has_start_and_end: bool,
    /// The API lists nothing without both.
    needs_start_and_end: bool,
    /// The service answers with HTTP 400 for an ID that no item has.
    bad_request_is_missing: bool,
    /// The name says who somebody is, so no message has it.
    name_is_private: bool,
    /// `list` returns less of each item than `get`.
    short_list: bool,
    /// Only the whole item tells whether a change is right, and not what `list` returns.
    change_needs_whole: bool,
    /// There is no command `get`, although `list` could find the item.
    no_get: bool,
    /// There are no commands `export` and `import`, although the calls for them are there.
    no_export: bool,
    /// Fields that the SDK's types do not know.
    untyped: Vec<&'static str>,
    /// The commands that tell the service who makes the change, and where the body of `create` or `update`
    /// has it.
    updated_by: Vec<(&'static str, Option<&'static str>)>,
    /// The call of `delete` takes the name.
    deleted_by_name: bool,
    /// Where an item says that it is deleted, if `get` still shows it then.
    deleted_mark: Option<&'static str>,
    /// What it has there if it was archived. Without this, it has `true` and `delete` only asks for the deletion.
    deleted_text: Option<&'static str>,
    /// How many bytes an answer may have, if that is more than usual.
    largest_answer: Option<usize>,
    /// How to see whether an item is gone, if `delete` only asks for that and the item has no mark.
    deletion_requested: Option<&'static str>,
    /// What to know of an item before its parts are listed.
    parent_note: Option<fn(&Value) -> Option<&'static str>>,
    settle: Option<Settle>,
    /// See [`Resource::check_flags`].
    check_flags: Option<CheckFlags>,
    prepare: Option<Prepare>,
    /// What the service does with `--validate`.
    test: Option<Test>,
    saved_note: Option<fn(&Value) -> Option<String>>,
    /// What the service runs when it saves an item, unless `--draft` is given.
    draft: Option<Draft>,
    /// See [`Resource::published`].
    has_published: bool,
    /// See [`Resource::difference_note`].
    difference_note: Option<fn(&Value, &Value) -> Option<String>>,
    /// See [`Resource::only_shows`].
    only_shows: Option<OnlyShown>,
    /// See [`Resource::check_among_all`].
    check_among_all: Option<(&'static str, CheckAmongAll)>,
    /// See [`Resource::delete_warning_among_all`].
    delete_warning_among_all: Option<WarnAmongAll>,
    /// See [`Resource::asks_before_change`] and [`Resource::asks_if`].
    asks: Option<Ask>,
    /// See [`Resource::workspaces_at`].
    workspaces_at: Option<(&'static str, WorkspaceForm)>,
    /// What an action or `create` will do, by its name.
    plans: Vec<(&'static str, Plan)>,
    /// The fields of a new item that can be null in the answer to `create`, although they were sent.
    known_later: &'static [&'static str],
    /// What the calls that write answer with is not the item.
    has_receipts: bool,
    /// See [`Resource::shows_which_secrets`].
    shows_secrets: bool,
    /// See [`Resource::names_new_itself`].
    names_new: bool,
    /// See [`Resource::finds_new_by_name`].
    finds_new: bool,
}

/// See [`Resource::only_shows`].
#[derive(Clone, Copy)]
struct OnlyShown {
    one: &'static str,
    several: &'static str,
    is: fn(&Value) -> bool,
    /// What help says of them, if they are [no items](Resource::only_shown_are_no_items).
    no_items: Option<&'static str>,
}

/// A flag of an action that says where the item goes.
struct PlaceFlag {
    action: &'static str,
    flag: &'static str,
    words: &'static str,
    /// Its value is another item.
    names_another: bool,
}

/// See [`Resource::validate`].
#[derive(Clone, Copy)]
struct Test {
    whom: &'static str,
    what: &'static str,
}

/// See [`Resource::draft`].
struct Draft {
    runs: &'static str,
    run_again: &'static str,
    can_run: fn(&Value) -> Result<(), Error>,
}

struct ItemList {
    /// Its flags are the filters of the API.
    command: Command,
    /// What is in the list, or why there is none.
    entries: fn(&Value, &ArgMatches) -> Result<Entries, Error>,
    paging: Paging,
}

/// The flag of [`Resource::published`], and what the calls find it by.
const PUBLISHED: &str = "published";

/// Where `scm` says in an item that it is the published version.
const PUBLISHED_AT: &str = "/published";

/// What to say of an ID that changes.
const PREFER_THE_NAME: &str =
    "ID changes with every change to the item, so its name is the better choice";

impl Spec {
    fn id_changes(&self) -> bool {
        self.identity.is_some_and(|identity| identity.id_changes)
    }

    fn takes_a_file_to_create(&self) -> bool {
        // A flag can say another one of its group.
        let has_other = |field: &Field| {
            let mut others = self.fields.iter();
            field.group.is_some()
                && others.any(|other| other.group == field.group && !other.flag_ids().is_empty())
        };
        let mut fields = self.fields.iter();
        self.create_needs_file || fields.any(|field| field.needs_file() && !has_other(field))
    }

    /// The groups of [`Field::one_of`] whose fields are the keys of one object, such as `/protocol/tcp` and
    /// `/protocol/udp`, each with the pointer of that object. Any other key in it is then a kind that the description
    /// does not name. Beside other fields, as at the top of an item, it could as well be an unknown field.
    fn kind_groups(&self) -> Vec<(&'static str, &str)> {
        let mut found: Vec<(&str, &str)> = Vec::new();
        for field in &self.fields {
            let Some(group) = field.group else { continue };
            let Some((at, _)) = field.place().rsplit_once('/') else {
                continue;
            };
            if at.is_empty() || found.contains(&(group, at)) {
                continue;
            }
            let is_in = |pointer: &str, object: &str| {
                let rest = pointer.strip_prefix(object);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            };
            let kinds = || self.fields.iter().filter(|one| one.group == Some(group));
            let has_only_kinds = self.fields.iter().all(|other| {
                !is_in(&other.pointer, at)
                    || other.pointer == at
                    || kinds().any(|kind| is_in(&other.pointer, kind.place()))
            });
            let is_key = |kind: &Field| kind.place().rsplit_once('/').map(|(at, _)| at) == Some(at);
            if has_only_kinds && kinds().all(is_key) {
                found.push((group, at));
            }
        }
        found
    }

    /// The limit of [`Resource::finds_only`] in a sentence. None where an ID finds every item.
    fn finding_limit(&self) -> Option<String> {
        let identity = self.identity?;
        let by = match (identity.name_pointer(), identity.slug) {
            (_, Some(_)) => "a name or a slug",
            (Some(_), None) => "a name",
            // Such an ID is looked for in the list as well.
            (None, None) if !identity.told_apart_by.is_empty() => "an ID",
            (None, None) => return None,
        };
        Some(format!("{by} finds only {}", self.finds_only?))
    }
}

type CheckItem = fn(&Value) -> Result<(), Error>;
/// Gets every item that is there, the item before a change, and the item as it should be.
type CheckAmongAll = fn(&[Value], Option<&Value>, &Value) -> Result<(), Error>;
/// Gets every item that is there, and the item to delete.
type WarnAmongAll = fn(&[Value], &Value) -> Result<Option<String>, Error>;
/// Gets the item before a change, as it should be, and as it is now.
type SettleAfter = fn(&mut Value, &mut Value, &mut Value);

type CheckFlags = fn(&Value, &Value) -> Result<(), Error>;

/// Finishes the body of a request, or refuses it.
type Prepare = fn(&mut Value, Option<&Value>) -> Result<(), Error>;
/// Corrects the item before and after a change, from what the user gave, or refuses the change.
type Settle = fn(&mut Value, &mut Value, &Value) -> Result<(), Error>;
/// What to say of an answer.
type Note = fn(&Value) -> Option<String>;
type Plan = Box<dyn Fn(&Value, &ArgMatches) -> Result<String, Error>>;

impl Spec {
    /// Whether `command` tells the service who makes the change, and where the body has it.
    fn updated_by(&self, command: &str) -> Option<Option<&'static str>> {
        let mut commands = self.updated_by.iter();
        commands
            .find(|(name, _)| *name == command)
            .map(|(_, pointer)| *pointer)
    }

    /// Whether the name has a field of its own, with another flag than `--name`.
    fn has_name_field(&self) -> bool {
        let name = self.identity.and_then(|identity| identity.name_pointer());
        let mut fields = self.fields.iter();
        fields.any(|field| Some(&*field.pointer) == name)
    }

    fn if_lost(&self, command: &str) -> Option<&'static str> {
        let mut commands = self.if_lost.iter();
        commands
            .find(|(name, _)| *name == command)
            .map(|(_, left)| *left)
    }

    /// Where the answer to `command` has secrets that the service shows only once.
    fn shown_once(&self, command: &str) -> Vec<&'static str> {
        of_command(&self.shown_once, command)
    }

    /// Those of them that need not come, and why.
    fn shown_if_sent(&self, command: &str) -> Vec<(&'static str, &'static str)> {
        let own = self.shown_if_sent.iter();
        let own = own.filter(|(name, ..)| *name == command);
        own.map(|(_, pointer, why)| (*pointer, *why)).collect()
    }

    /// Where it has what goes to the file with them.
    fn saved_beside(&self, command: &str) -> Vec<&'static str> {
        of_command(&self.saved_beside, command)
    }
}

/// The pointers that a description gives for `command`.
fn of_command(pointers: &[(&'static str, &'static str)], command: &str) -> Vec<&'static str> {
    let own = pointers.iter().filter(|(name, _)| *name == command);
    own.map(|(_, pointer)| *pointer).collect()
}

/// Reads a list that belongs to one item, for a [`hand_written`](Resource::hand_written) command that shows it
/// with the rest of the item, or one that may need only its beginning. The rules are those of
/// [`Resource::item_list_by_offset`]. `key` is where the ID of each is, and one of `others` differs where that
/// is the same.
///
/// `work` gets the new items of each page before the next one is asked for, and returns whether it has enough.
/// It should make no requests: a list that changes before its next page is read is an error. Returns whether
/// `work` ended the list and not the service, so that there may be more.
pub(crate) async fn read_while<C: Clone + 'static, T: Serialize, M: Into<More>>(
    client: C,
    most: u32,
    key: &'static str,
    others: &'static [&'static str],
    call: impl AsyncFn(C, u32, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    work: impl AsyncFnMut(&[Value]) -> Result<bool, Error>,
) -> Result<bool, Error> {
    let call = api::counted_call(async move |client, query: Query, offset| {
        call(client, query.size, offset).await
    });
    let call = |query, position| call(client.clone(), query, position);
    let paging = Paging::Offset { size: most };
    let key = Some(page::Key::Id(key, others));
    let want = page::Want::all(None);
    let listed = page::read_while(paging, &call, key, want, work).await?;
    Ok(listed.cut_off)
}

/// Reads a list whose pages are numbered from zero, for a [`hand_written`](Resource::hand_written) `list` that
/// has something to find out before the first request, such as the end of a window. The rules are those of
/// [`Resource::list_by_page`]. `key` is where the ID of each item is, and `limit` how many to read, or nothing
/// for all. Also returns whether the limit ended the list, so that there may be more.
pub(crate) async fn read_by_page<C: Clone + 'static, T: Serialize, E: Into<Failure> + 'static>(
    client: C,
    most: u32,
    key: &'static str,
    limit: Option<u64>,
    call: impl AsyncFn(C, u32, u64) -> Result<(Vec<T>, More), E> + 'static,
) -> Result<(Vec<Value>, bool), Error> {
    let call = api::item_list_call(async move |client, (), query: Query, page| {
        call(client, query.size, page).await
    });
    let call = |query, position| call(client.clone(), (), query, position);
    let paging = Paging::Number {
        first: FirstPage::Zero,
        size: most,
    };
    let want = page::Want {
        limit,
        ..page::Want::all(None)
    };
    let listed = page::read(paging, &call, Some(page::Key::Id(key, &[])), want).await?;
    Ok((listed.items, listed.cut_off))
}

/// The whole of a list whose pages have a cursor, for a call that has to join it with something else. The rules are those
/// of [`Resource::list_by_cursor_checked`]. `key` is where the ID of each item is.
pub(crate) async fn read_by_cursor<T: Serialize, E: Into<Failure> + 'static>(
    most: u32,
    key: &'static str,
    call: impl AsyncFn(Query, Option<String>) -> Result<CursorPage<T>, E> + 'static,
) -> Result<Vec<Value>, Error> {
    let call = api::cursor_call(async move |(), query, cursor| call(query, cursor).await);
    let call = |query, position| call((), query, position);
    let key = Some(page::Key::Id(key, &[]));
    let listed = page::read(
        Paging::Cursor { size: most },
        &call,
        key,
        page::Want::all(None),
    )
    .await?;
    Ok(listed.items)
}

/// The description of one resource. `C` is its SDK client, and `K` what the client's calls take to
/// say which item they mean.
pub struct Resource<C, K: Key = String> {
    spec: Spec,
    calls: Calls<C, K>,
    hand_written: Vec<HandWritten>,
    short: Option<&'static str>,
    is_checked_elsewhere: bool,
}

impl<C: 'static> Resource<C> {
    /// `connect` makes the SDK client, such as `AddressClient::new`.
    pub fn new(
        names: Names,
        identity: Identity,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self::describe(names, Some(identity), service, connect)
    }

    /// The API returns every item in one response.
    #[must_use]
    pub fn list<T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, Query) -> SdkResult<Vec<T>> + 'static,
    ) -> Self {
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((Paging::Whole, api::whole_call(call)));
        self
    }

    /// The same for an API that also says how many items there are. The call returns that beside the
    /// items, as a [`More`] or an `Option<u64>`, and a list with fewer items is an error. So is
    /// [`More::Yes`], whatever the limit is, for an API that says that there are more but not how to get
    /// them.
    #[must_use]
    pub fn list_with_total<T: Serialize + DeserializeOwned, M: Into<More>>(
        self,
        call: impl AsyncFn(C, Query) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        self.list_with_total_checked(call)
    }

    /// The same as [`list_with_total`](Self::list_with_total) for a call that says itself what is wrong with the
    /// list, such as an item that does not belong there.
    #[must_use]
    pub fn list_with_total_checked<T, M, E>(
        mut self,
        call: impl AsyncFn(C, Query) -> Result<(Vec<T>, M), E> + 'static,
    ) -> Self
    where
        T: Serialize + DeserializeOwned,
        M: Into<More>,
        E: Into<Failure> + 'static,
    {
        let call = api::counted_call(async move |client, query, _| call(client, query).await);
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((Paging::Whole, call));
        self
    }

    /// The API skips as many items as the call is told to. The call returns the items and whether
    /// there are [`More`]; an `Option<u64>` with the total will do. If the API says where the next page
    /// starts, return that as [`More::NextOffset`]. `most` is how many items one page can hold. This
    /// also gives `list` the flag `--offset`.
    #[must_use]
    pub fn list_by_offset<T: Serialize + DeserializeOwned, M: Into<More>>(
        self,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        self.list_by_offset_checked(most, call)
    }

    /// The same as [`list_by_offset`](Self::list_by_offset) for a call that says itself what is wrong with a page,
    /// such as that the service account has no access.
    #[must_use]
    pub fn list_by_offset_checked<T, M, E>(
        mut self,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> Result<(Vec<T>, M), E> + 'static,
    ) -> Self
    where
        T: Serialize + DeserializeOwned,
        M: Into<More>,
        E: Into<Failure> + 'static,
    {
        let paging = Paging::Offset { size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::counted_call(call)));
        self
    }

    /// The API lists the items in parts, such as one for each type, and each part by offset. `parts` says which
    /// ones a query needs, and the call gets one of them before the offset. Otherwise the same as
    /// [`list_by_offset`](Self::list_by_offset), but every part is read to its end, so `list` has no
    /// `--offset`.
    #[must_use]
    pub fn list_parts_by_offset<P: Copy + 'static, T: Serialize + DeserializeOwned, M: Into<More>>(
        mut self,
        most: u32,
        parts: impl Fn(&Query) -> Vec<P> + 'static,
        call: impl AsyncFn(C, P, Query, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self
    where
        C: Clone,
    {
        let key = self.spec.identity.map(run::key_of);
        let call = page::parts_call(most, key, parts, api::item_list_call(call));
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((Paging::Whole, call));
        self
    }

    /// The API numbers its pages. Otherwise the same as [`list_by_offset`](Self::list_by_offset), but
    /// without a flag, because the number of a page means nothing without its size.
    #[must_use]
    pub fn list_by_page<T: Serialize + DeserializeOwned, M: Into<More>>(
        self,
        first: FirstPage,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        self.list_by_page_checked(first, most, call)
    }

    /// The same as [`list_by_page`](Self::list_by_page) for a call that says itself what is wrong with a page, such
    /// as an item that does not belong there.
    #[must_use]
    pub fn list_by_page_checked<T, M, E>(
        mut self,
        first: FirstPage,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> Result<(Vec<T>, M), E> + 'static,
    ) -> Self
    where
        T: Serialize + DeserializeOwned,
        M: Into<More>,
        E: Into<Failure> + 'static,
    {
        let paging = Paging::Number { first, size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::counted_call(call)));
        self
    }

    /// Each page says how to get the next one, if there is one. This also gives `list` the flag
    /// `--cursor`. A cursor belongs to the list that it came from, so the flags of [`filters`](Self::filters),
    /// [`days`](Self::days) and [`start_and_end`](Self::start_and_end) cannot be typed with it, but see
    /// [`cursor_needs_filters`](Self::cursor_needs_filters).
    #[must_use]
    pub fn list_by_cursor<T: Serialize + DeserializeOwned>(
        self,
        most: u32,
        call: impl AsyncFn(C, Query, Option<String>) -> SdkResult<(Vec<T>, Option<String>)> + 'static,
    ) -> Self {
        self.list_by_cursor_checked(most, async move |client, query, cursor| {
            let (items, next) = call(client, query, cursor).await?;
            Ok::<_, Failure>((items, next, None))
        })
    }

    /// The same as [`list_by_cursor`](Self::list_by_cursor) for a call that says itself what is wrong with a page.
    /// Its answer also has how many items there are in all, if the API says so: a list that was read from its start
    /// and ends with fewer different ones is then an error.
    #[must_use]
    pub fn list_by_cursor_checked<T: Serialize + DeserializeOwned, E: Into<Failure> + 'static>(
        mut self,
        most: u32,
        call: impl AsyncFn(C, Query, Option<String>) -> Result<CursorPage<T>, E> + 'static,
    ) -> Self {
        let paging = Paging::Cursor { size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::cursor_call(call)));
        self
    }

    /// Flags that only `list` has, for the API's own filters, such as `--role`. The call that lists
    /// reads each with [`Query::filter`] and passes it on. Each takes one value or is a switch. One that can be
    /// repeated, with `ArgAction::Append`, is read with [`Query::filter_values`]; its help says that it can.
    #[must_use]
    pub fn filters(mut self, flags: impl IntoIterator<Item = Arg>) -> Self {
        self.spec.filters.extend(flags);
        self
    }

    /// A cursor says only where to start, or nobody knows whether it says more. Every filter can then be typed again
    /// with `--cursor`, and help and the message that names the next cursor say to do so.
    #[must_use]
    pub fn cursor_needs_filters(mut self) -> Self {
        self.spec.cursor_needs_filters = true;
        self
    }

    /// A flag that only `list` has, for a filter that `scm` applies itself, because the API has none that can be
    /// trusted. An item passes if it has exactly the given text at `pointer`. Every page is read until there are
    /// enough, and `--offset` counts the items that pass.
    #[must_use]
    pub fn own_filter(mut self, name: &'static str, flag: Arg, pointer: &'static str) -> Self {
        self.spec.own_filters.push((name, pointer));
        self.filters([flag.id(name).long(name)])
    }

    /// The API lists what is in a window of days. `flag` is [`flags::days`] or [`flags::any_days`], and only
    /// `list` has it. The call that lists reads it with [`Query::days`].
    #[must_use]
    pub fn days(mut self, flag: Arg) -> Self {
        self.spec.days = Some(flag);
        self
    }

    /// The API lists what is between two times. `list` gets `--start` and `--end`, and the call reads them with
    /// [`Query::start_and_end`].
    #[must_use]
    pub fn start_and_end(mut self) -> Self {
        self.spec.has_start_and_end = true;
        self
    }

    /// The same for an API that refuses to list anything without both times: `list` then requires them. If it has
    /// pages with a cursor, they are typed again with `--cursor`, because each request has to have them.
    #[must_use]
    pub fn needs_start_and_end(mut self) -> Self {
        self.spec.needs_start_and_end = true;
        self.start_and_end()
    }

    /// For a [`hand_written`](Self::hand_written) command about items of this resource, which may itself be
    /// under another one. `work` gets the item that was typed, found as for any verb, or else every item of
    /// the list, in the window that `--days` of the command says. None of the [`filters`](Self::filters) is
    /// passed on. It runs once, with the SDK client.
    pub fn on_items<T>(
        &self,
        program: Program,
        matches: &ArgMatches,
        work: impl AsyncFnOnce(C, Vec<Value>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        run::on_items(program, &self.spec, &self.calls, matches, None, work)
    }

    /// The same for the one item with this ID, which was typed after a flag such as `--app-id`. A name finds
    /// nothing here.
    pub fn on_item_with_id<T>(
        mut self,
        program: Program,
        matches: &ArgMatches,
        id: &str,
        work: impl AsyncFnOnce(C, Vec<Value>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if let Some(identity) = &mut self.spec.identity {
            identity.only_by_id();
        }
        run::on_items(program, &self.spec, &self.calls, matches, Some(id), work)
    }

    /// The one item that `typed` names, by its name or ID, for a hand-written command that has a connection of
    /// its own because it needs items of several resources, or another client too. If the resource has a
    /// [`workspace`](Self::workspace), `within` is the one that [`find_workspace`](Self::find_workspace) gave.
    pub(crate) async fn find(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        within: Option<&Workspace>,
        typed: &str,
    ) -> Result<Value, Error> {
        let (spec, calls) = (&self.spec, &self.calls);
        run::find(program, spec, calls, matches, connection, within, typed).await
    }

    /// Every item, for a hand-written command as with [`find`](Self::find). Fails if the list is not whole.
    pub(crate) async fn all(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        within: Option<&Workspace>,
    ) -> Result<Vec<Value>, Error> {
        let (spec, calls) = (&self.spec, &self.calls);
        run::all(program, spec, calls, matches, connection, within).await
    }

    /// The body with which a hand-written command makes `item`, completed and checked as for `create`, with the
    /// items of other resources that it names looked up. `item` has no secret yet that is still to be asked for.
    pub(crate) async fn settled_new(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        item: &Value,
    ) -> Result<Value, Error> {
        let (spec, calls) = (&self.spec, &self.calls);
        run::settled_new(program, spec, calls, matches, connection, item).await
    }

    /// Makes the item with a body from [`settled_new`](Self::settled_new), and returns it as it is then. If
    /// something went wrong after the service made it, the error comes with its ID.
    pub(crate) async fn create_settled(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        body: Value,
    ) -> Result<Value, (Undone, Option<String>)> {
        let (spec, calls) = (&self.spec, &self.calls);
        run::create_settled(program, spec, calls, matches, connection, body).await
    }

    /// The body with which a hand-written command puts `changes` into `current`, an item that it found: completed
    /// and checked as for `update`, so that it loses no field and no secret. Nothing if the item is like that
    /// already. If there is something to know before a change, this says it.
    pub(crate) fn changed(
        &self,
        program: Program,
        matches: &ArgMatches,
        current: &Value,
        changes: &Value,
    ) -> Result<Option<Value>, Error> {
        run::changed(program, &self.spec, &self.calls, matches, current, changes)
    }

    /// The item as [`show`](Self::show) shows it, for a command that shows something else. From now on, no output
    /// has a secret of the item. `item` can also be a part or an older form of one.
    pub(crate) fn hide(&self, program: Program, matches: &ArgMatches, item: &Value) -> Value {
        run::hide(program, &self.spec, &self.calls, matches, item)
    }

    /// Takes in the secrets of an item that the user gave to a hand-written command, as the verbs do with one
    /// from a file. Fails if one is no usable secret, such as one that is too short to be hidden everywhere.
    pub(crate) fn learn_given(
        &self,
        program: Program,
        matches: &ArgMatches,
        item: &Value,
    ) -> Result<(), Error> {
        run::learn_given(program, &self.spec, &self.calls, matches, item)
    }

    /// Fails if an item that the user gave to a hand-written command in a file has the mark or the mask of a
    /// secret, or a field that no item can have like that. An item that is whole also needs what `create` needs.
    /// Call [`learn_given`](Self::learn_given) first.
    pub(crate) fn check_given(
        &self,
        program: Program,
        matches: &ArgMatches,
        item: &Value,
        is_whole: bool,
    ) -> Result<(), Error> {
        run::check_given(program, &self.spec, &self.calls, matches, item, is_whole)
    }

    /// The type of `B` is the SDK's own type for the request.
    #[must_use]
    pub fn create<B: DeserializeOwned, T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, B) -> SdkResult<T> + 'static,
    ) -> Self {
        let call = api::write_call(async move |client, (), body| call(client, body).await);
        self.calls.learn::<B>(Shape::Create);
        self.calls.learn::<T>(Shape::Answer);
        self.calls.create = Some(call);
        self
    }

    /// The same as [`create`](Self::create) for a call that says itself what is wrong, because it looks at more
    /// than the answer, such as whether other items are still what they were. If something may have changed,
    /// that is `Error::may_have_acted`. Pass on an error of the SDK with `?` as it is: made into ours first, it
    /// would no longer stop an `import` that cannot go on.
    #[must_use]
    pub fn create_checked<B: DeserializeOwned, T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, B) -> Result<T, Failure> + 'static,
    ) -> Self {
        let call = api::write_call(async move |client, (), body| call(client, body).await);
        self.calls.learn::<B>(Shape::Create);
        self.calls.learn::<T>(Shape::Answer);
        self.calls.create = Some(call);
        self
    }

    /// Refuses a new item that only a look at the service shows to be impossible, such as a second one where
    /// there is room for one. A dry run asks it, with the body of the request. The call of
    /// [`create_checked`](Self::create_checked) has to look itself, right before it sends anything.
    #[must_use]
    pub fn check_new(
        mut self,
        call: impl AsyncFn(C, Value) -> Result<(), Error> + 'static,
    ) -> Self {
        self.calls.check_new = Some(api::item_call(call));
        self
    }

    /// What the user should know before creating an item, such as that nothing can delete it. The help of
    /// `create` ends with it.
    #[must_use]
    pub fn create_note(mut self, note: &'static str) -> Self {
        self.spec.create_note = Some(note);
        self
    }

    /// Which items the list call returns when it leaves some out, such as `active ones`. A name or a slug
    /// finds no others, so help and the error for an unknown item say it.
    #[must_use]
    pub fn finds_only(mut self, which: &'static str) -> Self {
        self.spec.finds_only = Some(which);
        self
    }

    /// Takes what is at `pointer` out of each item of a list, for example because the service has it in another form
    /// there. Never take out a secret in the call: this makes it known first, so that no other field, and no
    /// command that finds an item through the list, shows it.
    #[must_use]
    pub fn not_in_list(mut self, pointer: &'static str) -> Self {
        self.spec.not_in_list.push(pointer);
        self
    }

    /// `list` returns less of each item than `get`, so `export` reads every item by itself.
    #[must_use]
    pub fn list_leaves_out_fields(mut self) -> Self {
        self.spec.short_list = true;
        self
    }

    /// The same, and [`prepare`](Self::prepare) or [`settle`](Self::settle) looks at fields that the list leaves
    /// out. So `import` checks a change only after it has read the whole item, also one that changes nothing.
    #[must_use]
    pub fn list_is_not_enough_to_change(mut self) -> Self {
        self.spec.change_needs_whole = true;
        self.list_leaves_out_fields()
    }

    #[must_use]
    pub fn delete<T: Serialize>(
        mut self,
        call: impl AsyncFn(C, Found) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.delete = Some(api::item_call(call));
        self
    }

    /// The same as [`delete`](Self::delete) for a call that says itself what is wrong, as in
    /// [`create_checked`](Self::create_checked). It can refuse to delete an item, also with `--force`.
    #[must_use]
    pub fn delete_checked<T: Serialize>(
        mut self,
        call: impl AsyncFn(C, Found) -> Result<T, Error> + 'static,
    ) -> Self {
        self.calls.delete = Some(api::item_call(call));
        self
    }

    /// The same as [`delete_warning`](Self::delete_warning), and an error refuses the deletion before the
    /// question and in a dry run. The call of [`delete_checked`](Self::delete_checked) has to refuse it too.
    #[must_use]
    pub fn delete_warning_checked(
        mut self,
        call: impl AsyncFn(C, Found) -> Result<Option<String>, Error> + 'static,
    ) -> Self {
        self.calls.delete_warning = Some(api::item_call(call));
        self
    }

    /// What the user should know before an item is deleted, such as `which has 2 users`, or nothing.
    /// The question of `delete` and its dry run say it after the item. If the call fails, nothing is
    /// deleted. With `--force` there is no question, and no call.
    #[must_use]
    pub fn delete_warning(
        mut self,
        call: impl AsyncFn(C, Found) -> SdkResult<Option<String>> + 'static,
    ) -> Self {
        self.calls.delete_warning = Some(api::item_call(call));
        self
    }

    /// The same as [`delete_warning_checked`](Self::delete_warning_checked) for a warning that comes from the other
    /// items, such as those below a folder. It gets every item of the list, and then the one to delete.
    #[must_use]
    pub fn delete_warning_among_all(mut self, warning: WarnAmongAll) -> Self {
        self.spec.delete_warning_among_all = Some(warning);
        self
    }

    /// Refuses a new or changed item whose value at `at` does not fit the other items, such as a parent that is not
    /// there. `check` gets every item of the list, the item before the change if there is one, and the item as it
    /// should be. It runs before anything is sent, for a dry run too. For an item that is there it runs only if the
    /// value at `at` is another one than before.
    ///
    /// `import` checks the whole file first. An item can name one that comes before it in the file. Not for items
    /// that live in a container. An `export` does not say that `import` refuses an empty text at `at` in a new item,
    /// because `check` may take it.
    #[must_use]
    pub fn check_among_all(mut self, at: &'static str, check: CheckAmongAll) -> Self {
        self.spec.check_among_all = Some((at, check));
        self
    }

    /// Some entries of the list are something else, such as a firewall among the folders, or the vendor's.
    /// `list` and `get` show them, every change refuses them, and an export of all items leaves them out. `one` says
    /// what such an entry is, and `several` the same of more.
    #[must_use]
    pub fn only_shows(
        mut self,
        one: &'static str,
        several: &'static str,
        is: fn(&Value) -> bool,
    ) -> Self {
        self.spec.only_shows = Some(OnlyShown {
            one,
            several,
            is,
            no_items: None,
        });
        self
    }

    /// Says that the entries which [`only_shows`](Self::only_shows) finds look like items and are none. Call that one
    /// first. `list` and `get` then say it too, and `import` changes nothing at all if its file has one or could
    /// change one. `help` is shown with `list`, `get`, `export` and every change.
    #[must_use]
    pub fn only_shown_are_no_items(mut self, help: &'static str) -> Self {
        debug_assert!(self.spec.only_shows.is_some(), "`only_shows` comes first");
        if let Some(shown) = &mut self.spec.only_shows {
            shown.no_items = Some(help);
        }
        self
    }

    /// The call of `delete` takes the name of the item and not its ID. An item that shares its name with
    /// another is then not deleted, because the service could delete the other one.
    #[must_use]
    pub fn deleted_by_name(mut self) -> Self {
        self.spec.deleted_by_name = true;
        self
    }

    /// The call of `delete` only asks for the deletion: the service marks the item as deleted, now or later, and
    /// `get` with its ID still shows it. `mark` is where the item then has `true`, such as `/is_deleted`.
    ///
    /// `delete` says no more than that the deletion was requested, `get` points out an item with the mark, and
    /// such an item is neither changed nor deleted again.
    #[must_use]
    pub fn deleted_softly(mut self, mark: &'static str) -> Self {
        self.spec.deleted_mark = Some(mark);
        self
    }

    /// The call of `delete` archives the item: it is out of use at once, `get` with its ID still shows it with `text`
    /// at `mark`, such as `deleted` at `/status`, and a new one can have its name.
    ///
    /// `delete` says that the item was archived, and `get` points out one that is. A name means one that is not, if
    /// there is any. One that is archived is neither changed nor deleted again, and no `export` has it.
    #[must_use]
    pub fn deleted_when(mut self, mark: &'static str, text: &'static str) -> Self {
        self.spec.deleted_mark = Some(mark);
        self.spec.deleted_text = Some(text);
        self
    }

    /// The same as [`deleted_softly`](Self::deleted_softly) for a service that only takes the request, and whose items have no mark. `how_to_tell` ends the message,
    /// as in "`lockers list` shows whether it is still there".
    #[must_use]
    pub fn deletion_only_requested(mut self, how_to_tell: &'static str) -> Self {
        self.spec.deletion_requested = Some(how_to_tell);
        self
    }

    /// What the user should know after an item was deleted, such as what is there in its place, or nothing. If
    /// the call fails, `delete` says that nobody knows, and is still a success.
    #[must_use]
    pub fn delete_note(
        mut self,
        call: impl AsyncFn(C, Found) -> SdkResult<Option<String>> + 'static,
    ) -> Self {
        self.calls.delete_note = Some(api::item_call(call));
        self
    }

    /// The items belong to an item of `parent`, such as prompts to a prompt set. Every command then
    /// requires `--<flag>`, which is named after it, such as `prompt-set`, and takes its name or its ID. A
    /// flag that ends in `-id` takes only the ID, for a parent without a usable name.
    ///
    /// `scm` finds the parent as it finds any item, once and before the first request that needs it, with
    /// the workspace and the other scope flags that both have. `select` gets its ID, or its name if it has
    /// no ID, and makes the client act on what belongs to it. If the parent is
    /// [marked as deleted](Self::deleted_softly), `get` and the lists say so, and every other command is refused.
    ///
    /// These items have no `export` and no `import`, because a file does not say which parent it is for. If
    /// the body of a request needs the ID of the parent, say where with [`parent_id_at`](Self::parent_id_at).
    #[must_use]
    pub fn parent<P: 'static>(
        self,
        flag: &'static str,
        parent: Resource<P>,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.belongs_to(flag, false, parent, select)
    }

    /// Where a body has the ID of the [`parent`](Self::parent), such as `/prompt_set_id`, which is also a
    /// [`Field::read_only`]. `scm` puts the ID that it found into the body of `create`, and into that of a
    /// change if the SDK's type insists on it. It does so before it checks the body against that type, also
    /// for a dry run. What a file says there is never sent.
    #[must_use]
    pub fn parent_id_at(mut self, pointer: &'static str) -> Self {
        self.spec.parent_at = Some(pointer);
        self
    }

    /// The same as [`parent`](Self::parent) for an API that needs the parent only to list the items, and has
    /// a call for one item by its ID alone. Only `list` then has the flag.
    #[must_use]
    pub fn parent_only_to_list<P: 'static>(
        self,
        flag: &'static str,
        parent: Resource<P>,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.belongs_to(flag, true, parent, select)
    }

    /// What to know of an item before its parts are listed, such as that a job is still running and an empty
    /// list means nothing yet. For the [`parent`](Self::parent) of other items and for the lists of one item, as
    /// the service sends it.
    #[must_use]
    pub fn parent_note(mut self, note: fn(&Value) -> Option<&'static str>) -> Self {
        self.spec.parent_note = Some(note);
        self
    }

    fn belongs_to<P: 'static>(
        mut self,
        flag: &'static str,
        only_to_list: bool,
        parent: Resource<P>,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        let parent = Parent::new(flag, only_to_list, parent.spec, parent.calls);
        self.spec.parent = Some(Box::new(parent));
        self.calls.scopes.push((flag, Box::new(select)));
        self
    }

    /// No command `get`, where a list is all there is: to read a whole list for one item would mislead.
    #[must_use]
    pub fn without_get(mut self) -> Self {
        self.spec.no_get = true;
        self
    }

    /// A verb of its own that lists what belongs to one existing item, such as the attacks of a scan, from
    /// an API that skips as many as the call is told to. It gets `--search` and the paging flags of `list`
    /// and its rules, so a part is never shown as the whole.
    ///
    /// The flags of `command` are the API's own filters, as in [`filters`](Self::filters), and the call
    /// reads them with [`Query::filter`]. The rest is as in [`list_by_offset`](Self::list_by_offset).
    ///
    /// `entries` gets the item as it was found and what was typed, and says what is in the list: a type of scan
    /// can have attacks and another one goals. It runs before the first request for the list, also if
    /// `--limit 0` asks for none, so what the item or a flag makes impossible is an error there.
    #[must_use]
    pub fn item_list_by_offset<T: Serialize, M: Into<More>>(
        mut self,
        command: Command,
        entries: fn(&Value, &ArgMatches) -> Result<Entries, Error>,
        most: u32,
        call: impl AsyncFn(C, Found, Query, u64) -> Result<(Vec<T>, M), Error> + 'static,
    ) -> Self {
        let name = command.get_name().to_owned();
        self.calls
            .item_lists
            .push((name, api::item_list_call(call)));
        self.spec.item_lists.push(ItemList {
            command,
            entries,
            paging: Paging::Offset { size: most },
        });
        self
    }

    /// The vendor documents no offset for the lists of [`item_list_by_offset`](Self::item_list_by_offset), so the
    /// service may ignore it. `scm` then reads them from their start and skips what `--offset` says itself.
    #[must_use]
    pub fn skips_in_item_lists(mut self) -> Self {
        self.spec.skips_in_item_lists = true;
        self
    }

    /// Items live in a folder, snippet or device. A command that has no ID to go by needs one of these
    /// flags. The item itself names its container in the field of the same name. One that names a snippet and a
    /// folder lives in the snippet alone. One that names none, or has no ID although items have one, is taken for
    /// one that the service made itself: `list` and `get` show it, and nothing else touches it.
    #[must_use]
    pub fn containers(mut self, kinds: &'static [ContainerKind]) -> Self {
        self.spec.containers = kinds;
        self
    }
}

impl<C: 'static> Resource<C, ()> {
    /// A resource that always has exactly one item. Its calls take no ID, but `()` in its place.
    pub fn singleton(
        names: Names,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self::describe(names, None, service, connect)
    }
}

impl<C: 'static, K: Key> Resource<C, K> {
    /// The workspace that a hand-written command with a connection of its own acts in: the one that was typed,
    /// or else the default one if the API acts there without the flag. Look it up once, first, and give it to every
    /// client of the command.
    pub(crate) async fn find_workspace(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
    ) -> Result<Workspace, Error> {
        run::find_workspace(program, &self.spec, &self.calls, matches, connection).await
    }

    /// A workspace that a hand-written command is about and does not act in, by its name, UUID or slug.
    pub(crate) async fn workspace_called(
        &self,
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        typed: &str,
        form: WorkspaceForm,
    ) -> Result<Workspace, Error> {
        let (spec, calls) = (&self.spec, &self.calls);
        run::workspace_called(program, spec, calls, matches, connection, typed, form).await
    }

    fn describe(
        names: Names,
        identity: Option<Identity>,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self {
            spec: Spec {
                names,
                identity,
                service,
                fields: Vec::new(),
                secrets: Vec::new(),
                addresses: Vec::new(),
                addresses_or_names: Vec::new(),
                public: Vec::new(),
                shown_once: Vec::new(),
                shown_if_sent: Vec::new(),
                saved_beside: Vec::new(),
                if_lost: Vec::new(),
                lookup: None,
                references: Vec::new(),
                fingerprints: Vec::new(),
                containers: &[],
                scopes: Vec::new(),
                has_region_of_tenant: false,
                workspace: None,
                parent: None,
                parent_at: None,
                version: None,
                difference_note: None,
                only_shows: None,
                check_among_all: None,
                delete_warning_among_all: None,
                asks: None,
                workspaces_at: None,
                help_note: None,
                empty_note: None,
                create_note: None,
                update_note: None,
                create_needs_file: false,
                update_from_file: false,
                delete_help: None,
                get_help: None,
                get_note: None,
                change_note: None,
                change_help: None,
                done_note: None,
                export_note: None,
                check_export: None,
                settle_export: None,
                settle_after: None,
                hides_unknown: false,
                known_parts: Vec::new(),
                id_is_enough: false,
                not_in_list: Vec::new(),
                finds_only: None,
                actions: Vec::new(),
                only_requested: Vec::new(),
                sends_item: Vec::new(),
                places: Vec::new(),
                other_checks: Vec::new(),
                has_rulebase: false,
                order_note: None,
                no_new_in_post: None,
                action_notes: Vec::new(),
                item_lists: Vec::new(),
                skips_in_item_lists: false,
                filters: Vec::new(),
                own_filters: Vec::new(),
                cursor_needs_filters: false,
                days: None,
                has_start_and_end: false,
                needs_start_and_end: false,
                bad_request_is_missing: false,
                name_is_private: false,
                short_list: false,
                change_needs_whole: false,
                no_get: false,
                no_export: false,
                untyped: Vec::new(),
                updated_by: Vec::new(),
                deleted_by_name: false,
                deleted_mark: None,
                deleted_text: None,
                largest_answer: None,
                deletion_requested: None,
                parent_note: None,
                settle: None,
                check_flags: None,
                test: None,
                saved_note: None,
                draft: None,
                has_published: false,
                prepare: None,
                plans: Vec::new(),
                known_later: &[],
                has_receipts: false,
                shows_secrets: false,
                names_new: false,
                finds_new: false,
            },
            calls: Calls::new(connect),
            hand_written: Vec::new(),
            short: None,
            is_checked_elsewhere: false,
        }
    }

    /// What the user should know before choosing this resource, such as when another one is the right one. The help
    /// of the resource and that of `list` end with it, or that of `get` if there is only one item.
    #[must_use]
    pub fn help_note(mut self, note: &'static str) -> Self {
        self.spec.help_note = Some(note);
        self
    }

    /// What it can mean that the service has nothing to list, if it answers the same for a container that is not there.
    /// It is a message of `list`, unless a filter or `--limit` can be why nothing is shown.
    #[must_use]
    pub fn empty_note(mut self, note: &'static str) -> Self {
        self.spec.empty_note = Some(note);
        self
    }

    /// The fields that have a flag or a place in `pretty` and `table` output, in the order that help
    /// and output show them. Leave out the ID, the name and the container: they come by themselves.
    /// Only where `create` is the one call can the name be a field, for a flag such as `--email`.
    #[must_use]
    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.spec.fields.extend(fields);
        self
    }

    /// A secret that no flag sets, such as `/servers/*/secret`, where `*` is every item of a list or
    /// every field of an object, and a text or number that is there instead. Name every secret in the item here
    /// or as a [`Field::secret`]. One that is not named is hidden only if its name looks like that of a secret.
    ///
    /// What is hidden here is hidden in all other output too. Only under names that the pointer leaves open, as
    /// `/headers/*` does, a value that looks like a word, a number or a date is hidden in its place alone, unless
    /// the name, or that of the object around it, says that it signs in. An address there follows the rules of
    /// [`address_at`](Self::address_at).
    #[must_use]
    pub fn secret_at(mut self, pointer: &'static str, when_unchanged: WhenUnchanged) -> Self {
        let rule = Rule::always(pointer, when_unchanged);
        self.spec.secrets.push(rule);
        self
    }

    /// The same for a value that is a secret unless `is_public` says otherwise. It gets the object that has
    /// the value and its name there. So `|variable, _| variable["type"] == "VAR"` is for a value that only
    /// what is beside it tells about, and `|_, name| name == "region"` for settings with room for a field that
    /// nobody knows. The object can be without the value. Say what is public and never what is secret, so that
    /// something new is hidden.
    ///
    /// A text with a mask of the service in it is always hidden, so that an export has one kind of mark. A
    /// pointer that ends in `/**` stands for every text below, and with `|_, _| true` only for the masked ones.
    #[must_use]
    pub fn secret_unless(
        mut self,
        pointer: &'static str,
        when_unchanged: WhenUnchanged,
        is_public: fn(&Value, &str) -> bool,
    ) -> Self {
        let rule = Rule::always(pointer, when_unchanged).unless(is_public);
        self.spec.secrets.push(rule);
        self
    }

    /// The same for texts whose whole place says what they are, such as those of a list in which each entry has
    /// settings of its own. `is_public` gets the entry of the outermost list that has the text, or else the
    /// item, the place, as `/checks/*/name` with a `*` for each position in a list, and the text. In such a list, only the description knows which entry is which, so `scm` itself looks
    /// only for a mask that would go back: refuse a change that loses a secret in [`settle`](Self::settle).
    #[must_use]
    pub fn secret_text_unless(
        mut self,
        pointer: &'static str,
        when_unchanged: WhenUnchanged,
        is_public: fn(&Value, &str, &str) -> bool,
    ) -> Self {
        let rule = Rule::always(pointer, when_unchanged).unless_text(is_public);
        self.spec.secrets.push(rule);
        self
    }

    /// An address that can have a secret in it, such as `/model_uri`: a user name, a password or a signed query.
    /// `pointer` may have `*` in it. Whatever is shown has a mark in the place of the user information and of
    /// each value in the query and the fragment. What was there is hidden everywhere else too, if it is not an
    /// ordinary or a very short value of the query. A flag takes only an address without them, because other users can see a command line. A file can have them, but
    /// neither the mark of `scm` nor the mask of a service.
    #[must_use]
    pub fn address_at(mut self, pointer: &'static str) -> Self {
        self.spec.addresses.push(pointer);
        self
    }

    /// The same as [`address_at`](Self::address_at) for a text that can also be a name such as `cutter@2`, which
    /// has nothing to hide. Use it only where the service or the user can have either. A flag takes any name.
    #[must_use]
    pub fn address_or_name_at(mut self, pointer: &'static str) -> Self {
        self.spec.addresses_or_names.push(pointer);
        self
    }

    /// The answer to `command`, which is `create` or an [`action`](Self::action), has a secret at
    /// `pointer` that the service makes and never shows again. The command then needs
    /// `--secret-output`, and the secret goes to that file only. `import` does not create such items.
    ///
    /// If the answer has several secrets, say it once for each. The file is then one JSON object with all of them,
    /// each where the answer has it. If only some come, those are saved, and the command fails and names the others.
    ///
    /// An action that also [sends the item](Self::sends_item) and [answers with a
    /// receipt](Self::answers_with_receipt) is followed by a look at what the item is then, as a change is.
    #[must_use]
    pub fn shown_once(mut self, command: &'static str, pointer: &'static str) -> Self {
        self.spec.shown_once.push((command, pointer));
        self
    }

    /// The same as [`shown_once`](Self::shown_once) for a secret that need not come. If it does not, the command
    /// does not fail, and a message says so with `why`. The answer needs another secret that always comes.
    #[must_use]
    pub fn shown_if_sent(
        mut self,
        command: &'static str,
        pointer: &'static str,
        why: &'static str,
    ) -> Self {
        self.spec.shown_if_sent.push((command, pointer, why));
        self.shown_once(command, pointer)
    }

    /// What the file has beside several secrets of [`shown_once`](Self::shown_once), because nobody can use them
    /// without it, such as a user name. It is no secret, and no error if the answer does not have it.
    #[must_use]
    pub fn saved_beside(mut self, command: &'static str, pointer: &'static str) -> Self {
        self.spec.saved_beside.push((command, pointer));
        self
    }

    /// What is left if the secret of [`shown_once`](Self::shown_once) is lost, because its file cannot be
    /// written or the answer does not come, and what to do then. It ends the error. When nobody knows whether
    /// the service acted, it says what is left if it did. Such as `the account is there without it; use
    /// \`reset\``.
    ///
    /// Also for a `create` without such a secret, if doing it twice does harm: it then says how to look for
    /// what the service may have made. Only for a resource without `import`, which would not say it.
    #[must_use]
    pub fn if_lost(mut self, command: &'static str, left: &'static str) -> Self {
        self.spec.if_lost.push((command, left));
        self
    }

    /// `create` can take its secret at `secret` from an item of `other`, which has it at the same place, so
    /// that nobody has to see it. The new item names that item at `by`. Both are fields of one required
    /// group, so a new item has one of them, from a flag or a file.
    ///
    /// `scm` finds the other item before it sends anything, also for a dry run. It must have a name and no ID,
    /// as in [`Identity::name`].
    #[must_use]
    pub fn looked_up<P: 'static>(
        mut self,
        secret: &'static str,
        by: &'static str,
        other: Resource<P>,
    ) -> Self {
        self.spec.lookup = Some(Box::new(Lookup {
            secret,
            by,
            spec: other.spec,
            api: Box::new(other.calls),
        }));
        self
    }

    /// The field at `at` of a new item is the ID of an item of another resource. `create` finds that by what was
    /// typed after the flag of the field, which can be all that finds such an item, before it sends anything and
    /// for a dry run too. No match and several are errors. A file has the ID itself, which is looked for as well,
    /// also by `import`: a file from another tenant has an ID that this one may not know.
    ///
    /// The other resource is on the same host and is found without a flag of its own. If both have the
    /// [`region_of_tenant`](Self::region_of_tenant), it is looked for in the region of the new item.
    #[must_use]
    pub fn refers_to<P: 'static>(mut self, at: &'static str, other: Resource<P>) -> Self {
        self.spec.references.push(Reference {
            at,
            spec: other.spec,
            api: Box::new(other.calls),
            takes: Vec::new(),
            is_id_enough: false,
            is_list: false,
            looks_up_each: false,
            all: OnceCell::new(),
        });
        self
    }

    /// The same for a field that is a list of such IDs, which a change can set too. A flag and a file can have names and
    /// IDs. `scm` finds each before the first change, also for a dry run and a whole `import`, and looks for none that
    /// the item has already. The other resource can need the region of the tenant, if this one does.
    #[must_use]
    pub fn refers_to_several<P: 'static>(self, at: &'static str, other: Resource<P>) -> Self {
        let mut resource = self.refers_to(at, other);
        if let Some(reference) = resource.spec.references.last_mut() {
            reference.is_list = true;
        }
        resource
    }

    /// For a field that [`refers_to_several`](Self::refers_to_several) items of a list which is too long to read, such as
    /// a catalog of the vendor: `scm` then asks for each by its ID or its name, which the list call of the other resource
    /// has to pass on.
    #[must_use]
    pub fn looks_up_each(mut self, at: &'static str) -> Self {
        let mut references = self.spec.references.iter_mut();
        let reference = references.find(|reference| reference.at == at && reference.is_list);
        debug_assert!(reference.is_some(), "`{at}` refers to no several items");
        if let Some(reference) = reference {
            reference.looks_up_each = true;
        }
        self
    }

    /// If what was typed for `at`, or is there in a file, can be an ID, [`refers_to`](Self::refers_to) sends it as it
    /// is. For an item that not everybody who can make a new one may read: the service says whether it knows the ID.
    #[must_use]
    pub fn takes_id_unseen(mut self, at: &'static str) -> Self {
        let mut references = self.spec.references.iter_mut();
        let reference = references.find(|reference| reference.at == at);
        debug_assert!(reference.is_some(), "`{at}` refers to nothing");
        if let Some(reference) = reference {
            reference.is_id_enough = true;
        }
        self
    }

    /// The new item also needs `field` of the item that [`refers_to`](Self::refers_to) finds for `at`, and has it
    /// under the same pointer. So nobody has to type it, and a file that has another value there is refused.
    #[must_use]
    pub fn takes_from_reference(mut self, at: &'static str, field: &'static str) -> Self {
        let mut references = self.spec.references.iter_mut();
        let reference = references.find(|reference| reference.at == at);
        debug_assert!(reference.is_some(), "`{at}` refers to nothing");
        if let Some(reference) = reference {
            reference.takes.push(field);
        }
        self
    }

    /// The service never shows the secret at `secret`, but has something at `shown` that tells one from another,
    /// such as its last letters. After a change that did not send the secret, the command fails if that is not what
    /// it was. Only for a resource that [answers with a receipt](Self::answers_with_receipt).
    #[must_use]
    pub fn fingerprint(mut self, secret: &'static str, shown: &'static str) -> Self {
        self.spec.fingerprints.push((secret, shown));
        self
    }

    /// Hides every field of an item that the description does not name, because nobody knows whether it is a
    /// secret. It is not learned as one, since it can be any word. An export leaves it out: no call takes it.
    /// That is about the fields of the item itself, and [`hides_unknown_parts`](Self::hides_unknown_parts) about
    /// what is inside one.
    #[must_use]
    pub fn hides_unknown_fields(mut self) -> Self {
        self.spec.hides_unknown = true;
        self
    }

    /// The same for the parts of the object at `pointer`, or of each object in the list there, that are not in
    /// `known`.
    #[must_use]
    pub fn hides_unknown_parts(
        mut self,
        pointer: String,
        known: impl IntoIterator<Item = &'static str>,
    ) -> Self {
        let known = known.into_iter().collect();
        self.spec.known_parts.push((pointer, known));
        self
    }

    /// A UUID that `get` finds is not looked for in the list as well. For a list that the service may cut short,
    /// so that an item can still be reached. An item with that UUID as its name is then not noticed.
    #[must_use]
    pub fn id_needs_no_list(mut self) -> Self {
        self.spec.id_is_enough = true;
        self
    }

    /// The name of an item is private, such as the email address of a person. Errors and messages then have only the ID.
    #[must_use]
    pub fn name_is_private(mut self) -> Self {
        self.spec.name_is_private = true;
        self
    }

    /// The service answers with HTTP 400, and not 404, for an ID that no item has. Only for IDs with a form of their
    /// own, because elsewhere a 400 says that the request is wrong.
    #[must_use]
    pub fn unknown_id_is_bad_request(mut self) -> Self {
        self.spec.bad_request_is_missing = true;
        self
    }

    /// An answer can have up to `bytes`, which is more than the 8 MiB of the SDK.
    #[must_use]
    pub fn answers_up_to(mut self, bytes: usize) -> Self {
        self.spec.largest_answer = Some(bytes);
        self
    }

    /// A text that is no secret although its name looks like one, so it is shown. The pointer may have
    /// `*` in it. If there is an object or a list instead, what looks like a secret in it is hidden.
    #[must_use]
    pub fn public_at(mut self, pointer: &'static str) -> Self {
        self.spec.public.push(pointer);
        self
    }

    /// The service has this field, but the SDK's types do not know it. Without this, a debug build takes
    /// a pointer that no type knows for a typo.
    #[must_use]
    pub fn untyped(mut self, pointer: &'static str) -> Self {
        self.spec.untyped.push(pointer);
        self
    }

    /// A field that is different after every change, such as `/etag`. With it, a change that somebody
    /// else made in the meantime is an error. Without it, the last change wins.
    #[must_use]
    pub fn version(mut self, pointer: &'static str) -> Self {
        self.spec.version = Some(pointer);
        self
    }

    /// Adds `--workspace` to every command. The user types a name, a UUID or a slug, and `scm` looks up
    /// the `form` that the calls take, once and before any other request. `select` gets it, and makes the
    /// client act in that workspace. What `scm` says about a change names the workspace.
    #[must_use]
    pub fn workspace(
        mut self,
        need: Need,
        form: WorkspaceForm,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.workspace = Some(form);
        self.scope("workspace", flags::workspace(), need, select)
    }

    /// Adds the filter `--in-workspace` to `list`, for items of the tenant that also belong to a workspace. `scm`
    /// looks up what was typed, as for [`workspace`](Self::workspace), and `select` gets the UUID, for the call of
    /// the list to send. Nothing that looks for an item uses it.
    #[must_use]
    pub fn list_in_workspace(
        mut self,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.filters.push(flags::in_workspace());
        self.calls
            .scopes
            .push((flags::IN_WORKSPACE, Box::new(select)));
        self
    }

    /// Adds the switch `--all-in-tenant` to every command. `select` makes the client see what is in the
    /// whole tenant, and not only what the service account may use.
    #[must_use]
    pub fn all_in_tenant(self, select: impl Fn(C) -> SdkResult<C> + 'static) -> Self {
        let select = move |client, _| select(client);
        let flag = flags::all_in_tenant();
        self.scope("all-in-tenant", flag, Need::Optional, select)
    }

    /// Adds `--region` to every command. `select` makes the client act in that region.
    #[must_use]
    pub fn region(self, need: Need, select: impl Fn(C, String) -> SdkResult<C> + 'static) -> Self {
        self.scope("region", flags::region(), need, select)
    }

    /// The same for a service that needs a region with each request. Without the flag, it is the `region` of the
    /// registered tenant, and a tenant without one is an error before anything is sent.
    #[must_use]
    pub fn region_of_tenant(
        mut self,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.has_region_of_tenant = true;
        self.region(Need::Optional, select)
    }

    /// Adds a required `--rulebase pre|post` to every command, for rules. `select` makes the client
    /// act on that rulebase, and `C` can be the SDK client together with its [`Rulebase`].
    ///
    /// The rulebase is then a part of where a rule lives, as its container is. Every message names it. A rule that was
    /// read by its ID has to be in the list of the rulebase as well, which needs a `list` call and
    /// [`containers`](Self::containers). An export has it in the field `rulebase` of each rule, a file with another one
    /// is refused, and the field is never sent. Nobody knows the rulebase of a rule that is there in a snippet, so
    /// messages and an export name none for it.
    #[must_use]
    pub fn rulebase(mut self, select: impl Fn(C, Rulebase) -> SdkResult<C> + 'static) -> Self {
        let select = move |client, rulebase: String| {
            // Clap accepts only the two.
            let is_post = rulebase == "post";
            select(
                client,
                if is_post {
                    Rulebase::Post
                } else {
                    Rulebase::Pre
                },
            )
        };
        self.spec.has_rulebase = true;
        self.scope("rulebase", flags::rulebase(), Need::Required, select)
    }

    /// For a [`rulebase`](Self::rulebase) whose calls cannot create a rule in `post`, for the reason `why`. `create` and
    /// `import` refuse a new one there before they change anything, also in a dry run, and their help says it.
    #[must_use]
    pub fn no_new_in_post(mut self, why: &'static str) -> Self {
        self.spec.no_new_in_post = Some(why);
        self
    }

    /// Adds the switch `--validate` to the commands that save an item, for a service that can test it against a
    /// system of the customer. `select` makes the client ask for that. The client that `connect` makes has to
    /// say in each request that it does not want it, because a service can do it by itself.
    ///
    /// `whom` is what the service then contacts, such as `the endpoint of the target`, and `what` it sends there.
    /// Help says both, and so does the change. A dry run also says if nothing would be contacted.
    #[must_use]
    pub fn validate(
        mut self,
        whom: &'static str,
        what: &'static str,
        select: impl Fn(C) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.test = Some(Test { whom, what });
        let select = move |client, _| select(client);
        self.calls.scopes.push(("validate", Box::new(select)));
        self
    }

    /// Adds the switch `--draft` to the commands that save an item, for a service that runs code of the customer
    /// before it saves, unless it is told not to. `select` makes the client tell it that. The client that `connect`
    /// makes has to ask for the run in each request, so that no request leaves it to the service.
    ///
    /// `runs` is what runs and where, such as `the script of the adapter on its channel`. Help says it, and so
    /// does each change and its dry run, before anything is sent. The item has the `status` `DRAFT` until a run
    /// passes. If nothing else is to change in such an item, that is an error with `run_again`, which says how to
    /// run it. `can_run` refuses a body that the service cannot run, such as one without a channel.
    #[must_use]
    pub fn draft(
        mut self,
        runs: &'static str,
        run_again: &'static str,
        can_run: fn(&Value) -> Result<(), Error>,
        select: impl Fn(C) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.draft = Some(Draft {
            runs,
            run_again,
            can_run,
        });
        let select = move |client, _| select(client);
        self.calls.scopes.push(("draft", Box::new(select)));
        self
    }

    /// Adds the switch `--published` to `list` and `get`, for a service that shows a draft unless it is asked for what
    /// is published. `select` makes the client ask for that in each request of the two calls. No other command has the
    /// flag, so whatever looks for an item to change it reads the draft.
    ///
    /// A message says which version is shown, and so does JSON: each item gets `"published": true`, which is never sent
    /// from a file. An item that is only in the draft is an error that says so. The calls must not look up in the draft
    /// what they show with an item, such as the names of others.
    #[must_use]
    pub fn published(mut self, select: impl Fn(C) -> SdkResult<C> + 'static) -> Self {
        self.spec.has_published = true;
        let mark = Field::read_only(PUBLISHED).at(PUBLISHED_AT);
        self.spec.fields.push(mark.only_in_json());
        self.spec.untyped.push(PUBLISHED_AT);
        let select = move |client, _| select(client);
        self.calls.scopes.push((PUBLISHED, Box::new(select)));
        self
    }

    /// Another flag that the calls need belongs in `flags.rs`, with a method like those above.
    fn scope(
        mut self,
        name: &'static str,
        flag: Arg,
        need: Need,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.scopes.push(flag.required(need == Need::Required));
        self.calls.scopes.push((name, Box::new(select)));
        self
    }

    /// Reads one item by its ID or unique name.
    #[must_use]
    pub fn get<T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, K) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<T>(Shape::Answer);
        self.calls.get = Some(api::item_call(call));
        self
    }

    /// The same for a call that looks at more than the answer, such as whether the item belongs to the tenant.
    /// Every command that finds an item by its ID then refuses it.
    #[must_use]
    pub fn get_checked<T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, K) -> Result<T, Failure> + 'static,
    ) -> Self {
        self.calls.learn::<T>(Shape::Answer);
        self.calls.get = Some(api::item_call(call));
        self
    }

    /// For an API that takes a whole item and forgets what is left out.
    #[must_use]
    pub fn replace<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Replace);
        self.calls.replace = Some(api::write_call(call));
        self
    }

    /// The same as [`replace`](Self::replace) for a call that says itself what is wrong, as in
    /// [`create_checked`](Resource::create_checked).
    #[must_use]
    pub fn replace_checked<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> Result<T, Failure> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Replace);
        self.calls.replace = Some(api::write_call(call));
        self
    }

    /// For an API that takes only the fields to change and keeps the rest.
    #[must_use]
    pub fn update<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Update);
        self.calls.update = Some(api::write_call(call));
        self
    }

    /// The same as [`update`](Self::update) for a call that says itself what is wrong, as in
    /// [`create_checked`](Resource::create_checked).
    #[must_use]
    pub fn update_checked<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> Result<T, Failure> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Update);
        self.calls.update = Some(api::write_call(call));
        self
    }

    /// `create` takes nothing but `--file`, because what the flags give would never be enough. One field that is
    /// always needed and only in a file says the same by itself: this is for several of which one is needed.
    #[must_use]
    pub fn create_needs_file(mut self) -> Self {
        self.spec.create_needs_file = true;
        self
    }

    /// `update` also takes `--file`, with only the fields to change. For a field that a flag cannot say, where
    /// there is neither `replace` nor `import`. What the file leaves out stays, also inside an object, and a
    /// list takes the place of the whole list. [`update_note`](Self::update_note) should say what to put in it.
    #[must_use]
    pub fn update_from_file(mut self) -> Self {
        self.spec.update_from_file = true;
        self
    }

    /// What `get` shows in a way that the user would not expect, such as only in JSON. It is a sentence in its help.
    #[must_use]
    pub fn get_help(mut self, note: &'static str) -> Self {
        self.spec.get_help = Some(note);
        self
    }

    /// What the user should know of the item that `get` shows, such as that the service did not send all of it. It is
    /// a message.
    #[must_use]
    pub fn get_note(mut self, note: fn(&Value) -> Option<String>) -> Self {
        self.spec.get_note = Some(note);
        self
    }

    /// What `delete` does to every item that its name does not say, such as that it removes only a part. It is a
    /// sentence in the help of `delete`. What is different for each item goes in
    /// [`delete_warning`](Resource::delete_warning).
    #[must_use]
    pub fn delete_help(mut self, note: &'static str) -> Self {
        self.spec.delete_help = Some(note);
        self
    }

    /// What the user should know before changing an item, such as what a change does not reach. The help of
    /// `update` ends with it.
    #[must_use]
    pub fn update_note(mut self, note: &'static str) -> Self {
        self.spec.update_note = Some(note);
        self
    }

    /// What the user should know before a change, such as what nobody knows about it. It is a sentence in the
    /// help of `update`, `replace` and `import`, and a message with every change and its dry run.
    #[must_use]
    pub fn change_note(mut self, note: &'static str) -> Self {
        self.spec.change_note = Some(note);
        self
    }

    /// What a change can do that its flags do not say, such as that a new parent moves everything below. It is a
    /// sentence in the help of `update`, `replace` and `import`, and no message. What one change does is for
    /// [`difference_note`](Self::difference_note).
    #[must_use]
    pub fn change_help(mut self, note: &'static str) -> Self {
        self.spec.change_help = Some(note);
        self
    }

    /// What is still to do after any change, such as to push it. It is the last message of each command that changed
    /// something, actions included, also if something else failed after that, and of a dry run that found something
    /// to change.
    #[must_use]
    pub fn done_note(mut self, note: &'static str) -> Self {
        self.spec.done_note = Some(note);
        self
    }

    /// What of an item is not in the file of `export`, such as the prompts of a prompt set. It is a sentence in
    /// the help of `export` and `import`, and a message with every export. If `import` would lose it in an item
    /// that is there, use [`without_export`](Resource::without_export).
    #[must_use]
    pub fn export_note(mut self, note: &'static str) -> Self {
        self.spec.export_note = Some(note);
        self
    }

    /// What `create` and `import` do to the order of the items, where the order means something, as with rules. It is
    /// in the help of both, and a message of both, also of a dry run.
    #[must_use]
    pub fn order_note(mut self, note: &'static str) -> Self {
        self.spec.order_note = Some(note);
        self
    }

    /// What the user should know of an item as it is after `create` or a change, such as what it still lacks to be
    /// of use. It is a message, also of a dry run, and in the report of `import`.
    #[must_use]
    pub fn saved_note(mut self, note: fn(&Value) -> Option<String>) -> Self {
        self.spec.saved_note = Some(note);
        self
    }

    /// What a change does that the user should know before it is made, from the item before it and after it, such as
    /// who loses access. It is a message, also of a dry run, and in the report of `import`.
    #[must_use]
    pub fn difference_note(mut self, note: fn(&Value, &Value) -> Option<String>) -> Self {
        self.spec.difference_note = Some(note);
        self
    }

    /// `update`, `replace` and the `import` of a singleton ask before a change, and get `--force`. Other changes do
    /// not ask, so this is only for what a wrong value can do to many people at once, such as lock them out. A
    /// resource with several items has no `import` then, because one question cannot say what a file does to each of
    /// them: leave it out with [`without_export`](Self::without_export). The question has `danger`, the end of a sentence such as `Change the door, which can lock everybody out`, and what [`difference_note`](Self::difference_note) says.
    /// `advice` says what to do if nobody knows what became of the change. It ends the error then.
    #[must_use]
    pub fn asks_before_change(mut self, danger: &'static str, advice: &'static str) -> Self {
        self.spec.asks = Some(Ask {
            danger,
            advice,
            only_if: None,
        });
        self
    }

    /// The same, but only a change asks for which `can_harm` is true, from the item before it and after it, such as
    /// one that takes something away. Let [`difference_note`](Self::difference_note) name what that is.
    #[must_use]
    pub fn asks_if(
        mut self,
        can_harm: fn(&Value, &Value) -> bool,
        danger: &'static str,
        advice: &'static str,
    ) -> Self {
        self.spec.asks = Some(Ask {
            danger,
            advice,
            only_if: Some(can_harm),
        });
        self
    }

    /// The [`Field::texts`] at `pointer` has workspaces. The user can name each by its name, UUID or slug, in a flag
    /// and in a file, and the item gets what `form` says. They are looked up before anything else is asked for or
    /// sent, also for a dry run. UUIDs are in lower case, so let `get` return them like that. If the API takes slugs,
    /// a UUID that the AI Gateway does not list stays: refuse it in [`settle`](Self::settle) unless the item has it.
    /// Any other word that it does not list is refused, but not before the item is read, because it can be a slug that
    /// the item has there or as the `slug` of an entry of its `workspaces`.
    #[must_use]
    pub fn workspaces_at(mut self, pointer: &'static str, form: WorkspaceForm) -> Self {
        self.spec.workspaces_at = Some((pointer, form));
        self
    }

    /// Refuses to export an item that the service did not show in full. It gets the item as `get` has it.
    #[must_use]
    pub fn check_export(mut self, check: fn(&Value) -> Result<(), Error>) -> Self {
        self.spec.check_export = Some(check);
        self
    }

    /// Takes out of an item in an export what no call takes, such as a secret that only the service sets or what the
    /// service finds below a folder, or what `import` would take for the word of the user, such as null for a secret
    /// that may be there. What the user has to put in again stays: that is hidden, and a message says so.
    #[must_use]
    pub fn settle_export(mut self, settle: fn(&mut Value)) -> Self {
        self.spec.settle_export = Some(settle);
        self
    }

    /// Takes out what the service changes by itself, such as a counter, before the item after a write is compared
    /// with what it should be. Only for a resource that [answers with a receipt](Self::answers_with_receipt). It
    /// gets the item before the change, which is null for a new one, the item as it should be, and as it is now.
    ///
    /// The service may add a field to an object that a change named. If one that it could add gives access or turns
    /// something off, put null for it in the item as it should be, where that does not have it: then it is an error.
    #[must_use]
    pub fn settle_after(mut self, settle: fn(&mut Value, &mut Value, &mut Value)) -> Self {
        self.spec.settle_after = Some(settle);
        self
    }

    /// Finishes a body, or refuses one that the SDK would not send as it is. It runs for each call that
    /// sends one: `create`, `replace` and `update`, also from `import` and for a dry run. So this is the
    /// place to check what the SDK would only refuse with the request, or drop. For
    /// [`update`](Self::update), whose body has only the changes, it also gets the item as it is now.
    /// The error names the field and never its value.
    #[must_use]
    pub fn prepare(mut self, prepare: fn(&mut Value, Option<&Value>) -> Result<(), Error>) -> Self {
        self.spec.prepare = Some(prepare);
        self
    }

    /// The same as [`prepare`](Self::prepare) with the client of the calls, for a body that needs what only that
    /// knows, such as the ID of the tenant or of the workspace that the command acts in. It runs last, right
    /// before the body is checked against the SDK's type, for a dry run and an `import` too. It makes no
    /// request, so that a dry run costs no more than it does without it. What it sets is a
    /// [`Field::read_only`], if the item shows it at all: what a file says there is never sent.
    ///
    /// Not for a resource that a hand-written command gives to `changed`, which has no client.
    #[must_use]
    pub fn prepare_with(
        mut self,
        prepare: impl Fn(&C, &mut Value, Option<&Value>) -> Result<(), Error> + 'static,
    ) -> Self {
        self.calls.prepare = Some(Box::new(prepare));
        self
    }

    /// The calls of `create`, `update` and `replace` answer with a receipt, such as an ID and a version, or with
    /// nothing of use, and not with the item. `scm` then reads the item again with [`get`](Self::get), and that
    /// is what it shows. Without that call it looks in the whole list, for items that live in no container. After
    /// `create` it takes the ID from the receipt, at the place that the [`Identity`] names, or the name that was sent
    /// if items have only a name, and after a change it takes the one that the item had.
    ///
    /// It also compares the item with what was asked for, and after a change with what it was. If a field is not
    /// what was asked for, or not what it was, although the change did not name it, the command fails and names
    /// the field. So everything that the service sets itself, such as a time, has to be a [`Field::read_only`].
    /// What the service adds is no fault: to a new item, to a field that the change named, and to the item itself if no
    /// field that a user can set has that name and there was nothing before.
    /// Of a secret that the item had before a change it compares only whether there still is one, and no other
    /// secret. If the calls take a field in another form than they return it, let `get` return the form that they
    /// take. A field that the service never returns makes a command that names it fail, unless it is a new item and the
    /// field is [`only_if_there`](Field::only_if_there).
    #[must_use]
    pub fn answers_with_receipt(mut self) -> Self {
        self.spec.has_receipts = true;
        self
    }

    /// The same for a service whose answer to `create` does not even have an ID. `scm` reads the list before the
    /// request and after it, and the new item is the one with that name and an ID that was not there before. If there
    /// is none, or several, the command fails and says so, and never sends the request again.
    #[must_use]
    pub fn finds_new_by_name(mut self) -> Self {
        self.spec.finds_new = true;
        self.answers_with_receipt()
    }

    /// The service shows something for every secret that an item has, such as an encrypted text. So a change with
    /// [`WhenUnchanged::Refuse`] asks only for those again, and where it shows none, there is none to lose.
    #[must_use]
    pub fn shows_which_secrets(mut self) -> Self {
        self.spec.shows_secrets = true;
        self
    }

    /// The service does not take the name of a new item, but gives it one of its own. The call of `create` has to find
    /// the new item, and answer with that name. `create` and `import` say so before their request, because another
    /// `import` of the same file does not find the item and makes one more. Only for items that have nothing but a name
    /// and [answer with a receipt](Self::answers_with_receipt).
    #[must_use]
    pub fn names_new_itself(mut self) -> Self {
        self.spec.names_new = true;
        self
    }

    /// Where comparing the fields is not enough to see what changes, for example because the service has a value in
    /// two forms. It runs before `scm` compares, and gets the item as it is,
    /// the item with the changes in it, where null stands for what was taken away, and what the user gave, with
    /// the fields that are never sent. It can correct the first two. Nothing is sent if they are then equal, a
    /// field is sent if it differs, and a dry run shows the second. [`prepare`](Self::prepare) gets the first.
    /// It also runs for `replace`, which always sends, and for a new item, where the first is null.
    #[must_use]
    pub fn settle(
        mut self,
        settle: fn(&mut Value, &mut Value, &Value) -> Result<(), Error>,
    ) -> Self {
        self.spec.settle = Some(settle);
        self
    }

    /// Refuses what the flags of `update` must not do, although a file can. It gets the item as it is and what the
    /// flags say. [`settle`](Self::settle) cannot tell flags from a file.
    #[must_use]
    pub fn check_flags(mut self, check: fn(&Value, &Value) -> Result<(), Error>) -> Self {
        self.spec.check_flags = Some(check);
        self
    }

    /// The service wants to be told who runs `command`, which is `delete` or an [`action`](Self::action).
    /// The command gets the flag `--updated-by`, and its call finds the answer in [`Found::updated_by`]: what
    /// was typed, or else the client ID of the tenant. The question and a dry run say it too.
    #[must_use]
    pub fn updated_by(mut self, command: &'static str) -> Self {
        self.spec.updated_by.push((command, None));
        self
    }

    /// The same for `create` or `update`, whose body has it at `pointer`, such as `/created_by`. That is also
    /// a [`Field::read_only`], so a file cannot say it.
    #[must_use]
    pub fn updated_by_at(mut self, command: &'static str, pointer: &'static str) -> Self {
        self.spec.updated_by.push((command, Some(pointer)));
        self
    }

    /// A verb of its own on one existing item, such as `move`. `command` has its name, its help and its
    /// flags. The item and the scope flags are added, and the item is found as for `delete`.
    ///
    /// With [`flags::force`] among its flags, the command asks before it calls. With
    /// [`flags::dry_run`], it can stop before that. `shows` says what the call returns, and any other
    /// answer is an error: to show nothing, return `()` and say [`Shows::Item`].
    #[must_use]
    pub fn action<T: Serialize>(
        mut self,
        command: Command,
        shows: Shows,
        call: impl AsyncFn(C, K::Found, ArgMatches) -> Result<T, Error> + 'static,
    ) -> Self {
        let name = command.get_name().to_owned();
        self.calls.actions.push((name, api::action_call(call)));
        self.spec.actions.push((command, shows));
        self
    }

    /// The answer to this [`action`](Self::action) does not say that it has happened, only that the service took
    /// the request. `scm` then says no more than that, and `how_to_tell` goes on with where to see it, as in
    /// "`scans get` shows whether it stopped".
    #[must_use]
    pub fn only_requested(mut self, action: &'static str, how_to_tell: &'static str) -> Self {
        self.spec.only_requested.push((action, how_to_tell));
        self
    }

    /// With `flag`, this [`action`](Self::action) puts the item somewhere, and `words` say where, such as `to the
    /// top`. They follow the item in the dry run, in the question, and in the message before and after the request.
    #[must_use]
    pub fn says_where(self, action: &'static str, flag: &'static str, words: &'static str) -> Self {
        self.place_flag(action, flag, words, false)
    }

    /// The same for a flag whose text names another item of this resource, by its name or ID, such as `--before` with
    /// the words `to the place before`. `scm` finds that item in the same container and rulebase, also for a dry run,
    /// and refuses the item itself and one that the service made. The call gets its ID in [`Found::other_id`].
    #[must_use]
    pub fn names_another(
        self,
        action: &'static str,
        flag: &'static str,
        words: &'static str,
    ) -> Self {
        self.place_flag(action, flag, words, true)
    }

    /// Refuses the other item of [`names_another`](Self::names_another) before anything is sent, also for a dry run,
    /// because of what it is.
    #[must_use]
    pub fn checks_another(
        mut self,
        action: &'static str,
        check: fn(&Value) -> Result<(), Error>,
    ) -> Self {
        self.spec.other_checks.push((action, check));
        self
    }

    fn place_flag(
        mut self,
        action: &'static str,
        flag: &'static str,
        words: &'static str,
        names_another: bool,
    ) -> Self {
        self.spec.places.push(PlaceFlag {
            action,
            flag,
            words,
            names_another,
        });
        self
    }

    /// This [`action`](Self::action) is an order that the service takes only in a change, so its call sends the
    /// whole item again. `scm` then reads the item with [`get`](Self::get), and refuses what it would refuse in a
    /// change that names no field, such as the mask of a secret, also for a dry run. It says the
    /// [`change_note`](Self::change_note) as well. After the question it reads and checks the item once more, and
    /// the call gets that one: it has to send what [`prepare`](Self::prepare) makes of it, and nothing older.
    #[must_use]
    pub fn sends_item(mut self, action: &'static str) -> Self {
        self.spec.sends_item.push(action);
        self
    }

    /// What the answer to this [`action`](Self::action) says that the user should know, as a message. It comes after
    /// a secret of [`shown_once`](Self::shown_once) is in its file. The call itself never writes a message, because
    /// nobody may read it, and the secret would then wait for that and could be lost.
    #[must_use]
    pub fn action_note(mut self, action: &'static str, note: fn(&Value) -> Option<String>) -> Self {
        self.spec.action_notes.push((action, note));
        self
    }

    /// No `export` and no `import`, although the calls for them are there. For items of which a file
    /// would leave out something that an import then loses, such as the states of the rules in a group.
    #[must_use]
    pub fn without_export(mut self) -> Self {
        self.spec.no_export = true;
        self
    }

    /// Says what an [`action`](Self::action) will do to the item, or why it cannot, before it asks, stops for
    /// `--dry-run` or calls. The text follows the name of the action, as in `unbind the workspace 7 from
    /// the scope lab`. Without a plan it is only the item.
    ///
    /// For `create` it gets the body of the request, and the text also says what was created. That is for items
    /// that do more than their name says, such as one that lets something through, and that have no `import`.
    /// If the answer has another value for something that was sent, the item is not said to be created.
    #[must_use]
    pub fn plan(
        mut self,
        action: &'static str,
        plan: impl Fn(&Value, &ArgMatches) -> Result<String, Error> + 'static,
    ) -> Self {
        self.spec.plans.push((action, Box::new(plan)));
        self
    }

    /// Fields at the top of an item that the service finds out for itself after `create`, so that its answer
    /// can have null for what was sent. With a [`plan`](Self::plan) for `create`, any other difference between
    /// the two is an error.
    #[must_use]
    pub fn known_later(mut self, fields: &'static [&'static str]) -> Self {
        self.spec.known_later = fields;
        self
    }

    /// Shows one item that a hand-written command got, as `get` does and without its secrets.
    pub(crate) fn show(
        &self,
        program: Program,
        matches: &ArgMatches,
        item: &Value,
    ) -> Result<(), Error> {
        run::show(program, &self.spec, &self.calls, matches, item)
    }

    /// A command beside the verbs, with code of its own, for what no verb and no action can do.
    #[must_use]
    pub fn hand_written(
        mut self,
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        self.hand_written.push(HandWritten::new(command, run));
        self
    }

    /// The same as [`Area::short`].
    #[must_use]
    pub fn short(mut self, short: &'static str) -> Self {
        self.short = Some(short);
        self
    }

    /// The same as [`Area::checked_elsewhere`].
    #[must_use]
    pub(crate) fn checked_elsewhere(mut self) -> Self {
        self.is_checked_elsewhere = true;
        self
    }

    /// The resource with its verbs, as [`Area::resource`] adds it.
    #[must_use]
    pub fn command(&self) -> Command {
        self.build(Check::Once)
    }

    /// Runs what was typed after its name, for a resource that is a domain by itself and so is in no [`Area`].
    pub(crate) fn run(&self, program: Program, matches: &ArgMatches) -> Result<(), Error> {
        self.start(program, self.spec.names.name, matches)
    }
}

/// Which descriptions a debug build checks while it makes the commands. That takes most of its time.
#[derive(Clone, Copy, PartialEq)]
enum Check {
    /// All but those that are [`checked_elsewhere`](Area::checked_elsewhere).
    Once,
    #[cfg(test)]
    All,
    Nothing,
}

/// What can be in an [`Area`].
trait Node {
    fn name(&self) -> &str;
    fn build(&self, check: Check) -> Command;
    /// `path` is the words of this node after `scm`.
    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error>;
    /// Adds every resource in it that has `import`. `path` is the words after the domain, up to and with this node.
    fn add_importers<'a>(&'a self, _path: &str, _found: &mut Vec<Importer<'a>>) {}
}

type Run = Box<dyn Fn(Program, &ArgMatches) -> Result<(), Error>>;

struct HandWritten {
    command: Command,
    run: Run,
}

impl HandWritten {
    fn new(
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        let run = Box::new(run);
        Self { command, run }
    }
}

impl Node for HandWritten {
    fn name(&self) -> &str {
        self.command.get_name()
    }

    fn build(&self, _: Check) -> Command {
        self.command.clone()
    }

    fn start(&self, program: Program, _: &str, matches: &ArgMatches) -> Result<(), Error> {
        (self.run)(program, matches)
    }
}

struct Placeholder {
    name: &'static str,
    about: &'static str,
}

impl Node for Placeholder {
    fn name(&self) -> &str {
        self.name
    }

    fn build(&self, _: Check) -> Command {
        placeholder(self.name, self.about)
    }

    fn start(&self, program: Program, path: &str, _: &ArgMatches) -> Result<(), Error> {
        Err(not_available(program, path))
    }
}

impl<C: 'static, K: Key> Node for Resource<C, K> {
    fn name(&self) -> &str {
        self.spec.names.name
    }

    fn build(&self, check: Check) -> Command {
        // Like clap's own check of a command: a mistake in a description fails every test that
        // builds the tree, and costs a release nothing.
        let is_due = match check {
            Check::Once => !self.is_checked_elsewhere,
            #[cfg(test)]
            Check::All => true,
            Check::Nothing => false,
        };
        if cfg!(debug_assertions) && is_due {
            let problems = check::problems(&self.spec, &self.calls);
            assert!(
                problems.is_empty(),
                "the description of `{}` is wrong: {}",
                self.spec.names.name,
                problems.join("; ")
            );
        }
        let hand_written = self.hand_written.iter().map(|node| {
            // It finds an item as the others do.
            command::with_item_note(&self.spec, node.build(check))
        });
        command::build(&self.spec, self.calls.offers())
            .visible_aliases(self.short)
            .subcommands(hand_written)
    }

    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error> {
        if let Some((name, inner)) = matches.subcommand()
            && let Some(command) = self.hand_written.iter().find(|node| node.name() == name)
        {
            return command.start(program, path, inner);
        }
        run::run(program, &self.spec, &self.calls, matches)
    }

    fn add_importers<'a>(&'a self, path: &str, found: &mut Vec<Importer<'a>>) {
        found.extend(Importer::new(path.to_owned(), &self.spec, &self.calls));
    }
}

/// A domain or an area: a name with resources, other areas and hand-written commands under it.
///
/// Shared configuration is one function that returns areas, called for `firewalls` and for `sase`.
pub struct Area {
    name: &'static str,
    about: &'static str,
    short: Option<&'static str>,
    note: Option<&'static str>,
    is_checked_elsewhere: bool,
    nodes: Vec<Box<dyn Node>>,
}

impl Area {
    #[must_use]
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            name,
            about,
            short: None,
            note: None,
            is_checked_elsewhere: false,
            nodes: Vec::new(),
        }
    }

    /// Another text for a shared area to which one domain adds something.
    #[must_use]
    pub(crate) fn about(mut self, about: &'static str) -> Self {
        self.about = about;
        self
    }

    /// A short name, which the grammar test has to know.
    #[must_use]
    pub fn short(mut self, short: &'static str) -> Self {
        self.short = Some(short);
        self
    }

    /// What the help ends with, such as which of the commands belong together.
    #[must_use]
    pub fn help_note(mut self, note: &'static str) -> Self {
        self.note = Some(note);
        self
    }

    /// For an area that another domain has too, from the same function. A debug build then checks its
    /// descriptions only there, and a test in `shared/` checks them here.
    #[must_use]
    pub(crate) fn checked_elsewhere(mut self) -> Self {
        self.is_checked_elsewhere = true;
        self
    }

    #[must_use]
    pub fn resource<C: 'static, K: Key>(mut self, resource: Resource<C, K>) -> Self {
        self.nodes.push(Box::new(resource));
        self
    }

    #[must_use]
    pub fn areas(mut self, areas: impl IntoIterator<Item = Self>) -> Self {
        for area in areas {
            self.nodes.push(Box::new(area));
        }
        self
    }

    /// A command with code of its own. `run` gets what was typed after its name.
    #[must_use]
    pub fn hand_written(
        mut self,
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        self.nodes.push(Box::new(HandWritten::new(command, run)));
        self
    }

    /// A resource, an area or a command that is still to come. Whatever is typed after its name, it
    /// says that it is not available yet.
    #[must_use]
    pub fn placeholder(mut self, name: &'static str, about: &'static str) -> Self {
        self.nodes.push(Box::new(Placeholder { name, about }));
        self
    }

    /// The area with everything in it. Its help says so while all of that is still to come.
    #[must_use]
    pub fn command(&self) -> Command {
        self.build(Check::Once)
    }

    /// The same, with every description checked.
    #[cfg(test)]
    pub(crate) fn command_with_all_checked(&self) -> Command {
        self.build(Check::All)
    }

    /// Every resource with `import` in a domain, for a workflow that runs it for several.
    pub(crate) fn importers(&self) -> Vec<Importer<'_>> {
        let mut found = Vec::new();
        for node in &self.nodes {
            node.add_importers(node.name(), &mut found);
        }
        found
    }

    /// Runs what was typed after the name of the area, which is directly under `scm`.
    pub fn run(&self, program: Program, matches: &ArgMatches) -> Result<(), Error> {
        self.start(program, self.name, matches)
    }
}

impl Node for Area {
    fn name(&self) -> &str {
        self.name
    }

    fn build(&self, check: Check) -> Command {
        let check = if self.is_checked_elsewhere && check == Check::Once {
            Check::Nothing
        } else {
            check
        };
        let command = Command::new(self.name)
            .about(self.about)
            .visible_aliases(self.short)
            .subcommand_required(true)
            .subcommands(self.nodes.iter().map(|node| node.build(check)));
        let command = match self.note {
            Some(note) => command.after_help(note),
            None => command,
        };
        if is_available(&command) {
            return command;
        }
        command.about(not_available_yet(self.about))
    }

    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error> {
        let Some((name, matches)) = matches.subcommand() else {
            return Err(Error::Usage("a command is required".into()));
        };
        match self.nodes.iter().find(|node| node.name() == name) {
            Some(node) => node.start(program, &format!("{path} {name}"), matches),
            None => Err(Error::Operational("this command cannot be run".into())),
        }
    }

    fn add_importers<'a>(&'a self, path: &str, found: &mut Vec<Importer<'a>>) {
        for node in &self.nodes {
            node.add_importers(&format!("{path} {}", node.name()), found);
        }
    }
}
