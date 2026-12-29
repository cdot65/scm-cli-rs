use scm_sdk::strata::objects::HttpServerProfileClient;
use serde_json::Value;

use crate::error::Error;
use crate::redact;
use crate::resource::{
    ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged, is_encrypted,
};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::shared::settle::{DROPPED, kept_secret, refuse_not_kept, refuse_untold};
use crate::tenant::Service;

/// Beside every command that takes a file.
macro_rules! no_description {
    () => {
        "The service keeps no `description` for an HTTP profile, so scm refuses one in a file."
    };
}

/// `username` and `password` of a server have no flag: the SDK and the service know them, and the vendor's specification
/// does not. `description` is here only to be refused: the service drops it, and older files can have it.
pub(super) fn http_profiles() -> Resource<HttpServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "http-profiles",
            one: "HTTP profile",
            about: "HTTP profiles for sending logs",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        HttpServerProfileClient::new,
    )
    .fields([
        Field::only_in_file("server").heading("Servers").required(),
        Field::boolean("tag-registration", "Whether to register tags on a match; a real tenant refused `true`"),
        Field::only_in_file("format")
            .heading("Formats")
            .only_if_there(),
        Field::only_in_file("description").only_if_there(),
    ])
    .untyped("/description")
    .address_at("/server/*/address")
    // It goes back only to where it came from: it is the address.
    .secret_unless("/server/*/address", WhenUnchanged::SendBack, |server, name| {
        let address = server[name].as_str();
        !address.is_some_and(redact::has_key_in_path)
    })
    // `refuse_lost` asks for one that the service does not show.
    .secret_unless(
        "/server/*/password",
        WhenUnchanged::SendBackEncrypted(&[
            "/address",
            "/port",
            "/protocol",
            "/tls_version",
            "/certificate_profile",
        ]),
        |server, name| server[name].is_null(),
    )
    // Each can have the key of a service that takes logs, and nobody can tell it from the rest.
    .secret_unless("/format/**", WhenUnchanged::Refuse, is_harmless)
    .settle(settle)
    .create_note(no_description!())
    .update_note(
        "The servers and the formats come from a file: use `replace` or `import`. If a format has a secret, `update` is \
         refused, and the file needs every secret of the formats for every change. What scm hides there counts as one, \
         such as a payload. Null for one says that it is to go, and null as the `value` of a header or a parameter takes \
         out the whole entry.",
    )
    .change_help(concat!(
        kept_secret!(),
        " That is only so for the password of a server, which goes by its name in a file. A new or renamed server, and \
         one with another address, port, protocol, `tls_version` or `certificate_profile`, needs its password, or null \
         where there is none. So does each server without one if another signs in.\n\n",
        "If a server signs in and the service shows neither its user name nor its password, scm cannot know: a change \
         without them in the file can lose them.\n\n",
        no_description!(),
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// What is in a format, or in one of its headers and parameters: only their names, and the value of a header that says
/// no more than a type.
fn is_harmless(holder: &Value, name: &str) -> bool {
    match name {
        "name" => true,
        "value" => holder["name"].as_str().is_some_and(|header| {
            ["accept", "content-type"].contains(&header.to_ascii_lowercase().as_str())
        }),
        _ => holder[name].is_null(),
    }
}

/// Takes out what null says is to go, and refuses a change that loses a secret.
fn settle(current: &mut Value, result: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_not_kept("description", DROPPED, current, result, given)?;
    if current.is_null() {
        let mut servers = given["server"].as_array().into_iter().flatten();
        // For a profile that is there already, the rule for its secrets asks for it.
        return if servers.any(|server| server["password"] == "") {
            Err(refuse_untold("server.*.password"))
        } else {
            Ok(())
        };
    }
    drop_nulls(&current["format"], result);
    if result == current {
        return Ok(());
    }
    refuse_lost(current, result, given)
}

/// The SDK takes no null for a type of log, nor for the value of a header or parameter. A null value of an entry that
/// the profile does not have is left for the SDK to refuse.
fn drop_nulls(current: &Value, result: &mut Value) {
    let Some(formats) = result.get_mut("format").and_then(Value::as_object_mut) else {
        return;
    };
    formats.retain(|_, format| !format.is_null());
    for (log, format) in formats {
        for list in ["headers", "params"] {
            let had = current[log][list].as_array();
            let is_there = |name: &Value| had.into_iter().flatten().any(|old| old["name"] == *name);
            if let Some(entries) = format.get_mut(list).and_then(Value::as_array_mut) {
                entries.retain(|entry| {
                    !(entry.get("value").is_some_and(Value::is_null) && is_there(&entry["name"]))
                });
            }
        }
    }
}

/// A server that signs in and a header without its value may have a secret that the service does not show.
fn refuse_lost(current: &Value, result: &Value, given: &Value) -> Result<(), Error> {
    let lost = |field: &str| {
        let none = if field.ends_with(".*.value") {
            "an empty text where there is none, or null where the whole entry is to go"
        } else {
            "null where there is none"
        };
        Err(Error::Operational(format!(
            "this change could lose `{field}`, a secret that the service does not give back or that the file leaves \
             out; use `import` or `replace` with a file that has it, or has {none}"
        )))
    };
    let mut servers = current["server"].as_array().into_iter().flatten();
    let signs_in =
        servers.any(|server| !(server["username"].is_null() && server["password"].is_null()));
    let count = result["server"].as_array().map_or(0, Vec::len);
    // What the profile has goes back only in its encrypted form.
    let is_untold = |index: usize| {
        let sent = result["server"][index]["password"].as_str();
        given["server"][index].get("password").is_none() && !sent.is_some_and(is_encrypted)
    };
    if signs_in && (0..count).any(is_untold) {
        return lost("server.*.password");
    }
    if let Some(field) = left_out(&current["format"], given.get("format"), "format") {
        return lost(&field);
    }
    // One that the profile did not have.
    for (log, format) in result["format"].as_object().into_iter().flatten() {
        for list in ["headers", "params"] {
            let mut entries = format[list].as_array().into_iter().flatten();
            if entries.any(|entry| entry.get("name").is_some() && entry.get("value").is_none()) {
                return lost(&format!("format.{log}.{list}.*.value"));
            }
        }
    }
    Ok(())
}

/// The first secret in `current`, a part of a format at `place`, about which the file says nothing: neither a value,
/// nor null for it or for what holds it. The entries of a list go by their names.
fn left_out(current: &Value, given: Option<&Value>, place: &str) -> Option<String> {
    if given.is_some_and(Value::is_null) {
        return None;
    }
    match current {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        Value::Object(fields) => fields
            .iter()
            .filter(|(name, _)| !is_harmless(current, name))
            .find_map(|(name, value)| {
                let given = given.and_then(|given| given.get(name));
                left_out(value, given, &format!("{place}.{name}"))
            }),
        Value::Array(entries) => {
            let place = format!("{place}.*");
            let given = given.and_then(Value::as_array);
            let mut left: Vec<&Value> = given.into_iter().flatten().collect();
            entries.iter().find_map(|entry| {
                let Some(name) = entry.get("name") else {
                    // Without a name, only the whole list can be compared.
                    return given.map_or_else(|| left_out(entry, None, &place), |_| None);
                };
                let same = left.iter().position(|other| other["name"] == *name);
                let same = same.map(|index| left.swap_remove(index));
                let is_unshown = entry["value"].is_null() && !is_harmless(entry, "value");
                if is_unshown && same.is_none_or(|same| same.get("value").is_none()) {
                    return Some(format!("{place}.value"));
                }
                left_out(entry, same, &place)
            })
        }
        _ => given.is_none().then(|| place.to_owned()),
    }
}
