//! `scm airs gateway deployments`: gateways that a customer runs, for the whole tenant.
//!
//! The service makes a secret for one, or two, and shows them once: in the answer to a new deployment, and in that to
//! a change with the order to rotate them. The SDK's own calls fail on an answer that lacks something else, which
//! would lose the secrets, so `scm` sends these two requests itself.

use clap::{ArgMatches, Command};
use scm_sdk::airs::gateway::models::{
    GatewayDeploymentCreateRequest, GatewayDeploymentUpdateRequest,
};
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::mcp_integrations::foreign;
use super::{Gateway, HOST, read_of, told};
use crate::airs::refuse_wrong;
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::looks_random;
use crate::resource::{
    Failure, Field, Found, IdForm, Identity, More, Names, Resource, Shows, WhenUnchanged,
    WorkspaceForm, has_mask, is_same,
};
use crate::shortcut::Program;

const ONE: &str = "deployment";
const SETTINGS: &str = "auth_settings";
const PATH: &str = "/deployments";
/// The longest body of a request that `scm` sends itself.
const LONGEST: usize = 1 << 20;

/// What the service takes in a change and shows.
const TAKEN: [&str; 7] = [
    "name",
    "type",
    "status",
    "deployment_config",
    "is_default",
    SETTINGS,
    "tags",
];

/// The same in `auth_settings`.
const TAKEN_SETTINGS: [&str; 8] = [
    "gateway_base_url",
    "mcp_gateway_base_url",
    "is_dataservice_hosted",
    "is_playground_proxy_allowed",
    WORKSPACES,
    SUBJECTS,
    MAPPING,
    ALL_WORKSPACES,
];

/// Those that a service may show as empty, as null or not at all, which all mean the same. Without a word about all
/// workspaces, it does not serve all of them.
const MAY_BE_EMPTY: [&str; 4] = [WORKSPACES, SUBJECTS, MAPPING, ALL_WORKSPACES];

/// What is there too, and no request of the SDK or the vendor's documents has.
const SHOWN_SETTINGS: [&str; 3] = [
    "private_link_endpoint",
    "use_private_link_proxy",
    "disable_portkey_gateway",
];

const WORKSPACES: &str = "workspaces_allowed";
const ALL_WORKSPACES: &str = "allow_all_workspaces";
const SUBJECTS: &str = "jwt_subs_allowed";
/// From a subject to the slug of a workspace. The service lets both in, whatever the lists say.
const MAPPING: &str = "jwt_sub_workspace_mapping";

/// The lists that a shorter one most likely takes nothing from, and the order that does.
const LISTS: [(&str, &str); 2] = [
    (WORKSPACES, "remove_workspaces_allowed"),
    (SUBJECTS, "remove_subs_allowed"),
];

/// Booleans in a request, and numbers in an answer.
const BOOLEANS: [&str; 2] = ["/is_default", "/auth_settings/allow_all_workspaces"];

/// What is in the answer to both commands, and goes to the file.
const CLIENT_AUTH: &str = "/client_auth";
const PASSWORD: &str = "/credentials/password";
const USER_NAME: &str = "/credentials/username";

const ROTATE: &str = "rotate-credentials";

const LOST: &str = "the deployment is there without it; look for it with `list`, and `rotate-credentials` makes \
                    another `client_auth` for it";

const LOST_ROTATION: &str = "the old credentials may no longer work; run `rotate-credentials` again to get another `client_auth`";

const NO_PASSWORD: &str = "the vendor's documents promise it only for a new deployment of a tenant with registry credentials, and one that is masked, also in part, does not count";

const ROTATED: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Client auth", CLIENT_AUTH),
    Column::new("Username", USER_NAME),
    Column::new("Password", PASSWORD),
];

const PINGED: &[Column] = &[
    Column::new("Status", "/status"),
    Column::new("Gateway base URL", "/gateway_base_url"),
    Column::new("Outbound", "/outbound/status"),
    Column::new("Outbound status code", "/outbound/status_code"),
    Column::new("Version", "/outbound/version"),
    Column::new("Outbound error", "/outbound/error"),
    Column::new("Inbound", "/inbound/status"),
    Column::new("Inbound error", "/inbound/error"),
];

pub(super) fn deployments() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "deployments",
            one: ONE,
            about: "Gateways that you run yourself",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields(fields())
    .hides_unknown_fields()
    .hides_unknown_parts(
        "/auth_settings".into(),
        TAKEN_SETTINGS.into_iter().chain(SHOWN_SETTINGS),
    )
    .hides_unknown_parts("/credentials".into(), ["username", "password"])
    .hides_unknown_parts("/workspaces".into(), ["id", "slug", "name"])
    .address_at("/auth_settings/gateway_base_url")
    .address_at("/auth_settings/mcp_gateway_base_url")
    .address_at("/auth_settings/private_link_endpoint")
    .address_or_name_at("/deployment_config/**")
    // From any subject to a slug.
    .public_at("/auth_settings/jwt_sub_workspace_mapping/*")
    // Nobody can look into a text.
    .secret_unless("/credentials", WhenUnchanged::LeaveOut, |item, name| {
        item[name].is_object()
    })
    .secret_unless(
        "/deployment_config",
        WhenUnchanged::SendBack,
        |item, name| item[name].is_object(),
    )
    // Nobody says what is in it.
    .secret_unless(
        "/deployment_config/**",
        WhenUnchanged::SendBack,
        |holder, name| {
            let value = holder
                .get(name)
                .or_else(|| holder.get(name.parse::<usize>().ok()?));
            let text = value.and_then(Value::as_str);
            text.is_some_and(|text| !looks_random(text))
        },
    )
    .workspaces_at("/auth_settings/workspaces_allowed", WorkspaceForm::Slug)
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file()
    // The SDK has a choice there, in which the sample of the check does not fit.
    .untyped("/status")
    .settle(settle)
    .prepare(prepare)
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            GatewayDeploymentUpdateRequest::SCHEMA
        } else {
            body["organisation_id"] = gateway.tsg_id.as_str().into();
            GatewayDeploymentCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    })
    .settle_after(settle_after)
    .settle_export(settle_export)
    .difference_note(tell);
    with_calls(with_credentials(with_notes(resource))).hand_written(ping_command(), ping)
}

fn fields() -> Vec<Field> {
    let setting = |flag, pointer, help| Field::text(flag, help).at(pointer);
    let in_file = |name, pointer| Field::only_in_file(name).at(pointer).only_in_json();
    let shown = |name, pointer| Field::read_only(name).at(pointer);
    vec![
        Field::text("slug", "A short word for it, which cannot change later")
            .only_on_create()
            .in_list(),
        Field::choice("type", &["production", "non_production"], "What it is for")
            .required()
            .in_list(),
        Field::only_in_file("status").in_list(),
        Field::read_only("connection-status").in_list(),
        Field::boolean(
            "is-default",
            "Whether it is the default deployment of the tenant",
        )
        .in_list(),
        setting(
            "gateway-base-url",
            "/auth_settings/gateway_base_url",
            "Address of the gateway; one with a secret in it belongs in a file",
        ),
        setting(
            "mcp-gateway-base-url",
            "/auth_settings/mcp_gateway_base_url",
            "Its address for MCP; one with a secret in it belongs in a file",
        )
        .heading("MCP gateway base URL"),
        Field::boolean("allow-all-workspaces", "Whether it serves every workspace")
            .at("/auth_settings/allow_all_workspaces"),
        Field::texts(
            "allowed-workspace",
            "Workspace that it serves, by its name, UUID or slug, once for each",
        )
        .at("/auth_settings/workspaces_allowed")
        .heading("Allowed workspaces"),
        Field::only_in_file("auth-settings").only_in_json(),
        in_file(
            "is-dataservice-hosted",
            "/auth_settings/is_dataservice_hosted",
        ),
        in_file(
            "is-playground-proxy-allowed",
            "/auth_settings/is_playground_proxy_allowed",
        ),
        in_file("jwt-subs-allowed", "/auth_settings/jwt_subs_allowed"),
        in_file(
            "jwt-sub-workspace-mapping",
            "/auth_settings/jwt_sub_workspace_mapping",
        ),
        Field::only_in_file("deployment-config").only_in_json(),
        Field::only_in_file("tags").only_in_json(),
        shown(
            "private-link-endpoint",
            "/auth_settings/private_link_endpoint",
        )
        .must_stay(),
        shown(
            "use-private-link-proxy",
            "/auth_settings/use_private_link_proxy",
        )
        .only_in_json()
        .must_stay(),
        shown(
            "disable-portkey-gateway",
            "/auth_settings/disable_portkey_gateway",
        )
        .only_in_json()
        .must_stay(),
        Field::read_only("workspaces").only_in_json().must_stay(),
        shown("username", USER_NAME),
        Field::read_only("credentials").only_in_json(),
        Field::read_only("client-auth").only_in_json(),
        // Only a real tenant has it, and no document.
        Field::read_only("previous-client-auth-expires-at").only_if_there(),
        Field::read_only("created-by").only_in_json(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("last-synced-at"),
        Field::read_only("last-resynced-at"),
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("object").only_in_json(),
    ]
}

fn with_notes(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .create_note(
            "Without `--allowed-workspace` the deployment serves every workspace, as the vendor's documents say. They \
             have `allow_all_workspaces` only for a change, so give it to `update` afterwards. The first active \
             deployment of a tenant always becomes the default one. Nobody says what becomes of the default \
             deployment when another one is made the default. `deployment_config`, `tags` and the other parts of \
             `auth_settings` need `--file`.",
        )
        .update_note(
            "What is given for `--allowed-workspace` takes the place of the whole list. scm names each workspace \
             that is taken away. One that the AI Gateway does not list can only stay, by the ID or the slug that \
             the deployment shows. An empty list means every workspace, so scm refuses to take the last one away. A \
             list does not go with `--allow-all-workspaces true` in the same change, because nobody says which of \
             the two counts; one that is there already stays and is sent too. In a file, null takes away one tag, \
             all tags or `deployment_config`, and what the file leaves out stays.",
        )
        .change_note(
            "It is not proven that the service keeps what a change leaves out, so scm sends back all that it can. No \
             request takes `private_link_endpoint`, `use_private_link_proxy` or `disable_portkey_gateway`: scm looks \
             afterwards whether they are as before. It refuses to change a deployment with a limit that it cannot send back, or one \
             that shows the private link in the place of its address.",
        )
        .export_note(
            "The file has no credentials, so `import` changes deployments and creates none. The IDs of workspaces are \
             those of the tenant that the file comes from.",
        )
        .delete_help(
            "The service archives the deployment and does not erase it. Nobody says whether the gateway can still \
             connect then, whether `list` goes on showing it, or whether `status: active` in a file for `update` \
             brings it back. If `list` still has it, its name finds it too, also beside a new one of that name: \
             then use the ID.",
        )
        .delete_warning(async |_, found| {
            Ok(Some(if found.item["status"] == "archived" {
                "which is archived already".into()
            } else {
                "which archives it; nobody says whether the gateway can still connect then".into()
            }))
        })
        .delete_note(async |_, _| {
            Ok(Some(
                "the service archives a deployment and does not erase it, so `list` may still show it"
                    .into(),
            ))
        })
}

fn with_credentials(resource: Resource<Gateway>) -> Resource<Gateway> {
    let commands = [("create", LOST), (ROTATE, LOST_ROTATION)];
    let resource = commands
        .into_iter()
        .fold(resource, |resource, (command, left)| {
            let resource = resource.if_lost(command, left);
            let resource = ["/id", USER_NAME]
                .into_iter()
                .fold(resource, |resource, at| resource.saved_beside(command, at));
            resource
                .shown_once(command, CLIENT_AUTH)
                .shown_if_sent(command, PASSWORD, NO_PASSWORD)
        });
    resource
        .action(
            Command::new(ROTATE)
                .about("Give one deployment new credentials in the place of the old ones")
                .args([flags::force(), flags::dry_run()])
                .after_help(
                    "The vendor's documents promise a new `client_auth`, and say nothing of the password. \
                     Nobody says how long the old credentials still work, so be ready to give the gateway the new \
                     ones at once. The service takes this order only in a change, so scm sends back all that it \
                     shows of the deployment, and looks afterwards whether that is still there.",
                ),
            Shows::Other(ROTATED),
            async |gateway, found, _| rotate(&gateway, &found).await,
        )
        .sends_item(ROTATE)
        .plan(ROTATE, |deployment, _| {
            Ok(format!(
                "of {}, whose old credentials may stop working at once, because nobody says how long they still work",
                label(deployment)
            ))
        })
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .list_with_total(async |gateway, _| {
            let options = without_response_defaults()?;
            let answer = gateway.client.deployments().list(Some(&options)).await;
            let answer = or_raw(&gateway, answer, &[]).await?;
            let sent = answer["data"].as_array();
            let sent = sent.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
            let more: More = told(&answer, sent.len())?;
            Ok((sent.iter().cloned().map(read).collect::<Vec<Value>>(), more))
        })
        .get(async |gateway, id| {
            let options = without_response_defaults()?;
            let answer = gateway.client.deployments().get(&id, Some(&options)).await;
            or_raw(&gateway, answer, &[&id]).await.map(read)
        })
        .create_checked(async |gateway, body: GatewayDeploymentCreateRequest| {
            let body = serde_json::to_value(body);
            let mut body = body.map_err(|_| SdkError::new(ErrorKind::Validation))?;
            // No document has it for a new one. It is false here, and afterwards it is compared.
            if let Some(settings) = body.get_mut(SETTINGS).and_then(Value::as_object_mut) {
                settings.remove(ALL_WORKSPACES);
            }
            let request = request("POST", None)?.json_value(&body, LONGEST)?;
            let answer = send(&gateway, request).await.map_err(Failure::Own)?;
            Ok::<_, Failure>(made(&answer))
        })
        .update(
            async |gateway, found, body: GatewayDeploymentUpdateRequest| {
                let options = without_response_defaults()?;
                let deployments = gateway.client.deployments();
                deployments.update(&found.id, &body, Some(&options)).await
            },
        )
        .delete(async |gateway, found| {
            let deployments = gateway.client.deployments();
            deployments.delete(&found.id, &gateway.tsg_id, None).await
        })
}

fn label(deployment: &Value) -> String {
    let text = |field: &str| deployment[field].as_str().unwrap_or_default();
    format!("the {ONE} {} (ID {})", text("name"), text("id"))
}

// Calls.

async fn or_raw(
    gateway: &Gateway,
    answer: SdkResult<impl Serialize>,
    path: &[&str],
) -> SdkResult<Value> {
    super::or_raw(
        gateway.client.deployments().client(),
        answer,
        read_of(PATH, path)?,
    )
    .await
}

fn request(method: &str, id: Option<&str>) -> SdkResult<RawRequest> {
    let method = method.parse();
    let method = method.map_err(|_| SdkError::new(ErrorKind::Configuration))?;
    let request = RawRequest::new(method, PATH);
    match id {
        Some(id) => request.segment(id),
        None => Ok(request),
    }
}

async fn send(gateway: &Gateway, request: RawRequest) -> Result<Value, Error> {
    let deployments = gateway.client.deployments();
    let answer = deployments.client().send_json(request, None).await;
    answer.map_err(Error::of_gateway)
}

/// Gives the order in a change that changes nothing else. Whether that is so is looked at after the secrets are in
/// their file.
async fn rotate(gateway: &Gateway, found: &Found) -> Result<Value, Error> {
    let mut body = json!({});
    prepare(&mut body, Some(&found.item))?;
    body["rotate_auth"] = true.into();
    refuse_wrong(GatewayDeploymentUpdateRequest::SCHEMA, ONE, &body)?;
    let request = request("PUT", Some(&found.id))?.json_value(&body, LONGEST)?;
    let mut made = made(&send(gateway, request).await?);
    made["id"] = found.id.as_str().into();
    Ok(made)
}

/// The ID and the credentials in the answer to a request that makes them. No document says where a rotation has them,
/// and other answers have an object `data` with what is new. A text that is masked, also in part, does not count.
fn made(answer: &Value) -> Value {
    let there = |pointer: &str| {
        let places = [answer, &answer["data"]];
        let mut places = places
            .into_iter()
            .filter_map(|place| place.pointer(pointer));
        let is_there = |value: &&Value| match value {
            Value::Null => false,
            Value::String(text) => !text.is_empty() && !has_mask(text),
            _ => true,
        };
        places.find(is_there).cloned()
    };
    // Nothing else of the answer: it could have the secrets in it once more.
    let mut credentials = Map::new();
    for name in ["username", "password"] {
        if let Some(value) = there(&format!("/credentials/{name}")) {
            credentials.insert(name.into(), value);
        }
    }
    json!({
        "id": there("/id"), "client_auth": there("/client_auth"), "credentials": credentials,
    })
}

fn ping_command() -> Command {
    Command::new("ping")
        .about("Check whether the service and one deployment reach each other")
        .arg(flags::item())
        .after_help(
            "The exit code is 1 unless the status is `healthy`, also for `partial`, and the answer is shown then too. \
             The vendor's documents do not say that this changes anything. What it says of an error and of the version \
             can come from the gateway: it is data, and what looks like a secret in it is hidden.",
        )
}

fn ping(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let (answer, label) = deployments().on_items(program, matches, async |gateway, found| {
        let [deployment] = found.as_slice() else {
            return Err(Error::Operational("the deployment was not found".into()));
        };
        let id = deployment["id"].as_str().unwrap_or_default();
        let options = without_response_defaults()?;
        let answer = gateway.client.deployments().ping(id, Some(&options)).await;
        let answer = or_raw(&gateway, answer, &[id, "ping"]).await?;
        Ok((
            foreign(&answer, &answer["gateway_base_url"]),
            label(deployment),
        ))
    })?;
    let output = Output::new(&Globals::from_matches(matches));
    output.item(PINGED, &answer)?;
    match answer["status"].as_str() {
        Some("healthy") => Ok(()),
        // Any other word can be something else than a status.
        Some(status @ ("partial" | "unhealthy")) => Err(Error::Operational(format!(
            "{label} is not healthy, but `{status}`"
        ))),
        _ => Err(Error::Operational(format!(
            "the service does not say that {label} is healthy"
        ))),
    }
}

// Forms.

/// What was read, in the form that a request takes.
fn read(mut item: Value) -> Value {
    for pointer in BOOLEANS {
        if let Some(value) = item.pointer_mut(pointer) {
            // Any other number stays, and stops a change.
            match value.as_u64() {
                Some(0) => *value = false.into(),
                Some(1) => *value = true.into(),
                _ => {}
            }
        }
    }
    if item[SETTINGS][WORKSPACES].is_null()
        && let Some(served) = only_served(&item)
    {
        let forms = served.iter().map(|one| {
            let mut forms = [&one["slug"], &one["id"]].into_iter();
            forms.find(|form| form.is_string()).cloned()
        });
        // If one has neither, `prepare` refuses a change.
        if let Some(forms) = forms.collect::<Option<Vec<Value>>>() {
            item[SETTINGS][WORKSPACES] = forms.into();
        }
    }
    settle_empty(&mut item);
    item
}

/// The `workspaces` of a deployment, if only they say whom it serves, because its settings do not. For an
/// empty list, that is not certain.
fn only_served(item: &Value) -> Option<&Vec<Value>> {
    let settings = item[SETTINGS].as_object()?;
    let has_list = settings.get(WORKSPACES).is_some_and(is_set);
    let is_unsaid = !has_list && settings.get(ALL_WORKSPACES) != Some(&true.into());
    let served = item["workspaces"].as_array()?;
    (is_unsaid && !served.is_empty()).then_some(served)
}

/// Nothing, null and an empty object are the same. Null takes one tag or one entry of the mapping away: the service
/// has only texts there.
fn settle_empty(item: &mut Value) {
    let maps = ["/tags", "/auth_settings/jwt_sub_workspace_mapping"];
    for pointer in maps {
        if let Some(Value::Object(entries)) = item.pointer_mut(pointer) {
            entries.retain(|_, value| !value.is_null());
        }
    }
    for pointer in ["/tags", "/deployment_config"] {
        if let Some(value) = item.pointer_mut(pointer)
            && value.as_object().is_some_and(Map::is_empty)
        {
            *value = Value::Null;
        }
    }
}

/// Indexing would put a null in the place of a setting that is not there.
fn setting<'i>(item: &'i mut Value, name: &str) -> Option<&'i mut Value> {
    item.get_mut(SETTINGS)?.get_mut(name)
}

fn is_set(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
        Value::Bool(true) => true,
    }
}

fn refuse(why: String) -> Result<(), Error> {
    Err(Error::Operational(why))
}

/// `before` is null for a new deployment.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_orders(before, given)?;
    settle_empty(after);
    let is_new = before.is_null();
    let is_all = given[SETTINGS][ALL_WORKSPACES] == true;
    if is_new && is_all {
        return refuse(format!(
            "the vendor's documents have `{SETTINGS}.{ALL_WORKSPACES}` only for a change; leave it out, because a new \
             deployment without a list of workspaces serves every one, or use `update --allow-all-workspaces true` \
             afterwards"
        ));
    }
    for (list, _) in LISTS {
        let before_list = before[SETTINGS][list].clone();
        let known = before["workspaces"].clone();
        let Some(wanted) = setting(after, list) else {
            continue;
        };
        let Some(entries) = wanted.as_array_mut() else {
            continue;
        };
        if list == WORKSPACES {
            as_shown(entries, &before_list, &known);
            refuse_unclear(entries, &before_list, &known)?;
        }
        let mut seen: Vec<Value> = Vec::new();
        entries.retain(|entry| {
            let is_first = !seen.contains(entry);
            seen.push(entry.clone());
            is_first
        });
        // The order says nothing.
        if has_same(entries, &before_list) {
            *wanted = before_list;
        }
    }
    if is_new {
        return Ok(());
    }
    keep_empty(before, after);
    let names_some = given[SETTINGS][WORKSPACES].as_array();
    let names_some = names_some.is_some_and(|list| !list.is_empty());
    let is_other = |name: &str| !is_same(before[SETTINGS].get(name), after[SETTINGS].get(name));
    if after[SETTINGS][ALL_WORKSPACES] == true
        && names_some
        && (is_other(WORKSPACES) || is_other(ALL_WORKSPACES))
    {
        return refuse(format!(
            "with `{SETTINGS}.{ALL_WORKSPACES}` the deployment serves every workspace, and nobody says what a list \
             means then; set it to false in the same change, or name no workspace"
        ));
    }
    let is_open = |item: &Value| {
        !is_set(&item[SETTINGS][WORKSPACES]) && item[SETTINGS][ALL_WORKSPACES] != true
    };
    if is_open(after) && !is_open(before) {
        return refuse(format!(
            "`{SETTINGS}.{WORKSPACES}` would be empty, and the vendor's documents say that the deployment then serves \
             every workspace; name at least one, or use `--allow-all-workspaces true` if that is what you want"
        ));
    }
    refuse_mapped(before, after)
}

/// Leaves what is empty before and after a change in the form that it has.
fn keep_empty(before: &Value, after: &mut Value) {
    let Some(settings) = after.get_mut(SETTINGS).and_then(Value::as_object_mut) else {
        return;
    };
    for name in MAY_BE_EMPTY {
        let had = before[SETTINGS].get(name);
        if settings.get(name).is_some_and(is_set) || had.is_some_and(is_set) {
            continue;
        }
        match had {
            Some(had) => settings.insert(name.into(), had.clone()),
            None => settings.remove(name),
        };
    }
    if has_nothing(settings) && !before[SETTINGS].is_object() {
        match before.get(SETTINGS) {
            Some(had) => after[SETTINGS] = had.clone(),
            None => remove(after, SETTINGS),
        }
    }
}

fn has_nothing(settings: &Map<String, Value>) -> bool {
    settings.values().all(Value::is_null)
}

/// Refuses a list of workspaces with one that could be another than it seems, because the slug of it, or of one that
/// goes, is not known. The same one could else be new and be taken away in one change.
fn refuse_unclear(entries: &[Value], shown: &Value, known: &Value) -> Result<(), Error> {
    let shown = shown.as_array().map(Vec::as_slice).unwrap_or_default();
    let known = known.as_array().map(Vec::as_slice).unwrap_or_default();
    let is_id = |entry: &&Value| entry.as_str().is_some_and(|text| IdForm::Uuid.fits(text));
    let mut new = entries
        .iter()
        .filter(|entry| !shown.contains(entry))
        .peekable();
    if new.peek().is_none() {
        return Ok(());
    }
    if let Some(id) = new.find(is_id).and_then(Value::as_str) {
        return refuse(format!(
            "the service wants the slug of a workspace, and the AI Gateway lists none with the ID {id}; it lists only \
             active workspaces that the service account may use"
        ));
    }
    let has_slug = |entry: &Value| {
        let mut known = known.iter().filter(|one| is_workspace(one, entry));
        known.any(|one| one["slug"].is_string())
    };
    let mut gone = shown.iter().filter(|entry| !entries.contains(entry));
    let unclear = gone.find(|entry| is_id(entry) && !has_slug(entry));
    if let Some(id) = unclear.and_then(Value::as_str) {
        return refuse(format!(
            "the deployment serves the workspace with the ID {id} and does not show its slug, so scm cannot tell \
             whether it is one of those that you named; change the list in Strata Cloud Manager"
        ));
    }
    Ok(())
}

/// Refuses to take away who or what the mapping still lets in.
fn refuse_mapped(before: &Value, after: &Value) -> Result<(), Error> {
    let gone = |list| gone(&before[SETTINGS], after[SETTINGS].get(list), list);
    let (workspaces, subjects) = (gone(WORKSPACES), gone(SUBJECTS));
    let known = before["workspaces"].as_array().map(Vec::as_slice);
    let is_one = |one: &Value, other: &Value| {
        let mut known = known.unwrap_or_default().iter();
        is_same_entry(one, other)
            || known.any(|known| is_workspace(known, one) && is_workspace(known, other))
    };
    for (subject, workspace) in after[SETTINGS][MAPPING].as_object().into_iter().flatten() {
        let what = if subjects.iter().any(|gone| gone == subject) {
            format!("the JWT subject {subject}")
        } else if workspaces.iter().any(|gone| is_one(gone, workspace)) {
            format!("the workspace {}", workspace.as_str().unwrap_or_default())
        } else {
            continue;
        };
        return refuse(format!(
            "`{SETTINGS}.{MAPPING}.{subject}` still names {what}, and the vendor's documents say that the service lets \
             in whatever the mapping names; set that entry to null in a file with the same change"
        ));
    }
    Ok(())
}

/// Refuses what looks like a property of a deployment in a file, and is an order or cannot be set.
fn refuse_orders(before: &Value, given: &Value) -> Result<(), Error> {
    let is_given = |value: &Value| !matches!(value, Value::Null | Value::Bool(false));
    if is_given(&given["rotate_auth"]) {
        return refuse(format!(
            "`rotate_auth` is an order and no property of a deployment; remove the field, and use the command \
             `{ROTATE}`"
        ));
    }
    if is_given(&given["override_existing"]) {
        return refuse(
            "`override_existing` is an order and no property of a deployment, and nobody says what it does; remove \
             the field"
                .into(),
        );
    }
    let settings = &given[SETTINGS];
    for (list, order) in LISTS {
        if is_set(&settings[order]) {
            return refuse(format!(
                "`{SETTINGS}.{order}` is an order and no property of a deployment; give the whole `{SETTINGS}.{list}` \
                 as it should be, and scm takes the others away"
            ));
        }
    }
    for name in SHOWN_SETTINGS {
        let now = &before[SETTINGS][name];
        let is_other = settings.get(name).is_some_and(|wanted| {
            !is_same(Some(wanted), Some(now)) && (is_set(wanted) || is_set(now))
        });
        if is_other {
            return refuse(format!(
                "`{SETTINGS}.{name}` is not what the deployment has, and no request can set it; remove the field, or \
                 change it in Strata Cloud Manager"
            ));
        }
    }
    let is_archived = given["status"] == "archived" && before["status"] != "archived";
    if is_archived {
        return refuse(
            "`status` cannot become `archived` here, because that takes the deployment away; use the command \
             `delete`"
                .into(),
        );
    }
    Ok(())
}

/// Gives each workspace the form that the deployment has for it. The vendor's documents say that this is the slug, but
/// no real tenant showed it, and what is there goes back as it is. A new one has its slug.
fn as_shown(entries: &mut [Value], shown: &Value, known: &Value) {
    for entry in entries {
        let mut known = known.as_array().into_iter().flatten();
        let one = known.find(|one| is_workspace(one, entry));
        let mut shown = shown.as_array().into_iter().flatten();
        let form = shown.find(|shown| {
            is_same_entry(shown, entry) || one.is_some_and(|one| is_workspace(one, shown))
        });
        let slug = one.map(|one| &one["slug"]).filter(|slug| slug.is_string());
        if let Some(form) = form.or(slug) {
            *entry = form.clone();
        }
    }
}

/// Whether `entry` is the ID or the slug of this workspace.
fn is_workspace(workspace: &Value, entry: &Value) -> bool {
    ["slug", "id"]
        .iter()
        .any(|name| is_same_entry(&workspace[*name], entry))
}

/// Whether both are the same slug or the same ID, which can be in upper case.
fn is_same_entry(one: &Value, other: &Value) -> bool {
    let texts = one.as_str().zip(other.as_str());
    texts.is_some_and(|(one, other)| {
        one == other || (IdForm::Uuid.fits(one) && IdForm::Uuid.is_same(one, other))
    })
}

/// Whether both lists have the same texts.
fn has_same(entries: &[Value], other: &Value) -> bool {
    let other = other.as_array().map(Vec::as_slice).unwrap_or_default();
    entries.len() == other.len() && entries.iter().all(|entry| other.contains(entry))
}

/// Finishes the body of a request. A change sends everything that can go back, because nobody says whether the
/// service keeps what is left out. Only `create` has no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return refuse("the definition of a deployment must be an object".into());
    };
    let Some(current) = current else {
        // An export has them, and null for what is not there.
        for name in ["status", "rotate_auth", "override_existing"] {
            fields.remove(name);
        }
        if let Some(settings) = fields.get_mut(SETTINGS).and_then(Value::as_object_mut) {
            settings.retain(|name, value| !(value.is_null() || is_order(name)));
        }
        fields.retain(|_, value| !value.is_null());
        return Ok(());
    };
    refuse_limits(current)?;
    if only_served(current).is_some() {
        if !current[SETTINGS][WORKSPACES].is_null() {
            return refuse(format!(
                "`{SETTINGS}.{WORKSPACES}` is empty, which means every workspace in the vendor's documents, but the \
                 deployment names some in `workspaces`, so scm does not know which it serves; change the deployment \
                 in Strata Cloud Manager"
            ));
        }
        return refuse(format!(
            "the deployment does not show `{SETTINGS}.{WORKSPACES}`, and one of its `workspaces` has neither a slug nor \
             an ID, so the change could take the deployment from it without a word; change the deployment in Strata \
             Cloud Manager"
        ));
    }
    refuse_hidden_address(&current[SETTINGS])?;
    for name in TAKEN {
        if !fields.contains_key(name) && !current[name].is_null() {
            fields.insert(name.into(), current[name].clone());
        }
    }
    fields.retain(|name, _| !["rotate_auth", "override_existing"].contains(&name.as_str()));
    if let Some(settings) = fields.get_mut(SETTINGS).and_then(Value::as_object_mut) {
        let before = &current[SETTINGS];
        settings.retain(|name, value| {
            let is_as_before = is_same(Some(value), before.get(name));
            let is_taken = TAKEN_SETTINGS.contains(&name.as_str());
            !(is_order(name) || (is_as_before && (value.is_null() || !is_taken)))
        });
        for (list, order) in LISTS {
            let gone = gone(before, settings.get(list), list);
            if !gone.is_empty() {
                settings.insert(order.into(), gone.into());
            }
        }
    }
    for pointer in BOOLEANS {
        let value = body.pointer(pointer).unwrap_or(&Value::Null);
        if value.is_number() {
            return refuse(format!(
                "the service has {value} for `{}`, and scm knows only 0 and 1; say in the same change whether it is \
                 true or false",
                pointer[1..].replace('/', ".")
            ));
        }
    }
    Ok(())
}

fn is_order(name: &str) -> bool {
    LISTS.iter().any(|(_, order)| *order == name)
}

/// What the settings have in `list` before a change, and not after it.
fn gone(before: &Value, after: Option<&Value>, list: &str) -> Vec<Value> {
    let Some(after) = after.and_then(Value::as_array) else {
        return Vec::new();
    };
    let before = before[list].as_array().into_iter().flatten();
    let gone = before.filter(|entry| !after.contains(entry));
    gone.cloned().collect()
}

/// Fails if the deployment has something that says who or what may use it, and that no request can send back.
fn refuse_limits(current: &Value) -> Result<(), Error> {
    const WORDS: [&str; 15] = [
        "allow",
        "allowed",
        "allowlist",
        "block",
        "blocked",
        "blocklist",
        "cidrs",
        "denied",
        "deny",
        "disable",
        "disabled",
        "ip",
        "ips",
        "restricted",
        "restrictions",
    ];
    for (holder, place) in [(current, ""), (&current[SETTINGS], "auth_settings.")] {
        for (name, value) in holder.as_object().into_iter().flatten() {
            let is_limit = name.split('_').any(|word| WORDS.contains(&word));
            // Those that the service only reports are looked at afterwards.
            let is_known = !place.is_empty()
                && (TAKEN_SETTINGS.contains(&name.as_str())
                    || SHOWN_SETTINGS.contains(&name.as_str()));
            if is_set(value) && is_limit && !is_known {
                return refuse(format!(
                    "the deployment has `{place}{name}`, which scm cannot send back, so the change could take that \
                     limit away; change the deployment in Strata Cloud Manager"
                ));
            }
        }
    }
    Ok(())
}

/// Fails if the deployment shows the address of the private link in the place of its own, which would go back as its
/// own. Naming the right one does not help: the look afterwards would see the other one again.
fn refuse_hidden_address(settings: &Value) -> Result<(), Error> {
    let is_hidden = is_set(&settings["use_private_link_proxy"])
        && !is_set(&settings["private_link_endpoint"])
        && is_set(&settings["gateway_base_url"]);
    if is_hidden {
        return refuse(format!(
            "the deployment has `{SETTINGS}.use_private_link_proxy`, and the vendor's documents say that the service \
             then shows the private link in the place of `{SETTINGS}.gateway_base_url`, so scm does not know the \
             address of the gateway and could overwrite it; change the deployment in Strata Cloud Manager"
        ));
    }
    Ok(())
}

/// What a change does to others.
fn tell(before: &Value, after: &Value) -> Option<String> {
    let mut notes = Vec::new();
    let (old, new) = (&before[SETTINGS], &after[SETTINGS]);
    if old[ALL_WORKSPACES] == true && new[ALL_WORKSPACES] == false {
        notes.push(
            "the deployment then no longer serves every workspace, but only those that it names"
                .to_owned(),
        );
    }
    if old[ALL_WORKSPACES] != true && new[ALL_WORKSPACES] == true && is_set(&new[WORKSPACES]) {
        notes.push(format!(
            "the list in `{SETTINGS}.{WORKSPACES}` stays and is sent too, and nobody says which of the two counts"
        ));
    }
    let known = before["workspaces"].as_array().map(Vec::as_slice);
    let workspaces = gone(old, new.get(WORKSPACES), WORKSPACES)
        .into_iter()
        .map(|entry| {
            let mut known = known.unwrap_or_default().iter();
            let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
            match known.find(|one| is_workspace(one, &entry)) {
                Some(one) if !one["slug"].is_string() => {
                    format!("the workspace with the ID {}", text(&entry))
                }
                Some(one) => format!(
                    "the workspace {} (ID {})",
                    text(&one["slug"]),
                    text(&one["id"])
                ),
                None => format!("the workspace {}", text(&entry)),
            }
        });
    let subjects = gone(old, new.get(SUBJECTS), SUBJECTS);
    let subjects = subjects.iter().filter_map(Value::as_str);
    let subjects = subjects.map(|subject| format!("the JWT subject {subject}"));
    let gone: Vec<String> = workspaces.chain(subjects).collect();
    if !gone.is_empty() {
        notes.push(format!(
            "this takes {} from the deployment",
            gone.join(", ")
        ));
    }
    if before["is_default"] != true && after["is_default"] == true {
        notes.push("nobody says what becomes of the deployment that was the default before".into());
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// The ID of each workspace in the list, as far as the deployment tells it.
fn with_ids(item: &mut Value, known: &Value) {
    let list = setting(item, WORKSPACES);
    for entry in list.and_then(Value::as_array_mut).into_iter().flatten() {
        let mut known = known.as_array().into_iter().flatten();
        let one = known.find(|one| is_workspace(one, entry));
        if let Some(id) = one.map(|one| &one["id"]).filter(|id| id.is_string()) {
            *entry = id.clone();
        }
    }
}

/// Puts who and what the mapping names in the lists, as the vendor's documents say that the service does.
fn merge_mapping(item: &mut Value) {
    let Some(settings) = item.get_mut(SETTINGS).and_then(Value::as_object_mut) else {
        return;
    };
    let Some(Value::Object(mapping)) = settings.get(MAPPING).cloned() else {
        return;
    };
    for (subject, workspace) in mapping {
        for (list, entry) in [(SUBJECTS, subject.into()), (WORKSPACES, workspace)] {
            let list = settings.entry(list).or_insert(Value::Null);
            if list.is_null() {
                *list = json!([]);
            }
            if let Some(list) = list.as_array_mut() {
                list.push(entry);
            }
        }
    }
}

/// `before` is null for a new deployment.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    let known = [&*before, &*now].map(|item| item["workspaces"].as_array().cloned());
    let known: Value = known.into_iter().flatten().flatten().collect();
    for item in [&mut *before, &mut *result, &mut *now] {
        if !item.is_object() {
            continue;
        }
        merge_mapping(item);
        with_ids(item, &known);
        for (list, _) in LISTS {
            let list = setting(item, list).and_then(Value::as_array_mut);
            if let Some(list) = list {
                list.sort_by_key(ToString::to_string);
                list.dedup();
            }
        }
        for name in MAY_BE_EMPTY {
            if let Some(value) = setting(item, name).filter(|value| !is_set(value)) {
                *value = Value::Null;
            }
        }
        if let Some(served) = item.get_mut("workspaces").and_then(Value::as_array_mut) {
            served.sort_by_key(|one| one["id"].to_string());
        }
    }
    let is_served =
        |item: &Value| [WORKSPACES, ALL_WORKSPACES].map(|name| item[SETTINGS][name].clone());
    if before.is_null() || is_served(before) != is_served(result) {
        // It follows from the settings, which are compared.
        for item in [&mut *before, &mut *result, &mut *now] {
            remove(item, "workspaces");
        }
    }
    // What the service adds by itself is no loss.
    let without_new = |now: Option<&mut Value>, had: &Value, known: &[&str]| {
        if let Some(now) = now.and_then(Value::as_object_mut) {
            now.retain(|name, _| known.contains(&name.as_str()) || !had[name.as_str()].is_null());
        }
    };
    let known = [&TAKEN_SETTINGS[..], &SHOWN_SETTINGS].concat();
    // One that is known must not come by itself, whatever else has changed.
    if !before.is_null()
        && let Some(settings) = result.get_mut(SETTINGS).and_then(Value::as_object_mut)
    {
        for name in &known {
            settings.entry(*name).or_insert(Value::Null);
        }
    }
    without_new(now.get_mut(SETTINGS), &result[SETTINGS], &known);
    without_new(Some(now), result, &TAKEN);
    // Nothing, null and settings with nothing in them are the same.
    for item in [before, result, now] {
        if item[SETTINGS].as_object().is_some_and(has_nothing) {
            remove(item, SETTINGS);
        }
    }
}

fn remove(item: &mut Value, name: &str) {
    if let Some(fields) = item.as_object_mut() {
        fields.remove(name);
    }
}

/// An export has the same form for every workspace, and no credentials.
fn settle_export(item: &mut Value) {
    let known = item["workspaces"].clone();
    if item[SETTINGS].is_object() {
        with_ids(item, &known);
    }
    for name in ["credentials", "client_auth"] {
        remove(item, name);
    }
}
