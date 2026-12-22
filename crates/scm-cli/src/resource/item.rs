//! Reads and changes parts of an item by JSON Pointer.

use serde_json::{Map, Value};

use crate::redact::HIDDEN;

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
/// and every field of an object.
pub(super) fn find(item: &Value, pattern: &str) -> Vec<String> {
    let mut found = vec![(String::new(), item)];
    for part in pattern.split('/').skip(1) {
        let mut inner = Vec::new();
        for (pointer, value) in found {
            match (part, value) {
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

fn unescape(key: &str) -> String {
    key.replace("~1", "/").replace("~0", "~")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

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
