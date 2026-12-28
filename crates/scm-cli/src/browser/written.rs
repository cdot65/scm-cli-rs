//! The service shows `{id, name}` where it takes only the ID. `scm` shows what it takes, so that a file can be what `get`
//! printed, and puts the names into a field of their own, which no change sends.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::error::Error;

/// Where the names are, by the ID that each belongs to. A person has the email address there, because that is what finds
/// one.
pub(super) const NAMES: &str = "names";

/// Puts the IDs in the place of the entries of the list at `pointer`. An entry in another form stays as it is.
pub(super) fn only_ids(item: &mut Value, pointer: &str) {
    let mut names = Vec::new();
    let list = item.pointer_mut(pointer).and_then(Value::as_array_mut);
    for entry in list.into_iter().flatten() {
        names.extend(only_id(entry));
    }
    add_names(item, names);
}

/// Moves the ID of the object at `from` to the field `to` beside it.
pub(super) fn id_beside(item: &mut Value, object: &str, from: &str, to: &str) {
    let fields = item.pointer_mut(object).and_then(Value::as_object_mut);
    let Some(fields) = fields.filter(|fields| !fields.contains_key(to)) else {
        return;
    };
    let mut id = fields.get(from).cloned().unwrap_or_default();
    if let Some(name) = only_id(&mut id) {
        fields.remove(from);
        fields.insert(to.to_owned(), id);
        add_names(item, vec![name]);
    }
}

/// Gives a field another name.
pub(super) fn rename(item: &mut Value, from: &str, to: &str) {
    let fields = item.as_object_mut();
    let fields = fields.filter(|fields| !fields.contains_key(to));
    if let Some(fields) = fields
        && let Some(value) = fields.remove(from)
    {
        fields.insert(to.to_owned(), value);
    }
}

/// Puts the ID in the place of `entry`, and returns both the ID and what it stands for.
fn only_id(entry: &mut Value) -> Option<(String, Value)> {
    let id = entry["id"].as_str()?.to_owned();
    let name = ["email", "name"].map(|field| &entry[field]);
    let name = name.into_iter().find(|name| name.is_string());
    let name = name.cloned().unwrap_or_default();
    *entry = id.as_str().into();
    Some((id, name))
}

fn add_names(item: &mut Value, names: Vec<(String, Value)>) {
    if names.is_empty() {
        return;
    }
    if item[NAMES].is_null() {
        item[NAMES] = json!({});
    }
    for (id, name) in names {
        item[NAMES][id] = name;
    }
}

/// What every change of the configuration says at its end.
pub(super) const IN_DRAFT: &str = "This is in the draft of the browser configuration. Users get it with `scm browser publish`, which publishes the whole draft.";

/// For the help of what can change the configuration, until it was tried.
macro_rules! in_draft {
    ($more:literal) => {
        concat!(
            $more,
            "\n\nA change goes into the draft of the browser configuration, which the whole tenant shares, and people get it with \
             `scm browser publish`."
        )
    };
}
pub(super) use in_draft;

/// Lets `item` have a list at `field`, for one that the service left out because it is empty.
pub(super) fn with_list(item: &mut Value, field: &str) {
    if item[field].is_null() {
        item[field] = json!([]);
    }
}

fn members(item: &Value, field: &str, form: impl Fn(&str) -> String) -> Option<BTreeSet<String>> {
    match &item[field] {
        Value::Null => Some(BTreeSet::new()),
        Value::Array(list) => {
            let texts = list
                .iter()
                .map(|entry| entry.as_str().or_else(|| entry["url"].as_str()));
            texts.map(|text| text.map(&form)).collect()
        }
        _ => None,
    }
}

/// Puts the list of `from` into `to`, if both have the same entries in some order. `form` gives the form in which two
/// that mean the same are equal.
pub(super) fn align(from: &Value, to: &mut Value, field: &str, form: impl Fn(&str) -> String) {
    let same = [from, &*to].map(|item| members(item, field, &form));
    if let [Some(one), Some(other)] = &same
        && one == other
        && let Some(fields) = to.as_object_mut()
    {
        match from.get(field) {
            Some(list) => fields.insert(field.to_owned(), list.clone()),
            None => fields.remove(field),
        };
    }
}

/// The same for IDs, which have only one form.
pub(super) fn align_ids(from: &Value, to: &mut Value, field: &str) {
    align(from, to, field, str::to_owned);
}

/// The entries of the list in `body` that `current` does not have, and those that it has and `body` does not.
pub(super) fn come_and_go(current: &Value, body: &Value, field: &str) -> (Vec<Value>, Vec<Value>) {
    let of = |item: &Value| item[field].as_array().cloned().unwrap_or_default();
    let (before, after) = (of(current), of(body));
    let only = |some: &[Value], others: &[Value]| {
        let some = some.iter().filter(|entry| !others.contains(entry));
        some.cloned().collect()
    };
    (only(&after, &before), only(&before, &after))
}

/// Fails if a text is longer than the vendor allows. The service would refuse it with an error that names no field.
pub(super) fn at_most(body: &Value, field: &str, most: usize) -> Result<(), Error> {
    let length = body[field].as_str().map_or(0, |text| text.chars().count());
    if length > most {
        return Err(Error::Operational(format!(
            "`{field}` can have at most {most} characters, and this one has {length}"
        )));
    }
    Ok(())
}
