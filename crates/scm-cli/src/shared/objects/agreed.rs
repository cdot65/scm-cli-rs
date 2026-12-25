//! For items whose fields the SDK and the vendor's specification name in different ways (C8 in the PRD). Nobody knows
//! which name the service takes, and it could ignore the wrong one without an error. So `scm` sends only the fields
//! that both have under one name.

use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, spell_all};

/// The clients take no device.
pub(super) const CONTAINERS: &[ContainerKind] = &[ContainerKind::Folder, ContainerKind::Snippet];

/// What every item has beside the fields that a resource names.
const EVERY_ITEM: [&str; 4] = ["id", "name", "folder", "snippet"];

/// The fields of `item` that are not among the `agreed` ones. A null says that there is nothing.
fn others<'i>(item: &'i Value, agreed: &[&str]) -> Vec<&'i str> {
    let fields = item.as_object().into_iter().flatten();
    let others = fields.filter(|(name, value)| !value.is_null() && !is_agreed(name, agreed));
    others.map(|(name, _)| name.as_str()).collect()
}

fn is_agreed(name: &str, agreed: &[&str]) -> bool {
    EVERY_ITEM.contains(&name) || agreed.contains(&name)
}

/// For `.settle`: refuses to change an item that has another field already, also if the change would only take it out,
/// because `scm` could not put it back. It first takes out the other fields that are null, so that they are no change
/// and are not sent.
pub(super) fn refuse_change(
    before: &mut Value,
    after: &mut Value,
    agreed: &[&str],
) -> Result<(), Error> {
    for item in [&mut *before, &mut *after] {
        if let Some(fields) = item.as_object_mut() {
            fields.retain(|name, value| !value.is_null() || is_agreed(name, agreed));
        }
    }
    let others = others(before, agreed);
    if before == after || others.is_empty() {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "the service has {} in this item, and scm changes no item with a field that the SDK and the vendor's documents \
         do not name in the same way, because the service could lose it without an error",
        spell_all(others, "and")
    )))
}

/// For `.prepare`, which sees all that is sent: refuses every other field.
pub(super) fn send_only(body: &Value, agreed: &[&str]) -> Result<(), Error> {
    let others = others(body, agreed);
    if others.is_empty() {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "scm does not send {}: only a field that the SDK and the vendor's documents name in the same way, because the \
         service could ignore another one without an error",
        spell_all(others, "and")
    )))
}

/// For the question of `delete`.
pub(super) fn cannot_make_again(item: &Value, agreed: &[&str]) -> Option<String> {
    let others = others(item, agreed);
    (!others.is_empty()).then(|| {
        format!(
            "which scm cannot make again with its {}",
            spell_all(others, "and")
        )
    })
}
