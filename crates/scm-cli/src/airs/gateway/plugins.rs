//! `scm airs gateway plugins`: plugins with credentials, for the whole tenant. They have no name.
//!
//! The service can neither change nor delete one, so `create` is careful. The vendor's documents do not have these
//! calls: what is known of them is the SDK's, and `create` was never tried.

use scm_sdk::airs::gateway::models::GatewayPluginCreateRequest;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Value, json};

use super::{Gateway, HOST, or_raw, read_of, refuse_failed_change, telemetry, told};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{
    Failure, Field, IdForm, Identity, More, Names, Resource, WhenUnchanged, has_mask,
};

const ONE: &str = "plugin";
const PATH: &str = "/plugins";
const CREDENTIALS: &str = "credentials";
const INTEGRATION: &str = "integration_id";

pub(super) fn plugins() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "plugins",
            one: ONE,
            about: "Plugins of the gateway, which nothing can delete",
        },
        Identity::id(IdForm::Any, "/id"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::read_only("integration-slug").heading("Integration").in_list(),
        Field::only_in_file("integration-id").required().in_list(),
        Field::read_only("plugin-provider-slug").heading("Plugin provider").in_list(),
        Field::read_only("status").in_list(),
        Field::only_in_file(CREDENTIALS).required().only_in_json(),
        Field::read_only("plugin-provider-id").only_in_json(),
        Field::read_only("organisation-id").only_in_json(),
        Field::read_only("owner-id"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("object").only_in_json(),
    ])
    .hides_unknown_fields()
    .secret_unless("/credentials", WhenUnchanged::SendBack, |item, name| {
        item[name].is_object()
    })
    .secret_at("/credentials/*", WhenUnchanged::SendBack)
    .answers_with_receipt()
    .prepare(prepare)
    .prepare_with(|gateway, body, _| {
        body["organisation_id"] = gateway.tsg_id.as_str().into();
        refuse_wrong(GatewayPluginCreateRequest::SCHEMA, ONE, body)
    })
    .help_note(
        "A plugin has only an ID. Its credentials are never shown. The service can neither change nor delete one, and \
         `get` finds it in the list. No document of the vendor describes these calls.",
    )
    .create_note(
        "scm can neither change nor delete the new plugin, because the service has no request for that. So nothing \
         can delete a wrong one, and scm refuses a second one for the same integration. The file needs \
         `integration_id`, a UUID, and `credentials`, an object with one or more texts.",
    )
    .plan("create", |plugin, _| {
        let integration = plugin[INTEGRATION].as_str().unwrap_or_default();
        Ok(format!(
            "a {ONE} for the integration {integration}, which nothing can delete or change afterwards"
        ))
    })
    .if_lost("create", "nothing can delete a plugin, so look with `list` before you try again")
    .list_with_total_checked(async |gateway, _| list(&gateway).await)
    .get_checked(async |gateway, id: String| {
        let (plugins, more) = list(&gateway).await?;
        let sent = plugins.len();
        let found = plugins
            .into_iter()
            .find(|plugin| plugin["id"].as_str().is_some_and(|own| IdForm::Any.is_same(own, &id)));
        found.ok_or_else(|| missing(more, sent).into())
    })
    .check_new(async |gateway, body: Value| refuse_second(&gateway, &body[INTEGRATION]).await)
    .create_checked(async |gateway, body: GatewayPluginCreateRequest| {
        let integration = serde_json::to_value(&body).unwrap_or_default();
        refuse_second(&gateway, &integration[INTEGRATION]).await?;
        let options = without_response_defaults()?;
        let plugins = gateway.client.plugins();
        let answer = plugins.create(&body, Some(&options)).await?;
        let answer = refuse_failed_change(answer)?;
        // Not the masks that it may have for the credentials.
        let id = [&answer["id"], &answer["data"]["id"]];
        let Some(id) = id.into_iter().find(|id| id.is_string()) else {
            return Err(Error::may_have_acted("the service sent no ID for the plugin").into());
        };
        Ok(json!({ "id": id }))
    })
}

async fn list(gateway: &Gateway) -> Result<(Vec<Value>, More), Failure> {
    let plugins = gateway.client.plugins();
    let answer = plugins.list(Some(&without_response_defaults()?)).await;
    // The client of the plugins has none to give. This one is on the same host and plane.
    let organisations = gateway.client.organisations();
    let client = organisations.client();
    let answer = or_raw(client, answer, read_of(PATH, &[])?).await?;
    if answer["success"] == false {
        return Err(telemetry::failed().into());
    }
    let sent = answer["data"].as_array();
    // An answer without the list is no empty list.
    let sent = sent.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    Ok((sent.clone(), told(&answer, sent.len())?))
}

/// Why no plugin was found among those that were `sent`.
fn missing(more: More, sent: usize) -> Error {
    let part = part_of(&more, sent);
    Error::Operational(match part {
        Some(part) => format!("{part}, so nobody can tell whether it has this {ONE}"),
        None => format!("no {ONE} has this ID; `list` shows them"),
    })
}

/// What is wrong with a list that has only a part of the plugins.
fn part_of(more: &More, sent: usize) -> Option<String> {
    let of = match more {
        More::Total(total) if *total > sent as u64 => format!("of {total}"),
        More::Yes => "and says that there are more".into(),
        _ => return None,
    };
    Some(format!("the service sent only {sent} {of} {ONE}s"))
}

/// Nothing could take one of the two away. After a lost answer, this also keeps a second try from making another.
async fn refuse_second(gateway: &Gateway, integration: &Value) -> Result<(), Error> {
    let (plugins, more) = list(gateway).await?;
    if let Some(part) = part_of(&more, plugins.len()) {
        return Err(Error::Operational(format!(
            "{part}, so scm cannot tell whether the integration has one already, and nothing can delete a second one"
        )));
    }
    let wanted = integration.as_str().unwrap_or_default();
    let there = plugins.iter().find(|plugin| {
        let own = plugin[INTEGRATION].as_str();
        own.is_some_and(|own| own.eq_ignore_ascii_case(wanted))
    });
    let Some(there) = there else {
        let mut plugins = plugins.iter();
        let Some(odd) = plugins.find(|plugin| !plugin[INTEGRATION].is_string()) else {
            return Ok(());
        };
        return Err(Error::Operational(format!(
            "the service does not say for which integration the {ONE} with the ID {} is, so scm cannot tell whether \
             the integration has one already, and nothing can delete a second one",
            odd["id"].as_str().unwrap_or("not known")
        )));
    };
    Err(Error::Operational(format!(
        "the integration has a {ONE} already (ID {}), and nothing can delete a second one",
        there["id"].as_str().unwrap_or("not known")
    )))
}

/// The SDK takes every text.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let known = [INTEGRATION, CREDENTIALS, "organisation_id"];
    let fields = body.as_object().into_iter().flatten();
    let strange = fields.filter(|(name, _)| !known.contains(&name.as_str()));
    if strange.count() > 0 {
        return Err(Error::Operational(format!(
            "a new {ONE} takes only `{INTEGRATION}` and `{CREDENTIALS}`"
        )));
    }
    let Some(credentials) = body[CREDENTIALS].as_object().filter(|all| !all.is_empty()) else {
        return Err(Error::Operational(format!(
            "`{CREDENTIALS}` must be an object with at least one text"
        )));
    };
    if credentials
        .values()
        .any(|value| value.as_str().is_some_and(has_mask))
    {
        return Err(Error::Operational(format!(
            "`{CREDENTIALS}` has a mask in it, which is what the service shows in place of a secret"
        )));
    }
    Ok(())
}
