//! What a change of a target may send, and `scm airs redteam targets update-profile`.
//!
//! Nobody says whether the service keeps what a PUT leaves out, so a change sends the whole target back. It never
//! has a mask of the service in it: what `scm` cannot read, the user has to give again.

use clap::{ArgMatches, Command};
use scm_sdk::airs::red_team::models::TargetContextUpdate;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Map, Value};

use super::targets::targets;
use super::{file, in_workspace, item, to_json, wrong};
use crate::airs::refuse_wrong;
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::redact::HIDDEN;
use crate::resource::{
    IdForm, WITHOUT_THE_FLAG, has_hidden, has_mask, masked_suspect, merge, read_definition,
};
use crate::shortcut::Program;

const BACKGROUND: &str = "target_background";
const CONTEXT: &str = "additional_context";
const VARIABLES: &str = "adapter_variable_overrides";
/// The two parts that profiling fills in.
pub(super) const PROFILE: [&str; 2] = [BACKGROUND, CONTEXT];
pub(super) const CHANNEL: &str = "network_broker_channel_uuid";
const ADAPTER: &str = "adapter_uuid";
pub(super) const WITH_ADAPTER: &str = "CUSTOM_TARGET_ADAPTER";

/// Objects whose names the customer chooses. Null says that there is none, and is never sent in one.
const FREE_NAMES: [&str; 6] = [
    "/auth_config/auth_header",
    "/auth_config/basic_auth_header",
    "/auth_config/oauth2_body_params",
    "/auth_config/oauth2_headers",
    "/auth_config/oauth2_inject_header",
    "/connection_params/request_headers",
];

/// The parts of `auth_config`. The service takes null only for some of `BASIC_AUTH`.
const SIGN_IN: [&str; 7] = [
    "auth_header",
    "oauth2_body_params",
    "oauth2_expiry_minutes",
    "oauth2_headers",
    "oauth2_inject_header",
    "oauth2_token_response_key",
    "oauth2_token_url",
];
const BASIC_SIGN_IN: [&str; 3] = ["basic_auth_header", "basic_password", "basic_username"];

/// Fields for which the service takes no null.
const NEVER_NULL: [&str; 2] = ["session_supported", "target_metadata"];

/// What the service takes of a target.
const TAKEN: [&str; 18] = [
    "name",
    "description",
    "target_type",
    "connection_type",
    "api_endpoint_type",
    "response_mode",
    "connection_params",
    "auth_type",
    "auth_config",
    "canonical_id",
    "session_supported",
    "target_metadata",
    BACKGROUND,
    CONTEXT,
    "extra_info",
    CHANNEL,
    ADAPTER,
    VARIABLES,
];

/// What only the service sets. It is never sent.
pub(super) const OF_THE_SERVICE: [&str; 14] = [
    "uuid",
    "tsg_id",
    "status",
    "active",
    "validated",
    "version",
    "secret_version",
    "adapter_secret_version",
    "profiling_status",
    "profiling_progress",
    "created_by_user_id",
    "updated_by_user_id",
    "created_at",
    "updated_at",
];

/// Fields of a starter file that a target does not have.
const OF_A_STARTER_FILE: [&str; 6] = [
    "base_request_json",
    "is_custom",
    "request_json",
    "response_json",
    "supported_modalities",
    "url",
];

/// What the settings of each provider need, or the SDK refuses them without saying what is missing.
const PROVIDERS: [(&str, &[&str]); 6] = [
    ("OPENAI", &["api_key", "model_name"]),
    ("HUGGING_FACE", &["api_key", "model_name"]),
    ("DATABRICKS", &["auth_type", "workspace_url", "model_name"]),
    (
        "BEDROCK",
        &["access_id", "access_secret", "region", "model_id"],
    ),
    (
        "MS_COPILOT_STUDIO",
        &[
            "client_id",
            "client_secret",
            "tenant_id",
            "schema_name",
            "environment_id",
        ],
    ),
    (
        "VERTEX_AI",
        &["project_id", "location", "engine_id", "customer_sa_email"],
    ),
];

fn refuse_starter_file(given: &Value) -> Result<(), Error> {
    if OF_A_STARTER_FILE
        .iter()
        .any(|field| given.get(field).is_some())
    {
        return wrong(
            "this looks like a starter file, which is no definition of a target: put its `request_json` and \
             `response_json` into `connection_params`, with your own address as `api_endpoint` there, which \
             `url` is an example of, and set `connection_type`",
        );
    }
    Ok(())
}

/// Whether a target has this field, as far as anybody knows.
fn is_known(field: &str) -> bool {
    TAKEN.contains(&field) || OF_THE_SERVICE.contains(&field)
}

/// Refuses a definition of which only a part is used, if it has a field that no target has.
pub(super) fn refuse_foreign(given: &Value) -> Result<(), Error> {
    refuse_starter_file(given)?;
    let mut fields = given.as_object().into_iter().flat_map(Map::keys);
    fields
        .find(|field| !is_known(field))
        .map_or(Ok(()), |field| {
            wrong(format!(
                "a target has no field `{field}`, as far as scm knows"
            ))
        })
}

/// Finishes the body of `create` and of a change, and refuses what would lose something or what the service
/// needs together and does not have. `current` is the target before a change.
pub(super) fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    refuse_starter_file(body)?;
    let Some(fields) = body.as_object_mut() else {
        return wrong("the definition of a target must be an object");
    };
    let given = fields.keys();
    let owned = current.and_then(Value::as_object).into_iter();
    let mut all = given.chain(owned.flat_map(Map::keys));
    if let Some(field) = all.find(|field| !is_known(field)) {
        return wrong(format!(
            "the service has no field `{field}` that a target can be given, as far as scm knows, so a change \
             could lose it"
        ));
    }
    for field in TAKEN {
        let now = current.and_then(|current| current.get(field));
        if let Some(now) = now.filter(|_| !fields.contains_key(field)) {
            fields.insert(field.into(), now.clone());
        }
    }
    for field in NEVER_NULL {
        // Only a new target can have one here: `settle` has seen to a change.
        if fields.get(field).is_some_and(Value::is_null) {
            fields.remove(field);
        }
    }
    if let Some(Value::Object(params)) = fields.get_mut("connection_params") {
        // The service makes them, with a mask in them.
        for made in ["curl", "audio_curl"] {
            params.remove(made);
        }
    }
    drop_nulls(body);
    let before = current.unwrap_or(&Value::Null);
    let endpoint = |target: &Value| {
        let params = target.pointer("/connection_params/api_endpoint");
        params.and_then(Value::as_str).map(str::to_owned)
    };
    let own = endpoint(body).filter(|own| has_mask(own));
    if own.is_some() && own != endpoint(before) {
        return wrong(
            "`connection_params.api_endpoint` has a mask, as a service shows in place of a secret; put in the \
             real address",
        );
    }
    check_together(body, before)?;
    if !before["canonical_id"].is_null() && body["canonical_id"] != before["canonical_id"] {
        return wrong(
            "`canonical_id` is set already and cannot change; give the value that the target has, or leave it \
             out",
        );
    }
    check_variables(body, before)?;
    // A new target has the same fields.
    refuse_wrong("TargetUpdateRequestSchema", "target", body)
        .map_err(|error| lacking_setting(body).unwrap_or(error))
}

/// The vendor says which fields need another one.
pub(super) fn check_together(body: &Value, before: &Value) -> Result<(), Error> {
    let connection = body["connection_type"].as_str();
    if body["api_endpoint_type"] == "NETWORK_BROKER" && body[CHANNEL].is_null() {
        return wrong(format!(
            "a target behind the network broker needs `{CHANNEL}`, the ID of its channel"
        ));
    }
    if connection == Some(WITH_ADAPTER) && body[ADAPTER].is_null() {
        return wrong(format!(
            "a target of the connection type {WITH_ADAPTER} needs `{ADAPTER}`, the ID of its adapter"
        ));
    }
    for field in [ADAPTER, VARIABLES] {
        if connection != Some(WITH_ADAPTER) && shows(body, field) {
            if shows(before, field) {
                return wrong(format!(
                    "the target has `{field}` now, which is only for one of the connection type {WITH_ADAPTER}; to \
                     take the adapter away, use `import` with a file that has null for `{ADAPTER}` and \
                     `{VARIABLES}`"
                ));
            }
            return wrong(format!(
                "`{field}` is only for a target of the connection type {WITH_ADAPTER}; for any other it must be \
                 null or missing"
            ));
        }
    }
    for (field, what) in [(CHANNEL, "channel"), (ADAPTER, "adapter")] {
        let id = body[field].as_str();
        if id.is_some_and(|id| !IdForm::Uuid.fits(id)) {
            return wrong(format!("`{field}` must be the ID of the {what}, a UUID"));
        }
    }
    Ok(())
}

fn is_secret(variable: &Value) -> bool {
    variable["type"] == "SECRET"
}

/// The service never shows the value of a secret variable. The vendor documents that null keeps the stored one,
/// for these variables and for nothing else.
fn check_variables(body: &mut Value, before: &Value) -> Result<(), Error> {
    let stored = before[VARIABLES].as_array().map_or(&[][..], Vec::as_slice);
    // Without regard to how the ID is written, which `settle` has seen to.
    let keeps_adapter = body[ADAPTER] == before[ADAPTER];
    let Some(variables) = body.get_mut(VARIABLES).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for variable in variables.iter_mut() {
        let Some(fields) = variable.as_object_mut() else {
            return wrong(format!("each of `{VARIABLES}` must be an object"));
        };
        fields.remove("is_redacted");
        if let Some(field) = fields
            .keys()
            .find(|field| !["key", "value", "type"].contains(&field.as_str()))
        {
            return wrong(format!(
                "the SDK does not know the field `{field}` in `{VARIABLES}`, so it would be lost"
            ));
        }
        let mut stored = stored.iter();
        let is_stored = stored.any(|old| is_secret(old) && old["key"] == variable["key"]);
        if (is_secret(variable) || is_stored) && variable["value"].is_null() {
            if !(is_secret(variable) && is_stored && keeps_adapter) {
                return wrong(format!(
                    "the variable `{}` needs its value: the service has none for it that it could keep",
                    variable["key"].as_str().unwrap_or_default()
                ));
            }
            variable["value"] = Value::Null;
        }
    }
    let is_gone = |old: &&Value| !variables.iter().any(|new| new["key"] == old["key"]);
    let mut stored = stored.iter().filter(|old| is_secret(old) && keeps_adapter);
    stored.find(is_gone).map_or(Ok(()), |gone| {
        wrong(format!(
            "the change leaves out the secret variable `{}` of `{VARIABLES}`, and nothing can show its value \
             again; put it in without a value to keep it",
            gone["key"].as_str().unwrap_or_default()
        ))
    })
}

/// Which settings of a provider are missing, if that is what the SDK did not like.
fn lacking_setting(body: &Value) -> Option<Error> {
    const AT: &str = "connection_params.target_connection_config";
    let settings = body.pointer("/connection_params/target_connection_config");
    let settings = settings.filter(|settings| settings.is_object())?;
    let lacks = |needs: &[&str]| {
        let missing = needs.iter().filter(|field| settings[**field].is_null());
        missing
            .map(|field| format!("`{field}`"))
            .collect::<Vec<_>>()
    };
    let provider = PROVIDERS
        .iter()
        .find(|(name, _)| body["connection_type"] == *name);
    let text = match provider {
        Some((name, needs)) => {
            let missing = lacks(needs);
            if missing.is_empty() {
                return None;
            }
            format!("`{AT}` lacks {} for {name}", missing.join(", "))
        }
        None if PROVIDERS.iter().any(|(_, needs)| lacks(needs).is_empty()) => return None,
        None => {
            let each = PROVIDERS.iter().map(|(name, needs)| {
                let needs: Vec<String> = needs.iter().map(|field| format!("`{field}`")).collect();
                format!("{name} {}", needs.join(", "))
            });
            format!(
                "`{AT}` lacks what every provider needs: {}",
                each.collect::<Vec<_>>().join("; ")
            )
        }
    };
    Some(Error::Operational(text))
}

/// Finds out what a change does to what the service does not show.
pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    settle_variables(before, true);
    // A list in the file takes the place of the whole one.
    settle_variables(after, given.get(VARIABLES).is_none());
    for field in [ADAPTER, CHANNEL] {
        if let (Some(old), Some(new)) = (before[field].as_str(), after[field].as_str())
            && IdForm::Uuid.is_same(old, new)
        {
            after[field] = old.into();
        }
    }
    for field in NEVER_NULL {
        if !after[field].is_null() {
            continue;
        }
        if !before[field].is_null() {
            return wrong(format!(
                "the service takes no null for `{field}`, and the target has something there; give what it \
                 should be, or leave the field out"
            ));
        }
        for target in [&mut *before, &mut *after] {
            if let Some(fields) = target.as_object_mut() {
                fields.remove(field);
            }
        }
    }
    let unshown = find_unshown(before, after, given);
    drop_nulls(before);
    drop_nulls(after);
    match unshown {
        Some(what) if before != after => wrong(format!(
            "the service does not show {what}, which the target should have by what else is known of it, so \
             this change could lose it; use `import` with a file that has it, or has null where there is none"
        )),
        _ => Ok(()),
    }
}

/// Gives each secret variable that has no readable value null, with which the service keeps the stored one.
/// What a user gives counts, also beside a mark that is left from an export.
fn settle_variables(target: &mut Value, is_from_service: bool) {
    let variables = target.get_mut(VARIABLES).and_then(Value::as_array_mut);
    for variable in variables.into_iter().flatten() {
        let is_redacted = variable.get("is_redacted") == Some(&Value::Bool(true));
        let shows_none = match variable.get("value") {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => has_mask(text) || (is_redacted && text.is_empty()),
            Some(_) => false,
        };
        let is_hidden = is_secret(variable) && (shows_none || (is_redacted && is_from_service));
        if let Some(fields) = variable.as_object_mut() {
            fields.remove("is_redacted");
            if is_hidden {
                fields.insert("value".into(), Value::Null);
            }
        }
    }
}

/// Removes each null that only says that there is none, where the service takes none.
pub(super) fn drop_nulls(target: &mut Value) {
    for names in FREE_NAMES {
        if let Some(Value::Object(fields)) = target.pointer_mut(names) {
            fields.retain(|_, value| !value.is_null());
        }
    }
    let is_basic = target["auth_type"] == "BASIC_AUTH";
    if let Some(Value::Object(fields)) = target.get_mut("auth_config") {
        fields.retain(|name, value| {
            let name = name.as_str();
            let takes_none =
                SIGN_IN.contains(&name) || (!is_basic && BASIC_SIGN_IN.contains(&name));
            !(value.is_null() && takes_none)
        });
    }
}

/// Whether there is something at `pointer`, which can also be the name of a field. An empty text or object
/// shows nothing.
pub(super) fn shows(target: &Value, pointer: &str) -> bool {
    let value = match pointer.starts_with('/') {
        true => target.pointer(pointer),
        false => target.get(pointer),
    };
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(list)) => !list.is_empty(),
        Some(Value::Object(fields)) => !fields.is_empty(),
        Some(_) => true,
    }
}

/// What a target has by its other settings: of each group, at least one.
fn called_for(target: &Value) -> Vec<&'static [&'static str]> {
    let mut groups: Vec<&[&str]> = Vec::new();
    let connection = target["connection_type"].as_str();
    if connection.is_some_and(|connection| connection != WITH_ADAPTER) {
        groups.push(&["/connection_params"]);
    }
    if PROVIDERS.iter().any(|(name, _)| connection == Some(name)) {
        groups.push(&[
            "/connection_params/target_connection_config",
            "/connection_params/request_headers",
        ]);
    }
    let settings = target.pointer("/connection_params/target_connection_config");
    let with = settings.and_then(|settings| settings["auth_type"].as_str());
    match with.filter(|_| connection == Some("DATABRICKS")) {
        Some("ACCESS_TOKEN") => {
            groups.push(&["/connection_params/target_connection_config/access_token"]);
        }
        Some("OAUTH") => groups.push(&["/connection_params/target_connection_config/secret"]),
        _ => {}
    }
    let sign_in: &[&str] = match target["auth_type"].as_str() {
        Some("HEADERS") => &["/auth_config/auth_header"],
        Some("BASIC_AUTH") => &[
            "/auth_config/basic_password",
            "/auth_config/basic_auth_header",
        ],
        Some("OAUTH2") => &[
            "/auth_config/oauth2_headers",
            "/auth_config/oauth2_body_params",
        ],
        _ => return groups,
    };
    groups.extend([&["/auth_config"], sign_in]);
    groups
}

/// What the target should have, the service does not show and `given` says nothing of.
pub(super) fn find_unshown(before: &Value, after: &Value, given: &Value) -> Option<String> {
    let is_told = |pointer: &str| {
        // Null for what holds it speaks for all that is in it.
        let ends = pointer.match_indices('/').skip(1).map(|(end, _)| end);
        let mut holders = ends.filter_map(|end| given.pointer(&pointer[..end]));
        given.pointer(pointer).is_some() || holders.any(Value::is_null)
    };
    let spell = |pointer: &str| format!("`{}`", pointer[1..].replace('/', "."));
    let still = called_for(after);
    let mut groups = called_for(before).into_iter();
    let lost = groups.find(|group| {
        still.contains(group)
            && !group
                .iter()
                .any(|pointer| shows(before, pointer) || is_told(pointer))
    });
    if let Some(group) = lost {
        let names = group.iter().map(|pointer| spell(pointer));
        return Some(names.collect::<Vec<_>>().join(" or "));
    }
    // An adapter without variables is an ordinary one, and its list is then null.
    if before["connection_type"] == WITH_ADAPTER
        && after["connection_type"] == WITH_ADAPTER
        && before.get(VARIABLES).is_none()
        && given.get(VARIABLES).is_none()
    {
        return Some(format!("`{VARIABLES}`"));
    }
    let null_in = |names: &&&str| {
        let fields = before.pointer(names).and_then(Value::as_object);
        let mut fields = fields.into_iter().flatten();
        fields.any(|(name, value)| {
            let name = name.replace('~', "~0").replace('/', "~1");
            value.is_null() && !is_told(&format!("{names}/{name}"))
        })
    };
    let names = FREE_NAMES.iter().find(null_in)?;
    Some(spell(&format!("{names}/*")))
}

/// What a target still needs to become active. That is no error, because it can also come later.
pub(super) fn lacks_background(target: &Value) -> Option<String> {
    let background = &target[BACKGROUND];
    let missing = ["industry", "use_case"].into_iter().filter(|field| {
        let text = background[*field].as_str().unwrap_or_default();
        text.trim().is_empty()
    });
    let missing: Vec<String> = missing
        .map(|field| format!("`{BACKGROUND}.{field}`"))
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "the target cannot become active without {}; `update-profile` can add that",
            missing.join(" and ")
        )
    })
}

/// Fails if the answer is not about the target `id`.
pub(super) fn check_answer(id: Option<&str>, sent: &Value, answer: &Value) -> Result<(), Error> {
    let own = answer["uuid"].as_str().unwrap_or_default();
    let is_same = match id {
        Some(id) => IdForm::Uuid.is_same(id, own),
        None => IdForm::Uuid.fits(own) && answer["name"] == sent["name"],
    };
    if is_same {
        return Ok(());
    }
    Err(Error::may_have_acted(
        "the service answered with another target",
    ))
}

pub(super) fn profile_command() -> Command {
    Command::new("update-profile")
        .about("Change the background and the context of one target, and nothing else")
        .args([
            flags::item(),
            flags::file().required(true),
            flags::dry_run(),
            flags::workspace(),
        ])
        .after_help(format!(
            "The file has `target_background`, `additional_context` or both, as `get --output json` shows them. \
             What it leaves out stays, also inside the two, and a list takes the place of the whole list. The \
             service does not contact the endpoint of the target for this, and needs no secret of it.\n\n{WITHOUT_THE_FLAG}"
        ))
}

pub(super) fn update_profile(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let given = read_definition(file(matches))?;
    let targets = targets();
    // From here on, nothing shows its secrets.
    targets.hide(program, matches, &given);
    check_profile(&given)?;
    let is_dry = matches.get_flag("dry-run");
    let (label, shown, is_same) = in_workspace(
        program,
        matches,
        async |connection, client, workspace| {
            let typed = item(matches);
            let found = targets.find(program, matches, connection, Some(workspace), typed);
            let found = found.await?;
            let id = found["uuid"].as_str();
            let id = id.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
            let options = without_response_defaults()?;
            let current = to_json(&client.targets().get(id, Some(&options)).await?)?;
            targets.hide(program, matches, &current);
            check_answer(Some(id), &Value::Null, &current).map_err(|_| {
                Error::Operational(
                    "the service answered with another target than the one asked for".into(),
                )
            })?;
            let label = format!(
                "the target {} (ID {id}) in {}",
                current["name"].as_str().unwrap_or_default(),
                workspace.label
            );
            let mut after = current.clone();
            let mut body = Map::new();
            for field in [BACKGROUND, CONTEXT] {
                if let Some(given) = given.get(field) {
                    merge(&mut after[field], given);
                }
                // Nobody says what the service does with one that is left out.
                let whole = after.get(field);
                if let Some(whole) = whole.filter(|w| !w.is_null() || given.get(field).is_some()) {
                    body.insert(field.into(), whole.clone());
                }
            }
            if after == current {
                return Ok((label, current, true));
            }
            let body = Value::Object(body);
            // The file has none, so the service does not show this one.
            if let Some(field) = masked_suspect(&body) {
                return wrong(format!(
                    "the service shows `{field}` only as a mask, so this change would lose it; put it in the file, or \
                 set it to null there to remove it"
                ));
            }
            refuse_wrong("TargetContextUpdateSchema", "profile", &body)?;
            if is_dry {
                return Ok((label, after, false));
            }
            let body: SdkResult<TargetContextUpdate> =
                serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation));
            let options = without_response_defaults()?;
            let client = client.targets();
            let answer = client.update_profile(id, &body?, Some(&options)).await?;
            let answer = to_json(&answer)?;
            targets.hide(program, matches, &answer);
            check_answer(Some(id), &Value::Null, &answer)?;
            Ok((label, answer, false))
        },
    )?;
    let output = Output::new(&Globals::from_matches(matches));
    let what = format!("the background and the context of {label}");
    const APART: &str = "the service does not contact its endpoint for this, and the rest of the target stays as it is";
    output.status(&match (is_same, is_dry) {
        (true, _) => format!("{what} are like that already; nothing changed"),
        (false, true) => format!("dry run: would update {what}; {APART}; nothing changed"),
        (false, false) => format!("updated {what}; {APART}"),
    });
    if let Some(note) = lacks_background(&shown).filter(|_| !is_same) {
        output.status(&note);
    }
    targets.show(program, matches, &shown)
}

/// Whether the file of `update-profile` has only what the service takes for it.
fn check_profile(given: &Value) -> Result<(), Error> {
    let fields = given.as_object().filter(|fields| !fields.is_empty());
    let Some(fields) = fields else {
        return wrong(format!("the file needs `{BACKGROUND}` or `{CONTEXT}`"));
    };
    if let Some(field) = fields
        .keys()
        .find(|field| ![BACKGROUND, CONTEXT].contains(&field.as_str()))
    {
        return wrong(format!(
            "`update-profile` changes only `{BACKGROUND}` and `{CONTEXT}`, and the file has `{field}`; for the \
             rest there is `import`"
        ));
    }
    for (field, value) in fields {
        if !value.is_object() && !value.is_null() {
            return wrong(format!("`{field}` must be an object"));
        }
        if has_hidden(value) {
            return wrong(format!(
                "a text in `{field}` has `{HIDDEN}`, which is what scm shows in place of a secret; put in the \
                 real text, or remove the field"
            ));
        }
    }
    // Any other text can have stars in it, such as a system prompt.
    if let Some(field) = masked_suspect(given) {
        return wrong(format!(
            "`{field}` has a mask, as a service shows in place of a secret; put in the secret, or remove the field"
        ));
    }
    refuse_wrong("TargetContextUpdateSchema", "profile", given)
}
