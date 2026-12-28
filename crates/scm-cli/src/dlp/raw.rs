//! Requests for the newer resources, whose answers the SDK's types may not read: they want the times in
//! `audit_metadata` as text, and a real tenant sent numbers wherever it had items. The SDK's types still check what is
//! sent, in the `.prepare` of each resource.

use scm_sdk::dlp::DlpClient;
use scm_sdk::{ErrorKind, RawRequest};
use serde::Serialize;
use serde_json::Value;

use super::page;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, More, Query};
use crate::sase::request;

/// One page of a list, with `filters` beside what each page needs.
pub(super) async fn list(
    dlp: &DlpClient,
    path: &'static str,
    query: &Query,
    number: u64,
    filters: Vec<(String, String)>,
) -> Result<(Vec<Value>, More), Failure> {
    let mut sent = vec![
        ("page".into(), number.to_string()),
        ("size".into(), query.size.to_string()),
    ];
    sent.extend(page::sorts().into_iter().map(|sort| ("sort".into(), sort)));
    sent.extend(filters);
    let mut answer = send(dlp, RawRequest::read(path).query(sent)).await?;
    let total = [&answer["totalElements"], &answer["total_elements"]];
    let total = total.into_iter().find_map(Value::as_u64);
    // Without its items, a page is no empty one.
    let Value::Array(items) = answer.get_mut("content").map_or(Value::Null, Value::take) else {
        return Err(scm_sdk::Error::new(ErrorKind::Decode).into());
    };
    let total = total.ok_or_else(|| {
        let why = "the service did not say how many items there are, so nobody knows whether the list is complete";
        Failure::Own(Error::Operational(why.into()))
    })?;
    Ok((items, More::Total(total)))
}

pub(super) async fn get(dlp: &DlpClient, path: &'static str, id: &str) -> Result<Value, Failure> {
    send(dlp, RawRequest::read(path).segment(id)?).await
}

pub(super) async fn create(
    dlp: &DlpClient,
    path: &'static str,
    body: impl Serialize,
) -> Result<Value, Failure> {
    send(dlp, request(dlp.client(), "POST", path, &body)?).await
}

pub(super) async fn replace(
    dlp: &DlpClient,
    path: &'static str,
    id: &str,
    body: impl Serialize,
) -> Result<Value, Failure> {
    let request = request(dlp.client(), "PUT", path, &body)?.segment(id)?;
    send(dlp, request).await
}

/// A JSON Merge Patch that makes `item` into `body`, as far as `fields` go.
pub(super) async fn patch(
    dlp: &DlpClient,
    path: &'static str,
    item: (&str, &Value),
    fields: &[&str],
    mut body: Value,
) -> Result<Value, Failure> {
    let (id, before) = item;
    for field in fields.iter().filter(|field| !before[**field].is_null()) {
        take_away(&before[*field], &mut body[*field]);
    }
    let kind = "application/merge-patch+json";
    let request = request(dlp.client(), "PATCH", path, &())?.segment(id)?;
    let request = request.body(body.to_string().into_bytes().into(), kind)?;
    send(dlp, request).await
}

/// Puts null into `after` for all that only `before` has.
fn take_away(before: &Value, after: &mut Value) {
    if let (Some(before), Some(after)) = (before.as_object(), after.as_object_mut()) {
        for (field, value) in before.iter().filter(|(_, value)| !value.is_null()) {
            take_away(value, after.entry(field.as_str()).or_insert(Value::Null));
        }
    }
}

pub(super) async fn send(dlp: &DlpClient, request: RawRequest) -> Result<Value, Failure> {
    let options = without_response_defaults()?;
    let answer = dlp.client().send_json(request, Some(&options)).await;
    answer.map_err(|error| Failure::of_dlp(error, "dlp."))
}
