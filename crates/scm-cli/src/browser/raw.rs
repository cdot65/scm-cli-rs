//! Requests whose answers are read without the types of the SDK. For those, a list without its items is an empty one, and
//! one field of another type spoils a whole page. The SDK still signs in for the browser and says which tenant it is.

use scm_sdk::RawRequest;
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{CursorPage, Failure, Query, read_by_cursor};

/// The most items on one page.
pub(super) const MOST: u32 = 1000;

/// The path of something, and the word with which the service lets a client use what is still a preview.
#[derive(Clone, Copy)]
pub(super) struct Place {
    path: &'static str,
    preview: Option<&'static str>,
}

impl Place {
    pub(super) const fn new(path: &'static str) -> Self {
        Self {
            path,
            preview: None,
        }
    }

    pub(super) const fn preview(path: &'static str, name: &'static str) -> Self {
        Self {
            path,
            preview: Some(name),
        }
    }

    fn read(self) -> scm_sdk::Result<RawRequest> {
        let request = RawRequest::read(self.path);
        match self.preview {
            Some(name) => request.header("x-prisma-browser-preview", name),
            None => Ok(request),
        }
    }
}

/// One page of a list, with `filters` beside what each page needs.
pub(super) async fn list(
    browser: &PrismaBrowserClient,
    place: Place,
    query: &Query,
    cursor: Option<String>,
    filters: Vec<(String, String)>,
) -> Result<CursorPage<Value>, Failure> {
    page(browser, place.read()?, query.size, cursor, filters).await
}

async fn page(
    browser: &PrismaBrowserClient,
    request: RawRequest,
    size: u32,
    cursor: Option<String>,
    filters: Vec<(String, String)>,
) -> Result<CursorPage<Value>, Failure> {
    let mut sent = vec![("limit".to_owned(), size.to_string())];
    sent.extend(cursor.map(|cursor| ("cursor".to_owned(), cursor)));
    sent.extend(filters);
    let mut answer: Value = send(browser, request.query(sent)).await?;
    let items = items(&mut answer, "data")?;
    let info = &answer["pageInfo"];
    let Some(has_next) = info["hasNextPage"].as_bool() else {
        return Err(own(
            "the service did not say whether there are more items, so nobody knows whether the list is complete",
        ));
    };
    // The last page of a real tenant had a cursor too.
    let next = info["cursor"].as_str().filter(|_| has_next);
    let next = next.filter(|next| !next.is_empty()).map(str::to_owned);
    if has_next && next.is_none() {
        return Err(own(
            "the service has more items than it sent, and does not say how to get them",
        ));
    }
    Ok((items, next, None))
}

/// Everything that belongs to the item with this ID under the name `part`.
pub(super) async fn all_of(
    browser: &PrismaBrowserClient,
    place: Place,
    id: &str,
    part: &'static str,
) -> Result<Vec<Value>, Failure> {
    let (browser, id) = (browser.clone(), id.to_owned());
    let page = async move |query: Query, cursor| {
        let request = place.read()?.segment(&id)?.segment(part)?;
        page(&browser, request, query.size, cursor, Vec::new()).await
    };
    Ok(read_by_cursor(MOST, "/id", page).await?)
}

/// A list that comes in one answer, under the name `key`.
pub(super) async fn whole_list(
    browser: &PrismaBrowserClient,
    place: Place,
    key: &str,
) -> Result<Vec<Value>, Failure> {
    let mut answer: Value = send(browser, place.read()?).await?;
    items(&mut answer, key)
}

pub(super) async fn get(
    browser: &PrismaBrowserClient,
    place: Place,
    id: &str,
) -> Result<Value, Failure> {
    let item = send(browser, place.read()?.segment(id)?).await?;
    if !item.is_object() {
        return Err(own("the service sent something else than an item"));
    }
    Ok(item)
}

async fn send(browser: &PrismaBrowserClient, request: RawRequest) -> Result<Value, Failure> {
    Ok(browser.client().send_json(request, None).await?)
}

/// The items of an answer. Without them it is no empty list.
fn items(answer: &mut Value, key: &str) -> Result<Vec<Value>, Failure> {
    match answer.get_mut(key).map(Value::take) {
        Some(Value::Array(items)) => Ok(items),
        _ => Err(own(
            "the service sent a list without its items, so nobody knows whether there are any",
        )),
    }
}

pub(super) fn own(why: &str) -> Failure {
    Failure::Own(Error::Operational(why.into()))
}
