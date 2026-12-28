//! Reads a list page by page until it has what was asked for.

use std::collections::HashSet;
use std::rc::Rc;

use clap::ArgMatches;
use serde_json::Value;

use super::api::{
    Answer, Failure, FirstPage, ItemListCall, ListCall, More, Next, Page, Paging, Position, Query,
};
use super::describe::Container;
use super::item;
use crate::error::Error;

/// An API may answer with a few empty pages before the next item, but not for ever.
const MOST_EMPTY_PAGES: u32 = 100;

/// What to read.
pub(super) struct Want<'a> {
    pub(super) container: Option<Container>,
    /// Passed on to the API, which may ignore it.
    pub(super) name: Option<String>,
    /// What was typed after `list` or an action that lists, for the API's own filters. Only those give it:
    /// whatever else reads a list must see every item.
    pub(super) typed: Option<&'a ArgMatches>,
    /// The window to list, or nothing for the longest.
    pub(super) days: Option<u32>,
    /// Where to start.
    pub(super) offset: u64,
    pub(super) cursor: Option<String>,
    /// How many items to return, or nothing for all of them.
    pub(super) limit: Option<u64>,
    /// Which items count. None for every item.
    pub(super) filter: Option<&'a dyn Fn(&Value) -> bool>,
    /// Whether this looks for the name of an item because none has it as its ID.
    pub(super) is_no_id: bool,
}

impl Want<'_> {
    /// Everything in the container.
    pub(super) fn all(container: Option<Container>) -> Self {
        Self {
            container,
            name: None,
            typed: None,
            days: None,
            offset: 0,
            cursor: None,
            limit: None,
            filter: None,
            is_no_id: false,
        }
    }
}

pub(super) struct Listed {
    pub(super) items: Vec<Value>,
    /// The limit ended the list, not the API.
    pub(super) cut_off: bool,
    /// Where the list goes on. Only if the last page was used up.
    pub(super) cursor: Option<String>,
}

/// Where to look to tell items apart.
#[derive(Clone, Copy)]
pub(super) enum Key {
    /// The second is what tells items with the same ID apart.
    Id(&'static str, &'static [&'static str]),
    /// Items have no ID, and may share a name.
    Name(&'static str),
}

impl Key {
    /// What only one item has, if it has an ID.
    pub(super) fn of(self, item: &Value) -> Option<String> {
        let Self::Id(key, others) = self else {
            return None;
        };
        let id = item::text(item, key)?;
        if others.is_empty() {
            return Some(id);
        }
        let others = others.iter().map(|other| item.pointer(other).cloned());
        let others = others.map(Option::unwrap_or_default);
        let parts: Vec<Value> = std::iter::once(id.into()).chain(others).collect();
        Some(Value::from(parts).to_string())
    }
}

/// Reads until the API has no more items or the limit is reached. `call` asks for one page.
///
/// An item that comes twice counts once: when somebody adds an item during the walk, the last ones of
/// a page move to the next. Without an ID, only an item that is exactly like one of an earlier page came
/// twice. Others with the same name are listed, because they may be different items. But one whose name was
/// on an earlier page may also be the same item, changed since, so it does not count towards the total.
///
/// A page with nothing new on it is an error, because the API is not going on. So is a next offset that
/// does not advance, a list that ends with fewer different items than the total it gave, and one whose
/// total becomes smaller during the walk, because then items move to pages that were read already: never
/// take a part for the whole. A list in one answer that says that there are more items is an error too,
/// whatever the limit is, because nothing can ask for them.
pub(super) async fn read(
    paging: Paging,
    call: &dyn Fn(Query, Position) -> Answer<Page>,
    key: Option<Key>,
    want: Want<'_>,
) -> Result<Listed, Error> {
    read_while(paging, call, key, want, async |_| Ok(false)).await
}

/// The same for a reader that finds out on the way how much it needs. It gets the new items of each page before
/// the next one is asked for, and returns whether it has enough, which ends the list as the limit does.
pub(super) async fn read_while(
    paging: Paging,
    call: &dyn Fn(Query, Position) -> Answer<Page>,
    key: Option<Key>,
    want: Want<'_>,
    mut work: impl AsyncFnMut(&[Value]) -> Result<bool, Error>,
) -> Result<Listed, Error> {
    let mut listed = Listed {
        items: Vec::new(),
        cut_off: false,
        cursor: None,
    };
    let limit = want.limit.unwrap_or(u64::MAX);
    if limit == 0 {
        return Ok(listed);
    }
    // With a filter nobody knows how many items it takes to find enough, and the offset counts the
    // items that pass.
    let (mut skip, mut offset) = match want.filter {
        Some(_) => (want.offset, 0),
        None => (0, want.offset),
    };
    let enough = match want.filter {
        Some(_) => u64::MAX,
        None => limit,
    };
    let mut position = match paging {
        Paging::Offset { .. } => Position::Offset(offset),
        Paging::Number { first, .. } => Position::Offset(match first {
            FirstPage::Zero => 0,
            FirstPage::One => 1,
        }),
        Paging::Whole | Paging::Cursor { .. } => Position::Cursor(want.cursor.clone()),
    };
    let start = offset;
    // Nobody knows how much of the list is before a cursor that was typed.
    let is_from_start = want.cursor.is_none();
    let mut seen = HashSet::new();
    // The names on the pages before, of items without an ID.
    let mut names = HashSet::new();
    let mut different: u64 = 0;
    let mut cursors: HashSet<String> = want.cursor.into_iter().collect();
    let mut empty_pages = 0;
    let mut least_total = 0;
    // The API has said that its total is a cap. It may not say so again on each page.
    let mut is_capped = false;
    // The last request was small, and had only items that moved there from the page before.
    let mut only_moved = false;
    loop {
        let size = match paging {
            Paging::Whole => u32::MAX,
            // Each request says where it starts, so the last one can be small.
            Paging::Offset { size } if !only_moved => {
                at_most(size, enough - listed.items.len() as u64)
            }
            Paging::Offset { size } => size,
            // The size also decides where a page starts, so it stays the same.
            Paging::Number { size, .. } | Paging::Cursor { size } => at_most(size, enough),
        };
        let query = Query {
            container: want.container.clone(),
            name: want.name.clone(),
            size,
            typed: want.typed.cloned(),
            days: want.days,
        };
        let page = call(query, position.clone()).await?;
        is_capped |= matches!(page.next, Next::More(More::AtLeast(_)));
        if matches!(page.next, Next::More(More::Passed)) && !is_capped {
            return Err(broken("sent more items than it announced"));
        }
        if let Next::More(More::Total(total) | More::AtLeast(Some(total)))
        | Next::Cursor(_, Some(total)) = page.next
        {
            if total < least_total {
                return Err(Error::Operational(
                    "the list became shorter while it was read, so an item may be missing; try again"
                        .into(),
                ));
            }
            least_total = total;
        }
        if matches!(paging, Paging::Whole) && matches!(page.next, Next::More(More::Yes)) {
            return Err(Error::Operational(
                "the service has more items than it sent, and does not say how to get them".into(),
            ));
        }
        let received = page.items.len() as u64;
        let before = listed.items.len();
        let mut fresh = 0;
        let mut without_id = Vec::new();
        let mut names_here = Vec::new();
        for found in page.items {
            let id = key.and_then(|key| key.of(&found));
            let name = match key {
                Some(Key::Name(key)) => item::text(&found, key),
                _ => None,
            };
            let is_new = match id {
                Some(id) => seen.insert(id),
                None => {
                    let whole = found.to_string();
                    let is_new = !seen.contains(&whole);
                    without_id.push(whole);
                    is_new
                }
            };
            if !is_new {
                continue;
            }
            fresh += 1;
            if !name.as_ref().is_some_and(|name| names.contains(name)) {
                different += 1;
            }
            names_here.extend(name);
            if want.filter.is_some_and(|filter| !filter(&found)) {
                continue;
            }
            if skip > 0 {
                skip -= 1;
                continue;
            }
            if listed.items.len() as u64 == limit {
                listed.cut_off = true;
                return Ok(listed);
            }
            listed.items.push(found);
        }
        seen.extend(without_id);
        names.extend(names_here);
        let has_enough = work(&listed.items[before..]).await? || listed.items.len() as u64 == limit;
        only_moved = received > 0 && fresh == 0;
        if only_moved && !matches!(paging, Paging::Offset { size: whole } if size < whole) {
            return Err(broken(&format!(
                "sent the same page twice{}",
                so_far(start.saturating_add(different), least_total)
            )));
        }
        empty_pages = if received == 0 { empty_pages + 1 } else { 0 };
        offset = offset.saturating_add(received);

        position = match (page.next, position) {
            (Next::Cursor(None, _), _) => {
                if is_from_start && different < least_total && !has_enough {
                    return Err(fewer(different, least_total));
                }
                return Ok(listed);
            }
            (Next::Cursor(Some(next), _), _) => {
                if !cursors.insert(next.clone()) {
                    return Err(broken("sent the same cursor twice"));
                }
                if empty_pages == MOST_EMPTY_PAGES {
                    return Err(broken("keeps sending empty pages"));
                }
                listed.cursor = Some(next.clone());
                Position::Cursor(Some(next))
            }
            (Next::More(more), last) => {
                let ends = match more {
                    _ if matches!(paging, Paging::Whole) => true,
                    More::No => true,
                    More::Total(total) if !is_capped => offset >= total,
                    More::NextOffset(next) => next.unwrap_or(0) == 0,
                    More::Unknown | More::AtLeast(_) | More::Total(_) | More::Passed => {
                        received == 0
                    }
                    More::Yes => false,
                };
                // An item that came twice may have taken the place of one that never came. The total may have
                // come with an earlier page only.
                let is_complete = start.saturating_add(different) >= least_total;
                if ends && is_complete {
                    return Ok(listed);
                }
                if ends && !has_enough {
                    return Err(fewer(start.saturating_add(different), least_total));
                }
                match (paging, last, more) {
                    (
                        Paging::Offset { .. },
                        Position::Offset(from),
                        More::NextOffset(Some(next)),
                    ) => {
                        if next <= from {
                            return Err(broken("sent a next offset that does not advance"));
                        }
                        if empty_pages == MOST_EMPTY_PAGES {
                            return Err(broken("keeps sending empty pages"));
                        }
                        offset = next;
                        Position::Offset(next)
                    }
                    _ if received == 0 => {
                        return Err(broken(&format!(
                            "ended the list before its own count of the items{}",
                            so_far(start.saturating_add(different), least_total)
                        )));
                    }
                    (Paging::Number { .. }, Position::Offset(number), _) => {
                        Position::Offset(number.saturating_add(1))
                    }
                    _ => Position::Offset(offset),
                }
            }
        };
        if has_enough {
            listed.cut_off = true;
            return Ok(listed);
        }
        listed.cursor = None;
    }
}

/// Joins the lists of several parts, each read to its end by offset, into one answer.
pub(super) fn parts_call<C: Clone + 'static, P: Copy + 'static>(
    size: u32,
    key: Option<Key>,
    parts: impl Fn(&Query) -> Vec<P> + 'static,
    call: ItemListCall<C, P>,
) -> ListCall<C> {
    let call = Rc::new(call);
    Box::new(move |client, query, _| {
        let call = Rc::clone(&call);
        let parts = parts(&query);
        Box::pin(async move {
            let mut items = Vec::new();
            for part in parts {
                let call = |query, position| call(client.clone(), part, query, position);
                let want = Want {
                    name: query.name.clone(),
                    typed: query.typed.as_ref(),
                    days: query.days,
                    ..Want::all(query.container.clone())
                };
                let listed = read(Paging::Offset { size }, &call, key, want).await;
                items.extend(listed.map_err(Failure::Own)?.items);
            }
            Ok(Page {
                items,
                next: Next::More(More::No),
            })
        })
    })
}

fn at_most(size: u32, wanted: u64) -> u32 {
    u32::try_from(wanted).map_or(size, |wanted| wanted.min(size))
}

/// How much of the list there is, if the service said how long it is.
fn so_far(different: u64, total: u64) -> String {
    match total {
        0 => String::new(),
        _ => format!(" ({different} of {total})"),
    }
}

fn fewer(different: u64, total: u64) -> Error {
    Error::Operational(format!(
        "the service sent fewer different items than it announced{}, so an item may be missing; try again",
        so_far(different, total)
    ))
}

fn broken(what: &str) -> Error {
    Error::Operational(format!(
        "the service {what}, so the list cannot be read to its end"
    ))
}
