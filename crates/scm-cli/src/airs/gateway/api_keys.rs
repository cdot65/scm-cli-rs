//! `scm airs gateway service-api-keys` and `user-api-keys`: the keys with which programs and people use the AI
//! Gateway, in one workspace.
//!
//! Only the list says which workspace it is for. Every other call takes the ID of a key alone, so what was read is
//! what tells whether a key may be touched.

use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::gateway::AIGatewayWorkspaceScopedListOptions;
use scm_sdk::airs::gateway::models::{
    GatewayApiKeyUpdateRequest, GatewayServiceApiKeyCreateRequest, GatewayUserApiKeyCreateRequest,
};
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::integration_workspaces::REPORTED_OF_LIMIT;
use super::{Gateway, HOST, refuse_lost_addresses, told};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::redact::{self, looks_random};
use crate::resource::{
    Failure, Field, Found, IdForm, Identity, More, Names, Need, Resource, Shows, WhenUnchanged,
    WorkspaceForm, is_same,
};

/// What tells the two kinds apart.
#[derive(Clone, Copy)]
struct Kind {
    name: &'static str,
    one: &'static str,
    about: &'static str,
    path: &'static str,
    /// What the service calls it.
    type_: &'static str,
    /// What is needed of a new one.
    create_schema: &'static str,
    is_of_user: bool,
}

const SERVICE: Kind = Kind {
    name: "service-api-keys",
    one: "service API key",
    about: "API keys of the AI Gateway for programs",
    path: "/api-keys/service",
    type_: "workspace-service",
    create_schema: GatewayServiceApiKeyCreateRequest::SCHEMA,
    is_of_user: false,
};

const USER: Kind = Kind {
    name: "user-api-keys",
    one: "user API key",
    about: "API keys of the AI Gateway for people",
    path: "/api-keys/user",
    type_: "workspace-user",
    create_schema: GatewayUserApiKeyCreateRequest::SCHEMA,
    is_of_user: true,
};

/// What the service takes in a change. `reset_usage` is an order and none of them.
const TAKEN: [&str; 9] = [
    "name",
    "description",
    "scopes",
    "rate_limits",
    "usage_limits",
    "defaults",
    "alert_emails",
    "expires_at",
    "rotation_policy",
];

/// When something happens next. The service moves it on by itself, so `scm` shows it, and sends it back only while
/// what decides it stays. The vendor lets a user set it too, and `scm` refuses that.
const NEXT: [(&str, &str, &[&str]); 2] = [
    (
        "usage_limits",
        "next_usage_reset_at",
        &["periodic_reset", "periodic_reset_days"],
    ),
    ("rotation_policy", "next_rotation_at", &["rotation_period"]),
];

/// What a real service has at the top of its answer, and no document. It sets them by itself, some only with the first
/// change, so another value is no fault of a change. What a user can set of `allow_config_override` is in `defaults`.
const OWN: [&str; 8] = [
    "/allow_config_override",
    "/api_key_defaults_id",
    "/created_by",
    "/expiry_enforced",
    "/last_reset_at",
    "/last_rotated_at",
    "/last_updated_by",
    "/next_usage_reset_at",
];

/// What `scm` never takes from a file inside an object that a change takes.
const REPORTED: [&str; 9] = [
    "/usage_limits/next_usage_reset_at",
    "/rotation_policy/next_rotation_at",
    "/usage_limits/id",
    "/usage_limits/created_at",
    "/usage_limits/current_usage",
    "/usage_limits/is_exhausted_alerts_sent",
    "/usage_limits/is_threshold_alerts_sent",
    "/usage_limits/last_reset_at",
    "/usage_limits/last_updated_at",
];

const LOST: &str = "the key is there without it; in the same workspace, `rotate` gives it another value, and \
                    `delete` revokes it";

const LOST_ROTATION: &str = "the old value may stop working soon; run `rotate` again in the same workspace to get \
                             a new one";

const ROTATED: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Key", "/key"),
    Column::new("Old value works until", "/key_transition_expires_at"),
];

pub(super) fn service_api_keys() -> Resource<Gateway> {
    api_keys(SERVICE).create(async |gateway, body: GatewayServiceApiKeyCreateRequest| {
        let keys = gateway.client.api_keys();
        let options = without_response_defaults()?;
        keys.create_service(&body, Some(&options)).await
    })
}

pub(super) fn user_api_keys() -> Resource<Gateway> {
    api_keys(USER).create(async |gateway, body: GatewayUserApiKeyCreateRequest| {
        let keys = gateway.client.api_keys();
        let options = without_response_defaults()?;
        keys.create_user(&body, Some(&options)).await
    })
}

/// All of a kind but `create`, whose body has a type of its own.
fn api_keys(kind: Kind) -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: kind.name,
            one: kind.one,
            about: kind.about,
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        HOST,
        Gateway::connect,
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, |gateway, id| {
        gateway.in_workspace(&id)
    })
    .fields(fields(kind))
    .fields(REPORTED.map(|at| Field::read_only("reported").at(at).only_in_json()))
    .fields(OWN.map(|at| Field::read_only("own").at(at).only_in_json()))
    .shown_once("create", "/key")
    .if_lost("create", LOST)
    .shown_once("rotate", "/key")
    .if_lost("rotate", LOST_ROTATION)
    // It is for people to read, but anything can be in it.
    .secret_unless(
        "/defaults/metadata/**",
        WhenUnchanged::SendBack,
        |holder, name| {
            let value = holder
                .get(name)
                .or_else(|| holder.get(name.parse::<usize>().ok()?));
            let text = value.and_then(Value::as_str);
            text.is_some_and(|text| !looks_random(text))
        },
    )
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .settle(settle)
    .settle_after(settle_after)
    .prepare(prepare)
    .prepare_with(move |gateway, body, current| {
        let schema = if current.is_some() {
            GatewayApiKeyUpdateRequest::SCHEMA
        } else {
            body["type"] = kind.type_.into();
            body["organisation_id"] = gateway.tsg_id.as_str().into();
            body["workspace_id"] = gateway.client.workspace_id().into();
            kind.create_schema
        };
        refuse_wrong(schema, kind.one, body)
    })
    .saved_note(|key| {
        let expires = key["expires_at"].as_str().and_then(time)?;
        let is_over = expires <= OffsetDateTime::now_utc();
        is_over.then(|| "its `expires_at` is in the past, so the key does not work".into())
    });
    // The SDK and the vendor's documents know only some of these.
    let resource = REPORTED.into_iter().fold(resource, Resource::untyped);
    let resource = ["/status", "/masked_key", "/creation_mode", "/created_at"]
        .into_iter()
        .chain(["/last_updated_at", "/allowed_ips"])
        .chain(OWN)
        .fold(resource, Resource::untyped);
    with_calls(with_notes(resource), kind)
}

fn fields(kind: Kind) -> Vec<Field> {
    let mut fields = vec![
        Field::text("description", "What it is for; an empty text removes it"),
        Field::texts("scope", "What the key may do, such as completions.write")
            .at("/scopes")
            .heading("Scopes")
            .required()
            .in_list(),
        Field::text(
            "expires-at",
            "When it stops working, such as 2027-01-31T00:00:00Z; an empty text removes it",
        )
        .in_list(),
        Field::texts(
            "alert-email",
            "Who hears of a limit that is almost used up, once for each",
        )
        .at("/alert_emails")
        .heading("Alert emails"),
        Field::only_in_file("usage-limits"),
        Field::only_in_file("rate-limits"),
        Field::only_in_file("defaults"),
        Field::only_in_file("rotation-policy"),
        Field::read_only("status").in_list(),
        Field::read_only("masked-key").in_list(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("type").only_in_json(),
        Field::read_only("creation-mode").only_in_json(),
        Field::read_only("workspace-id").only_in_json(),
        Field::read_only("organisation-id").only_in_json(),
        Field::read_only("object").only_in_json(),
        // No request can have it, and without it the key could work from everywhere.
        Field::read_only("allowed-ips").only_in_json().must_stay(),
    ];
    if kind.is_of_user {
        let user = Field::text("user-id", "UUID of the person who gets the key");
        fields.insert(
            0,
            user.heading("User ID")
                .required()
                .only_on_create()
                .in_list(),
        );
    } else {
        fields.push(Field::read_only("user-id").only_in_json());
    }
    fields
}

fn with_notes(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .create_note(
            "`usage_limits`, `rate_limits`, `defaults` and `rotation_policy` need `--file`. The known scopes are \
             `agents.invoke`, `completions.write`, `logs.write`, `mcp.invoke` and `prompts.render`. There may be \
             others, so scm sends what you give. scm cannot set `next_usage_reset_at` or `next_rotation_at`, and \
             refuses a file that wants to. The vendor's documents do not say whether a `credit_limit` of the type \
             `cost` is in cents or in dollars. In `defaults`, `config_id` is that of a config in the same workspace, \
             and scm does not look for it.",
        )
        .update_note(
            "What is given for `--scope` or `--alert-email` takes the place of the whole list. With another scope, \
             everybody who has the key can do more. For the limits, `defaults` and `rotation_policy`, use `import` \
             with a file that has the name or the ID, and what should change. `reset-usage` starts to count the \
             usage from zero again.",
        )
        .change_note(
            "It is not proven that the service keeps what a change leaves out, so scm sends everything back that it \
             shows. The vendor's documents do not say that it shows `rotation_policy`: if the key has one and `get` \
             does not show it, look at it afterwards in Strata Cloud Manager.",
        )
        .export_note(
            "An export has no key, so `import` changes API keys and creates none. scm cannot set \
             `next_usage_reset_at` or `next_rotation_at`. It refuses a time there that is not the one of the key, \
             unless that time is over and the file also says how often. What the file leaves out stays, null takes \
             a setting away, and a list takes the place of the whole list.",
        )
        .delete_help("This revokes the key: whatever uses it stops working.")
        .delete_warning(async |_, _| {
            Ok(Some(
                "which revokes it, so whatever uses it stops working".into(),
            ))
        })
}

fn with_calls(resource: Resource<Gateway>, kind: Kind) -> Resource<Gateway> {
    resource
        .list_with_total(async move |gateway, _| list(&gateway, kind).await)
        .get_checked(async move |gateway, id| get(&gateway, kind, &id).await)
        .update(
            async move |gateway, found, body: GatewayApiKeyUpdateRequest| {
                update(&gateway, kind, &found.id, &body).await
            },
        )
        .delete(async move |gateway, found| {
            let keys = gateway.client.api_keys();
            if kind.is_of_user {
                keys.delete_user(&found.id, None).await
            } else {
                keys.delete_service(&found.id, None).await
            }
        })
        .action(
            rotate_command(),
            Shows::Other(ROTATED),
            async move |gateway, found, matches| {
                let answer = rotate(&gateway, kind, &found.id, transition(&matches)).await?;
                let until = answer["key_transition_expires_at"]
                    .as_str()
                    .and_then(time)
                    .and_then(|time| flags::in_utc(time.replace_nanosecond(0).unwrap_or(time)));
                // Nothing else of the answer: it could have the key in it once more.
                Ok(json!({
                    "id": found.id, "key": answer["key"], "key_transition_expires_at": until,
                }))
            },
        )
        .action_note("rotate", |answer| {
            Some(match answer["key_transition_expires_at"].as_str() {
                Some(until) => format!("the old value works until {until}"),
                None => "the service did not say until when the old value works".into(),
            })
        })
        .plan("rotate", move |key, matches| {
            let time = match transition(matches) {
                Some(transition) => format!("another {}", transition.text),
                None => "a time that the service chooses".into(),
            };
            let label = label(kind, key);
            Ok(format!("{label}, whose old value works for {time}"))
        })
        .action(
            reset_command(),
            Shows::Item,
            async move |gateway, found, _| reset_usage(&gateway, kind, &found).await,
        )
        .sends_item("reset-usage")
        .plan("reset-usage", move |key, _| {
            let label = label(kind, key);
            Ok(format!(
                "of {label}, which then has its whole usage limit again"
            ))
        })
}

fn label(kind: Kind, key: &Value) -> String {
    let text = |field: &str| key[field].as_str().unwrap_or_default();
    format!("the {} {} (ID {})", kind.one, text("name"), text("id"))
}

fn rotate_command() -> Command {
    let transition = Arg::new("transition")
        .long("transition")
        .value_name("DURATION")
        .value_parser(Transition::parse)
        .help(
            "How long the old value keeps working, with its unit: `30m`, `2h` or `7d`, and at least `30m`; without \
             the flag, the service chooses",
        );
    Command::new("rotate")
        .about("Give one API key a new value; the old one keeps working for a time")
        .args([transition, flags::force(), flags::dry_run()])
        .after_help(
            "Limits, scopes and the expiry stay as they are, and no flag changes them here. Nobody says what becomes \
             of the values before when a key is rotated again while an old one still works, so wait until the time \
             is over.",
        )
}

fn reset_command() -> Command {
    Command::new("reset-usage")
        .about("Start to count the usage of one API key from zero again")
        .args([flags::force(), flags::dry_run()])
        .after_help(
            "The service takes this order only in a change, so scm sends back all that it shows of the key, and looks \
             afterwards whether that is still there.",
        )
}

/// How long the old value of a key keeps working. A number without its unit is refused: the service counts in
/// milliseconds, and other flags in seconds.
#[derive(Clone)]
struct Transition {
    text: String,
    milliseconds: u64,
}

impl Transition {
    const LEAST: u64 = 30 * 60_000;

    /// Clap's text is never shown.
    fn parse(text: &str) -> Result<Self, &'static str> {
        let units = [('m', 60_000), ('h', 3_600_000), ('d', 86_400_000)];
        let mut units = units.into_iter();
        let count_and_unit = units.find_map(|(name, unit)| Some((text.strip_suffix(name)?, unit)));
        let (count, unit) = count_and_unit.ok_or("no unit")?;
        let is_number = (1..=4).contains(&count.len()) && count.bytes().all(|b| b.is_ascii_digit());
        // Before it is multiplied, which a larger number would not survive.
        if !is_number {
            return Err("no number");
        }
        let count: u64 = count.parse().map_err(|_| "no number")?;
        let milliseconds = count * unit;
        (milliseconds >= Self::LEAST)
            .then(|| Self {
                text: text.into(),
                milliseconds,
            })
            .ok_or("not a time")
    }
}

fn transition(matches: &ArgMatches) -> Option<&Transition> {
    matches.get_one("transition")
}

// Calls.

/// The keys of the workspace, and whether there are more. The SDK can ask for no page.
async fn list(gateway: &Gateway, kind: Kind) -> SdkResult<(Vec<Value>, More)> {
    let unknown = || SdkError::new(ErrorKind::Decode);
    let workspace = gateway.client.workspace_id();
    let workspace = workspace.ok_or_else(|| SdkError::new(ErrorKind::Configuration))?;
    let query = AIGatewayWorkspaceScopedListOptions::new(workspace);
    let options = without_response_defaults()?;
    let keys = gateway.client.api_keys();
    let answer = if kind.is_of_user {
        keys.list_user(&query, Some(&options)).await
    } else {
        keys.list_service(&query, Some(&options)).await
    };
    let answer = match answer {
        Ok(answer) => serde_json::to_value(answer).map_err(|_| unknown())?,
        // The SDK insists on a total, which other lists of the gateway do not have. So it is read once more.
        Err(error) if error.kind() == ErrorKind::Decode => {
            let query = [("workspace_id".into(), workspace.into())];
            let request = RawRequest::read(kind.path).query(query);
            let client = gateway.client.client();
            client.send_json(request, Some(&options)).await?
        }
        Err(error) => return Err(error),
    };
    let sent = answer["data"].as_array().ok_or_else(unknown)?;
    let more = told(&answer, sent.len())?;
    // Nothing may touch a key of another workspace, should the service send one.
    let own = sent
        .iter()
        .filter(|key| is_in(workspace, key) != Some(false));
    Ok((own.map(read).collect::<SdkResult<_>>()?, more))
}

/// Whether an item, such as a key, says that it is in the workspace. The vendor's documents do not say that it always does, or that
/// it is the UUID.
pub(super) fn is_in(workspace: &str, item: &Value) -> Option<bool> {
    let own = item["workspace_id"].as_str();
    let own = own.filter(|own| IdForm::Uuid.fits(own))?;
    Some(IdForm::Uuid.is_same(own, workspace))
}

/// One key, if it is in the workspace. The service gets no workspace with this call, or with any that changes one.
async fn get(gateway: &Gateway, kind: Kind, id: &str) -> Result<Value, Failure> {
    let keys = gateway.client.api_keys();
    let options = without_response_defaults()?;
    let key = if kind.is_of_user {
        keys.get_user(id, Some(&options)).await?
    } else {
        keys.get_service(id, Some(&options)).await?
    };
    let key = read(&key)?;
    let elsewhere = |what: &str| {
        let one = kind.one;
        Err(Failure::Own(Error::Operational(format!(
            "the {one} with that ID {what}"
        ))))
    };
    match is_in(gateway.client.workspace_id().unwrap_or_default(), &key) {
        Some(true) => Ok(key),
        Some(false) => elsewhere("belongs to another workspace than the one given"),
        None => {
            let (items, _) = list(gateway, kind).await?;
            let own = |item: &Value| item["id"].as_str().map(str::to_owned);
            let mut ids = items.iter().filter_map(own);
            if ids.any(|own| IdForm::Uuid.is_same(&own, id)) {
                return Ok(key);
            }
            elsewhere(
                "does not say which workspace it belongs to, and is not in the list of the one given",
            )
        }
    }
}

async fn update(
    gateway: &Gateway,
    kind: Kind,
    id: &str,
    body: &GatewayApiKeyUpdateRequest,
) -> SdkResult<impl Serialize + use<>> {
    let keys = gateway.client.api_keys();
    let options = without_response_defaults()?;
    if kind.is_of_user {
        keys.update_user(id, body, Some(&options)).await
    } else {
        keys.update_service(id, body, Some(&options)).await
    }
}

/// Sent without the SDK's own call. That fails if the answer has no time in it, and the new value, which nothing
/// shows again, would be lost.
async fn rotate(
    gateway: &Gateway,
    kind: Kind,
    id: &str,
    transition: Option<&Transition>,
) -> Result<Value, Error> {
    let body = match transition {
        Some(transition) => json!({"key_transition_period_ms": transition.milliseconds}),
        None => json!({}),
    };
    let method = "POST".parse();
    let method = method.map_err(|_| SdkError::new(ErrorKind::Configuration))?;
    let request = RawRequest::new(method, kind.path)
        .segment(id)?
        .segment("rotate")?
        .json_value(&body, 1024)?;
    let answer = gateway.client.client().send_json(request, None).await;
    answer.map_err(Error::of_gateway)
}

/// Gives the order in a change that changes nothing else, and looks afterwards whether that is so.
async fn reset_usage(gateway: &Gateway, kind: Kind, found: &Found) -> Result<Value, Error> {
    let (id, before) = (&found.id, &found.item);
    let mut body = json!({});
    prepare(&mut body, Some(before))?;
    body["reset_usage"] = true.into();
    refuse_wrong(GatewayApiKeyUpdateRequest::SCHEMA, kind.one, &body)?;
    let body = serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    update(gateway, kind, id, &body).await?;
    let done = format!("the usage of {} was reset", label(kind, before));
    let now = get(gateway, kind, id).await.map_err(|failure| {
        let why = Error::from(failure);
        Error::Operational(format!(
            "{done}, but what the key has now is not known: {why}; look at it with `get`"
        ))
    })?;
    // The same as after any other change, which here should have left the key as it was.
    let (mut old, mut wanted, mut new) = (before.clone(), before.clone(), now.clone());
    settle_after(&mut old, &mut wanted, &mut new);
    let sent = |key: &Value| {
        let mut sent = json!({});
        prepare(&mut sent, Some(key)).map(|()| without_next(sent))
    };
    let (old, new) = (sent(&wanted)?, sent(&new)?);
    let lost = TAKEN
        .into_iter()
        .filter(|name| !is_same(old.get(name), new.get(name)));
    let lost: Vec<String> = lost.map(|name| format!("`{name}`")).collect();
    if lost.is_empty() {
        return Ok(now);
    }
    Err(Error::Operational(format!(
        "{done}, but {} is not what it was, although nothing was to change it; look at it with `get`",
        lost.join(", ")
    )))
}

// Forms.

/// What was read, in one form for what the service can say in several. The vendor's documents have the key itself in
/// it, which `scm` takes out.
fn read(key: &impl Serialize) -> SdkResult<Value> {
    let item = serde_json::to_value(key);
    let mut item = item.map_err(|_| SdkError::new(ErrorKind::Decode))?;
    let fields = item
        .as_object_mut()
        .ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    if let Some(Value::String(key)) = fields.remove("key") {
        let _ = redact::learn(&key);
    }
    // The name of an order. Nobody says what the number means that comes under it.
    fields.remove("reset_usage");
    let limits = fields.get_mut("rate_limits").and_then(Value::as_array_mut);
    for limit in limits.into_iter().flatten() {
        if let Some(parts) = limit.as_object_mut() {
            parts.retain(|part, _| !REPORTED_OF_LIMIT.contains(&part.as_str()));
        }
    }
    settle_forms(fields);
    Ok(item)
}

fn time(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

/// One form for what the service or a file can say in several. What no form fits stays, and is refused.
fn settle_forms(key: &mut Map<String, Value>) {
    for name in ["usage_limits", "rotation_policy", "defaults"] {
        if let Some(parts) = key.get_mut(name).and_then(Value::as_object_mut) {
            if let Some(Value::Object(metadata)) = parts.get_mut("metadata") {
                metadata.retain(|_, value| !value.is_null());
                if metadata.is_empty() {
                    parts.remove("metadata");
                }
            }
            parts.retain(|_, value| !value.is_null());
        }
    }
    let of_objects = NEXT.map(|(object, next, _)| (object, Some(next)));
    for (name, inner) in of_objects.into_iter().chain([("expires_at", None)]) {
        let value = key.get_mut(name);
        let value = value.and_then(|value| match inner {
            Some(inner) => value.get_mut(inner),
            None => Some(value),
        });
        if let Some(value) = value
            && let Some(utc) = value.as_str().and_then(time).and_then(flags::in_utc)
        {
            *value = utc.into();
        }
    }
    for name in TAKEN {
        let is_empty = match key.get(name) {
            Some(Value::String(text)) => text.is_empty() && name != "name",
            Some(Value::Array(list)) => list.is_empty() && name != "scopes",
            Some(Value::Object(parts)) => parts.is_empty(),
            _ => false,
        };
        if is_empty {
            key.insert(name.into(), Value::Null);
        }
    }
}

/// Whether a config can be overridden is a setting of the user, so it is compared. But the service puts `false` there
/// by itself with a change, if nothing else is to be there, and that lets nobody do more.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    const NAME: &str = "allow_config_override";
    let is_set = |key: &Value| !key["defaults"][NAME].is_null();
    if before.is_null() || is_set(result) {
        return;
    }
    if let Some(defaults) = now["defaults"].as_object_mut()
        && defaults.get(NAME) == Some(&Value::Bool(false))
    {
        defaults.remove(NAME);
        if defaults.is_empty() {
            now["defaults"] = Value::Null;
        }
    }
    // Any other value that comes by itself is no field that the service adds.
    if let Some(defaults) = result["defaults"].as_object_mut() {
        defaults.insert(NAME.into(), Value::Null);
    }
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if !matches!(given["reset_usage"], Value::Null | Value::Bool(false)) {
        return Err(Error::Operational(
            "`reset_usage` is an order and no property of a key; remove the field, and use the command `reset-usage`"
                .into(),
        ));
    }
    for (object, next, periods) in NEXT {
        let Some(wanted) = given[object].get(next) else {
            continue;
        };
        let now = &before[object][next];
        let [wanted_time, now_time] = [wanted, now].map(|value| value.as_str().and_then(time));
        let is_same = wanted == now || (wanted_time.is_some() && wanted_time == now_time);
        // The service has moved on since an export, or is to find the time itself.
        let is_over = wanted_time.is_some_and(|time| time <= OffsetDateTime::now_utc());
        let has_period = periods
            .iter()
            .any(|period| !given[object][period].is_null());
        if !is_same && !(has_period && (is_over || wanted.is_null())) {
            return Err(Error::Operational(format!(
                "`{object}.{next}` is not what the key has, and scm cannot set it; remove the field"
            )));
        }
    }
    let Some(after) = after.as_object_mut() else {
        return Ok(());
    };
    after.remove("reset_usage");
    settle_forms(after);
    if let Some(before) = before.as_object_mut() {
        for name in TAKEN {
            for key in [&mut *before, &mut *after] {
                key.entry(name).or_insert(Value::Null);
            }
        }
    }
    Ok(())
}

/// Completes a change with what the key has, because nobody says whether the service keeps what is left out. Only
/// `create` has no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(
            "the definition of an API key must be an object".into(),
        ));
    };
    let Some(current) = current else {
        fields.retain(|_, value| !value.is_null());
        return Ok(());
    };
    refuse_lost_addresses("key", current)?;
    for name in TAKEN {
        if !fields.contains_key(name) && !current[name].is_null() {
            fields.insert(name.into(), current[name].clone());
        }
    }
    for (object, next, periods) in NEXT {
        let Some(parts) = fields.get_mut(object).and_then(Value::as_object_mut) else {
            continue;
        };
        parts.retain(|part, _| part != next && !REPORTED_OF_LIMIT.contains(&part.as_str()));
        let before = &current[object];
        let is_as_before = |period: &&str| is_same(parts.get(*period), before.get(*period));
        // The SDK takes no time beside a period of rotation, which decides it.
        let is_decided = object == "rotation_policy" && parts.contains_key("rotation_period");
        if periods.iter().all(is_as_before) && !is_decided && !before[next].is_null() {
            parts.insert(next.into(), before[next].clone());
        }
        // Left out, one that was there might stay.
        for period in periods {
            if !parts.contains_key(*period) && !before[period].is_null() {
                parts.insert((*period).into(), Value::Null);
            }
        }
    }
    if let Some(defaults) = fields.get_mut("defaults").and_then(Value::as_object_mut)
        && !current["defaults"]["metadata"].is_null()
    {
        defaults.entry("metadata").or_insert_with(|| json!({}));
    }
    // The service takes no null for these.
    for (name, nothing) in [("description", json!("")), ("alert_emails", json!([]))] {
        if let Some(value @ Value::Null) = fields.get_mut(name) {
            *value = nothing;
        }
    }
    Ok(())
}

/// Without the times that move on by themselves.
fn without_next(mut key: Value) -> Value {
    for (object, next, _) in NEXT {
        if let Some(parts) = key[object].as_object_mut() {
            parts.remove(next);
        }
    }
    key
}
