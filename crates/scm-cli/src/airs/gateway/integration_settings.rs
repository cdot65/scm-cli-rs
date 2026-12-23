//! What `integrations` and `mcp-integrations` share: `configurations`, which can have secrets in it, the names of
//! secrets in a vault, and tags.
//!
//! No document says what the service returns in the place of a secret, or whether a change keeps what it leaves out.
//! So a change sends all that was read, and is refused if a secret could get lost.

use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::Value;

use crate::error::Error;
use crate::resource::has_mask;

/// What the service takes of a secret in a vault.
const MAPPING: [&str; 4] = [
    "target_field",
    "secret_reference_id",
    "secret_key",
    "value_format",
];

/// What is particular to one of the two.
pub(super) struct Settings {
    /// What one is called.
    pub(super) one: &'static str,
    /// What the service takes in a change and shows.
    pub(super) taken: &'static [&'static str],
    pub(super) signs: &'static [Sign],
}

/// What says that an integration signs in with a secret in `configurations`.
pub(super) struct Sign {
    /// The field that says so, and its value if only one does.
    at: &'static str,
    value: Option<&'static str>,
    secret: &'static str,
    /// The settings that can be there in the place of the secret, one in an object as `<object>/<name>`.
    or: &'static [&'static str],
    /// Whether a new integration needs the secret too.
    is_for_new: bool,
}

impl Sign {
    pub(super) const fn of(
        at: &'static str,
        value: Option<&'static str>,
        secret: &'static str,
    ) -> Self {
        Self {
            at,
            value,
            secret,
            or: &[],
            is_for_new: false,
        }
    }

    pub(super) const fn or(self, or: &'static [&'static str]) -> Self {
        Self { or, ..self }
    }

    pub(super) const fn also_for_new(self) -> Self {
        Self {
            is_for_new: true,
            ..self
        }
    }

    /// As a file has it.
    fn field(&self) -> String {
        self.at[1..].replace('/', ".")
    }
}

/// What was read, with `configurations` as an object: the SDK knows that it can be the text of one.
pub(super) fn read(integration: &impl Serialize) -> SdkResult<Value> {
    let item = serde_json::to_value(integration);
    let mut item = item.map_err(|_| SdkError::new(ErrorKind::Decode))?;
    if let Some(configurations) = item.get_mut("configurations")
        && let Some(text) = configurations.as_str()
    {
        let decoded = serde_json::from_str(text).ok();
        if let Some(decoded @ (Value::Object(_) | Value::Null)) = decoded {
            *configurations = decoded;
        } else if text.is_empty() {
            *configurations = Value::Null;
        }
        // Any other text stays, and is hidden.
    }
    if let Some(tags) = item.get_mut("tags") {
        settle_tags(tags);
    }
    Ok(item)
}

pub(super) fn has_parts(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// Null takes one tag away. The service has only texts there, and takes null for all of them.
///
/// Null for a setting that the service shows without a value says that there is none. If the change is more than
/// that, `before` loses the setting, so that [`Settings::prepare`] can tell this null from one of the service.
pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    for integration in [&mut *before, &mut *after] {
        if let Some(fields) = integration.as_object_mut() {
            settle_tags(fields.entry("tags").or_insert(Value::Null));
        }
    }
    if before != after
        && let Some(settings) = before.get_mut("configurations")
    {
        take_out_denied(settings, &given["configurations"]);
    }
    Ok(())
}

fn take_out_denied(settings: &mut Value, given: &Value) {
    let (Some(settings), Some(given)) = (settings.as_object_mut(), given.as_object()) else {
        return;
    };
    for (name, value) in given {
        if value.is_null() && settings.get(name).is_some_and(is_blank) {
            settings.remove(name);
        } else if let Some(setting) = settings.get_mut(name) {
            take_out_denied(setting, value);
        }
    }
}

/// Whether a setting is there without a value.
fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Object(fields) => fields.values().all(is_blank),
        _ => false,
    }
}

/// No tags are null, in whichever way that is said.
pub(super) fn settle_tags(tags: &mut Value) {
    if let Some(all) = tags.as_object_mut() {
        all.retain(|_, value| !value.is_null());
        if all.is_empty() {
            *tags = Value::Null;
        }
    }
}

impl Settings {
    /// Completes the body of a new integration, and that of a change with what the integration has. Only `create`
    /// has no `current`.
    pub(super) fn prepare(&self, body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
        let Some(fields) = body.as_object_mut() else {
            return Err(Error::Operational(format!(
                "the definition of an {} must be an object",
                self.one
            )));
        };
        let Some(current) = current else {
            // An export has null for what is not there, and the service takes it for few fields.
            fields.retain(|_, value| !value.is_null());
            let signs = self.signs.iter().filter(|sign| sign.is_for_new);
            let Some(sign) = unshown(signs, body, &Value::Null) else {
                return Ok(());
            };
            return Err(Error::Operational(format!(
                "`{}` says that there is a secret, and there is none; use `--file` with `configurations.{secret}` \
                 or `secret_mappings`",
                sign.field(),
                secret = sign.secret
            )));
        };
        for field in self.taken {
            // The service takes null for few of them, and it says nothing.
            if let Some(now) = current.get(field).filter(|now| !now.is_null())
                && !fields.contains_key(*field)
            {
                let mut now = now.clone();
                if *field == "secret_mappings" {
                    without_foreign_fields(&mut now);
                }
                fields.insert((*field).into(), now);
            }
        }
        if let Some(description @ Value::Null) = fields.get_mut("description") {
            *description = "".into();
        }
        let (secret, why, or) = if let Some(secret) = masked(body) {
            let why = "the service shows only a mask there".to_owned();
            (secret.to_owned(), why, String::new())
        } else if let Some((setting, name)) = blank_header(body, current) {
            let why = "the service names the header and shows no value".to_owned();
            let or = ", or null for it if there is none".to_owned();
            (format!("{setting}.{name}"), why, or)
        } else if let Some(sign) = unshown(self.signs.iter(), body, current) {
            let at = sign.field();
            let why =
                format!("`{at}` says that there is a secret, which the service does not show");
            let or = format!(", or null for it or another `{at}` if there is none");
            (sign.secret.to_owned(), why, or)
        } else {
            return Ok(());
        };
        Err(Error::Operational(format!(
            "this change could lose `configurations.{secret}`: {why}, and nobody knows whether it keeps what a \
             change leaves out; use `update --file` or `import` with a file that has it{or}"
        )))
    }
}

/// Whether a secret in a vault takes the place of one of these settings, or of a part of it such as one header.
fn is_in_vault(body: &Value, is_it: impl Fn(&str) -> bool) -> bool {
    let mut mappings = body["secret_mappings"].as_array().into_iter().flatten();
    mappings.any(|mapping| {
        let target = mapping["target_field"].as_str().unwrap_or_default();
        // Nobody says whether it starts with `configurations`.
        target.split(['.', '/']).any(&is_it)
    })
}

/// What says that an integration signs in with a secret that is nowhere in `body`.
fn unshown<'a>(
    mut signs: impl Iterator<Item = &'a Sign>,
    body: &Value,
    current: &Value,
) -> Option<&'a Sign> {
    let configurations = &body["configurations"];
    let is_empty = |value: Option<&Value>| match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Object(fields)) => fields.is_empty(),
        _ => false,
    };
    // Null that the service does not show is from the user, who knows that there is none.
    let is_denied = |secret: &str| {
        configurations.get(secret).is_some_and(Value::is_null)
            && current["configurations"].get(secret).is_none()
    };
    signs.find(|sign| {
        let there = body.pointer(sign.at);
        let says_so = sign.value.map_or(!is_empty(there), |value| {
            there.and_then(Value::as_str) == Some(value)
        });
        let there = |name: &str| configurations.pointer(&format!("/{name}"));
        let mut enough = std::iter::once(&sign.secret).chain(sign.or);
        says_so
            && !is_denied(sign.secret)
            && !enough.any(|name| !is_empty(there(name)) || is_in_vault(body, |part| part == *name))
    })
}

/// The first header that the service names without its value, and that neither the user nor a vault has one for.
fn blank_header<'a>(body: &'a Value, current: &Value) -> Option<(&'static str, &'a str)> {
    ["custom_headers", "headers"]
        .into_iter()
        .find_map(|setting| {
            let was_blank = |name: &str| {
                let was = current["configurations"][setting].get(name);
                was.is_some_and(is_blank)
            };
            let headers = body["configurations"][setting].as_object();
            let mut names = headers.into_iter().flatten();
            let blank = names.find(|(name, value)| {
                let is_it = |part: &str| part.eq_ignore_ascii_case(name);
                is_blank(value) && was_blank(name) && !is_in_vault(body, is_it)
            });
            blank.map(|(name, _)| (setting, name.as_str()))
        })
}

/// The service may add fields to what it was given, and takes none of them back.
fn without_foreign_fields(mappings: &mut Value) {
    let mappings = mappings.as_array_mut().into_iter().flatten();
    for mapping in mappings.filter_map(Value::as_object_mut) {
        mapping.retain(|name, _| MAPPING.contains(&name.as_str()));
    }
}

/// The first setting with a mask in it. That comes from the service, because one in a file was refused before.
/// The shared check would refuse it too, but could not name the setting.
fn masked(body: &Value) -> Option<&str> {
    // A text such as `*` is an ordinary value.
    let is_masked = |text: &str| text.chars().count() > 2 && has_mask(text);
    let mut settings = body["configurations"].as_object().into_iter().flatten();
    let setting = settings.find(|(_, value)| has_text(value, &is_masked));
    setting.map(|(name, _)| name.as_str())
}

fn has_text(value: &Value, fits: &impl Fn(&str) -> bool) -> bool {
    match value {
        Value::String(text) => fits(text),
        Value::Array(values) => values.iter().any(|value| has_text(value, fits)),
        Value::Object(fields) => fields.values().any(|value| has_text(value, fits)),
        _ => false,
    }
}
