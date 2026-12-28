//! `scm dlp`: Enterprise DLP. The plan is `docs/dlp-and-browser/dlp.md`, and `live.md` next to it has what a real
//! tenant answered.

mod content;
mod data_patterns;
mod data_profiles;
mod dictionaries;
mod document_types;
mod edm_datasets;
mod endpoint_policies;
mod filtering_profiles;
mod incidents;
mod ocr;
mod page;
mod peripherals;
mod raw;
mod reports;

use std::path::Path;

use serde_json::Value;

use crate::error::Error;
use crate::resource::{Area, Failure, read_input};

/// What a user cannot change, in one text for both reasons.
const ONE_OF_OTHERS: &str = "one of Palo Alto Networks or of a parent tenant";
const SEVERAL_OF_OTHERS: &str = "ones of Palo Alto Networks or of a parent tenant";

/// The most bytes in one answer: a dictionary can have more keywords than the SDK reads by itself.
const LARGEST_ANSWER: usize = 32 << 20;

/// The most bytes that the SDK sends, without some for what a form has around its parts.
const LARGEST_UPLOAD: usize = (8 << 20) - 4096;

/// What `list` starts from.
const OWN_FIRST: &str =
    "`list --type custom` leaves out those of Palo Alto Networks, which can be most of the list.";

pub(crate) fn area() -> Area {
    Area::new("dlp", "Enterprise DLP")
        .resource(data_patterns::data_patterns())
        .resource(dictionaries::dictionaries())
        .resource(data_profiles::data_profiles())
        .resource(document_types::document_types())
        .resource(edm_datasets::edm_datasets())
        .resource(filtering_profiles::filtering_profiles())
        .resource(endpoint_policies::endpoint_policies())
        .resource(peripherals::peripherals())
        .resource(ocr::ocr())
        .resource(incidents::incidents())
        .resource(reports::reports())
}

/// The error of a `RawRequest`, which does not say for which service it was. `operation` is the name that the SDK has
/// for the same request. "Not found" stays as it is, for whoever looks for an item.
fn failed(error: scm_sdk::Error, operation: &'static str) -> Failure {
    if error.status() == Some(404) {
        return error.into();
    }
    Error::of_dlp(error, operation).into()
}

/// The lines of a text file that have something in them.
fn read_lines(path: &Path) -> Result<Vec<String>, Error> {
    let text = read_input(path)?;
    // A byte order mark is no part of the text.
    let lines = text.strip_prefix('\u{feff}').unwrap_or(&text).lines();
    let lines = lines.filter(|line| !line.trim().is_empty());
    Ok(lines.map(str::to_owned).collect())
}

/// Whether `item` belongs to somebody else. A type that is missing or not one of `own` counts as that.
fn is_of_others(item: &Value, own: &[&str]) -> bool {
    let kind = item["type"].as_str();
    item["is_parent_managed"] == true || kind.is_none_or(|kind| !own.contains(&kind))
}

/// Takes out what is null, at any depth. The service writes null for what is not set, and does not take it back in
/// a whole item.
fn without_nulls(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|_, value| !value.is_null());
            fields.values_mut().for_each(without_nulls);
        }
        Value::Array(list) => list.iter_mut().for_each(without_nulls),
        _ => {}
    }
}

/// Puts what the item has into a change that needs it although it stays as it is.
fn complete(body: &mut Value, current: &Value, fields: &[&str]) {
    let Some(body) = body.as_object_mut() else {
        return;
    };
    for field in fields {
        let now = current.get(*field).filter(|now| !now.is_null());
        if let Some(now) = now {
            body.entry(*field).or_insert_with(|| now.clone());
        }
    }
}

/// Whether there are only objects and lists with nothing in them, at any depth.
fn says_nothing(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().all(says_nothing),
        Value::Array(list) => list.iter().all(says_nothing),
        _ => value.is_null(),
    }
}
