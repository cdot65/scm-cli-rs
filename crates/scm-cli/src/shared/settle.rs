//! What descriptions in several areas look at with [`Resource::settle`](crate::resource::Resource::settle).

use serde_json::Value;

use crate::error::Error;

/// Whether `holder` leaves the secret `name` out. Null says that there is none.
pub(crate) fn is_untold(holder: &Value, name: &str) -> bool {
    holder.get(name).is_none_or(|secret| secret == "")
}

/// The service may leave secrets out of its answers, and then an export lacks them. A copy of it in another folder
/// must not lose them without a word.
pub(crate) fn refuse_untold(at: &str) -> Error {
    Error::Operational(format!(
        "what is new here needs `{at}`, which an export can lack; put in the secret, or null where there is none"
    ))
}

/// For a text at the pointer `at` that is one of a few. Refuses one that is not `known`, unless the service has it
/// there already.
pub(super) fn settle_choice(
    at: &str,
    known: &[&str],
    before: &Value,
    given: &Value,
) -> Result<(), Error> {
    match given.pointer(at).and_then(Value::as_str) {
        Some(name) if !known.contains(&name) && before.pointer(at) != given.pointer(at) => {
            Err(Error::Operational(format!(
                "`{}` is `{name}`, which is not known; it needs one of `{}`",
                at.trim_start_matches('/').replace('/', "."),
                known.join("`, `")
            )))
        }
        _ => Ok(()),
    }
}
