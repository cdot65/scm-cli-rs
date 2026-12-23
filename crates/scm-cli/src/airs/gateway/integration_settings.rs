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
    /// Where the secret is, by the vendor's documents.
    secret: &'static str,
    /// Where a tenant can have it instead, one in an object as `<object>/<name>`.
    elsewhere: &'static [&'static str],
    /// The settings that can be there in the place of the secret.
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
            elsewhere: &[],
            or: &[],
            is_for_new: false,
        }
    }

    pub(super) const fn also_at(self, elsewhere: &'static [&'static str]) -> Self {
        Self { elsewhere, ..self }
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

    /// Every place that the secret can have.
    fn places(&self) -> impl Iterator<Item = &'static str> {
        self.elsewhere.iter().copied().chain([self.secret])
    }

    /// The place that these settings have for the secret, whether it is there or not.
    fn place(&self, configurations: &Value) -> &'static str {
        let has_room = |place: &&str| match place.rsplit_once('/') {
            Some((object, _)) => configurations[object].is_object(),
            None => configurations.get(place).is_some(),
        };
        self.places().find(has_room).unwrap_or(self.secret)
    }

    /// The places in which a secret, or a null for it, counts. If `configurations` have an object for it, one beside
    /// the object counts only if the service has a place for it there too: it could drop any other.
    fn own_places(
        &self,
        configurations: &Value,
        current: &Value,
    ) -> impl Iterator<Item = &'static str> {
        let own = self.place(configurations);
        self.places().filter(move |place| {
            !own.contains('/') || *place == own || at(&current["configurations"], place).is_some()
        })
    }

    /// Whether the user has said with null that there is no secret. One that `current` has too is of the service:
    /// see [`settle`].
    fn is_denied(&self, configurations: &Value, current: &Value) -> bool {
        let is_null = |settings: &Value, place| at(settings, place).is_some_and(Value::is_null);
        let mut places = self.own_places(configurations, current);
        current.is_object()
            && places.any(|place| {
                is_null(configurations, place) && !is_null(&current["configurations"], place)
            })
    }

    /// Whether the secret, or what can be there in its place, is in `configurations`.
    fn is_there(&self, configurations: &Value, current: &Value) -> bool {
        let mut places = self.own_places(configurations, current);
        let mut or = self.or.iter().copied();
        let is_set = |place| !is_empty(at(configurations, place));
        places.any(is_set) || or.any(is_set)
    }
}

/// The setting at `<name>` or `<object>/<name>`.
fn at<'a>(configurations: &'a Value, place: &str) -> Option<&'a Value> {
    configurations.pointer(&format!("/{place}"))
}

pub(super) fn is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Object(fields)) => fields.is_empty(),
        _ => false,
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
/// that, `before` gets an empty text there, so that [`Settings::prepare`] can tell this null from one of the service.
pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    for integration in [&mut *before, &mut *after] {
        if let Some(fields) = integration.as_object_mut() {
            settle_tags(fields.entry("tags").or_insert(Value::Null));
        }
    }
    if before != after
        && let Some(settings) = before.get_mut("configurations")
    {
        mark_denied(settings, &given["configurations"]);
    }
    Ok(())
}

fn mark_denied(settings: &mut Value, given: &Value) {
    let (Some(settings), Some(given)) = (settings.as_object_mut(), given.as_object()) else {
        return;
    };
    for (name, value) in given {
        let Some(setting) = settings.get_mut(name) else {
            continue;
        };
        if value.is_null() && is_blank(setting) {
            *setting = "".into();
        } else {
            mark_denied(setting, value);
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
            // Only what leads to no second error.
            let or = match self.way_out(sign, body, current) {
                Some(way) => format!(", or null for it or {way} if there is none"),
                None => ", or null for it if there is none".to_owned(),
            };
            let secret = sign.place(&body["configurations"]).replace('/', ".");
            (secret, why, or)
        } else {
            return Ok(());
        };
        Err(Error::Operational(format!(
            "this change could lose `configurations.{secret}`: {why}, and nobody knows whether it keeps what a \
             change leaves out; use `update --file` or `import` with a file that has it{or}"
        )))
    }

    /// What else than null for the secret takes `sign` away, unless something would then still say that there is one:
    /// another way to sign in, or null for the object that has the ID. Another ID would need its secret too.
    fn way_out(&self, sign: &Sign, body: &Value, current: &Value) -> Option<String> {
        let (pointer, way) = if sign.value.is_some() {
            (sign.at, format!("another `{}`", sign.field()))
        } else {
            let (object, _) = sign.at.rsplit_once('/')?;
            let name = object.strip_prefix("/configurations/")?;
            (object, format!("for `configurations.{name}`"))
        };
        let mut without = body.clone();
        *without.pointer_mut(pointer)? = Value::Null;
        let is_enough = unshown(self.signs.iter(), &without, current).is_none();
        is_enough.then_some(way)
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
    signs.find(|sign| {
        let there = body.pointer(sign.at);
        let says_so = sign.value.map_or(!is_empty(there), |value| {
            there.and_then(Value::as_str) == Some(value)
        });
        let mut names = sign.places().chain(sign.or.iter().copied());
        says_so
            && !sign.is_denied(configurations, current)
            && !sign.is_there(configurations, current)
            && !names.any(|place| {
                let name = place.rsplit('/').next().unwrap_or(place);
                is_in_vault(body, |part| part == name)
            })
    })
}

/// The first header that the service names without its value, and that neither the user nor a vault has one for.
fn blank_header<'a>(body: &'a Value, current: &Value) -> Option<(&'static str, &'a str)> {
    ["custom_headers", "headers"]
        .into_iter()
        .find_map(|setting| {
            // Null is the word of the user, unless the service has it too: see `settle`.
            let was_blank = |name: &str, value: &Value| {
                let was = current["configurations"][setting].get(name);
                was.is_some_and(|was| is_blank(was) && (was.is_null() || !value.is_null()))
            };
            let headers = body["configurations"][setting].as_object();
            let mut names = headers.into_iter().flatten();
            let blank = names.find(|(name, value)| {
                let is_it = |part: &str| part.eq_ignore_ascii_case(name);
                is_blank(value) && was_blank(name, value) && !is_in_vault(body, is_it)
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
