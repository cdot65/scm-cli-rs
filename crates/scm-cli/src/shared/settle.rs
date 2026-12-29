//! What descriptions in several areas look at with [`Resource::settle`](crate::resource::Resource::settle).

use serde_json::Value;

use crate::error::Error;

/// The help of each change of an item with a secret that goes back encrypted
/// ([`WhenUnchanged::SendBackEncrypted`](crate::resource::WhenUnchanged::SendBackEncrypted)), for a note that goes on
/// with `concat!`.
macro_rules! kept_secret {
    () => {
        "If nothing is said of a secret, scm sends back the encrypted text that the service shows for it, which begins \
         with `-AQ==`. One real tenant kept the secret then, but nobody has checked a sign-in with a real server after \
         a push. If the service shows anything else, the change needs the secret again."
    };
}
pub(crate) use kept_secret;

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

/// Refuses the `field` of an item that the SDK has and the service does not keep, for the reason `why`, unless the
/// service has the same there already. Null asks for nothing, so it is taken out of `result`.
pub(crate) fn refuse_not_kept(
    field: &str,
    why: &str,
    before: &Value,
    result: &mut Value,
    given: &Value,
) -> Result<(), Error> {
    match given.get(field) {
        Some(Value::Null) => {
            if let Some(fields) = result.as_object_mut() {
                fields.remove(field);
            }
            Ok(())
        }
        Some(value) if before.get(field) != Some(value) => Err(Error::Operational(format!(
            "`{field}` cannot be set: {why}; take it out of the file"
        ))),
        _ => Ok(()),
    }
}

/// Why nobody can set a `description` that the vendor's specification does not have.
pub(crate) const DROPPED: &str = "the service drops it without an error";

/// For a text at the pointer `at` that is one of a few. Refuses one that is not `known`, unless the service has it
/// there already.
pub(crate) fn settle_choice(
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

/// Refuses what a file has in the object at the pointer `at` that is none of the `known` fields, such as a typo, unless
/// the service has the same there. Null takes a field away. Something else in place of the object is refused too.
pub(crate) fn refuse_unknown(
    at: &str,
    known: &[&str],
    before: &Value,
    given: &Value,
) -> Result<(), Error> {
    let there = before.pointer(at);
    refuse_other_shape(at, Value::is_object, "an object", there, given.pointer(at))?;
    let fields = given.pointer(at).and_then(Value::as_object);
    let unknown = fields.into_iter().flatten().find(|(name, value)| {
        let is_there = there.and_then(|there| there.get(name.as_str())) == Some(*value);
        !known.contains(&name.as_str()) && !value.is_null() && !is_there
    });
    match unknown {
        Some((name, _)) => Err(Error::Operational(format!(
            "`{}.{name}` is not known; it can have `{}`",
            at.trim_start_matches('/').replace('/', "."),
            known.join("`, `")
        ))),
        None => Ok(()),
    }
}

/// Refuses a value at the pointer `at` that is not of the shape `what`, unless it is null or the service has it there.
pub(crate) fn refuse_other_shape(
    at: &str,
    is_right: fn(&Value) -> bool,
    what: &str,
    there: Option<&Value>,
    given: Option<&Value>,
) -> Result<(), Error> {
    match given {
        Some(value) if !value.is_null() && given != there && !is_right(value) => {
            Err(Error::Operational(format!(
                "`{}` must be {what}",
                at.trim_start_matches('/').replace('/', ".")
            )))
        }
        _ => Ok(()),
    }
}

/// Refuses an object whose key says which of several it is, if it has two of them or one that is not `known`. For the
/// entries of a list, which a [`Field`](crate::resource::Field) cannot name. `place` is what the error calls it.
pub(super) fn refuse_kinds(place: &str, known: &[&str], object: &Value) -> Result<(), Error> {
    let kinds = object.as_object().into_iter().flatten();
    let kinds: Vec<&String> = kinds
        .filter(|(_, value)| !value.is_null())
        .map(|(kind, _)| kind)
        .collect();
    let all = known.join("`, `");
    if let Some(kind) = kinds.iter().find(|kind| !known.contains(&kind.as_str())) {
        return Err(Error::Operational(format!(
            "`{place}.{kind}` is not known; it needs at most one of `{all}`"
        )));
    }
    if kinds.len() > 1 {
        return Err(Error::Operational(format!(
            "`{place}` needs at most one of `{all}`"
        )));
    }
    Ok(())
}
