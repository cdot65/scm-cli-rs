//! Requests whose answers are read without the types of the SDK. For those, a list without its items is an empty one, and
//! one field of another type spoils a whole page. The SDK still signs in for the browser and says which tenant it is.

use reqwest::Method;
use scm_sdk::prisma_browser::PrismaBrowserClient;
use scm_sdk::{ErrorKind, RawRequest};
use serde_json::Value;

use crate::error::Error;
use crate::resource::{CursorPage, Failure, Query, read_by_cursor};
use crate::sase::{self, request};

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

    pub(super) fn read(self) -> scm_sdk::Result<RawRequest> {
        self.previewed(RawRequest::read(self.path))
    }

    fn previewed(self, request: RawRequest) -> scm_sdk::Result<RawRequest> {
        match self.preview {
            Some(name) => request.header("x-prisma-browser-preview", name),
            None => Ok(request),
        }
    }

    /// The same for a request that changes something.
    pub(super) fn write(
        self,
        browser: &PrismaBrowserClient,
        method: &str,
        body: Option<&Value>,
    ) -> scm_sdk::Result<RawRequest> {
        let request = match body {
            Some(body) => request(browser.client(), method, self.path, body)?,
            None => {
                let method = method.parse();
                let method = method.map_err(|_| scm_sdk::Error::new(ErrorKind::Configuration))?;
                RawRequest::new(method, self.path)
            }
        };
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
    let page = page_and_rest(browser, request, size, cursor, filters).await?;
    let (items, next, _) = page;
    Ok((items, next, None))
}

/// The first page of a list or the one at `cursor`, and the answer without its items, for a list whose answer says more.
pub(super) async fn list_and_rest(
    browser: &PrismaBrowserClient,
    place: Place,
    cursor: Option<String>,
) -> Result<(Vec<Value>, Option<String>, Value), Failure> {
    page_and_rest(browser, place.read()?, MOST, cursor, Vec::new()).await
}

pub(super) async fn page_and_rest(
    browser: &PrismaBrowserClient,
    request: RawRequest,
    size: u32,
    cursor: Option<String>,
    filters: Vec<(String, String)>,
) -> Result<(Vec<Value>, Option<String>, Value), Failure> {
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
    Ok((items, next, answer))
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
    item(browser, place.read()?.segment(id)?).await
}

pub(super) async fn item(
    browser: &PrismaBrowserClient,
    request: RawRequest,
) -> Result<Value, Failure> {
    let item = send(browser, request).await?;
    if !item.is_object() {
        return Err(own("the service sent something else than an item"));
    }
    Ok(item)
}

/// Sends one change, which is never repeated. `segments` come after the path of `place`. The answer to most has nothing of
/// use, and nobody promises what it has.
pub(super) async fn change(
    browser: &PrismaBrowserClient,
    method: &str,
    place: Place,
    segments: &[&str],
    body: &Value,
) -> Result<Value, Failure> {
    let request = sase::request(browser.client(), method, place.path, body)?;
    act(browser, place, segments, request).await
}

/// The same for a request without a body.
pub(super) async fn change_without_body(
    browser: &PrismaBrowserClient,
    method: Method,
    place: Place,
    segments: &[&str],
) -> Result<Value, Failure> {
    let request = RawRequest::new(method, place.path);
    act(browser, place, segments, request).await
}

async fn act(
    browser: &PrismaBrowserClient,
    place: Place,
    segments: &[&str],
    request: RawRequest,
) -> Result<Value, Failure> {
    let mut request = place.previewed(request)?;
    for segment in segments {
        request = request.segment(segment)?;
    }
    send(browser, request).await
}

pub(super) async fn delete(
    browser: &PrismaBrowserClient,
    place: Place,
    id: &str,
) -> Result<Value, Failure> {
    change_without_body(browser, Method::DELETE, place, &[id]).await
}

/// What belongs to the item with this ID under the name `part`, if that is one item.
pub(super) async fn part(
    browser: &PrismaBrowserClient,
    place: Place,
    id: &str,
    part: &'static str,
) -> Result<Value, Failure> {
    item(browser, place.read()?.segment(id)?.segment(part)?).await
}

pub(super) async fn send(
    browser: &PrismaBrowserClient,
    request: RawRequest,
) -> Result<Value, Failure> {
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
