//! What the profiles that decide about threats have in common: lists of objects with a name inside, which only a file
//! gives.

use serde_json::Value;

use crate::error::Error;
use crate::resource::spell_all;

/// How far the two kinds were tried, for a note that goes on after it with `concat!`.
macro_rules! threats_tried {
    () => {
        "On 2026-12-26, `create`, `get`, `delete` and `import` of a new profile worked with one real tenant. The service \
         refused every change that named the container in its body, and another name for a profile."
    };
}
pub(super) use threats_tried;

/// The keys of an `action`, of which it has one. The vendor's specification has no `default` for the rules of an
/// anti-spyware profile. That is for the service to refuse.
const ACTIONS: [&str; 8] = [
    "default",
    "allow",
    "alert",
    "drop",
    "reset_client",
    "reset_server",
    "reset_both",
    "block_ip",
];

pub(super) fn entries<'a>(item: &'a Value, list: &str) -> impl Iterator<Item = &'a Value> {
    item[list].as_array().into_iter().flatten()
}

/// For what the SDK insists on. It refuses these too, but does not say why.
pub(super) fn refuse_incomplete(item: &Value, list: &str, needed: &[&str]) -> Result<(), Error> {
    if entries(item, list).any(|entry| lacks(entry, needed)) {
        return Err(Error::Operational(format!(
            "each entry in `{list}` needs {}",
            spell_all(needed.iter().copied(), "and")
        )));
    }
    Ok(())
}

pub(super) fn lacks(object: &Value, needed: &[&str]) -> bool {
    needed.iter().any(|field| object[field].is_null())
}

/// Refuses an `action` that is not exactly one that `scm` knows, unless the profile has it already: the service could
/// ignore a misspelled one, and then a threat gets through that somebody wanted to block. An entry without an action
/// is right by the vendor's specification.
pub(super) fn refuse_unclear_actions(before: &Value, given: &Value) -> Result<(), Error> {
    for list in ["rules", "threat_exception"] {
        for entry in entries(given, list) {
            let action = &entry["action"];
            let is_there = || entries(before, list).any(|old| old["action"] == *action);
            if !action.is_null() && !is_clear(action) && !is_there() {
                return Err(Error::Operational(format!(
                    "each `action` in `{list}` needs exactly one of {}, such as `drop: {{}}`",
                    spell_all(ACTIONS, "or")
                )));
            }
        }
    }
    Ok(())
}

fn is_clear(action: &Value) -> bool {
    let mut kinds = action.as_object().into_iter().flatten();
    let (Some((kind, value)), None) = (kinds.next(), kinds.next()) else {
        return false;
    };
    value.is_object() && ACTIONS.contains(&kind.as_str())
}
