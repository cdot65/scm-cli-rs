//! The rules for settings with which somebody signs in: `auth_settings` of the tenant, and `auth_config` of a secret
//! reference. A secret can be anywhere in them, also in a list, and the service can show it as a mask, as null, as an
//! empty text or not at all.

use serde_json::Value;

use crate::resource::guess::is_suspect;
use crate::resource::{has_mask, is_same};

/// What the service puts before the name of a setting whose value it masks.
const MASKED: &str = "masked_";

/// Whether there is no value: null, an empty text, or no field at all.
pub(super) fn is_nothing(value: Option<&Value>) -> bool {
    value.is_none_or(|value| value.is_null() || value == "")
}

/// Gives each value that the service masks under a name of its own, such as `masked_token`, its real name, however
/// deep it is.
pub(super) fn unmask_names(settings: &mut Value) {
    match settings {
        Value::Array(entries) => entries.iter_mut().for_each(unmask_names),
        Value::Object(fields) => {
            // A switch is no mask.
            let masked = fields.iter().filter(|(_, value)| !value.is_boolean());
            let masked = masked.filter_map(|(name, _)| name.strip_prefix(MASKED));
            let masked: Vec<String> = masked.map(str::to_owned).collect();
            for name in masked {
                let mask = fields.remove(&format!("{MASKED}{name}"));
                // Whatever the mask looks like, this is one that is never sent. Without one, there is no value.
                let mask = if is_nothing(mask.as_ref()) {
                    Value::Null
                } else {
                    "***".into()
                };
                let own = fields.entry(name).or_insert(Value::Null);
                if is_nothing(Some(own)) {
                    *own = mask;
                }
            }
            fields.values_mut().for_each(unmask_names);
        }
        _ => {}
    }
}

/// What each of these has under `name`.
fn below<'a>(values: &[&'a Value], name: &str) -> Vec<&'a Value> {
    values.iter().filter_map(|value| value.get(name)).collect()
}

/// The entries of all these lists. A file gives a list as a whole, so the place of an entry says nothing.
fn entries<'a>(values: &[&'a Value]) -> Vec<&'a Value> {
    let lists = values.iter().filter_map(|value| value.as_array());
    lists.flatten().collect()
}

/// Whether something that is `now` at `place` is not what was `wanted`. What the service adds to an object does not
/// count, and a mask says nothing. What is not there is a difference if the service showed something there `before`,
/// be it a mask, or if it is nothing that the service `may_hide`.
pub(super) fn is_other(
    place: &str,
    before: &[&Value],
    wanted: Option<&Value>,
    now: Option<&Value>,
    may_hide: fn(&str, &Value) -> bool,
) -> bool {
    if now.and_then(Value::as_str).is_some_and(has_mask) {
        return false;
    }
    let is_gone = is_nothing(now);
    match (wanted, now) {
        (Some(Value::Object(fields)), _)
            if !fields.is_empty() && (is_gone || now.is_some_and(Value::is_object)) =>
        {
            fields.iter().any(|(name, wanted)| {
                let now = now.and_then(|now| now.get(name));
                let place = format!("{place}/{}", escaped(name));
                is_other(&place, &below(before, name), Some(wanted), now, may_hide)
            })
        }
        (Some(Value::Array(list)), _)
            if !list.is_empty()
                && (is_gone || now.and_then(Value::as_array).map(Vec::len) == Some(list.len())) =>
        {
            let before = entries(before);
            let place = format!("{place}/*");
            list.iter().enumerate().any(|(index, wanted)| {
                let now = now.and_then(|now| now.get(index));
                is_other(&place, &before, Some(wanted), now, may_hide)
            })
        }
        (Some(wanted), _) if is_gone && !is_nothing(Some(wanted)) => {
            let was_shown = before.iter().any(|before| !is_nothing(Some(before)));
            was_shown || !may_hide(place, wanted)
        }
        _ => !is_same(wanted, now),
    }
}

/// The place of a secret, by its name, that the service shows as null or empty in `before`, and that would be sent
/// so or be missing `after` the change, although the file does not say what is there.
pub(super) fn untold_secret(
    place: &str,
    before: &[&Value],
    after: Option<&Value>,
    given: Option<&Value>,
) -> Option<String> {
    match after {
        Some(Value::Object(fields)) => {
            let old = before.iter().filter_map(|before| before.as_object());
            let mut names = fields.keys().chain(old.flat_map(|old| old.keys()));
            names.find_map(|name| {
                let given = given.and_then(|given| given.get(name));
                let place = format!("{place}/{}", escaped(name));
                untold_secret(&place, &below(before, name), fields.get(name), given)
            })
        }
        Some(Value::Array(list)) => {
            let before = entries(before);
            let place = format!("{place}/*");
            list.iter().enumerate().find_map(|(index, entry)| {
                let given = given.and_then(|given| given.get(index));
                // An entry of the file that is one of the old ones says all that the service shows of it.
                let is_told = given.is_some() && before.contains(&entry);
                let entry = (!is_told).then_some(entry)?;
                untold_secret(&place, &before, Some(entry), given)
            })
        }
        after => {
            let is_untold = given.is_none() && is_nothing(after);
            let mut before = before.iter();
            (is_untold && before.any(|before| hides_secret(place, before)))
                .then(|| place.to_owned())
        }
    }
}

/// Whether `value` is null or empty and has the name of a secret, or has such a field in it.
fn hides_secret(place: &str, value: &Value) -> bool {
    match value {
        Value::Object(fields) => {
            let mut fields = fields.iter();
            fields.any(|(name, value)| hides_secret(&format!("{place}/{}", escaped(name)), value))
        }
        Value::Array(list) => {
            let place = format!("{place}/*");
            list.iter().any(|value| hides_secret(&place, value))
        }
        value => is_nothing(Some(value)) && is_suspect(place),
    }
}

/// Takes out each field that [`hides_secret`], because null in a file is the word of the user. Returns whether
/// `value` itself has to go: a list does if one of its entries has to, because it is only ever given as a whole.
pub(super) fn drop_untold(place: &str, value: &mut Value) -> bool {
    match value {
        Value::Object(fields) => {
            fields.retain(|name, value| !drop_untold(&format!("{place}/{}", escaped(name)), value));
            false
        }
        Value::Array(list) => {
            let place = format!("{place}/*");
            list.iter_mut().any(|value| drop_untold(&place, value))
        }
        value => hides_secret(place, value),
    }
}

/// `name` as a part of a pointer.
fn escaped(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}
