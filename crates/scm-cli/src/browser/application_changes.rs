//! What a change of an application sends, and how it is compared with what the service has afterwards.

use serde_json::{Value, json};

use super::application_urls::{align_new, as_saved, known_urls, refuse_same};
use super::written::{align_ids, at_most, come_and_go};
use crate::error::Error;

/// The types that a tenant can make itself.
pub(super) const OWN_TYPES: &[&str] = &["custom", "private", "non-web", "localdesktopcustom"];
/// What can change in an application of the vendor.
const OF_CATALOG: &[&str] = &["classification", "tagIDs"];

const CUSTOM: &str = "custom";
const NON_WEB: &str = "non-web";
const GATEWAY: &str = "rdsGatewayHostname";
const BYPASS: &str = "bypassRdsGatewayForLocalAddresses";

/// The fields that only some types have, with these types.
const OF_TYPES: &[(&str, &[&str])] = &[
    ("urls", &["custom", "private"]),
    ("category", &["custom", "private", "localdesktopcustom"]),
    ("iconId", &["custom", "private"]),
    ("primaryUrl", &["private"]),
    ("cidrs", &["private"]),
    ("domainSuffix", &["private"]),
    ("routeToPrisma", &["private", "non-web"]),
    ("address", &["non-web"]),
    ("protocol", &["non-web"]),
    ("port", &["non-web"]),
    (GATEWAY, &["non-web"]),
    (BYPASS, &["non-web"]),
    ("executables", &["localdesktopcustom"]),
];

/// What a new application needs beside its name.
const NEEDED: &[(&str, &[&str])] = &[
    ("custom", &["urls"]),
    ("private", &["urls", "primaryUrl", "routeToPrisma"]),
    ("non-web", &["address", "protocol", "port"]),
    ("localdesktopcustom", &["executables"]),
];

fn kind(application: &Value) -> &str {
    application["type"].as_str().unwrap_or_default()
}

/// An unknown type counts as one of the vendor, so nothing is taken away by mistake.
fn is_of_catalog(application: &Value) -> bool {
    !OWN_TYPES.contains(&kind(application))
}

pub(super) fn refuse_catalog(application: &Value) -> Result<(), Error> {
    if !is_of_catalog(application) {
        return Ok(());
    }
    Err(Error::Operational(
        "this application is of the catalog of Palo Alto Networks, so it cannot be deleted; `update` can change its \
         classification and tags"
            .into(),
    ))
}

pub(super) fn check_export(application: &Value) -> Result<(), Error> {
    if !is_of_catalog(application) {
        return Ok(());
    }
    Err(Error::Operational(
        "nothing was exported: this application is of the catalog of Palo Alto Networks, and `import` could not take the \
         file; `get --output json` shows it"
            .into(),
    ))
}

/// The service makes the URL of a non-web application from its address.
pub(super) fn settle_export(application: &mut Value) {
    if kind(application) == NON_WEB
        && let Some(fields) = application.as_object_mut()
    {
        fields.remove("urls");
    }
}

pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if before.is_null() {
        // A file can be what `get` printed. A URL that somebody typed is refused below.
        if !given["id"].is_null() {
            settle_export(after);
        }
    } else {
        known_urls(before, after, kind(before) == CUSTOM);
        align_ids(before, after, "urls");
        align_ids(before, after, "cidrs");
        align_ids(before, after, "tagIDs");
        without_gateway(before, after, given)?;
    }
    let kind = kind(after).to_owned();
    let is_same = |field: &str| before[field] == after[field];
    if !before.is_null() && is_of_catalog(after) {
        let mut fields = after.as_object().into_iter().flat_map(|all| all.keys());
        let other = fields.find(|field| !OF_CATALOG.contains(&&***field) && !is_same(field));
        return other.map_or(Ok(()), |field| {
            Err(Error::Operational(format!(
                "`{field}` cannot be changed, because the application is of the catalog of Palo Alto Networks: only \
                 `classification` and `tagIDs` can"
            )))
        });
    }
    let mut fields = OF_TYPES.iter();
    let wrong = fields.find(|(field, kinds)| {
        !kinds.contains(&&*kind) && !is_nothing(&after[*field]) && !is_same(field)
    });
    wrong.map_or(Ok(()), |(field, _)| {
        Err(Error::Operational(format!(
            "an application of the type `{kind}` has no `{field}` that can be set"
        )))
    })
}

/// The service clears `bypassRdsGatewayForLocalAddresses` together with the gateway.
fn without_gateway(before: &Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let is_cleared = !before[GATEWAY].is_null() && after[GATEWAY].is_null();
    if !is_cleared || after[BYPASS] != true {
        return Ok(());
    }
    if given[BYPASS] == true {
        return Err(Error::Operational(format!(
            "`{BYPASS}` cannot be true without `{GATEWAY}`; leave it out or set it to false"
        )));
    }
    after[BYPASS] = Value::Null;
    Ok(())
}

fn is_nothing(value: &Value) -> bool {
    value.is_null() || value == "" || value.as_array().is_some_and(Vec::is_empty)
}

/// The comparison after a change. What the service brings into its own form is no fault.
pub(super) fn settle_after(before: &mut Value, asked: &mut Value, now: &mut Value) {
    for application in [&mut *before, &mut *asked, &mut *now] {
        settle_export(application);
        let urls = application.get_mut("urls").and_then(Value::as_array_mut);
        for entry in urls.into_iter().flatten() {
            if entry["url"].is_string() {
                *entry = entry["url"].take();
            }
        }
    }
    let is_custom = kind(asked) == CUSTOM;
    align_new(before, asked, now, is_custom);
    align_ids(asked, now, "cidrs");
    align_ids(asked, now, "tagIDs");
    let is_same = |one: &Value, other: &Value| {
        let texts = [one, other].map(|item| item["primaryUrl"].as_str());
        matches!(texts, [Some(one), Some(other)] if as_saved(one, false) == as_saved(other, false))
    };
    if is_same(asked, now) {
        now["primaryUrl"] = asked["primaryUrl"].clone();
    }
    let is_off = |item: &Value| item[BYPASS].is_null() || item[BYPASS] == false;
    if asked[GATEWAY].is_null() && is_off(asked) && is_off(now) {
        now[BYPASS] = asked[BYPASS].clone();
    }
}

/// What a request sends.
pub(super) fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let kind = kind(current.unwrap_or(body)).to_owned();
    at_most(body, "name", if kind == NON_WEB { 50 } else { 255 })?;
    at_most(body, "description", 2500)?;
    match current {
        None => new(body, &kind),
        Some(current) => change(body, current, &kind),
    }
}

fn new(body: &mut Value, kind: &str) -> Result<(), Error> {
    if let Some(fields) = body.as_object_mut() {
        // The service shows an icon that was removed as an empty text.
        fields.retain(|field, value| !value.is_null() && !(field == "iconId" && value == ""));
    }
    let mut needed = NEEDED.iter();
    let needed = needed
        .find(|(of, _)| *of == kind)
        .map(|(_, needed)| *needed);
    let mut needed = needed.into_iter().flatten();
    if let Some(field) = needed.find(|field| is_nothing(&body[**field])) {
        return Err(Error::Operational(format!(
            "`{field}` is required for an application of the type `{kind}`"
        )));
    }
    if !body["urls"].is_null() {
        body["urls"] = urls(body["urls"].take())?;
    }
    Ok(())
}

fn change(body: &mut Value, current: &Value, kind: &str) -> Result<(), Error> {
    body["type"] = kind.into();
    // The service clears it together with the gateway, and refuses a change that names both, whatever it says.
    if body.get(GATEWAY).is_some_and(Value::is_null)
        && let Some(fields) = body.as_object_mut()
    {
        fields.remove(BYPASS);
    }
    if body.get("urls").is_some() {
        if is_nothing(&body["urls"]) {
            return Err(Error::Operational(
                "`urls` must keep at least one URL".into(),
            ));
        }
        let (add, remove) = come_and_go(current, body, "urls");
        refuse_same(&add, &remove, kind == CUSTOM)?;
        // A whole list would say again whether each URL is strict, which the service does not show.
        body["urls"] = add_and_remove(urls(add.into())?, urls(remove.into())?);
    }
    if body.get("cidrs").is_some() {
        let (add, remove) = come_and_go(current, body, "cidrs");
        body["cidrs"] = add_and_remove(add.into(), remove.into());
    }
    Ok(())
}

fn add_and_remove(add: Value, remove: Value) -> Value {
    let mut changes = json!({"add": add, "remove": remove});
    if let Some(fields) = changes.as_object_mut() {
        fields.retain(|_, list| !is_nothing(list));
    }
    changes
}

/// URLs in the form that the service takes. A file can have it too.
fn urls(list: Value) -> Result<Value, Error> {
    let wrong = || {
        Error::Operational(
            "`urls` must be a list of texts, or of objects with `url` and `strict_mode`".into(),
        )
    };
    let Value::Array(list) = list else {
        return Err(wrong());
    };
    let of = |entry: Value| {
        if entry.is_string() {
            return Ok(json!({"url": entry}));
        }
        let fields = entry.as_object().ok_or_else(wrong)?;
        let fits = |(field, value): (&String, &Value)| match field.as_str() {
            "url" => value.is_string(),
            "strict_mode" => value.is_boolean(),
            _ => false,
        };
        if fields.contains_key("url") && fields.iter().all(fits) {
            Ok(entry)
        } else {
            Err(wrong())
        }
    };
    list.into_iter().map(of).collect()
}
