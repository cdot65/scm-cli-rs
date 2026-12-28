//! The calls a resource makes, with the types of the SDK client taken out.
//!
//! [`Calls`] keeps what a description gives, with its types, and [`Api`] is the same without them:
//! items are JSON from there on.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use clap::ArgMatches;
use clap::parser::ValueSource;
use scm_sdk::{Client, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::describe::Container;
use crate::error::Error;
use crate::flags;

/// What a list call is asked for.
#[non_exhaustive]
pub struct Query {
    /// The folder, snippet or device to list. Always there if the resource has containers.
    pub container: Option<Container>,
    /// Only items of this name are wanted. A call whose API can filter by name passes it on, which
    /// saves requests. Any other call ignores it: `scm` filters what comes back in either case.
    pub name: Option<String>,
    /// How many items to ask for. Never more than the resource says a page can hold.
    pub size: u32,
    /// What was typed after `list`, or after an action that lists. None for every other command.
    pub(super) typed: Option<ArgMatches>,
    /// The window in days of `list`, or of a command that wants all items of its own window.
    pub(super) days: Option<u32>,
}

impl Query {
    /// The value of a flag from [`filters`](super::Resource::filters), or of the command of an
    /// [`item_list_by_offset`](super::Resource::item_list_by_offset), or nothing if it was not typed.
    /// A switch is `true` or nothing. Always nothing when `scm` looks for an item, exports or imports,
    /// because those have to see every item. Read a flag that can be repeated with
    /// [`filter_values`](Self::filter_values).
    #[must_use]
    pub fn filter<T: Clone + Send + Sync + 'static>(&self, flag: &str) -> Option<T> {
        let values = self.filter_values(flag);
        debug_assert!(values.len() < 2, "`--{flag}` needs `filter_values`");
        values.into_iter().next()
    }

    /// The same for a flag that can be repeated: every value, in the order in which they were typed.
    #[must_use]
    pub fn filter_values<T: Clone + Send + Sync + 'static>(&self, flag: &str) -> Vec<T> {
        let typed = self.typed.as_ref();
        let typed =
            typed.filter(|typed| typed.value_source(flag) == Some(ValueSource::CommandLine));
        let values = typed.and_then(|typed| typed.get_many(flag));
        values.into_iter().flatten().cloned().collect()
    }

    /// Whether every item is wanted, because `scm` looks for one, exports or imports, and not a list with the
    /// filters that were typed. For an API that lists some items apart, such as archived ones: the parts of
    /// [`list_parts_by_offset`](super::Resource::list_parts_by_offset) are then all of them, or a name could look
    /// unique or missing.
    #[must_use]
    pub fn wants_all(&self) -> bool {
        self.typed.is_none()
    }

    /// What was typed after `--start` and after `--end`, in UTC as RFC 3339 has it, for a resource with
    /// [`start_and_end`](super::Resource::start_and_end).
    #[must_use]
    pub fn start_and_end(&self) -> [Option<String>; 2] {
        ["start", "end"].map(|flag| self.filter(flag).and_then(flags::in_utc))
    }

    /// The window of `list`, or of a command that uses [`on_items`](super::Resource::on_items), for a resource
    /// with [`days`](super::Resource::days): what was typed after `--days`, or else its default. Nothing when
    /// `scm` looks for an item. Ask for the longest window then, because a shorter one could make a name look
    /// unique or missing.
    #[must_use]
    pub fn days(&self) -> Option<u32> {
        self.days
    }
}

/// Whether a list goes on after a page.
#[derive(Clone, Copy)]
pub enum More {
    /// There are this many items in all, on all pages.
    Total(u64),
    Yes,
    No,
    /// The API says at which offset the next page starts, for
    /// [`list_by_offset`](super::Resource::list_by_offset). `scm` goes on there, also if that is not
    /// the number of items so far. Nothing and 0 both end the list, and an offset that does not advance
    /// is an error.
    NextOffset(Option<u64>),
    /// The API stopped counting at this many items, so there are as many or more. `scm` then takes no total of
    /// this list for the real one, and reads on until a page is empty. Nothing if it does not say where it stopped.
    AtLeast(Option<u64>),
    /// The items up to this page are already more than the total that came with it. That is an error, unless an
    /// earlier page said that the total of this list is a cap.
    Passed,
    /// The API does not say. `scm` reads on until a page is empty.
    Unknown,
}

impl From<Option<u64>> for More {
    /// The total, if the API gave one.
    fn from(total: Option<u64>) -> Self {
        total.map_or(Self::Unknown, Self::Total)
    }
}

/// The number of the first page.
#[derive(Clone, Copy)]
pub enum FirstPage {
    Zero,
    One,
}

/// The rules that are applied before or after those of the containers below, which the APIs call the
/// position.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rulebase {
    Pre,
    Post,
}

#[derive(Clone, Copy)]
pub(super) enum Paging {
    /// The API returns everything at once.
    Whole,
    Offset {
        size: u32,
    },
    Number {
        first: FirstPage,
        size: u32,
    },
    Cursor {
        size: u32,
    },
}

/// Where a page starts.
#[derive(Clone)]
pub(super) enum Position {
    Offset(u64),
    Cursor(Option<String>),
}

pub(super) enum Next {
    More(More),
    /// The second is how many items there are in all, if the API says so.
    Cursor(Option<String>, Option<u64>),
}

/// The items of a page, the next cursor, and how many items there are in all, if the API says so.
pub type CursorPage<T> = (Vec<T>, Option<String>, Option<u64>);

pub(super) struct Page {
    pub(super) items: Vec<Value>,
    pub(super) next: Next,
}

/// Why a call failed. The status is needed to tell a missing item from other failures.
///
/// `?` makes one of an error of the SDK and of one of ours. So a call of
/// [`create_checked`](super::Resource::create_checked) keeps the first as it is, and `import` can see whether the
/// next item would fail in the same way.
#[non_exhaustive]
pub enum Failure {
    Sdk(scm_sdk::Error),
    /// The body does not fit the type that the call takes.
    Body,
    /// The description has no such call.
    Missing,
    /// It is about something else than the request.
    Own(Error),
}

impl Failure {
    pub(super) fn status(&self) -> Option<u16> {
        match self {
            Self::Sdk(error) => error.status(),
            _ => None,
        }
    }

    /// For a `RawRequest` to Strata, whose error does not say for which service it was. One that `import` or a look
    /// for an item has to tell from the others stays as it is.
    pub(crate) fn of_strata(error: scm_sdk::Error) -> Self {
        Self::explained(error, Error::of_strata)
    }

    /// The same for Enterprise DLP, with the name that the SDK has for the request.
    pub(crate) fn of_dlp(error: scm_sdk::Error, operation: &str) -> Self {
        Self::explained(error, |error| Error::of_dlp(error, operation))
    }

    fn explained(error: scm_sdk::Error, explain: impl FnOnce(scm_sdk::Error) -> Error) -> Self {
        match Self::Sdk(error) {
            failure if failure.is_general() || failure.status() == Some(404) => failure,
            Self::Sdk(error) => explain(error).into(),
            failure => failure,
        }
    }

    /// Whether the next request would most likely fail in the same way.
    pub(super) fn is_general(&self) -> bool {
        // Not signed in, too many requests, not available.
        let refuses_all = matches!(self.status(), Some(401 | 429 | 503));
        refuses_all
            || matches!(self, Self::Sdk(error) if matches!(
                error.kind(),
                ErrorKind::Authentication
                    | ErrorKind::Cancelled
                    | ErrorKind::Configuration
                    | ErrorKind::Deadline
                    | ErrorKind::Destination
                    | ErrorKind::Transport
            ))
    }
}

impl From<scm_sdk::Error> for Failure {
    fn from(error: scm_sdk::Error) -> Self {
        Self::Sdk(error)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Own(error)
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Sdk(error) => error.into(),
            Failure::Body => Self::Operational(
                "the definition does not have the fields and types that the service takes".into(),
            ),
            Failure::Missing => Self::Operational("the service does not offer this".into()),
            Failure::Own(error) => error,
        }
    }
}

pub(super) type Answer<T> = Pin<Box<dyn Future<Output = Result<T, Failure>>>>;

/// What a request needs besides the call itself.
pub(super) struct Link {
    pub(super) client: Client,
    /// The scope flags that were given, by their names.
    pub(super) scopes: HashMap<String, String>,
}

/// The calls that a description gives.
#[derive(Clone, Copy, Default)]
pub(super) struct Offers {
    pub(super) list: Option<Paging>,
    pub(super) get: bool,
    pub(super) create: bool,
    pub(super) update: bool,
    pub(super) replace: bool,
    pub(super) delete: bool,
}

/// Where the SDK has a type for an item: the body of a call, or an answer with whole items.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Create,
    Update,
    Replace,
    Answer,
}

/// Reads JSON as a type of the SDK, and returns the error without its place in the text.
pub(super) type Probe = fn(&str) -> Result<(), String>;

fn probe<T: DeserializeOwned>(json: &str) -> Result<(), String> {
    match serde_json::from_str::<T>(json) {
        Ok(_) => Ok(()),
        Err(error) => {
            let error = error.to_string();
            let end = error.rfind(" at line ").unwrap_or(error.len());
            Err(error[..end].to_owned())
        }
    }
}

pub(super) trait Api {
    fn offers(&self) -> Offers;
    fn list(&self, link: &Link, query: Query, position: Position) -> Answer<Page>;
    fn get(&self, link: &Link, id: &str) -> Answer<Value>;
    fn create(&self, link: &Link, body: Value) -> Answer<Value>;
    fn checks_new(&self) -> bool;
    fn prepares(&self) -> bool;
    /// What the description does with a body that needs the client.
    fn prepare(
        &self,
        link: &Link,
        body: &mut Value,
        current: Option<&Value>,
    ) -> Result<(), Failure>;
    /// Fails if `create` would refuse `body` after a look at the service.
    fn check_new(&self, link: &Link, body: Value) -> Answer<Value>;
    fn update(&self, link: &Link, found: &Found, changes: Value) -> Answer<Value>;
    fn replace(&self, link: &Link, found: &Found, body: Value) -> Answer<Value>;
    fn delete(&self, link: &Link, found: &Found) -> Answer<Value>;
    /// What the user should know before the deletion: a text, or null.
    fn delete_warning(&self, link: &Link, found: &Found) -> Answer<Value>;
    /// What the user should know after it: a text, or null.
    fn delete_note(&self, link: &Link, found: &Found) -> Answer<Value>;
    fn act(&self, link: &Link, action: &str, found: &Found, matches: &ArgMatches) -> Answer<Value>;
    /// A page of the list that belongs to one item.
    fn list_of(
        &self,
        link: &Link,
        action: &str,
        found: &Found,
        query: Query,
        position: Position,
    ) -> Answer<Page>;
    /// The SDK's types.
    fn types(&self) -> &[(Shape, Probe)];
}

/// The item that a call changes, deletes or acts on, as it was just read.
#[derive(Clone)]
pub struct Found {
    /// Its ID, or its unique name if it has no ID.
    pub id: String,
    /// The whole item for a change. A deletion or an action may have only what a list says of it. It
    /// is for a call that needs more than the ID, such as the name or the kind of the item.
    pub item: Value,
    /// Who makes the change, for a command named in
    /// [`Resource::updated_by`](super::Resource::updated_by). Empty for any other.
    pub updated_by: String,
    /// The ID of the second item of an action, if a flag of
    /// [`Resource::names_another`](super::Resource::names_another) was typed.
    pub other_id: Option<String>,
    pub(super) is_whole: bool,
}

/// What the calls of a resource take to say which item they mean: its ID or unique name, or nothing
/// for a singleton.
pub trait Key: Sized + 'static {
    /// The same for a call that comes after the item was read.
    type Found: 'static;
    #[doc(hidden)]
    fn from_id(id: &str) -> Self;
    #[doc(hidden)]
    fn from_found(found: &Found) -> Self::Found;
}

impl Key for String {
    type Found = Found;

    fn from_id(id: &str) -> Self {
        id.to_owned()
    }

    fn from_found(found: &Found) -> Found {
        found.clone()
    }
}

impl Key for () {
    type Found = ();

    fn from_id(_: &str) -> Self {}

    fn from_found(_: &Found) -> Self::Found {}
}

type Connect<C> = Box<dyn Fn(Client) -> SdkResult<C>>;
type Scoped<C> = Box<dyn Fn(C, String) -> SdkResult<C>>;
pub(super) type ListCall<C> = Box<dyn Fn(C, Query, Position) -> Answer<Page>>;
type ItemCall<C, K> = Box<dyn Fn(C, K) -> Answer<Value>>;
type WriteCall<C, K> = Box<dyn Fn(C, K, Value) -> Answer<Value>>;
pub(super) type ItemListCall<C, F> = Box<dyn Fn(C, F, Query, Position) -> Answer<Page>>;
type Prepare<C> = Box<dyn Fn(&C, &mut Value, Option<&Value>) -> Result<(), Error>>;
type ActionCall<C, F> = Box<dyn Fn(C, F, ArgMatches) -> Answer<Value>>;

pub(super) struct Calls<C, K: Key> {
    pub(super) connect: Connect<C>,
    /// By the names of their flags.
    pub(super) scopes: Vec<(&'static str, Scoped<C>)>,
    pub(super) list: Option<(Paging, ListCall<C>)>,
    pub(super) get: Option<ItemCall<C, K>>,
    pub(super) create: Option<WriteCall<C, ()>>,
    /// Looks whether a new item can be created. A dry run asks it, and `create` itself does the same.
    pub(super) check_new: Option<ItemCall<C, Value>>,
    pub(super) prepare: Option<Prepare<C>>,
    pub(super) update: Option<WriteCall<C, K::Found>>,
    pub(super) replace: Option<WriteCall<C, K::Found>>,
    pub(super) delete: Option<ItemCall<C, K::Found>>,
    pub(super) delete_warning: Option<ItemCall<C, K::Found>>,
    pub(super) delete_note: Option<ItemCall<C, K::Found>>,
    /// By the names of their commands.
    pub(super) actions: Vec<(String, ActionCall<C, K::Found>)>,
    pub(super) item_lists: Vec<(String, ItemListCall<C, K::Found>)>,
    types: Vec<(Shape, Probe)>,
}

impl<C, K: Key> Calls<C, K> {
    pub(super) fn new(connect: impl Fn(Client) -> SdkResult<C> + 'static) -> Self {
        Self {
            connect: Box::new(connect),
            scopes: Vec::new(),
            list: None,
            get: None,
            create: None,
            check_new: None,
            prepare: None,
            update: None,
            replace: None,
            delete: None,
            delete_warning: None,
            delete_note: None,
            actions: Vec::new(),
            item_lists: Vec::new(),
            types: Vec::new(),
        }
    }

    pub(super) fn learn<T: DeserializeOwned>(&mut self, shape: Shape) {
        self.types.push((shape, probe::<T>));
    }

    pub(super) fn connect(&self, link: &Link) -> Result<C, Failure> {
        let mut client = (self.connect)(link.client.clone())?;
        for (flag, scoped) in &self.scopes {
            if let Some(value) = link.scopes.get(*flag) {
                client = scoped(client, value.clone())?;
            }
        }
        Ok(client)
    }

    /// Makes `call`, if there is one and the client can be built.
    fn make<F, T: 'static>(
        &self,
        link: &Link,
        call: Option<&F>,
        make: impl FnOnce(&F, C) -> Answer<T>,
    ) -> Answer<T> {
        match (call, self.connect(link)) {
            (Some(call), Ok(client)) => make(call, client),
            (None, _) => Box::pin(async { Err(Failure::Missing) }),
            (_, Err(failure)) => Box::pin(async { Err(failure) }),
        }
    }
}

impl<C, K: Key> Api for Calls<C, K> {
    fn offers(&self) -> Offers {
        Offers {
            list: self.list.as_ref().map(|(paging, _)| *paging),
            get: self.get.is_some(),
            create: self.create.is_some(),
            update: self.update.is_some(),
            replace: self.replace.is_some(),
            delete: self.delete.is_some(),
        }
    }

    fn list(&self, link: &Link, query: Query, position: Position) -> Answer<Page> {
        self.make(link, self.list.as_ref(), |(_, call), client| {
            call(client, query, position)
        })
    }

    fn get(&self, link: &Link, id: &str) -> Answer<Value> {
        self.make(link, self.get.as_ref(), |call, client| {
            call(client, K::from_id(id))
        })
    }

    fn create(&self, link: &Link, body: Value) -> Answer<Value> {
        self.make(link, self.create.as_ref(), |call, client| {
            call(client, (), body)
        })
    }

    fn checks_new(&self) -> bool {
        self.check_new.is_some()
    }

    fn check_new(&self, link: &Link, body: Value) -> Answer<Value> {
        self.make(link, self.check_new.as_ref(), |call, client| {
            call(client, body)
        })
    }

    fn prepares(&self) -> bool {
        self.prepare.is_some()
    }

    fn prepare(
        &self,
        link: &Link,
        body: &mut Value,
        current: Option<&Value>,
    ) -> Result<(), Failure> {
        match &self.prepare {
            Some(prepare) => Ok(prepare(&self.connect(link)?, body, current)?),
            None => Ok(()),
        }
    }

    fn update(&self, link: &Link, found: &Found, changes: Value) -> Answer<Value> {
        self.make(link, self.update.as_ref(), |call, client| {
            call(client, K::from_found(found), changes)
        })
    }

    fn replace(&self, link: &Link, found: &Found, body: Value) -> Answer<Value> {
        self.make(link, self.replace.as_ref(), |call, client| {
            call(client, K::from_found(found), body)
        })
    }

    fn delete(&self, link: &Link, found: &Found) -> Answer<Value> {
        self.make(link, self.delete.as_ref(), |call, client| {
            call(client, K::from_found(found))
        })
    }

    fn delete_warning(&self, link: &Link, found: &Found) -> Answer<Value> {
        if self.delete_warning.is_none() {
            return Box::pin(async { Ok(Value::Null) });
        }
        self.make(link, self.delete_warning.as_ref(), |call, client| {
            call(client, K::from_found(found))
        })
    }

    fn delete_note(&self, link: &Link, found: &Found) -> Answer<Value> {
        if self.delete_note.is_none() {
            return Box::pin(async { Ok(Value::Null) });
        }
        self.make(link, self.delete_note.as_ref(), |call, client| {
            call(client, K::from_found(found))
        })
    }

    fn act(&self, link: &Link, action: &str, found: &Found, matches: &ArgMatches) -> Answer<Value> {
        let call = self.actions.iter().find(|(name, _)| name == action);
        self.make(link, call, |(_, call), client| {
            call(client, K::from_found(found), matches.clone())
        })
    }

    fn list_of(
        &self,
        link: &Link,
        action: &str,
        found: &Found,
        query: Query,
        position: Position,
    ) -> Answer<Page> {
        let call = self.item_lists.iter().find(|(name, _)| name == action);
        self.make(link, call, |(_, call), client| {
            call(client, K::from_found(found), query, position)
        })
    }

    fn types(&self) -> &[(Shape, Probe)] {
        &self.types
    }
}

fn to_value(answer: impl Serialize) -> Result<Value, Failure> {
    serde_json::to_value(answer).map_err(|_| scm_sdk::Error::new(ErrorKind::Decode).into())
}

fn to_values<T: Serialize>(items: Vec<T>) -> Result<Vec<Value>, Failure> {
    items.into_iter().map(to_value).collect()
}

pub(super) fn item_call<C: 'static, K: 'static, T: Serialize, E: Into<Failure> + 'static>(
    call: impl AsyncFn(C, K) -> Result<T, E> + 'static,
) -> ItemCall<C, K> {
    let call = Rc::new(call);
    Box::new(move |client, key| {
        let call = Rc::clone(&call);
        Box::pin(async move { to_value(call(client, key).await.map_err(Into::into)?) })
    })
}

pub(super) fn write_call<C: 'static, K: 'static, B, T, E>(
    call: impl AsyncFn(C, K, B) -> Result<T, E> + 'static,
) -> WriteCall<C, K>
where
    B: DeserializeOwned,
    T: Serialize,
    E: Into<Failure> + 'static,
{
    let call = Rc::new(call);
    Box::new(move |client, key, body| {
        let call = Rc::clone(&call);
        Box::pin(async move {
            // The error of the parser may quote a value.
            let body = serde_json::from_value(body).map_err(|_| Failure::Body)?;
            to_value(call(client, key, body).await.map_err(Into::into)?)
        })
    })
}

pub(super) fn action_call<C: 'static, F: 'static, T: Serialize>(
    call: impl AsyncFn(C, F, ArgMatches) -> Result<T, Error> + 'static,
) -> ActionCall<C, F> {
    let call = Rc::new(call);
    Box::new(move |client, found, matches| {
        let call = Rc::clone(&call);
        Box::pin(async move { to_value(call(client, found, matches).await.map_err(Failure::Own)?) })
    })
}

pub(super) fn whole_call<C: 'static, T: Serialize>(
    call: impl AsyncFn(C, Query) -> SdkResult<Vec<T>> + 'static,
) -> ListCall<C> {
    let call = Rc::new(call);
    Box::new(move |client, query, _| {
        let call = Rc::clone(&call);
        Box::pin(async move {
            Ok(Page {
                items: to_values(call(client, query).await?)?,
                next: Next::More(More::No),
            })
        })
    })
}

/// For offsets and for page numbers.
pub(super) fn counted_call<C: 'static, T, M, E>(
    call: impl AsyncFn(C, Query, u64) -> Result<(Vec<T>, M), E> + 'static,
) -> ListCall<C>
where
    T: Serialize,
    M: Into<More>,
    E: Into<Failure> + 'static,
{
    let call =
        item_list_call(async move |client, (), query, offset| call(client, query, offset).await);
    Box::new(move |client, query, position| call(client, (), query, position))
}

pub(super) fn item_list_call<C: 'static, F: 'static, T, M, E>(
    call: impl AsyncFn(C, F, Query, u64) -> Result<(Vec<T>, M), E> + 'static,
) -> ItemListCall<C, F>
where
    T: Serialize,
    M: Into<More>,
    E: Into<Failure> + 'static,
{
    let call = Rc::new(call);
    Box::new(move |client, found, query, position| {
        let call = Rc::clone(&call);
        let position = match position {
            Position::Offset(position) => position,
            Position::Cursor(_) => 0,
        };
        Box::pin(async move {
            let answer = call(client, found, query, position).await;
            let (items, more) = answer.map_err(Into::into)?;
            Ok(Page {
                items: to_values(items)?,
                next: Next::More(more.into()),
            })
        })
    })
}

pub(super) fn cursor_call<C: 'static, T: Serialize, E: Into<Failure> + 'static>(
    call: impl AsyncFn(C, Query, Option<String>) -> Result<CursorPage<T>, E> + 'static,
) -> ListCall<C> {
    let call = Rc::new(call);
    Box::new(move |client, query, position| {
        let call = Rc::clone(&call);
        let cursor = match position {
            Position::Cursor(cursor) => cursor,
            Position::Offset(_) => None,
        };
        Box::pin(async move {
            let answer = call(client, query, cursor).await;
            let (items, next, total) = answer.map_err(Into::into)?;
            Ok(Page {
                items: to_values(items)?,
                next: Next::Cursor(next.filter(|cursor| !cursor.is_empty()), total),
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_connection_is_not_about_one_item() {
        let failure = |kind| Failure::Sdk(scm_sdk::Error::new(kind));
        assert!(failure(ErrorKind::Transport).is_general());
        assert!(!failure(ErrorKind::Decode).is_general());
        assert!(!Failure::Body.is_general());
    }
}
