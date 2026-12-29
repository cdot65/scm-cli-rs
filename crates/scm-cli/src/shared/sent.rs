//! For items of which the service drops a field that it does not know, without an error, as a real tenant showed on
//! 2026-12-28. The right names are those of the vendor's documents, but for a few that only the service showed. So `scm` sends only
//! the fields that a description names, and says which one takes the place of a wrong one.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::error::Error;
use crate::resource::spell_all;

/// What every item has beside the fields that a resource names. If it can live in a device, the resource names
/// `device`.
const EVERY_ITEM: [&str; 4] = ["id", "name", "folder", "snippet"];

/// The fields of one kind of item.
pub(crate) struct Sent {
    pub(crate) fields: &'static [&'static str],
    /// The fields of the objects at or in a field, by the name of that field. If it has other ones in another place, some
    /// names of the fields around it come before it, as in `set.ipv4`. The first that fits counts. What is not named
    /// here is sent as it is.
    pub(crate) inside: &'static [(&'static str, &'static [&'static str])],
    /// The names that the service drops or refuses, and what takes the place of each, if anything does.
    pub(crate) wrong: &'static [(&'static str, Option<&'static str>)],
}

impl Sent {
    fn has(&self, name: &str) -> bool {
        EVERY_ITEM.contains(&name) || self.fields.contains(&name)
    }

    /// The other fields of `item`, each with the names of those around it. A null says that there is nothing.
    fn others(&self, item: &Value) -> BTreeSet<String> {
        let mut others = BTreeSet::new();
        for (name, value) in item.as_object().into_iter().flatten() {
            if self.has(name) {
                self.others_inside(name, value, &mut others);
            } else if !value.is_null() {
                others.insert(name.clone());
            }
        }
        others
    }

    /// Adds the other fields in `value`, which is at `path`.
    fn others_inside(&self, path: &str, value: &Value, others: &mut BTreeSet<String>) {
        if let Value::Array(entries) = value {
            for entry in entries {
                self.others_inside(path, entry, others);
            }
        }
        let known = self.inside.iter().find(|(field, _)| {
            let before = path.strip_suffix(field);
            before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
        });
        for (name, value) in value.as_object().into_iter().flatten() {
            let path = format!("{path}.{name}");
            if known.is_none_or(|(_, known)| known.contains(&name.as_str())) {
                self.others_inside(&path, value, others);
            } else if !value.is_null() {
                others.insert(path);
            }
        }
    }

    /// For `.settle`: refuses to change an item that has another field already, also if the change would only take it
    /// out, because `scm` could not put it back. It first takes out what is null in both, so that it is no change and
    /// is not sent.
    pub(crate) fn refuse_change(&self, before: &mut Value, after: &mut Value) -> Result<(), Error> {
        let (old, new) = (before.clone(), after.clone());
        for item in [&mut *before, &mut *after] {
            if let Some(fields) = item.as_object_mut() {
                fields.retain(|name, value| {
                    let is_nothing = old[name].is_null() && new[name].is_null();
                    !is_nothing && (!value.is_null() || self.has(name))
                });
            }
        }
        let others = self.others(before);
        if before == after || others.is_empty() {
            return Ok(());
        }
        Err(Error::Operational(format!(
            "the service has {} in this item, and scm changes no item with a field that it does not send, because the \
             service could lose it without an error",
            spell_all(others.iter().map(String::as_str), "and")
        )))
    }

    /// For `.prepare`, which sees all that is sent: refuses every other field.
    pub(crate) fn refuse_others(&self, body: &Value) -> Result<(), Error> {
        let others = self.others(body);
        if others.is_empty() {
            return Ok(());
        }
        let mut why = format!(
            "scm does not send {}, because the service refuses it or ignores it without an error",
            spell_all(others.iter().map(String::as_str), "and")
        );
        for (wrong, right) in self.wrong {
            if others.contains(*wrong) {
                why += &match right {
                    Some(right) => format!("; use `{right}` in the place of `{wrong}`"),
                    None => format!("; nothing takes the place of `{wrong}`"),
                };
            }
        }
        Err(Error::Operational(why))
    }

    /// For the question of `delete`.
    pub(crate) fn cannot_make_again(&self, item: &Value) -> Option<String> {
        let others = self.others(item);
        (!others.is_empty()).then(|| {
            format!(
                "which scm cannot make again with its {}",
                spell_all(others.iter().map(String::as_str), "and")
            )
        })
    }
}

/// For `.prepare`: refuses anything but a list of objects at `at`, and anything but an object around it. The SDK's
/// error for another value does not name the field.
pub(crate) fn refuse_other_than_objects(body: &Value, at: &str) -> Result<(), Error> {
    let mut place = body;
    let mut is_right = true;
    for name in at.split('/').skip(1) {
        is_right &= place.is_object() || place.is_null();
        place = &place[name];
    }
    is_right &= match place {
        Value::Null => true,
        Value::Array(entries) => entries.iter().all(Value::is_object),
        _ => false,
    };
    if is_right {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "{} needs a list of objects",
        spell_all([at], "and")
    )))
}
