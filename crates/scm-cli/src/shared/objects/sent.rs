//! For items of which the service drops a field that it does not know, without an error, as a real tenant showed on
//! 2026-12-28. The SDK has such names for some fields, and the vendor's documents the right ones. So `scm` sends only
//! the fields that a description names, and says which one takes the place of a wrong one.

use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, spell_all};

/// The clients take no device.
pub(super) const CONTAINERS: &[ContainerKind] = &[ContainerKind::Folder, ContainerKind::Snippet];

/// What every item has beside the fields that a resource names.
const EVERY_ITEM: [&str; 4] = ["id", "name", "folder", "snippet"];

/// The fields of one kind of item.
pub(super) struct Sent {
    pub(super) fields: &'static [&'static str],
    /// The names that the service drops or refuses, and what takes the place of each, if anything does.
    pub(super) wrong: &'static [(&'static str, Option<&'static str>)],
}

impl Sent {
    fn has(&self, name: &str) -> bool {
        EVERY_ITEM.contains(&name) || self.fields.contains(&name)
    }

    /// The other fields of `item`. A null says that there is nothing.
    fn others<'i>(&self, item: &'i Value) -> Vec<&'i str> {
        let fields = item.as_object().into_iter().flatten();
        let others = fields.filter(|(name, value)| !value.is_null() && !self.has(name));
        others.map(|(name, _)| name.as_str()).collect()
    }

    /// For `.settle`: refuses to change an item that has another field already, also if the change would only take it
    /// out, because `scm` could not put it back. It first takes out what is null in both, so that it is no change and
    /// is not sent.
    pub(super) fn refuse_change(&self, before: &mut Value, after: &mut Value) -> Result<(), Error> {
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
            spell_all(others, "and")
        )))
    }

    /// For `.prepare`, which sees all that is sent: refuses every other field.
    pub(super) fn refuse_others(&self, body: &Value) -> Result<(), Error> {
        let others = self.others(body);
        if others.is_empty() {
            return Ok(());
        }
        let mut why = format!(
            "scm does not send {}, because the service refuses it or ignores it without an error",
            spell_all(others.iter().copied(), "and")
        );
        for (wrong, right) in self.wrong {
            if others.contains(wrong) {
                why += &match right {
                    Some(right) => format!("; use `{right}` in the place of `{wrong}`"),
                    None => format!("; nothing takes the place of `{wrong}`"),
                };
            }
        }
        Err(Error::Operational(why))
    }

    /// For the question of `delete`.
    pub(super) fn cannot_make_again(&self, item: &Value) -> Option<String> {
        let others = self.others(item);
        (!others.is_empty()).then(|| {
            format!(
                "which scm cannot make again with its {}",
                spell_all(others, "and")
            )
        })
    }
}
