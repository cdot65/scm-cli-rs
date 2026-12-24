//! `scm airs gateway guardrails`: what the AI Gateway checks in requests and answers, in one workspace. Those of the
//! whole tenant, in `admin_guardrails.rs`, share all but the calls.
//!
//! What a check is set up with depends on the check, and the vendor adds new ones. So a parameter is shown only if
//! the vendor's documents say what it is, and the rest is hidden.

use scm_sdk::airs::gateway::AIGatewayWorkspaceScopedListOptions;
use scm_sdk::airs::gateway::models::{
    GatewayGuardrailCreateRequest, GatewayGuardrailUpdateRequest,
};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Map, Value, json};

use super::guardrail_mcp_servers::{OfWorkspace, with_mcp_servers};
use super::{Gateway, HOST, counted, does_not_fit, or_raw};
use crate::airs::{refuse_wrong, whole};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::redact::{self, has_key, has_key_in_path};
use crate::resource::{
    Failure, Field, IdForm, Identity, Names, Need, Resource, WhenUnchanged, WorkspaceForm,
};

const ONE: &str = "guardrail";
pub(super) const FOR_MCP: &str = "mcp_tools";

/// What the service takes in a change.
const TAKEN: [&str; 3] = ["name", "checks", "actions"];

/// What the service reports in the actions, and no document has in a request. The vendor does not document the second
/// one at all. Each guardrail that a real tenant had before had both, and one that `scm` made there had neither.
const REPORTED: [&str; 2] = ["sequential", "soft_deny_200"];

/// What a request can have in the actions, and the service leaves out as long as nobody sets it. That is off.
const OFF_IF_LEFT_OUT: [&str; 2] = ["deny", "async"];

/// All that `scm` knows in the actions, beside [`REPORTED`].
const KNOWN_ACTIONS: [&str; 4] = ["deny", "async", "on_success", "on_fail"];

/// The rules for a file, which both kinds of guardrail have, and what comes after them.
macro_rules! export_note {
    ($more:literal) => {
        concat!(
            "A list of `checks` in the file takes the place of the whole list. The file has a mark for each parameter \
             that can be a secret: put the value in, or leave `checks` out to keep them as they are. A check that \
             would lose a secret is refused. The MCP servers of a guardrail are not imported: `sync-mcp-servers` sets \
             them.",
            $more
        )
    };
}
pub(super) use export_note;

pub(super) fn guardrails() -> Resource<Gateway> {
    let resource = described(
        Names {
            name: "guardrails",
            one: ONE,
            about: "Guardrails of the AI Gateway",
        },
        Field::read_only("workspace-id").only_in_json(),
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, |gateway, id| {
        gateway.in_workspace(&id)
    })
    .help_note(
        "These belong to one workspace, and a grant on that workspace is enough for them. Those of the whole tenant \
         are `admin-guardrails`, which need a grant at the tenant's root. Nobody says whether one kind also shows up \
         in the list of the other.",
    )
    .create_note(
        "A guardrail for models needs `checks` and `actions`, so it needs a file. `guardrail-checks` shows what \
         there is to check, and with which parameters.",
    )
    .export_note(export_note!(""))
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            GatewayGuardrailUpdateRequest::SCHEMA
        } else {
            body["workspace_id"] = gateway.client.workspace_id().into();
            GatewayGuardrailCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    });
    with_mcp_servers::<OfWorkspace>(with_calls(resource))
}

/// What the guardrails of a workspace and those of the whole tenant have in common, which is all but the calls and
/// the workspace.
pub(super) fn described(names: Names, workspace_id: Field) -> Resource<Gateway> {
    Resource::new(
        names,
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::read_only("slug").in_list(),
        Field::choice(
            "target",
            &["llm", FOR_MCP],
            "What it checks, which cannot change later: requests to models, which is the default, or calls of MCP tools",
        )
        .only_on_create()
        .in_list(),
        Field::read_only("status").in_list(),
        Field::only_in_file("checks"),
        Field::only_in_file("actions"),
        Field::read_only("version-id").heading("Version ID"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("mcp-server-mappings").only_in_json(),
        Field::read_only("updated-by").only_in_json(),
        Field::read_only("owner-id").only_in_json(),
        workspace_id,
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    // A real value goes back. Nobody knows what becomes of one that is left out.
    .secret_text_unless("/checks/**", WhenUnchanged::SendBack, is_harmless)
    .secret_text_unless("/actions/**", WhenUnchanged::SendBack, is_harmless)
    .address_at(ADDRESSES[0])
    .address_at(ADDRESSES[1])
    .address_at(ADDRESSES[2])
    .delete_help(
        "Configs and the defaults of a workspace or of the tenant can name a guardrail. The vendor says that the \
         service refuses the deletion as long as such a default does, and does not say what happens to a config.",
    )
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_note(
        "This changes only the name. To change `checks` or `actions`, use `import` with a file that has the name, and \
         what should change. If several share the name, the file needs the ID as well. `sequential` and \
         `soft_deny_200` in `actions` are sent only if one is on, or if false or null turns it off.",
    )
    .change_note(
        "It is not proven that the service keeps what a change leaves out, so scm sends back all checks and \
         actions that the service shows, with the secrets in them.",
    )
    .settle(settle)
    .settle_after(|before, result, now| {
        let actions = result.get_mut("actions").and_then(Value::as_object_mut);
        if let Some(actions) = actions.filter(|_| !before.is_null()) {
            // None of these may come by itself, whatever else has changed.
            for name in KNOWN_ACTIONS.iter().chain(&REPORTED) {
                actions.entry(*name).or_insert(Value::Null);
            }
        }
        for item in [before, result, now] {
            let actions = item.get_mut("actions").and_then(Value::as_object_mut);
            for (name, value) in actions.into_iter().flatten() {
                let can_be_off = REPORTED.iter().chain(&OFF_IF_LEFT_OUT).any(|own| own == name);
                if can_be_off && is_off(Some(value)) {
                    *value = Value::Null;
                }
            }
            let checks = item.get_mut("checks").and_then(Value::as_array_mut);
            for check in checks.into_iter().flatten() {
                *check = meaning(check);
            }
        }
    })
    .prepare(prepare)
    .saved_note(saved_note)
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .list_with_total(async |gateway, _| {
            let workspace = gateway.client.workspace_id();
            let workspace = workspace.ok_or_else(|| SdkError::new(ErrorKind::Configuration))?;
            let options = AIGatewayWorkspaceScopedListOptions::new(workspace);
            let guardrails = gateway.client.guardrails();
            let answer = guardrails
                .list(&options, Some(&without_response_defaults()?))
                .await?;
            // The SDK asks for no page, and the service sends at most 100 then.
            let more = counted(
                whole(answer.total)?,
                answer.data.len(),
                answer.has_more.into_option(),
            );
            Ok((answer.data, more))
        })
        .get_checked(async |gateway, id| {
            let guardrails = gateway.client.guardrails();
            let answer = guardrails
                .get(&id, Some(&without_response_defaults()?))
                .await;
            let request = gateway.read_in_workspace("/guardrails", &[&id])?;
            let guardrail = or_raw(gateway.client.client(), answer, request).await?;
            refuse_unreadable(&guardrail)?;
            let workspace = guardrail["workspace_id"].as_str().unwrap_or_default();
            gateway.refuse_other_workspace(ONE, workspace)?;
            Ok::<_, Failure>(guardrail)
        })
        .create(async |gateway, body: GatewayGuardrailCreateRequest| {
            let guardrails = gateway.client.guardrails();
            guardrails
                .create(&body, Some(&without_response_defaults()?))
                .await
        })
        .update(
            async |gateway, found, body: GatewayGuardrailUpdateRequest| {
                let guardrails = gateway.client.guardrails();
                guardrails
                    .update(&found.id, &body, Some(&without_response_defaults()?))
                    .await
            },
        )
        .delete(async |gateway, found| gateway.client.guardrails().delete(&found.id, None).await)
        .delete_warning(async |_, found| Ok(Some(lost_with(&found.item, "configs"))))
}

/// Fails if `checks` or `actions` came in a form in which nobody could find a secret, such as a text.
pub(super) fn refuse_unreadable(guardrail: &Value) -> Result<(), Failure> {
    let (checks, actions) = (&guardrail["checks"], &guardrail["actions"]);
    if !(checks.is_null() || checks.is_array()) {
        return Err(does_not_fit("checks"));
    }
    if !(actions.is_null() || actions.is_object()) {
        return Err(does_not_fit("actions"));
    }
    Ok(())
}

/// What the question of `delete` says of a guardrail that `users` may still use.
pub(super) fn lost_with(item: &Value, users: &str) -> String {
    let servers = if item["target"] == FOR_MCP {
        "with its mappings to MCP servers, "
    } else {
        ""
    };
    format!("{servers}which {users} may still use; nobody says what happens to them then")
}

/// What there is to say of a guardrail after a change.
fn saved_note(item: &Value) -> Option<String> {
    // A new one, which has no ID here, has none yet. Of another one, the service may leave the mappings out.
    let is_new = item.get("id").is_none();
    let mut notes = Vec::new();
    if item["target"] == FOR_MCP && (is_new || item["mcp_server_mappings"] == json!([])) {
        notes.push(
            "it checks nothing until it has an MCP server; add one with `set-mcp-server`"
                .to_owned(),
        );
    }
    let unseen = ["checks", "actions"].into_iter();
    let unseen: Vec<String> = unseen
        .filter(|field| !is_new && item[*field].is_null())
        .map(|field| format!("`{field}`"))
        .collect();
    if !unseen.is_empty() {
        notes.push(format!(
            "the service does not show {} of it, so scm cannot tell whether it has any",
            unseen.join(" and ")
        ));
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

const ADDRESSES: [&str; 3] = [
    "/checks/*/parameters/base_url",
    "/checks/*/parameters/webhookURL",
    "/checks/*/parameters/jwksUri",
];

/// The texts of each check that name something, or choose between things that the vendor or the catalog documents. A parameter of
/// the same name in any other check can be something else.
const NAMES: [(&str, &[&str]); 20] = [
    (
        "acuvity.scan",
        &[
            "language_values",
            "pii_categories/*",
            "secrets_categories/*",
        ],
    ),
    ("aporia.validateProject", &["projectID"]),
    (
        "azure.contentSafety",
        &["apiVersion", "blocklistNames/*", "categories/*"],
    ),
    ("azure.pii", &["apiVersion", "domain", "modelVersion"]),
    ("bedrock.guard", &["guardrailId", "guardrailVersion"]),
    (
        "default.allowedRequestTypes",
        &["allowedTypes/*", "blockedTypes/*"],
    ),
    ("default.contains", &["operator"]),
    ("default.containsCode", &["format"]),
    ("default.jsonKeys", &["keys/*", "operator"]),
    ("default.jwt", &["algorithms/*", "headerKey", "maxTokenAge"]),
    ("default.modelWhitelist", &["models/*"]),
    (
        "default.requiredMetadataKeys",
        &["metadataKeys/*", "operator"],
    ),
    ("mistral.moderateContent", &["categories/*"]),
    (
        "panw-prisma-airs.intercept",
        &[
            "ai_model",
            "app_name",
            "forwardHeaders/*",
            "profile_id",
            "profile_name",
            "region",
            "scan_scope",
        ],
    ),
    ("patronus.custom", &["profile"]),
    ("pillar.scanPrompt", &["scanners/*"]),
    ("pillar.scanResponse", &["scanners/*"]),
    ("portkey.language", &["language"]),
    ("portkey.moderateContent", &["categories/*"]),
    ("portkey.pii", &["categories/*"]),
];

/// What the user writes freely in a check. A key can be in it.
const FREE: [(&str, &str); 4] = [
    ("default.contains", "words/*"),
    ("default.endsWith", "suffix"),
    ("default.regexMatch", "rule"),
    ("panw-prisma-airs.intercept", "app_user"),
];

/// The address in a check. Its path can be a key.
const ADDRESS_OF: [(&str, &str); 3] = [
    ("default.jwt", "jwksUri"),
    ("default.webhook", "webhookURL"),
    // Not in the catalog, but in a check of a real tenant.
    ("panw-prisma-airs.intercept", "base_url"),
];

/// What JSON Schema says about a value, and not a value itself.
const OF_SCHEMA: [&str; 8] = [
    "$id",
    "$ref",
    "$schema",
    "description",
    "format",
    "pattern",
    "title",
    "type",
];

/// Whether a text of a check or of the actions is no secret, by its place in the guardrail and the check it is in.
fn is_harmless(check: &Value, place: &str, text: &str) -> bool {
    if ["/checks/*/id", "/checks/*/name"].contains(&place) {
        return true;
    }
    if place.starts_with("/actions/") {
        return place.ends_with("/feedback/metadata") && !has_key(text);
    }
    let Some(parameter) = place.strip_prefix("/checks/*/parameters/") else {
        return false;
    };
    let id = check["id"].as_str().unwrap_or_default();
    if let Some(below) = parameter.strip_prefix("schema/") {
        let holder = below.rsplit_once('/').map_or("", |(holder, _)| holder);
        let name = below.rsplit('/').next().unwrap_or_default();
        // An example or a default can have any object in it, with any names.
        let has_value = holder
            .split('/')
            .any(|part| ["const", "default", "enum", "example", "examples"].contains(&part));
        let is_known = OF_SCHEMA.contains(&name) || below.ends_with("required/*");
        return id == "default.jsonSchema" && is_known && !has_value && !has_key(text);
    }
    let mut names = NAMES.iter().filter(|(check, _)| *check == id);
    names.any(|(_, names)| names.contains(&parameter))
        || FREE.contains(&(id, parameter)) && !has_key(text)
        || ADDRESS_OF.contains(&(id, parameter)) && !has_key(text) && !has_key_in_path(text)
}

/// Whether this is one of [`REPORTED`] and off. False, null and nothing mean the same there.
fn is_reported_off((name, value): &(&String, &mut Value)) -> bool {
    REPORTED.contains(&name.as_str()) && is_off(Some(value))
}

fn is_off(value: Option<&Value>) -> bool {
    value.is_none_or(|value| value.is_null() || *value == false)
}

fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if before.get("workspace_id").is_none() && after["workspace_id"].is_null() {
        // Null and nothing both mean the whole tenant.
        after
            .as_object_mut()
            .map(|fields| fields.remove("workspace_id"));
    }
    let had = before["checks"].as_array().cloned().unwrap_or_default();
    if let Some(actions) = after.get_mut("actions").and_then(Value::as_object_mut) {
        for (name, value) in actions.iter_mut().filter(is_reported_off) {
            // What is off already stays in the form that it has, or goes below.
            let had = before["actions"].get(name);
            *value = match had {
                _ if !is_off(had) => false.into(),
                Some(had) => had.clone(),
                None => Value::Null,
            };
        }
        // If the service shows no actions, they are off only for MCP tools: one for models has some.
        let has_actions = before["actions"].is_object();
        if has_actions || before["target"] == FOR_MCP {
            for name in OFF_IF_LEFT_OUT {
                let is_left_out = before["actions"].get(name).is_none_or(Value::is_null);
                if is_left_out && actions.get(name).is_some_and(|value| *value == false) {
                    actions.insert(name.into(), Value::Null);
                }
            }
        }
        // Null for what is not there changes nothing.
        actions.retain(|name, value| !value.is_null() || before["actions"].get(name).is_some());
        if actions.is_empty() && !has_actions && before["target"] == FOR_MCP {
            // Nothing is asked for, so they stay in the form that they have.
            if let Some(had) = before.get("actions") {
                after["actions"] = had.clone();
            } else if let Some(fields) = after.as_object_mut() {
                fields.remove("actions");
            }
        }
    }
    let Some(checks) = after.get_mut("checks").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    if !before.is_null() && *checks != had {
        refuse_lost_secrets(&had, checks)?;
        for check in checks.iter_mut() {
            let same = had.iter().find(|had| meaning(had) == meaning(check));
            *check = same.cloned().unwrap_or_else(|| with_defaults(check));
        }
    }
    let changed = checks.iter_mut().filter(|check| !had.contains(check));
    for check in changed.filter_map(Value::as_object_mut) {
        if check.get("name").is_some_and(Value::is_null) {
            check.remove("name");
        }
        if let Some(parameters) = check.get_mut("parameters") {
            without_nulls(parameters);
        }
    }
    Ok(())
}

/// A check with what it means to leave out: the vendor documents that it is enabled then.
fn with_defaults(check: &Value) -> Value {
    let mut check = check.clone();
    if let Some(fields) = check.as_object_mut() {
        for (field, value) in [("is_enabled", json!(true)), ("parameters", json!({}))] {
            if fields.get(field).is_none_or(Value::is_null) {
                fields.insert(field.into(), value);
            }
        }
    }
    check
}

/// A check in the form in which two that mean the same are the same. A real service adds `failOnError: true` to the
/// parameters if a request leaves it out, so to leave it out means that.
fn meaning(check: &Value) -> Value {
    let mut check = with_defaults(check);
    if let Some(parameters) = check["parameters"].as_object_mut()
        && parameters.get("failOnError") == Some(&Value::Bool(true))
    {
        parameters.remove("failOnError");
    }
    check
}

/// Takes out each parameter that is null, which stands for one that is to go. In a JSON schema, it is a value.
fn without_nulls(parameters: &mut Value) {
    if let Some(fields) = parameters.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
        for (name, value) in fields {
            if name != "schema" {
                without_nulls(value);
            }
        }
    }
}

/// Fails if a check would lose a secret. The list in a file is the whole list, and a check has no ID of its own
/// there, so its name says which one it was, or else every one of its kind that is not there any more could be it.
fn refuse_lost_secrets(had: &[Value], checks: &[Value]) -> Result<(), Error> {
    let old: Vec<&Value> = had.iter().filter(|check| !checks.contains(check)).collect();
    let new: Vec<&Value> = checks.iter().filter(|check| !had.contains(check)).collect();
    let is_same = |one: &Value, other: &Value| {
        one["id"] == other["id"] && !one["name"].is_null() && one["name"] == other["name"]
    };
    for check in &new {
        let same = old.iter().filter(|old| is_same(old, check));
        let mut candidates: Vec<&&Value> = same.collect();
        if candidates.is_empty() {
            let others = old.iter().filter(|old| {
                old["id"] == check["id"] && !new.iter().any(|check| is_same(old, check))
            });
            candidates = others.collect();
        }
        let lost = candidates.into_iter().find_map(|old| {
            let parameters = &old["parameters"];
            let place = "/checks/*/parameters";
            lost_secret(old, parameters, check.get("parameters"), place).map(|place| (old, place))
        });
        if let Some((old, place)) = lost {
            let place = place.trim_start_matches("/checks/*/").replace('/', ".");
            let id = old["id"].as_str().unwrap_or_default();
            let lost = match place.strip_suffix(".*") {
                Some(list) => format!(
                    "every entry of `{list}`, and one that is missing can be a secret that would be lost; put them \
                     all in, or null for the whole list if it is to go"
                ),
                None => format!(
                    "`{place}`, which can be a secret that would be lost; put it in, or null if it is to go"
                ),
            };
            return Err(Error::Operational(format!(
                "a check `{id}` in the file does not have {lost}"
            )));
        }
    }
    Ok(())
}

/// The place of a hidden text in `old`, a part of `check`, that `new` neither has nor takes away with null. It ends
/// with `*` if a whole entry of a list is gone.
fn lost_secret(check: &Value, old: &Value, new: Option<&Value>, place: &str) -> Option<String> {
    if new.is_some_and(Value::is_null) {
        return None;
    }
    // A value of another type has nothing of what was there.
    match old {
        Value::String(text) => {
            // An address is shown without the password in it.
            let has_password = || ADDRESSES.contains(&place) && redact::address(text) != *text;
            let is_hidden = || !is_harmless(check, place, text) || has_password();
            let is_gone = !text.is_empty() && !new.is_some_and(Value::is_string);
            (is_gone && is_hidden()).then(|| place.to_owned())
        }
        Value::Object(fields) => fields.iter().find_map(|(name, value)| {
            let new = new.and_then(|new| new.get(name));
            lost_secret(check, value, new, &format!("{place}/{name}"))
        }),
        Value::Array(list) => {
            let now = new.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let place = format!("{place}/*");
            let gone = list.iter().filter(|value| !now.contains(value));
            let gone: Vec<&Value> = gone
                .filter(|value| lost_secret(check, value, None, &place).is_some())
                .collect();
            let changed = now
                .iter()
                .filter(|value| value.is_object() && !list.contains(value));
            let changed: Vec<&Value> = changed.collect();
            // Only an object can be there with something else in it, and nobody can tell which one it was.
            let objects = gone.iter().filter(|value| value.is_object()).count();
            if objects < gone.len() || objects > changed.len() {
                return Some(place);
            }
            gone.into_iter().find_map(|old| {
                let mut changed = changed.iter();
                changed.find_map(|new| lost_secret(check, old, Some(new), &place))
            })
        }
        _ => None,
    }
}

/// Makes a body that the service takes, and completes that of a change with what the guardrail has. Only `create`
/// has no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(
            "the definition of a guardrail must be an object".into(),
        ));
    };
    if let Some(current) = current {
        refuse_null_actions(fields.get("actions"))?;
        for field in TAKEN {
            if let Some(now) = current.get(field).filter(|now| !now.is_null()) {
                fields.entry(field).or_insert_with(|| now.clone());
            }
        }
    }
    fields.retain(|_, value| !value.is_null());
    if let Some(current) = current {
        refuse_unseen(fields, current)?;
    }
    let is_empty = |checks: Option<&Value>| {
        checks.is_none_or(|checks| checks.is_null() || *checks == json!([]))
    };
    let target = current.map_or_else(|| fields.get("target"), |current| current.get("target"));
    let is_for_mcp = target.is_some_and(|target| target == FOR_MCP);
    let missing = ["checks", "actions"].into_iter().find(|field| {
        let is_missing = !fields.contains_key(*field);
        is_missing || *field == "checks" && is_empty(fields.get(*field))
    });
    if let Some(field) = missing.filter(|_| current.is_none() && !is_for_mcp) {
        return Err(Error::Operational(format!(
            "a guardrail for models needs `{field}`: give both `checks` and `actions` in a file with `--file`, or \
             use the target `{FOR_MCP}`"
        )));
    }
    if is_empty(fields.get("checks")) {
        // The service takes no empty list.
        if current.is_some_and(|current| !is_empty(current.get("checks"))) {
            return Err(Error::Operational(
                "a guardrail cannot lose all of its `checks`, because the service takes no empty list; disable them \
                 with `is_enabled: false`, or delete the guardrail"
                    .into(),
            ));
        }
        fields.remove("checks");
    }
    let checks = fields.get_mut("checks").and_then(Value::as_array_mut);
    for (index, check) in checks.into_iter().flatten().enumerate() {
        if let Some(check) = check.as_object_mut() {
            let known = ["id", "name", "is_enabled", "parameters"];
            // The SDK sends no other field of a check, also if the guardrail has it.
            refuse_unknown(check, &format!("checks.{index}"), &known, &Value::Null)?;
        }
    }
    if let Some(Value::Object(actions)) = fields.get_mut("actions") {
        let had = current.map_or(&Value::Null, |current| &current["actions"]);
        // The service may refuse a request with them, so they go only if one is on or has to be turned off.
        for name in REPORTED {
            if is_off(actions.get(name)) && is_off(had.get(name)) {
                actions.remove(name);
            }
        }
        let known = [&KNOWN_ACTIONS[..], &REPORTED].concat();
        refuse_unknown(actions, "actions", &known, had)?;
        for on in ["on_success", "on_fail"] {
            if let Some(Value::Object(then)) = actions.get_mut(on) {
                refuse_unknown(then, &format!("actions.{on}"), &["feedback"], &had[on])?;
                if let Some(Value::Object(feedback)) = then.get_mut("feedback") {
                    let place = format!("actions.{on}.feedback");
                    let known = ["value", "weight", "metadata"];
                    refuse_unknown(feedback, &place, &known, &had[on]["feedback"])?;
                }
            }
        }
    }
    Ok(())
}

/// Fails if a guardrail for models has something that the service does not show, and the change does not bring it:
/// it could get lost. The vendor documents both as optional, and one for MCP tools can really be without them.
fn refuse_unseen(fields: &Map<String, Value>, current: &Value) -> Result<(), Error> {
    let mut both = ["checks", "actions"].into_iter();
    let unseen = both.find(|field| !fields.contains_key(*field) && current[*field].is_null());
    match unseen.filter(|_| current["target"] != FOR_MCP) {
        Some(field) => Err(Error::Operational(format!(
            "the service does not show `{field}` of this guardrail, so a change could lose them; import a file that \
             has `checks` and `actions`"
        ))),
        None => Ok(()),
    }
}

/// Fails if a change takes away something that is on or off, and that the service shows: it would keep it or put a
/// default there, and neither is what was asked for.
fn refuse_null_actions(actions: Option<&Value>) -> Result<(), Error> {
    let place = match actions {
        Some(Value::Null) => Some("actions"),
        Some(Value::Object(actions)) => [("deny", "actions.deny"), ("async", "actions.async")]
            .into_iter()
            .find(|(name, _)| actions.get(*name).is_some_and(Value::is_null))
            .map(|(_, place)| place),
        _ => None,
    };
    place.map_or(Ok(()), |place| {
        Err(Error::Operational(format!(
            "scm cannot take `{place}` away from a guardrail; to turn something off, set `deny` or `async` to false, or \
             `on_success` or `on_fail` to null"
        )))
    })
}

/// Fails if there is a field that is neither `known` nor in `had`, where the guardrail has the same place: it can be a
/// typing error, which the service may ignore without a word.
fn refuse_unknown(
    fields: &mut Map<String, Value>,
    place: &str,
    known: &[&str],
    had: &Value,
) -> Result<(), Error> {
    fields.retain(|_, value| !value.is_null());
    let mut names = fields.keys();
    let other = names.find(|name| !known.contains(&name.as_str()) && had.get(name).is_none());
    if let Some(name) = other {
        return Err(Error::Operational(format!(
            "scm does not know `{place}.{name}` and does not send it"
        )));
    }
    Ok(())
}
