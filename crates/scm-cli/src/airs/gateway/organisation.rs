//! `scm airs gateway organisation`: the tenant as the AI Gateway knows it. Only its name can change.
//!
//! The vendor's documents do not have these calls. What is known of them is the SDK's, and no change was tried.

use scm_sdk::ErrorKind;
use scm_sdk::airs::gateway::models::GatewayOrganisationUpdateRequest;
use serde_json::{Map, Value};

use super::{Gateway, HOST, or_raw, read_of, refuse_failed_change, telemetry};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, Names, Resource, is_same};

const ONE: &str = "organisation";
const PATH: &str = "/organisations";

/// What only the second request has. If the service refuses that, none of it is there, not even as null.
const INFO: [&str; 3] = ["settings", "benefits", "subscription"];

/// What the service counts or sets by itself. A file can have an older value of it, as an export has.
const COUNTED: [&str; 6] = [
    "object",
    "created_at",
    "last_updated_at",
    "is_first_generation_done",
    "benefits",
    "subscription",
];

pub(super) fn organisation() -> Resource<Gateway, ()> {
    Resource::singleton(
        Names {
            name: "organisation",
            one: ONE,
            about: "The tenant as the AI Gateway knows it",
        },
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::text("name", "").required(),
        Field::read_only("id").heading("ID"),
        Field::read_only("subscription").only_in_json().must_stay(),
        Field::read_only("subscription-type")
            .at("/subscription/type")
            .heading("Subscription"),
        Field::read_only("disable-portkey-gateway").must_stay(),
        Field::read_only("is-first-generation-done")
            .only_in_json()
            .must_stay(),
        Field::read_only("benefits").only_in_json().must_stay(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("object").only_in_json(),
    ])
    // Its `settings` too: the SDK says that they are secret, all of them.
    .hides_unknown_fields()
    .answers_with_receipt()
    .update_from_file()
    .settle(settle)
    .settle_after(settle_after)
    .prepare_with(|_, body, _| refuse_wrong(GatewayOrganisationUpdateRequest::SCHEMA, ONE, body))
    .help_note(
        "The fields come from two requests. If the service refuses the second one, such as for want of access, those \
         that only it has are missing, such as `subscription`. scm never shows the `settings` of the organisation, \
         because they can have secrets.",
    )
    .change_note(
        "scm can change only the name. It is not proven that the service keeps what a change leaves out, so scm looks \
         afterwards whether everything else is as before, as far as the service shows it.",
    )
    .export_note(
        "Of an organisation, only `name` can be imported again. The file has neither its `settings` nor fields that \
         scm does not know.",
    )
    .get_checked(async |gateway, ()| read(&gateway).await)
    .update_checked(async |gateway, (), body: GatewayOrganisationUpdateRequest| {
        let options = without_response_defaults()?;
        let organisations = gateway.client.organisations();
        refuse_failed_change(organisations.update_self(&body, Some(&options)).await?)
    })
}

/// What the first request has, and what only the second one adds.
async fn read(gateway: &Gateway) -> Result<Value, Failure> {
    let organisations = gateway.client.organisations();
    let options = without_response_defaults()?;
    let answer = organisations.get_self(Some(&options)).await;
    let answer = or_raw(organisations.client(), answer, read_of(PATH, &["self"])?).await?;
    let mut item = unwrapped(answer)?;
    let info = organisations
        .get_info(&gateway.tsg_id, Some(&options))
        .await;
    let segments = [gateway.tsg_id.as_str(), "info"];
    match or_raw(organisations.client(), info, read_of(PATH, &segments)?).await {
        // Something else than an object, or one that says that it failed, is no answer to this.
        Ok(info) => {
            let Ok(info) = unwrapped(info) else {
                return Ok(item.into());
            };
            let missing = INFO.map(|name| (name.to_owned(), Value::Null));
            for (name, value) in info.into_iter().chain(missing) {
                let own = item.entry(name).or_insert(Value::Null);
                if own.is_null() {
                    *own = value;
                }
            }
        }
        // Without access to this, the first answer counts alone. After another failure, nobody knows what is missing.
        Err(error)
            if matches!(error.status(), Some(403 | 404)) || error.kind() == ErrorKind::Decode => {}
        Err(error) => return Err(error.into()),
    }
    Ok(item.into())
}

/// What is in the `data` of an answer. A real tenant may send it without that.
pub(super) fn unwrapped(mut answer: Value) -> Result<Map<String, Value>, Failure> {
    if answer["success"] == false {
        return Err(telemetry::failed().into());
    }
    let is_wrapped = answer.get("data").is_some();
    let inner = if is_wrapped {
        answer["data"].take()
    } else {
        answer
    };
    match inner {
        Value::Object(mut fields) if is_wrapped || !fields.is_empty() => {
            fields.remove("success");
            Ok(fields)
        }
        _ => Err(scm_sdk::Error::new(ErrorKind::Decode).into()),
    }
}

/// Fails if a file has a field that no request takes and that is not what is there. `known` can change, and `counted`
/// says nothing. The name of a strange field could be a secret in the wrong place.
pub(super) fn refuse_unknown(
    before: &Value,
    given: &Value,
    known: &[&str],
    counted: &[&str],
) -> Result<(), Error> {
    let mut fields = given.as_object().into_iter().flatten();
    let other = fields.find(|(name, value)| {
        let name = name.as_str();
        !known.contains(&name)
            && !counted.contains(&name)
            && !is_same(before.get(name), Some(value))
    });
    let Some((name, _)) = other else {
        return Ok(());
    };
    let known: Vec<String> = known.iter().map(|name| format!("`{name}`")).collect();
    let what = match before.get(name) {
        Some(_) => format!("another `{name}` than the service"),
        None => "a field that the service does not show".into(),
    };
    Err(Error::Operational(format!(
        "the file has {what}, but scm can change only {}; remove the field",
        known.join(", ")
    )))
}

/// Marks each field that scm hides because it does not know it, if it is not what it was. What is hidden would else
/// look the same. A time says nothing.
pub(super) fn mark_changes(before: &Value, now: &mut Value, known: &[&str]) {
    let Some(now) = now.as_object_mut() else {
        return;
    };
    // What the service adds by itself is no loss.
    now.retain(|name, _| known.contains(&name.as_str()) || !before[name.as_str()].is_null());
    for (name, value) in before.as_object().into_iter().flatten() {
        let is_time = name.ends_with("_at");
        if known.contains(&name.as_str()) || value.is_null() {
            continue;
        }
        if is_time {
            now.insert(name.clone(), value.clone());
        } else if !is_same(Some(value), now.get(name)) {
            now.remove(name);
        }
    }
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    let is_other =
        given["id"].is_string() && before["id"].is_string() && given["id"] != before["id"];
    if is_other {
        return Err(Error::Operational(
            "the file has another `id`: it is for another organisation; remove the field to use its name here".into(),
        ));
    }
    refuse_unknown(before, given, &["name"], &COUNTED)
}

fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    let has_info = |item: &Value| INFO.iter().all(|name| item.get(*name).is_some());
    if has_info(before) != has_info(now) {
        // The second request was refused once, and nobody can tell what it would have said.
        let both = before.as_object().into_iter().flatten();
        let both = both.filter(|(name, value)| !value.is_null() && !now[name.as_str()].is_null());
        let both: Vec<String> = both.map(|(name, _)| name.clone()).collect();
        for item in [&mut *before, &mut *result, &mut *now] {
            if let Some(fields) = item.as_object_mut() {
                fields.retain(|name, _| name == "name" || both.contains(name));
            }
        }
    }
    for item in [&mut *before, &mut *now] {
        if let Some(settings) = item["settings"].as_object_mut() {
            // The service counts by itself.
            settings.retain(|name, _| !name.ends_with("_count"));
        }
    }
    let known = ["name", "id", "disable_portkey_gateway"];
    let known: Vec<&str> = known.into_iter().chain(COUNTED).collect();
    mark_changes(before, now, &known);
}
