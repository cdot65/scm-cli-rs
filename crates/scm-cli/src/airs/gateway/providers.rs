//! `scm airs gateway providers`: the use of an integration in one workspace, with limits of its own.
//!
//! The service returns the limits in another form than it takes: `rate_limits` is a list, and a change has room for
//! one. They are read in the form of a change, and a provider that has several is never changed.

use scm_sdk::airs::gateway::AIGatewayWorkspaceScopedListOptions;
use scm_sdk::airs::gateway::models::{GatewayProviderCreateRequest, GatewayProviderUpdateRequest};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use super::integration_workspaces::{NEXT_RESET, REPORTED_OF_LIMIT};
use super::integrations::integrations;
use super::{Gateway, HOST, or_raw};
use crate::airs::{refuse_wrong, whole};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{
    Failure, Field, IdForm, Identity, More, Names, Need, Resource, WhenUnchanged, WorkspaceForm,
    is_same,
};

const ONE: &str = "provider";

/// What the service takes in a change. `reset_usage` is an order and none of them.
const TAKEN: [&str; 5] = ["name", "note", "usage_limits", "rate_limits", "expires_at"];

/// Each limit, and what the service takes of it.
const LIMITS: [(&str, &[&str]); 2] = [
    (
        "usage_limits",
        &[
            "type",
            "credit_limit",
            "alert_threshold",
            "periodic_reset",
            "periodic_reset_days",
            NEXT_RESET,
        ],
    ),
    ("rate_limits", &["type", "unit", "value"]),
];

/// The parts of a limit for which the service takes no null.
const NEVER_NULL: [&str; 5] = ["type", "credit_limit", "alert_threshold", "unit", "value"];

const PARTS_OF_MAPPING: [&str; 4] = [
    "target_field",
    "secret_reference_id",
    "secret_key",
    "value_format",
];

/// What the service has of the credentials. No call takes any of it.
const CREDENTIALS: [&str; 4] = ["key", "model_config", "credentials", "configurations"];

pub(super) fn providers() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "providers",
            one: ONE,
            about: "Providers",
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
        Field::text("slug", "A short word for it, which cannot change later")
            .required()
            .only_on_create()
            .in_list(),
        Field::text(
            "integration",
            "Name, ID or slug of the integration, as `integrations list` shows it",
        )
        .at("/integration_id")
        .heading("Integration ID")
        .required()
        .only_on_create()
        .in_list(),
        Field::text("note", "What it is for; an empty text removes it"),
        Field::text(
            "expires-at",
            "When it stops working, such as 2027-01-31T00:00:00Z; an empty text removes it",
        ),
        Field::only_in_file("usage-limits"),
        Field::only_in_file("rate-limits"),
        Field::only_in_file("ai-provider-id")
            .heading("AI provider ID")
            .only_on_create()
            .only_if_there(),
        Field::read_only("status").in_list(),
        Field::read_only("ai-provider-name").heading("AI provider name"),
        Field::read_only("masked-api-key").heading("Masked API key"),
        Field::read_only("created-at"),
        Field::read_only("last-reset-at"),
        Field::read_only("workspace-id").only_in_json(),
        Field::read_only("tags").only_in_json().must_stay(),
        Field::read_only("secret-mappings")
            .only_in_json()
            .must_stay(),
        Field::read_only("object").only_in_json(),
    ])
    .refers_to("/integration_id", integrations())
    .takes_from_reference("/integration_id", "/ai_provider_id")
    .public_at("/masked_api_key")
    // Its name in the vault.
    .public_at("/secret_mappings/*/secret_key")
    .fingerprint("/key", "/masked_api_key")
    .hides_unknown_fields()
    .hides_unknown_parts("/secret_mappings".into(), PARTS_OF_MAPPING)
    .id_needs_no_list()
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file();
    let resource = LIMITS
        .into_iter()
        .fold(resource, |resource, (name, taken)| {
            let known = taken.iter().chain(&REPORTED_OF_LIMIT).copied();
            resource.hides_unknown_parts(format!("/{name}"), known)
        });
    let resource = ["/key", "/model_config", "/credentials", "/configurations"]
        .into_iter()
        .fold(resource, |resource, pointer| {
            // An empty one shows after a change that the service has lost it.
            resource.secret_unless(pointer, WhenUnchanged::LeaveOut, |item, name| {
                is_empty(&item[name])
            })
        });
    with_calls(with_notes(resource))
        .settle(settle)
        .settle_after(settle_after)
        .settle_export(settle_export)
        .prepare(prepare)
        .prepare_with(|gateway, body, current| {
            let schema = if current.is_some() {
                GatewayProviderUpdateRequest::SCHEMA
            } else {
                body["workspace_id"] = gateway.client.workspace_id().into();
                GatewayProviderCreateRequest::SCHEMA
            };
            refuse_wrong(schema, ONE, body)
        })
}

fn with_notes(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .create_note(
            "The workspace needs access to the integration, which `integrations list-workspaces` shows. The AI \
             provider and the credentials are those of the integration. `usage_limits` and `rate_limits` need \
             `--file`.",
        )
        .update_note(
            "In the file, `usage_limits: null` or `rate_limits: null` takes the limit away. What the file leaves out \
             stays, also inside a limit. A provider with several limits of one kind cannot be changed, because the \
             service takes only one.",
        )
        .change_note(
            "scm sends back the limits, the note and the expiry that a change does not name. It cannot send the \
             credentials, and it is not proven that the service keeps them: scm looks at `masked_api_key`, and at \
             whether the others are still there, before and after, and fails if that is not the same.",
        )
        .export_note(
            "An export has no credentials, because those of the integration are used, and no \
             `next_usage_reset_at`, which moves on by itself. It also leaves out what scm does not know, such as a \
             part of a limit that `get` shows as `[redacted]`. `integration_id` is that of the tenant that the file \
             comes from.",
        )
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        // The SDK can ask for no page of it.
        .list_with_total_checked(async |gateway, _| -> Result<_, Failure> {
            let workspace = gateway.client.workspace_id();
            let workspace = workspace.ok_or_else(|| SdkError::new(ErrorKind::Configuration))?;
            let options = AIGatewayWorkspaceScopedListOptions::new(workspace);
            let providers = gateway.client.providers();
            let answer = providers
                .list(&options, Some(&without_response_defaults()?))
                .await?;
            let total = whole(answer.total)?;
            let received = answer.data.len() as u64;
            let more = if total < received {
                More::Passed
            } else if total == received && answer.has_more.into_option() == Some(true) {
                More::Yes
            } else {
                More::Total(total)
            };
            let items: SdkResult<Vec<Value>> = answer.data.iter().map(read).collect();
            let items = items?;
            for item in &items {
                refuse_foreign(&gateway, item, "the service listed a provider of another workspace")?;
            }
            Ok((items, more))
        })
        .get_checked(async |gateway, id| -> Result<Value, Failure> {
            let providers = gateway.client.providers();
            let answer = providers
                .get(&id, Some(&without_response_defaults()?))
                .await;
            let request = gateway.read_in_workspace("/providers", &[&id])?;
            let provider = read(&or_raw(gateway.client.client(), answer, request).await?)?;
            refuse_foreign(&gateway, &provider, "the provider with that ID belongs to another workspace")?;
            Ok(provider)
        })
        .create(async |gateway, body: GatewayProviderCreateRequest| {
            let providers = gateway.client.providers();
            providers
                .create(&body, Some(&without_response_defaults()?))
                .await
        })
        .update(
            async |gateway, found, body: GatewayProviderUpdateRequest| {
                let providers = gateway.client.providers();
                providers
                    .update(&found.id, &body, Some(&without_response_defaults()?))
                    .await
            },
        )
        .delete(async |gateway, found| gateway.client.providers().delete(&found.id, None).await)
        .delete_help(
            "Configs, API keys and requests can name a provider by its slug. The vendor does not say whether the \
             service then refuses the deletion, or what happens to them.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which configs, API keys and requests may still name by its slug; nobody says what happens to them \
                 then"
                    .into(),
            ))
        })
}

/// Fails with `what` if a provider says that it is in another workspace.
fn refuse_foreign(gateway: &Gateway, provider: &Value, what: &str) -> Result<(), Failure> {
    let chosen = gateway.client.workspace_id().unwrap_or_default();
    // No document says that an answer names the workspace.
    let own = provider["workspace_id"].as_str();
    if own.is_some_and(|own| !own.eq_ignore_ascii_case(chosen)) {
        let error = format!("{what} than the one given");
        return Err(Failure::Own(Error::Operational(error)));
    }
    Ok(())
}

/// What was read, with each limit as a change takes it, and times in one form.
fn read(provider: &impl Serialize) -> SdkResult<Value> {
    let item = serde_json::to_value(provider);
    let mut item = item.map_err(|_| SdkError::new(ErrorKind::Decode))?;
    if let Some(fields) = item.as_object_mut() {
        // The name of an order. Nobody says what the number means that comes under it.
        fields.remove("reset_usage");
        settle_forms(fields);
    }
    Ok(item)
}

/// One form for what the service or a file can say in several.
fn settle_forms(provider: &mut Map<String, Value>) {
    for name in ["note", "expires_at"] {
        if provider.get(name).is_some_and(|text| text == "") {
            provider.insert(name.into(), Value::Null);
        }
    }
    if let Some(time) = provider.get_mut("expires_at") {
        settle_time(time);
    }
    for (name, _) in LIMITS {
        let Some(limit) = provider.get_mut(name) else {
            continue;
        };
        if let Value::Array(list) = limit
            && list.len() < 2
        {
            *limit = list.pop().unwrap_or_default();
        }
        if let Some(time) = limit.get_mut(NEXT_RESET) {
            settle_time(time);
        }
    }
}

/// The same moment is the same text. Any other text stays, and the SDK refuses to send it.
fn settle_time(time: &mut Value) {
    let text = time.as_str().unwrap_or_default();
    let parsed = OffsetDateTime::parse(text, &Rfc3339).ok();
    let utc = parsed.and_then(|parsed| parsed.checked_to_offset(UtcOffset::UTC));
    if let Some(text) = utc.and_then(|utc| utc.format(&Rfc3339).ok()) {
        *time = text.into();
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if !matches!(
        given.get("reset_usage"),
        None | Some(Value::Null | Value::Bool(false))
    ) {
        return Err(Error::Operational(
            "`reset_usage` is an order to the service and no property of a provider, and scm has no command for it; \
             remove the field"
                .into(),
        ));
    }
    let Some(after) = after.as_object_mut() else {
        return Ok(());
    };
    after.remove("reset_usage");
    settle_forms(after);
    for (name, _) in LIMITS {
        let old = before.get(name).cloned().unwrap_or_default();
        if let Some(limit) = after.get_mut(name).and_then(Value::as_object_mut) {
            limit.retain(|part, value| {
                // What nobody knows stays, so that `prepare` refuses it.
                let is_reported = REPORTED_OF_LIMIT.contains(&part.as_str());
                let says_nothing = value.is_null()
                    && (NEVER_NULL.contains(&part.as_str()) || is_empty(&old[part.as_str()]));
                !is_reported && !says_nothing
            });
        }
        if let Some(limit) = before.get_mut(name) {
            drop_reported(limit);
        }
        if after.get(name).is_some_and(is_empty) {
            after.insert(name.into(), Value::Null);
        }
    }
    Ok(())
}

/// Takes out of one limit what the service only reports. What nobody knows stays, so that its loss shows.
fn drop_reported(limit: &mut Value) {
    if let Some(parts) = limit.as_object_mut() {
        parts.retain(|part, value| !REPORTED_OF_LIMIT.contains(&part.as_str()) && !value.is_null());
        if parts.is_empty() {
            *limit = Value::Null;
        }
    }
}

/// What the service counts in a limit is no change. The time of the next reset is one only if it was asked for.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    for provider in [&mut *before, &mut *result, &mut *now] {
        for name in ["tags", "secret_mappings"] {
            if let Some(value) = provider.get_mut(name).filter(|value| is_empty(value)) {
                *value = Value::Null;
            }
        }
    }
    for (name, _) in LIMITS {
        for provider in [&mut *before, &mut *result, &mut *now] {
            if let Some(limit) = provider.get_mut(name) {
                drop_reported(limit);
            }
        }
        let reset = |provider: &Value| provider[name].get(NEXT_RESET).cloned();
        if is_same(reset(before).as_ref(), reset(result).as_ref()) {
            for provider in [&mut *result, &mut *now] {
                if let Some(parts) = provider.get_mut(name).and_then(Value::as_object_mut) {
                    parts.remove(NEXT_RESET);
                }
            }
        }
    }
}

/// Leaves out what no call takes, and would only stop an `import`.
fn settle_export(provider: &mut Value) {
    for (name, _) in LIMITS {
        if let Some(limit) = provider.get_mut(name) {
            drop_reported(limit);
            if let Some(parts) = limit.as_object_mut() {
                parts.remove(NEXT_RESET);
            }
        }
    }
    if let Some(fields) = provider.as_object_mut() {
        fields.retain(|name, _| !CREDENTIALS.contains(&name.as_str()));
    }
}

/// Completes a change with what the provider has, because nobody says whether the service keeps what is left out.
/// Only `create` has no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    for (name, _) in LIMITS {
        let has_several = current.is_some_and(|current| current[name].is_array());
        if has_several || body[name].is_array() {
            return Err(Error::Operational(if has_several {
                format!(
                    "the provider has several `{name}`, and the service takes only one, so any change could lose the \
                     others; change it in Strata Cloud Manager"
                )
            } else {
                format!("`{name}` has several limits, and the service takes only one")
            }));
        }
    }
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(
            "the definition of a provider must be an object".into(),
        ));
    };
    let Some(current) = current else {
        // A file can have null, or an empty credential, for what is not there.
        fields.retain(|name, value| {
            !value.is_null() && !(CREDENTIALS.contains(&name.as_str()) && is_empty(value))
        });
        return Ok(());
    };
    for name in TAKEN {
        if !fields.contains_key(name) && !current[name].is_null() {
            fields.insert(name.into(), current[name].clone());
        }
    }
    for (name, taken) in LIMITS {
        let parts = current[name].as_object().into_iter().flat_map(Map::keys);
        let unknown = parts.filter(|part| !taken.contains(&part.as_str()));
        let unknown: Vec<String> = unknown.map(|part| format!("`{part}`")).collect();
        // Whoever takes the whole limit away wants to lose them.
        if !unknown.is_empty() && fields.get(name).is_some_and(|limit| !limit.is_null()) {
            return Err(Error::Operational(format!(
                "`{name}` of the provider has {}, which scm does not know and cannot send, so any change could lose \
                 it; change the provider in Strata Cloud Manager",
                unknown.join(", ")
            )));
        }
    }
    if let Some(note @ Value::Null) = fields.get_mut("note") {
        // The vendor's documents have it as a text only.
        *note = "".into();
    }
    Ok(())
}
