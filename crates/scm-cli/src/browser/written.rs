//! The service shows `{id, name}` where it takes only the ID. `scm` shows what it takes, so that a file can be what `get`
//! printed, and puts the names into a field of their own, which no change sends.

use serde_json::{Value, json};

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
