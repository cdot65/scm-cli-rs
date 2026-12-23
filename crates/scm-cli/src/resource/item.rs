//! Reads and changes parts of an item by JSON Pointer.

use serde_json::{Map, Value};

use crate::error::Error;
use crate::redact::HIDDEN;

/// What a text that is not [plain](is_plain) breaks.
pub(super) const PLAIN: &str =
    "must not be empty, start or end with a space, or have control characters";

/// Whether the SDK and the services take `text` where they need one.
pub(crate) fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.contains(char::is_control)
}

/// For [`Resource::prepare`](super::Resource::prepare), where nobody says whether the API keeps a field
/// that a change leaves out: gives `body` what the item, which is `one` such as `service account`, has
/// in the texts `kept`. An empty one is nothing to keep. Then refuses each text of `plain` that is not, because
/// the SDK would, but only with the request and without naming the field.
pub(crate) fn keep_texts(
    body: &mut Value,
    current: Option<&Value>,
    one: &str,
    kept: &[&str],
    plain: &[&str],
) -> Result<(), Error> {
    let Some(body) = body.as_object_mut() else {
        return Ok(());
    };
    for key in kept {
        let now = current.and_then(|current| current[key].as_str());
        let now = now.filter(|now| !now.is_empty() && !body.contains_key(*key));
        if let Some(now) = now {
            body.insert((*key).into(), now.into());
        }
        let text = body.get(*key).and_then(Value::as_str);
        if !plain.contains(key) || text.is_none_or(is_plain) {
            continue;
        }
        return Err(Error::Operational(match now {
            Some(_) => format!(
                "the `{key}` that the {one} has cannot be sent back, because it {PLAIN}; give a new \
                 one in the same change"
            ),
            None => format!("`{key}` {PLAIN}"),
        }));
    }
    Ok(())
}

/// The text at `pointer`. An ID may be a number.
pub(super) fn text(item: &Value, pointer: &str) -> Option<String> {
    match item.pointer(pointer) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

/// Every text and number in `value`, as texts.
pub(super) fn texts(value: &Value) -> Vec<String> {
    match value {
        Value::Array(list) => list.iter().flat_map(texts).collect(),
        Value::Object(fields) => fields.values().flat_map(texts).collect(),
        _ => text(value, "").into_iter().collect(),
    }
}

pub(super) fn is_set(item: &Value, pointer: &str) -> bool {
    item.pointer(pointer).is_some_and(|value| !value.is_null())
}

/// Sets the value at `pointer`, and makes the objects on the way that are missing.
pub(super) fn set(item: &mut Value, pointer: &str, value: Value) {
    let mut place = item;
    for key in pointer.split('/').skip(1) {
        if !place.is_object() {
            *place = Value::Object(Map::new());
        }
        // An index makes the key, with null as its value, if it is not there.
        place = &mut place[unescape(key)];
    }
    *place = value;
}

pub(super) fn remove(item: &mut Value, pointer: &str) {
    if let Some((parent, key)) = pointer.rsplit_once('/')
        && let Some(Value::Object(fields)) = item.pointer_mut(parent)
    {
        fields.remove(&unescape(key));
    }
}

/// The pointer of each value in `item` that `pattern` stands for. A `*` in it is every item of a list
/// and every field of an object. A text or a number in the place of either stands for itself, so that a secret
/// that comes in another form than expected is not missed.
/// A `**` at the end is every text below, however deep.
pub(super) fn find(item: &Value, pattern: &str) -> Vec<String> {
    let mut found = vec![(String::new(), item)];
    for part in pattern.split('/').skip(1) {
        let mut inner = Vec::new();
        for (pointer, value) in found {
            match (part, value) {
                ("**", value) => texts_below(value, &pointer, &mut inner),
                ("*", Value::Array(list)) => inner.extend(
                    list.iter()
                        .enumerate()
                        .map(|(index, value)| (format!("{pointer}/{index}"), value)),
                ),
                ("*", Value::Object(fields)) => {
                    inner.extend(fields.iter().map(|(key, value)| {
                        let key = key.replace('~', "~0").replace('/', "~1");
                        (format!("{pointer}/{key}"), value)
                    }));
                }
                ("*", Value::String(_) | Value::Number(_) | Value::Bool(_)) => {
                    inner.push((pointer, value));
                }
                _ => {
                    if let Some(value) = value.pointer(&format!("/{part}")) {
                        inner.push((format!("{pointer}/{part}"), value));
                    }
                }
            }
        }
        found = inner;
    }
    found.into_iter().map(|(pointer, _)| pointer).collect()
}

fn texts_below<'a>(value: &'a Value, pointer: &str, found: &mut Vec<(String, &'a Value)>) {
    // A `*` also stands for a plain value itself, which has nothing below it.
    if !value.is_array() && !value.is_object() {
        return;
    }
    for below in find(value, "/*") {
        match value.pointer(&below) {
            Some(text @ Value::String(_)) => found.push((format!("{pointer}{below}"), text)),
            Some(inner) => texts_below(inner, &format!("{pointer}{below}"), found),
            None => {}
        }
    }
}

/// `pointer` with `*` for each position in a list, because what is there can move.
pub(super) fn pattern(item: &Value, pointer: &str) -> String {
    let mut pattern = String::new();
    let mut place = Some(item);
    for key in pointer.split('/').skip(1) {
        let is_position = place.is_some_and(Value::is_array);
        pattern.push('/');
        pattern.push_str(if is_position { "*" } else { key });
        place = place.and_then(|place| place.pointer(&format!("/{key}")));
    }
    pattern
}

/// Puts `changes` into `item`: objects field by field, anything else as a whole.
pub(super) fn merge(item: &mut Value, changes: &Value) {
    match (item, changes) {
        (Value::Object(fields), Value::Object(changes)) => {
            for (key, change) in changes {
                match fields.get_mut(key) {
                    Some(field) => merge(field, change),
                    None => {
                        fields.insert(key.clone(), change.clone());
                    }
                }
            }
        }
        (item, changes) => *item = changes.clone(),
    }
}

/// Whether any text in `value` has the mark that `scm` shows instead of a secret.
pub(super) fn has_hidden(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains(HIDDEN),
        Value::Array(list) => list.iter().any(has_hidden),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| key.contains(HIDDEN) || has_hidden(value)),
        _ => false,
    }
}

pub(super) fn unescape(key: &str) -> String {
    key.replace("~1", "/").replace("~0", "~")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_star_stands_for_whatever_is_there() {
        let item = json!({"map": {"a": 1, "b/c": 2}, "list": [1, 2], "text": "x", "none": null});
        assert_eq!(find(&item, "/map/*"), ["/map/a", "/map/b~1c"]);
        assert_eq!(find(&item, "/list/*"), ["/list/0", "/list/1"]);
        assert_eq!(find(&item, "/text/*"), ["/text"]);
        assert!(find(&item, "/text/*/key").is_empty());
        assert!(find(&item, "/none/*").is_empty());
    }

    #[test]
    fn a_nested_field_can_be_set_and_removed() {
        let mut item = json!({"owner": null, "kept": 1});
        set(&mut item, "/owner/team", "web".into());
        set(&mut item, "/name", "a".into());
        assert_eq!(
            item,
            json!({"owner": {"team": "web"}, "kept": 1, "name": "a"})
        );
        remove(&mut item, "/owner/team");
        remove(&mut item, "/missing/field");
        assert_eq!(item, json!({"owner": {}, "kept": 1, "name": "a"}));
    }

    #[test]
    fn a_star_stands_for_every_item_and_every_field() {
        let item = json!({
            "servers": [{"key": "a"}, {"other": 1}, {"key": "b"}],
            "headers": {"x/y": {"value": "c"}, "~": {"value": "d"}},
        });
        assert_eq!(
            find(&item, "/servers/*/key"),
            ["/servers/0/key", "/servers/2/key"]
        );
        let headers = find(&item, "/headers/*/value");
        assert_eq!(headers, ["/headers/x~1y/value", "/headers/~0/value"]);
        for pointer in headers {
            assert!(item.pointer(&pointer).is_some());
        }
        assert_eq!(find(&item, "/missing/*/key"), Vec::<String>::new());
        let deep = json!({"a": {"b/c": ["x", {"d": "y"}, 1]}, "e": "z"});
        assert_eq!(find(&deep, "/a/**"), ["/a/b~1c/0", "/a/b~1c/1/d"]);
        assert_eq!(find(&deep, "/e/**"), Vec::<String>::new());
        assert_eq!(find(&json!({"a": 1}), "/a/**"), Vec::<String>::new());
    }

    #[test]
    fn a_position_in_a_list_becomes_a_star() {
        let item = json!({"a": [{"1": [2]}]});
        assert_eq!(pattern(&item, "/a/0/1/0"), "/a/*/1/*");
    }

    #[test]
    fn a_merge_changes_only_what_is_given() {
        let mut item = json!({"a": {"b": 1, "c": [1, 2]}, "d": 1, "e": 1});
        merge(
            &mut item,
            &json!({"a": {"c": [3]}, "d": null, "f": {"g": 1}}),
        );
        assert_eq!(
            item,
            json!({"a": {"b": 1, "c": [3]}, "d": null, "e": 1, "f": {"g": 1}})
        );
    }
}
