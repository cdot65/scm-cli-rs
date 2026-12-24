//! `scm airs runtime api-keys`. The service shows the value of a key once, and has no call that changes one.

use clap::{Arg, ArgMatches, Command, value_parser};
use scm_sdk::airs::management::models::ApiKeyRegenerateRequest;
use scm_sdk::airs::management::{ApiKeysClient, PaginationOptions};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Value, json};

use super::deployment_profiles::deployment_profiles;
use super::{WORKSPACE, connect};
use crate::error::Error;
use crate::flags;
use crate::resource::{
    Field, IdForm, Identity, More, Names, Need, Resource, Shows, WhenUnchanged, is_plain,
};
use crate::tenant::Service;

/// The service counts in 32 bits. What 0 would mean is not known.
const MOST_ROTATION: i64 = i32::MAX as i64;

pub(super) fn api_keys() -> Resource<ApiKeysClient> {
    Resource::new(
        Names {
            name: "api-keys",
            one: "API key",
            about: "API keys",
        },
        Identity::id(IdForm::Any, "/api_key_id").named("/api_key_name"),
        Service::Apps,
        |client| Ok(connect(client)?.api_keys()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, id| client.with_workspace(&id))
    .fields([
        Field::text("customer-app", "The customer app that uses the key")
            .at("/cust_app")
            .required()
            .in_list(),
        // Exactly one of them. The other comes from the service.
        Field::secret(
            "auth-code",
            WhenUnchanged::LeaveOut,
            "the auth code of a deployment profile",
        )
        .one_of("licence")
        .required(),
        Field::text(
            "deployment-profile",
            "Take the auth code from the deployment profile with this name",
        )
        .at("/dp_name")
        .one_of("licence")
        .required()
        .in_list(),
        Field::integer(
            "rotation-interval",
            "After how many units of time the key rotates",
        )
        .at("/rotation_time_interval")
        .required(),
        Field::text("rotation-unit", "The unit of that time, such as `days`")
            .at("/rotation_time_unit")
            .required(),
        Field::text("environment", "The environment that the app runs in").at("/cust_env"),
        Field::text("cloud-provider", "The cloud that the app runs in").at("/cust_cloud_provider"),
        Field::text(
            "ai-agent-framework",
            "The framework that the AI agent of the app is built with",
        )
        .at("/cust_ai_agent_framework")
        .heading("AI agent framework"),
        Field::read_only("api-key-last8")
            .heading("Last 8 characters")
            .in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("expiration").in_list(),
        Field::read_only("revoked"),
        Field::read_only("revoke-reason"),
        Field::read_only("created-by"),
        Field::read_only("creation-ts").heading("Created at"),
        Field::read_only("updated-by"),
        Field::read_only("last-modified-ts").heading("Last modified at"),
        Field::read_only("api-key").heading("API key").only_in_json(),
        // The type for a new key does not have these, and would send them on.
        Field::read_only("customer-app-id")
            .at("/customer_appId")
            .only_in_json(),
        Field::read_only("csp-id").only_in_json(),
        Field::read_only("tsg-id").only_in_json(),
        Field::read_only("lic-expiration").only_in_json(),
        Field::read_only("avg-text-records").only_in_json(),
    ])
    .create_note(
        "The service makes the customer app if there is none with that name. It may refuse a key without \
         `--cloud-provider`, or for an app that has a key already, with HTTP 400 and no reason.",
    )
    .shown_once("create", "/api_key")
    .if_lost(
        "create",
        "the API key is there without it; in the same workspace, `regenerate` gives it another value, and \
         `delete` removes it",
    )
    .shown_once("regenerate", "/api_key")
    .if_lost(
        "regenerate",
        "the old value of the key has stopped working; run `regenerate` again in the same workspace",
    )
    // The list may have it too.
    .secret_at("/api_key", WhenUnchanged::LeaveOut)
    .looked_up("/auth_code", "/dp_name", deployment_profiles())
    .list_by_offset(100, async |client, query, offset| {
        let mut page = PaginationOptions::default();
        (page.offset, page.limit) = (offset, query.size);
        let page = client.list(page, None).await?;
        // An answer without the list is no empty list.
        let unknown = || SdkError::new(ErrorKind::Decode);
        let keys = page.api_keys.into_option().ok_or_else(unknown)?;
        let next = page.next_offset.into_option();
        let next = next.map(|next| next.as_u64().ok_or_else(unknown));
        Ok((keys, More::NextOffset(next.transpose()?)))
    })
    .prepare(prepare)
    .create(async |client, body| client.create(&body, None).await)
    .updated_by_at("create", "/created_by")
    .delete(async |client, found| {
        let name = found.item["api_key_name"].as_str().unwrap_or_default();
        client.delete(name, &found.updated_by, None).await
    })
    .updated_by("delete")
    .deleted_by_name()
    .delete_warning(async |_, found| {
        let app = found.item["cust_app"].as_str().unwrap_or_default();
        let app = format!("and with it its customer app {app}");
        Ok(Some(app.trim_end().to_owned()))
    })
    .action(
        regenerate_command(),
        Shows::Item,
        async |client, found, matches| {
            let (interval, unit) = rotation(&found.item, &matches)?;
            let body = json!({
                "rotation_time_interval": interval,
                "rotation_time_unit": unit,
                "updated_by": found.updated_by,
            });
            let body: ApiKeyRegenerateRequest =
                serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
            Ok(client.regenerate(&found.id, &body, None).await?)
        },
    )
    .updated_by("regenerate")
    .plan("regenerate", |key, matches| {
        let (interval, unit) = rotation(key, matches)?;
        let text = |field: &str| key[field].as_str().unwrap_or_default();
        Ok(format!(
            "the API key {} (ID {}), whose value stops working at once, with a rotation of {interval} {unit}",
            text("api_key_name"),
            text("api_key_id"),
        ))
    })
}

/// Completes a new key, which is not revoked.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let interval = body["rotation_time_interval"].as_i64();
    if !interval.is_some_and(|interval| (1..=MOST_ROTATION).contains(&interval)) {
        return Err(Error::Operational(format!(
            "`rotation_time_interval` must be a whole number from 1 to {MOST_ROTATION}"
        )));
    }
    body["revoked"] = false.into();
    Ok(())
}

fn regenerate_command() -> Command {
    let unit = |text: &str| {
        // Clap's text is never shown.
        is_plain(text).then(|| text.to_owned()).ok_or("not a value")
    };
    Command::new("regenerate")
        .about("Give one API key a new value; the old one stops working at once")
        .args([
            Arg::new("rotation-interval")
                .long("rotation-interval")
                .value_name("N")
                .value_parser(value_parser!(i64).range(1..=MOST_ROTATION))
                .requires("rotation-unit")
                .help("After how many units of time the key rotates; as it is unless given"),
            Arg::new("rotation-unit")
                .long("rotation-unit")
                .value_name("TEXT")
                .value_parser(unit)
                .requires("rotation-interval")
                .help("The unit of that time, such as `days`"),
            flags::force(),
            flags::dry_run(),
        ])
}

/// How often the key is to rotate, which the service has to be told: what was typed, or else what the key has.
fn rotation(key: &Value, matches: &ArgMatches) -> Result<(Value, String), Error> {
    let interval = matches.get_one::<i64>("rotation-interval");
    if let (Some(interval), Some(unit)) = (interval, matches.get_one::<String>("rotation-unit")) {
        return Ok(((*interval).into(), unit.clone()));
    }
    let (interval, unit) = (&key["rotation_time_interval"], &key["rotation_time_unit"]);
    match unit.as_str().filter(|unit| is_plain(unit)) {
        Some(unit) if interval.as_u64().is_some_and(|interval| interval > 0) => {
            Ok((interval.clone(), unit.to_owned()))
        }
        _ => Err(Error::Operational(
            "the service gives no rotation that can be sent back for the API key; give \
             `--rotation-interval` and `--rotation-unit`; nothing changed"
                .into(),
        )),
    }
}
