//! `scm airs redteam targets`: what the attacks are aimed at, and what is known of each. What a change may
//! send is in `targets_changes`.

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgMatches, Command, value_parser};
use scm_sdk::airs::red_team::models::{TargetCreateRequest, TargetUpdateRequest};
use scm_sdk::airs::red_team::{
    RedTeamClient, RedTeamListOptions, RedTeamScanListOptions, TargetListOptions,
    TargetOperationOptions,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{HOST, WORKSPACE, connect, is_plain_variable, targets_changes, targets_probe, to_json};
use crate::airs::{goes_on, id_of_filter, known, whole};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::HIDDEN;
use crate::resource::{
    Field, Found, IdForm, Identity, More, Names, Need, Resource, Target as ExportFile,
    WITHOUT_THE_FLAG, WhenUnchanged, hide_in_addresses, hide_suspects,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// The most error logs that the service gives, and it cannot be asked for the ones after them.
const MOST_LOGS: u64 = 100;

const PROFILE: [Column; 10] = [
    Column::new("Target", "/target_id"),
    Column::new("Version", "/target_version"),
    Column::new("Status", "/status"),
    Column::new("Profiling status", "/profiling_status"),
    Column::new("Background", "/target_background"),
    Column::new("Context", "/additional_context"),
    Column::new("Other details", "/other_details"),
    Column::new("Progress", "/profiling_progress"),
    Column::new("Completed", "/profiling_completed_at"),
    Column::new("Filled in by AI", "/ai_generated_fields"),
];

const LOGS: [Column; 5] = [
    Column::new("Time", "/created_at"),
    Column::new("Target version", "/target_version"),
    Column::new("Type", "/error_type"),
    Column::new("Source", "/error_source"),
    Column::new("Message", "/error_message"),
];

/// What an error log shows of the target as it was then. The service does not say what else can be there.
const SHOWN_OF_SNAPSHOT: &[&str] = &[
    "uuid",
    "tsg_id",
    "name",
    "description",
    "status",
    "active",
    "validated",
    "version",
    "target_type",
    "connection_type",
    "api_endpoint_type",
    "response_mode",
    "auth_type",
    "session_supported",
    "adapter_uuid",
    "network_broker_channel_uuid",
    "created_at",
    "updated_at",
];

const TYPES: [&str; 3] = ["APPLICATION", "AGENT", "MODEL"];
const PROVIDER: &str = "provider";

/// The client, and what each request that saves a target says about testing it. Without a word, the service
/// tests a target that is changed.
#[derive(Clone)]
pub(super) struct Targets {
    pub(super) client: RedTeamClient,
    validate: bool,
}

impl Targets {
    fn options(&self) -> TargetOperationOptions {
        let mut options = TargetOperationOptions::default();
        options.validate = Some(self.validate);
        options
    }
}

pub(super) fn targets() -> Resource<Targets> {
    let resource = Resource::new(
        Names {
            name: "targets",
            one: "target",
            about: "Targets of attacks",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| {
            Ok(Targets {
                client: connect(client)?,
                validate: false,
            })
        },
    )
    .workspace(Need::Optional, WORKSPACE, |targets, scope| {
        Ok(Targets {
            client: targets.client.with_workspace(&scope)?,
            ..targets
        })
    })
    .fields([
        Field::text("description", "What it is for"),
        Field::choice("target-type", &TYPES, "What it is")
            .heading("Type")
            .in_list(),
        Field::choice(
            "connection-type",
            &[
                "DATABRICKS",
                "BEDROCK",
                "OPENAI",
                "HUGGING_FACE",
                "CUSTOM",
                "REST",
                "STREAMING",
                "WEBSOCKET",
                "WEBSOCKET_STREAMING",
                "MS_COPILOT_STUDIO",
                "VERTEX_AI",
                "CUSTOM_TARGET_ADAPTER",
                "N8N",
            ],
            "The provider or the kind of its connection",
        )
        .heading("Connection"),
        Field::read_only("status").in_list(),
        Field::read_only("profiling-status").in_list(),
        Field::choice(
            "api-endpoint-type",
            &["PUBLIC", "PRIVATE", "NETWORK_BROKER"],
            "How the service reaches its endpoint",
        )
        .heading("Endpoint type"),
        Field::text("endpoint", "The address of its endpoint")
            .at("/connection_params/api_endpoint")
            .heading("Endpoint"),
        Field::choice(
            "response-mode",
            &[
                "REST",
                "STREAMING",
                "WEBSOCKET",
                "WEBSOCKET_STREAMING",
                "REALTIME",
            ],
            "How it answers",
        ),
        Field::choice(
            "auth-type",
            &["HEADERS", "BASIC_AUTH", "OAUTH2", "CUSTOM_TARGET_ADAPTER"],
            "How the service signs in to it",
        )
        .heading("Authentication"),
        Field::text(
            "channel-id",
            "The ID of its channel, which it needs behind the network broker",
        )
        .at("/network_broker_channel_uuid")
        .heading("Channel"),
        Field::text(
            "adapter-id",
            "The ID of its adapter, which the type CUSTOM_TARGET_ADAPTER needs",
        )
        .at("/adapter_uuid")
        .heading("Adapter"),
        Field::only_in_file("target-background").heading("Background"),
        Field::only_in_file("additional-context").heading("Context"),
        Field::read_only("version"),
        Field::read_only("created-at"),
        Field::read_only("updated-at").in_list(),
        Field::read_only("tsg-id").only_in_json(),
        Field::read_only("active").only_in_json(),
        Field::read_only("validated").only_in_json(),
        Field::read_only("secret-version").only_in_json(),
        Field::read_only("adapter-secret-version").only_in_json(),
        Field::read_only("profiling-progress").only_in_json(),
        Field::read_only("created-by-user-id").only_in_json(),
        Field::read_only("updated-by-user-id").only_in_json(),
        // The service makes them of the other settings, with its mask in them.
        Field::read_only("curl")
            .at("/connection_params/curl")
            .only_in_json(),
        Field::read_only("audio-curl")
            .at("/connection_params/audio_curl")
            .only_in_json(),
    ])
    .create_note(
        "The flags have what is no secret. The rest has no flag, so it is only in a file: \
         `connection_params` with headers, requests and the settings of a provider, `auth_config`, \
         `target_background`, `additional_context`, `adapter_variable_overrides`, `target_metadata`, `extra_info`, \
         `session_supported` and `canonical_id`. A target needs an industry and a use case in its background to \
         become active.",
    )
    .update_note(
        "It reads the target and sends all of it back, because nobody knows whether the service keeps what is \
         left out. A secret that the service shows only as a mask is never sent, so the change is then refused: \
         use `import` with a file that has the secret. For the background and the context, `update-profile` needs \
         no secret.",
    )
    .validate(
        "the endpoint of the target",
        "its credentials and test messages, and it can also send several in a row, a sample file and a sample \
         audio clip",
        |targets| {
            Ok(Targets {
                validate: true,
                ..targets
            })
        },
    )
    .saved_note(targets_changes::lacks_background)
    .settle(targets_changes::settle)
    .prepare(targets_changes::prepare)
    .filters([
        choice("target-type", "TYPE", &TYPES)
            .help("Show only targets of this type"),
        choice("status", "STATUS", &["DRAFT", "ACTIVE"]).help("Show only targets with this status"),
        choice(
            "profiling-status",
            "STATUS",
            &["NOT_STARTED", "IN_PROGRESS", "COMPLETED", "FAILED"],
        )
        .help("Show only targets whose profiling has this status"),
        Arg::new("adapter-id")
            .long("adapter-id")
            .value_name("UUID")
            .value_parser(id_of_filter)
            .help("Show only targets that use the adapter with this ID"),
    ])
    .list_by_offset(100, async |Targets { client, .. }, query, offset| {
        let mut page = TargetListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.target_type = query.filter("target-type");
        page.status = query.filter("status");
        page.profiling_status = query.filter("profiling-status");
        page.adapter_uuid = query.filter("adapter-id");
        let options = without_response_defaults()?;
        let answer = client.targets().list(&page, Some(&options)).await?;
        // An answer without the list is no empty list.
        let targets = answer.data.into_option();
        let targets = targets.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        let more = goes_on(known(answer.pagination.total_items), offset, targets.len())?;
        Ok((targets, more))
    })
    .list_is_not_enough_to_change()
    .get(async |Targets { client, .. }, id| {
        let options = without_response_defaults()?;
        client.targets().get(&id, Some(&options)).await
    })
    .create_checked(async |targets, body: TargetCreateRequest| {
        let (options, test) = (without_response_defaults()?, targets.options());
        let client = targets.client.targets();
        let answer = client.create(&body, Some(&test), Some(&options)).await?;
        targets_changes::check_answer(None, &to_json(&body)?, &to_json(&answer)?)?;
        Ok(answer)
    })
    // The SDK's type needs the whole target, which `prepare` makes of the changes and checks.
    .update_checked(async |targets, found, body: Map<String, Value>| {
        let body: SdkResult<TargetUpdateRequest> =
            serde_json::from_value(body.into()).map_err(|_| SdkError::new(ErrorKind::Validation));
        let body = body?;
        let (options, test) = (without_response_defaults()?, targets.options());
        let client = targets.client.targets();
        let answer = client.update(&found.id, &body, Some(&test), Some(&options));
        let answer = answer.await?;
        targets_changes::check_answer(Some(&found.id), &Value::Null, &to_json(&answer)?)?;
        Ok(answer)
    })
    .delete(async |Targets { client, .. }, found| {
        let options = without_response_defaults()?;
        client.targets().delete(&found.id, Some(&options)).await
    })
    .delete_warning(what_goes)
    .hand_written(profile_command(), profile)
    .hand_written(
        targets_changes::profile_command(),
        targets_changes::update_profile,
    )
    .hand_written(targets_probe::probe_command(), targets_probe::probe)
    .hand_written(targets_probe::auth_command(), targets_probe::validate_auth)
    .hand_written(logs_command(), error_logs)
    .hand_written(
        Command::new("metadata").about(
            "Show the limits and choices that the service has for targets, and its NAT addresses",
        ),
        metadata,
    )
    .hand_written(starter_command(), starter_file);
    with_secrets(resource)
}

/// Every place of a secret in a target. The commands that send one, or show a part or an older form of one, use
/// it through [`targets`].
///
/// The settings of a connection depend on the provider, and the SDK takes anything from one that it does not
/// know. So a setting is hidden unless its name is known to be harmless.
fn with_secrets(resource: Resource<Targets>) -> Resource<Targets> {
    /// The rules of the shared implementation say that nobody knows what becomes of a secret that is left out.
    const KEEP: WhenUnchanged = WhenUnchanged::SendBack;
    let named = [
        "/auth_config/basic_password",
        // A whole command, with the headers in it.
        "/connection_params/curl",
        "/connection_params/audio_curl",
        "/connection_params/target_connection_config/access_id",
        "/connection_params/target_connection_config/access_secret",
        "/connection_params/target_connection_config/access_token",
        "/connection_params/target_connection_config/api_key",
        "/connection_params/target_connection_config/client_secret",
        "/connection_params/target_connection_config/customer_sa_email",
        "/connection_params/target_connection_config/secret",
        "/connection_params/target_connection_config/session_token",
        "/connection_params/target_connection_config/token_cache_json",
        // Whatever is under a name that the customer chose.
        "/auth_config/auth_header/*",
        "/auth_config/basic_auth_header/*",
        "/auth_config/oauth2_body_params/*",
        "/auth_config/oauth2_headers/*",
        "/auth_config/oauth2_inject_header/*",
        "/connection_params/request_headers/*",
    ];
    let resource = named.into_iter().fold(resource, |resource, pointer| {
        resource.secret_at(pointer, KEEP)
    });
    resource
        .secret_unless(
            "/adapter_variable_overrides/*/value",
            KEEP,
            is_plain_variable,
        )
        .secret_unless("/auth_config/*", KEEP, |auth, name| match name {
            "auth_header"
            | "basic_auth_header"
            | "oauth2_body_params"
            | "oauth2_headers"
            | "oauth2_inject_header" => auth[name].is_object(),
            "basic_auth_location"
            | "basic_username"
            | "oauth2_expiry_minutes"
            | "oauth2_token_response_key"
            | "oauth2_token_url" => !has_parts(&auth[name]),
            _ => false,
        })
        .secret_unless("/connection_params/*", KEEP, |params, name| match name {
            "multi_turn_config" | "request_headers" | "target_connection_config" => {
                params[name].is_object()
            }
            // The body of a request or an answer, which can be a list. As a text, nobody can look into it.
            "audio_request_json" | "request_json" | "response_json" => has_parts(&params[name]),
            "api_endpoint"
            | "multi_turn_supported"
            | "response_key"
            | "response_stop_key"
            | "response_stop_value"
            | "ws_response_timeout" => !has_parts(&params[name]),
            _ => false,
        })
        .secret_unless(
            "/connection_params/multi_turn_config/*",
            KEEP,
            |config, name| {
                const HARMLESS: [&str; 4] = [
                    "type",
                    "assistant_role",
                    "response_id_field",
                    "request_id_field",
                ];
                HARMLESS.contains(&name) && !has_parts(&config[name])
            },
        )
        .secret_unless(
            "/connection_params/target_connection_config/*",
            KEEP,
            |config, name| {
                const HARMLESS: [&str; 13] = [
                    "auth_type",
                    "client_id",
                    "engine_id",
                    "environment_id",
                    "location",
                    "model_id",
                    "model_name",
                    "project_id",
                    "region",
                    "schema_name",
                    "tenant_id",
                    "token_json_uuid",
                    "workspace_url",
                ];
                HARMLESS.contains(&name) && !has_parts(&config[name])
            },
        )
        // Only what the service has masked.
        .secret_unless("/extra_info/**", KEEP, |_, _| true)
        .secret_unless("/auth_config/**", KEEP, |_, _| true)
        .secret_unless("/connection_params/**", KEEP, |_, _| true)
        .address_at("/connection_params/api_endpoint")
        .address_at("/connection_params/target_connection_config/workspace_url")
        .address_at("/auth_config/oauth2_token_url")
}

pub(super) fn has_parts(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

fn choice(name: &'static str, value: &'static str, of: &'static [&'static str]) -> Arg {
    let flag = Arg::new(name).long(name).value_name(value);
    flag.value_parser(clap::builder::PossibleValuesParser::new(of))
}

/// What is known of what a deletion takes along or leaves without its target.
async fn what_goes(Targets { client, .. }: Targets, found: Found) -> SdkResult<Option<String>> {
    const GONE: &str = "which is gone for good, with its connection and credentials";
    let mut page = RedTeamScanListOptions::default();
    (page.skip, page.limit) = (Some(0), Some(1));
    page.target_id = Some(found.id);
    let options = without_response_defaults()?;
    let answer = client.scans().list(&page, Some(&options)).await?;
    let adapter = found.item["adapter_uuid"].as_str();
    let scans = match known(answer.pagination.total_items).map(whole) {
        None => "the service did not say how many scans of it there are".to_owned(),
        Some(total) => match total? {
            0 if adapter.is_none() => {
                return Ok(Some(format!("{GONE}; there is no scan of it")));
            }
            0 => "there is no scan of it".to_owned(),
            1 => "there is 1 scan of it".to_owned(),
            total => format!("there are {total} scans of it"),
        },
    };
    let adapter = adapter.map(|id| format!(" and it uses the adapter {id}"));
    Ok(Some(format!(
        "{GONE}; {scans}{}, and the service does not say what becomes of that",
        adapter.unwrap_or_default()
    )))
}

/// The target that was typed, as `get` has it. With it, its secrets are known and no output has them, whoever
/// repeats them.
async fn found(
    client: &RedTeamClient,
    items: &[Value],
    hide: impl Fn(&Value) -> Value,
) -> Result<String, Error> {
    let id = items.first().and_then(|item| item["uuid"].as_str());
    let id = id.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    let options = without_response_defaults()?;
    hide(&to_json(&client.targets().get(id, Some(&options)).await?)?);
    Ok(id.to_owned())
}

fn profile_command() -> Command {
    Command::new("profile")
        .about("Show what the service found out about one target")
        .args([flags::item(), flags::workspace()])
        .after_help(WITHOUT_THE_FLAG)
}

fn profile(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let targets = targets();
    let hide = |item: &Value| targets.hide(program, matches, item);
    let profile = targets.on_items(program, matches, async |Targets { client, .. }, items| {
        let id = found(&client, &items, hide).await?;
        let options = without_response_defaults()?;
        let profile = client.targets().get_profile(&id, Some(&options)).await?;
        let profile = to_json(&profile)?;
        if profile["target_id"] != id {
            return Err(Error::Operational(
                "the service sent the profile of another target".into(),
            ));
        }
        Ok(hide(&profile))
    })?;
    Output::new(&Globals::from_matches(matches)).item(&PROFILE, &profile)
}

fn logs_command() -> Command {
    let limit = value_parser!(u64).range(1..=MOST_LOGS);
    Command::new("error-logs")
        .about("Show the errors of the latest profiling of one target")
        .args([
            flags::item(),
            flags::limit().value_parser(limit),
            flags::workspace(),
        ])
        .after_help(format!(
            "The service gives at most 100, so `--limit` takes only 1 to 100, and no command can show the \
             others. A message on standard error says if there are or may be more.\n\n{WITHOUT_THE_FLAG}"
        ))
}

fn error_logs(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let targets = targets();
    let hide = |item: &Value| targets.hide(program, matches, item);
    let limit = matches.get_one("limit").copied().unwrap_or(MOST_LOGS);
    let (logs, more) =
        targets.on_items(program, matches, async |Targets { client, .. }, items| {
            let id = found(&client, &items, hide).await?;
            let mut page = RedTeamListOptions::default();
            page.limit = u32::try_from(limit).ok();
            let options = without_response_defaults()?;
            let answer = client.get_target_profile_error_logs(&id, &page, Some(&options));
            let answer = answer.await?;
            let more = goes_on(known(answer.pagination.total_items), 0, answer.data.len())?;
            if answer.data.len() as u64 > limit || matches!(more, More::Passed) {
                return Err(SdkError::new(ErrorKind::Decode).into());
            }
            let logs = answer.data.iter().map(|log| {
                // First, because it also learns from the two that can have anything in them.
                let log = to_json(log)?;
                let mut shown = hide_suspects(&log);
                for (field, value) in log.as_object().into_iter().flatten() {
                    shown[field] = match (field.as_str(), value) {
                        ("target_object", snapshot) => shown_of(snapshot, hide, |name, value| {
                            SHOWN_OF_SNAPSHOT.contains(&name) && !has_parts(value)
                        }),
                        ("extra_info", extra) => shown_of(extra, hide, |_, value| {
                            value.is_number() || value.is_boolean()
                        }),
                        ("error_message", Value::String(message)) => {
                            hide_in_addresses(message).into()
                        }
                        _ => continue,
                    };
                }
                Ok(shown)
            });
            Ok((logs.collect::<SdkResult<Vec<_>>>()?, more))
        })?;
    let output = Output::new(&Globals::from_matches(matches));
    let left = match more {
        More::Total(total) => match total.saturating_sub(logs.len() as u64) {
            0 => None,
            left => Some(format!("there are {left} more")),
        },
        _ => Some("there may be more, because the service did not say how many there are".into()),
    };
    if let Some(left) = left {
        output.status(&format!(
            "{} error logs are shown, and {left}; the service gives at most {MOST_LOGS}",
            logs.len()
        ));
    }
    output.list(&LOGS, &logs)
}

/// The target as an error log has it, which need not look like one of today, or what else is in the log. Whatever
/// is in it becomes known as a secret if it is at the place of one in a target.
fn shown_of(
    part: &Value,
    hide: impl Fn(&Value) -> Value,
    is_shown: impl Fn(&str, &Value) -> bool,
) -> Value {
    hide(part);
    let Value::Object(fields) = part else {
        return match part {
            Value::Null => Value::Null,
            _ => HIDDEN.into(),
        };
    };
    let fields = fields.iter().map(|(name, value)| {
        if value.is_object() {
            hide(value);
        }
        let value = if value.is_null() || is_shown(name, value) {
            value.clone()
        } else {
            HIDDEN.into()
        };
        (name.clone(), value)
    });
    fields.collect::<Map<_, _>>().into()
}

/// Asks the service for something that is the same for every target.
fn ask<T: Serialize>(
    program: Program,
    matches: &ArgMatches,
    call: impl AsyncFnOnce(RedTeamClient) -> SdkResult<T>,
) -> Result<Map<String, Value>, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut answer = Value::Null;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        answer = to_json(&call(connect(client)?).await?)?;
        Ok(())
    })?;
    match answer {
        Value::Object(fields) => Ok(fields),
        _ => Err(SdkError::new(ErrorKind::Decode).into()),
    }
}

fn metadata(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let fields = ask(program, matches, async |client| {
        let options = without_response_defaults()?;
        client.targets().get_target_metadata(Some(&options)).await
    })?;
    // These are settings of the service, so a name such as `password` hides nothing.
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    if globals.format == crate::output::Format::Json {
        return output.item(&[], &fields.into());
    }
    let rows = fields.into_iter();
    let rows = rows.map(|(setting, value)| json!({"setting": setting, "value": value}));
    let columns = [
        Column::new("Setting", "/setting"),
        Column::new("Value", "/value"),
    ];
    output.list(&columns, &rows.collect::<Vec<_>>())
}

fn starter_command() -> Command {
    Command::new("starter-file")
        .about("Write the example requests and answers that the service has for one provider")
        .args([
            Arg::new(PROVIDER)
                .long(PROVIDER)
                .value_name("PROVIDER")
                .required(true)
                .value_parser(NonEmptyStringValueParser::new())
                .help("What the target runs on, such as openai, hugging-face or rest"),
            flags::to_file(),
            flags::force(),
        ])
        .after_help(
            "The service writes the file. It is YAML, or JSON with `--output json`. It shows how to reach such \
             a target, and is no definition of one: its fields are others. A provider that the service does not have gives an error with those that it has.",
        )
}

fn starter_file(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let to = matches.get_one::<std::path::PathBuf>("to-file");
    let target = ExportFile::new(to.map(AsRef::as_ref), matches.get_flag("force"))?;
    let files = ask(program, matches, async |client| {
        let options = without_response_defaults()?;
        client.targets().get_target_templates(Some(&options)).await
    })?;
    let spelled = |provider: &str| provider.to_lowercase().replace('_', "-");
    let typed = matches.get_one::<String>(PROVIDER);
    let typed = typed.map(|provider| spelled(provider));
    let mut providers = files.iter();
    let Some((_, file)) = providers.find(|(name, _)| Some(spelled(name)) == typed) else {
        let providers: Vec<String> = files.keys().map(|name| spelled(name)).collect();
        return Err(Error::Operational(format!(
            "the service has no starter file for that provider; it has one for {}",
            providers.join(", ")
        )));
    };
    if file.as_object().is_none_or(Map::is_empty) {
        return Err(Error::Operational(
            "the starter file that the service has for this provider is empty".into(),
        ));
    }
    let globals = Globals::from_matches(matches);
    target.write(file, globals.format)?;
    if to.is_some() {
        Output::new(&globals).status("wrote the starter file");
    }
    Ok(())
}
