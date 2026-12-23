//! `scm airs gateway configs`: how the AI Gateway routes, retries and caches, in one workspace.
//!
//! The service takes `config` as an object and returns it as a text with JSON in it. It is decoded where it is read,
//! and nothing else sees the text, because no secret in it would be hidden.

use std::collections::HashSet;

use clap::Command;
use scm_sdk::airs::gateway::AIGatewayWorkspaceScopedListOptions;
use scm_sdk::airs::gateway::models::{GatewayConfigCreateRequest, GatewayConfigUpdateRequest};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde::Serialize;
use serde_json::Value;

use super::{Gateway, HOST};
use crate::airs::{refuse_wrong, whole};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::output::Column;
use crate::redact::looks_random;
use crate::resource::{
    Failure, Field, IdForm, Identity, More, Names, Need, Resource, Shows, WhenUnchanged,
    WorkspaceForm, object_in,
};

const ONE: &str = "config";

/// What the service takes in a change.
const TAKEN: [&str; 4] = ["name", "config", "status", "workspace_id"];

/// What tells the versions of a config apart.
const VERSION: &[Column] = &[
    Column::new("Version ID", "/version_id"),
    Column::new("Name", "/name"),
    Column::new("Status", "/status"),
    Column::new("Created at", "/version_created_at"),
    Column::new("Owner ID", "/version_owner_id"),
];

pub(super) fn configs() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "configs",
            one: ONE,
            about: "Configs of the AI Gateway",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, |gateway, id| {
        gateway.in_workspace(&id)
    })
    .fields([
        Field::read_only("slug").in_list(),
        Field::only_in_file("status").in_list(),
        Field::read_only("is-default").in_list(),
        Field::only_in_file("config").required(),
        Field::read_only("version-id").heading("Version ID"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("updated-by").only_in_json(),
        Field::read_only("owner-id").only_in_json(),
        Field::read_only("workspace-id").only_in_json(),
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("format").only_in_json(),
        Field::read_only("type").only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    // A real value goes back. Nobody knows what becomes of one that is left out.
    .secret_unless("/config/**", WhenUnchanged::SendBack, is_harmless)
    // The SDK takes it only in a change.
    .untyped("/status")
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .create_note(
        "The file needs `config`, an object. `scm` checks only the parts of it that the \
         vendor's documents describe.",
    )
    .update_note(
        "This changes only the name. To change `config` or `status`, use `import` with a file \
         that has the name or the ID, and what should change.",
    )
    .change_note(
        "It is not proven that the service keeps what a change leaves out, so scm sends the \
         whole config back, with the secrets in it.",
    )
    .export_note(
        "What the file leaves out of `config` stays in a config that is there, null takes a \
         setting away, and a list takes the place of the whole list. What a config names, such \
         as a provider, has to exist in the workspace that it is imported to, and scm does not \
         look.",
    )
    .settle(settle)
    .prepare(prepare)
    .prepare_with(|gateway, body, current| {
        without_nulls(
            &mut body["config"],
            current.map_or(&Value::Null, |current| &current["config"]),
        )?;
        let schema = if current.is_some() {
            GatewayConfigUpdateRequest::SCHEMA
        } else {
            body["workspace_id"] = gateway.client.workspace_id().into();
            GatewayConfigCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    })
    .list_with_total(async |gateway, _| {
        let workspace = gateway.client.workspace_id();
        let workspace = workspace.ok_or_else(|| SdkError::new(ErrorKind::Configuration))?;
        let options = AIGatewayWorkspaceScopedListOptions::new(workspace);
        let configs = gateway.client.configs();
        let answer = configs
            .list(&options, Some(&without_response_defaults()?))
            .await?;
        let total = whole(answer.total)?;
        let received = answer.data.len() as u64;
        let has_more = answer.has_more.into_option() == Some(true);
        let items: Result<Vec<Value>, Error> = answer.data.iter().map(read).collect();
        let items = items.map_err(|_| SdkError::new(ErrorKind::Decode))?;
        let more = if total < received {
            More::Passed
        } else if has_more && total == received {
            More::Yes
        } else {
            More::Total(total)
        };
        Ok((items, more))
    })
    .get_checked(async |gateway, id| -> Result<Value, Failure> {
        let configs = gateway.client.configs();
        let config = configs
            .get(&id, Some(&without_response_defaults()?))
            .await?;
        let config = read(&config)?;
        let chosen = gateway.client.workspace_id().unwrap_or_default();
        let own = config["workspace_id"].as_str().unwrap_or_default();
        if !own.eq_ignore_ascii_case(chosen) {
            return Err(Failure::Own(Error::Operational(
                "the config with that ID belongs to another workspace than the one given".into(),
            )));
        }
        Ok(config)
    })
    .create(async |gateway, body: GatewayConfigCreateRequest| {
        let configs = gateway.client.configs();
        configs
            .create(&body, Some(&without_response_defaults()?))
            .await
    })
    .update(async |gateway, found, body: GatewayConfigUpdateRequest| {
        let configs = gateway.client.configs();
        configs
            .update(&found.id, &body, Some(&without_response_defaults()?))
            .await
    })
    .delete(async |gateway, found| gateway.client.configs().delete(&found.id, None).await)
    .delete_help(
        "An API key can have a config as its default, and a request can name one. The vendor \
         does not say whether the service then refuses the deletion, or what happens to them, \
         or what takes the place of the default config of a workspace.",
    )
    .delete_warning(async |_, found| {
        let is_default = matches!(found.item["is_default"].as_f64(), Some(number) if number != 0.0);
        let default = if is_default {
            "which is the default config of the workspace, "
        } else {
            ""
        };
        Ok(Some(format!(
            "{default}which API keys and requests may still use; nobody says what happens to \
             them then"
        )))
    })
    .action(
        Command::new("list-versions")
            .about("List every version of a config")
            .long_about(
                "List every version of a config. The order is that of the service, which is not \
             documented. An old version can still have the secrets that it had then, and they \
             are hidden like those of today.",
            ),
        Shows::Other(VERSION),
        async |gateway, found, _| versions(&gateway, &found.id).await,
    )
}

/// Every version of a config, or an error if some are missing: the call has no pages to ask for more.
async fn versions(gateway: &Gateway, id: &str) -> Result<Vec<Value>, Error> {
    let configs = gateway.client.configs();
    let defaults = without_response_defaults()?;
    let answer = configs.list_versions(id, Some(&defaults)).await?;
    let versions: Vec<Value> = answer.data.iter().map(read).collect::<Result<_, _>>()?;
    let ids = versions
        .iter()
        .map(|version| version["version_id"].as_str());
    let count = ids.collect::<HashSet<_>>().len() as u64;
    let total = whole(answer.total)?;
    let has_more = answer.has_more.into_option() == Some(true);
    if has_more || total != count {
        let more = if has_more {
            ", and says that there are more"
        } else {
            ""
        };
        return Err(Error::Operational(format!(
            "the list of versions is not complete: the service sent {count} different ones and announced \
             {total}{more}"
        )));
    }
    Ok(versions)
}

/// What was read, with `config` as an object.
fn read(config: &impl Serialize) -> Result<Value, Error> {
    let mut item = serde_json::to_value(config).map_err(|_| SdkError::new(ErrorKind::Decode))?;
    if let Some(fields) = item.as_object_mut() {
        // The vendor's documents have the config in `data` too, and nothing that is not elsewhere.
        fields.remove("data");
        fields.remove("success");
        if let Some(config) = fields.get_mut("config") {
            let decoded = config.as_str().and_then(object_in);
            *config = decoded.ok_or_else(|| {
                Error::Operational(
                    "the service sent a `config` that is not a JSON object, or one with the same field twice; scm \
                     does not show it, because it can have secrets in it"
                        .into(),
                )
            })?;
        }
    }
    Ok(item)
}

/// A config can have anything in it, at any depth, so only what is known to be harmless is shown. Whether a
/// `virtual_key` is a name or the key itself is in no document.
fn is_harmless(holder: &Value, name: &str) -> bool {
    // In a list, the name is a position. Only a text is harmless: an object can have a secret in it.
    let value = holder
        .get(name)
        .or_else(|| holder.get(name.parse::<usize>().ok()?));
    let text = value.and_then(Value::as_str);
    text.is_some_and(|text| {
        ["*", "**"].contains(&text)
            || ["mode", "model", "provider"].contains(&name)
            // The name of a target, and where a condition sends a request.
            || ["name", "default", "then"].contains(&name) && !looks_random(text)
    })
}

/// Null for what is not there changes nothing.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if !before.is_null() {
        let mut config = after["config"].clone();
        without_nulls(&mut config, &before["config"])?;
        if config == before["config"] {
            after["config"] = config;
        }
    }
    Ok(())
}

/// Takes the nulls out of a config that is sent, except those that it had `before`. A null stands for what was taken
/// away, and the service has it in no field that the vendor describes. One in a list is refused: nobody can tell
/// whether it is meant as an entry.
fn without_nulls(config: &mut Value, before: &Value) -> Result<(), Error> {
    match config {
        Value::Object(fields) => {
            fields.retain(|name, value| !value.is_null() || before.get(name) == Some(&Value::Null));
            for (name, value) in fields {
                without_nulls(value, &before[name])?;
            }
        }
        Value::Array(values) => {
            let known = before.as_array().map(Vec::as_slice).unwrap_or_default();
            for (index, value) in values.iter_mut().enumerate() {
                if known.contains(value) {
                    continue;
                }
                if value.is_null() {
                    return Err(Error::Operational(
                        "`config` has null in a list; a list takes the place of the whole list, so leave out what \
                         should not be in it"
                            .into(),
                    ));
                }
                without_nulls(value, &before[index])?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Completes the body of a change with what the config has. Only `create` has no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(
            "the definition of a config must be an object".into(),
        ));
    };
    if let Some(current) = current {
        for field in TAKEN {
            if let Some(now) = current.get(field).filter(|now| !now.is_null()) {
                fields.entry(field).or_insert_with(|| now.clone());
            }
        }
    } else if let Some(status) = fields.remove("status")
        && !status.is_null()
        && status != "active"
    {
        return Err(Error::Operational(
            "a new config cannot have this `status`: the service takes one only in a change; leave it out, and set it \
             with `import` afterwards"
                .into(),
        ));
    }
    if loses_digits(&body["config"]) {
        return Err(Error::Operational(
            "`config` has a number with more digits than scm can keep, so it would not be the same afterwards".into(),
        ));
    }
    Ok(())
}

/// A whole number beyond those that JSON values here keep exactly, which are the ones of `u64` and `i64`.
fn loses_digits(value: &Value) -> bool {
    const KEPT: std::ops::Range<f64> = -9_223_372_036_854_775_808.0..18_446_744_073_709_551_616.0;
    match value {
        Value::Number(number) => {
            // One that is just below the range is rounded to its start.
            let float = number.as_f64().filter(|_| number.is_f64());
            float.is_some_and(|float| float == KEPT.start || !KEPT.contains(&float))
        }
        Value::Array(values) => values.iter().any(loses_digits),
        Value::Object(fields) => fields.values().any(loses_digits),
        _ => false,
    }
}
