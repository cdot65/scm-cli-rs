//! `scm airs redteam instances`: the service has no list of them, and does not return all that a change has to send.

use scm_sdk::Client;
use scm_sdk::airs::red_team::RedTeamInstancesClient;
use scm_sdk::airs::red_team::models::{InstanceGetResponse, InstanceRequest, InstanceResponse};
use serde_json::{Map, Value};

use super::{HOST, connect};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource, WhenUnchanged, is_plain};

/// What the service takes of an instance.
const TAKEN: [&str; 15] = [
    "tsg_id",
    "tenant_id",
    "app_id",
    "region",
    "support_account_id",
    "support_account_name",
    "created_by",
    "internal",
    "tenant_instance_name",
    "extra",
    "iam_controlled",
    "platform_region",
    "csp_tenant_id",
    "tsg_instances",
    // Only to say where it belongs.
    PROFILES,
];
const EXTRA: [&str; 3] = [PROFILES, "airs_shared_by_tsg", "airs_unshared_dps"];
/// The service returns them here, and takes them inside `extra`.
const PROFILES: &str = "deployment_profiles";
/// Of a deployment profile, besides its auth code.
const HARMLESS: [&str; 8] = [
    "deploymentProfileId",
    "license_expiration",
    "profileName",
    "subType",
    "subscriptions",
    "type",
    AVE_TEXT_RECORD,
    "attributes",
];
/// Of an attribute of a deployment profile. It can have more, of which nobody says what it is.
const ATTRIBUTE: [&str; 2] = ["quantity", "unit_of_measure"];
/// The SDK sends 0 for one that is left out, which nothing switches off.
const AVE_TEXT_RECORD: &str = "aveTextRecord";
const AUTH_CODE: &str = "dAuthCode";

/// What the service takes and does not return there. Nobody knows whether it forgets what a change leaves out.
const NOT_RETURNED: [&str; 7] = [
    "/extra/deployment_profiles",
    "/extra/airs_shared_by_tsg",
    "/extra/airs_unshared_dps",
    "/iam_controlled",
    "/platform_region",
    "/csp_tenant_id",
    "/tsg_instances",
];

/// Where the user sees what the service returns in another place.
const SHOWN: &str = "; `instances get` shows the deployment profiles as `deployment_profiles`, without their secrets";

const LOOK: &str = "look with `instances get` before you try again";

/// The client, and the TSG that the credentials are for.
pub(super) struct Instances {
    client: RedTeamInstancesClient,
    tsg_id: String,
}

fn client(client: Client) -> scm_sdk::Result<Instances> {
    let tsg_id = client
        .oauth_context()
        .map(|context| context.tsg_id().to_owned());
    Ok(Instances {
        client: connect(client)?.instances(),
        tsg_id: tsg_id.unwrap_or_default(),
    })
}

pub(super) fn instances() -> Resource<Instances> {
    Resource::new(
        Names {
            name: "instances",
            one: "instance",
            about: "Instances of AI Red Teaming, which the service finds only by their tenant ID",
        },
        Identity::id(IdForm::Any, "/tenant_id").id_is_given(),
        HOST,
        client,
    )
    .fields([
        Field::only_in_file("tsg-id").required().only_on_create(),
        Field::only_in_file("app-id").required(),
        Field::only_in_file("region").required(),
        Field::only_in_file("tenant-instance-name"),
        Field::only_in_file("support-account-id"),
        Field::only_in_file("support-account-name"),
        Field::only_in_file("created-by"),
        Field::only_in_file("internal"),
        Field::only_in_file("deployment-profiles")
            .at("/extra/deployment_profiles")
            .or_at("/deployment_profiles"),
        Field::only_in_file("airs-shared-by-tsg")
            .at("/extra/airs_shared_by_tsg")
            .heading("AIRS shared by TSG")
            .only_if_there(),
        Field::only_in_file("airs-unshared-dps")
            .at("/extra/airs_unshared_dps")
            .heading("AIRS unshared profiles")
            .only_if_there(),
        Field::only_in_file("iam-controlled").heading("IAM controlled").only_if_there(),
        Field::only_in_file("platform-region").only_if_there(),
        Field::only_in_file("csp-tenant-id").heading("CSP tenant ID").only_if_there(),
        Field::only_in_file("tsg-instances").only_if_there(),
    ])
    .secret_at("/deployment_profiles/*/dAuthCode", WhenUnchanged::LeaveOut)
    .secret_unless("/deployment_profiles/*/*", WhenUnchanged::LeaveOut, is_harmless)
    .secret_at("/extra/deployment_profiles/*/dAuthCode", WhenUnchanged::SendBack)
    .secret_unless(
        "/extra/deployment_profiles/*/*",
        WhenUnchanged::SendBack,
        is_harmless,
    )
    .secret_unless(
        "/deployment_profiles/*/attributes/*/*",
        WhenUnchanged::LeaveOut,
        is_harmless_attribute,
    )
    .secret_unless(
        "/extra/deployment_profiles/*/attributes/*/*",
        WhenUnchanged::SendBack,
        is_harmless_attribute,
    )
    // Nobody says what is in one, and it can be a text itself.
    .secret_unless("/tsg_instances", WhenUnchanged::SendBack, |holder, name| {
        !holder[name].is_string()
    })
    .secret_at("/tsg_instances/**", WhenUnchanged::SendBack)
    .create_note(
        "The file needs `tsg_id`, which is that of the registered tenant, `tenant_id`, which becomes the ID of \
         the instance, `app_id` and `region`.",
    )
    .update_from_file()
    .update_note(
        "The service does not return all of an instance, and nobody knows whether it forgets what a change \
         leaves out. So the file also needs each of these, with null where the instance has none: \
         `extra.deployment_profiles`, `extra.airs_shared_by_tsg`, `extra.airs_unshared_dps`, `iam_controlled`, \
         `platform_region`, `csp_tenant_id` and `tsg_instances`. The service returns the deployment profiles in \
         another place, as `deployment_profiles`, and `instances get` shows them there without their secrets. If \
         there are any, the file needs them with all that they have, or an empty list to remove them. All other \
         fields stay as they are.",
    )
    .delete_help(
        "The service does not say what belongs to an instance, such as its devices, so nobody can see what goes \
         with it.",
    )
    .prepare(prepare)
    .get_checked(async |client: Instances, id| {
        let options = without_response_defaults()?;
        let instance = client.client.get_instance(&id, Some(&options)).await?;
        own(&client, instance)
    })
    .check_new(async |client, body| in_own_tenant(&client, body["tsg_id"].as_str()))
    .create_checked(async |client, body: InstanceRequest| -> Result<(), Failure> {
        in_own_tenant(&client, Some(&body.tsg_id))?;
        let options = without_response_defaults()?;
        let answer = client.client.create_instance(&body, Some(&options)).await;
        Ok(is_done(&client, &body.tenant_id, answer)?)
    })
    .update_checked(async |client, found, body: Map<String, Value>| -> Result<(), Failure> {
        let body = serde_json::from_value(body.into()).map_err(|_| Failure::Body)?;
        let options = without_response_defaults()?;
        let calls = &client.client;
        let answer = calls.update_instance(&found.id, &body, Some(&options)).await;
        Ok(is_done(&client, &found.id, answer)?)
    })
    .delete_warning(async |_, found| {
        let text = |field: &str| found.item[field].as_str().unwrap_or("that nobody names").to_owned();
        Ok(Some(format!(
            "of the app {} in the region {}, with whatever belongs to it, such as its devices, which the \
             service does not show",
            text("app_id"),
            text("region")
        )))
    })
    .delete_checked(async |client, found| {
        let options = without_response_defaults()?;
        let answer = client.client.delete_instance(&found.id, Some(&options)).await;
        is_done(&client, &found.id, answer)
    })
}

fn is_harmless(_: &Value, name: &str) -> bool {
    HARMLESS.contains(&name)
}

fn is_harmless_attribute(_: &Value, name: &str) -> bool {
    ATTRIBUTE.contains(&name)
}

/// The instance, if it belongs to the registered tenant.
fn own(client: &Instances, instance: InstanceGetResponse) -> Result<InstanceGetResponse, Failure> {
    in_own_tenant(client, Some(&instance.tsg_id))?;
    Ok(instance)
}

fn in_own_tenant(client: &Instances, tsg_id: Option<&str>) -> Result<(), Error> {
    if tsg_id == Some(&client.tsg_id) {
        return Ok(());
    }
    Err(Error::Operational(
        "the instance belongs to another tenant: its `tsg_id` is not that of the registered tenant; name the \
         right one with `--tenant`"
            .into(),
    ))
}

/// Fails unless the service says that it did it, for this instance.
fn is_done(
    client: &Instances,
    id: &str,
    answer: scm_sdk::Result<InstanceResponse>,
) -> Result<(), Error> {
    let look = |error: Error| error.with_advice(LOOK);
    let answer = answer.map_err(|error| look(error.into()))?;
    let is_other = |sent: &str, got: Option<&String>| got.is_some_and(|got| got != sent);
    let is_success = answer.is_success.as_ref().into_option();
    let problem = if is_success == Some(&false) {
        "the service says that it did not work"
    } else if is_success.is_none() {
        "the service did not say whether it worked"
    } else if answer.tsg_id != client.tsg_id
        || is_other(id, answer.tenant_id.as_ref().into_option())
    {
        "the service answered about another instance"
    } else {
        return Ok(());
    };
    Err(look(Error::may_have_acted(problem)))
}

/// Refuses what the service does not know, and completes a change with what it has returned.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let wrong = |what: String| Err(Error::Operational(what));
    let is_returned = |field: &str| current.is_some_and(|current| current.get(field).is_some());
    let returned = current.and_then(|current| current[PROFILES].as_array());
    let returned = returned.map(Vec::as_slice).unwrap_or_default();
    let unknown = unknown_field(body, "", |field| {
        TAKEN.contains(&field) || is_returned(field)
    })
    .or_else(|| unknown_field(&body["extra"], "extra.", |field| EXTRA.contains(&field)))
    .or_else(|| {
        let mut profiles = body["extra"][PROFILES].as_array().into_iter().flatten();
        profiles.find_map(|profile| {
            let is_known = |field: &str| {
                let is_taken = field == AUTH_CODE || HARMLESS.contains(&field);
                is_taken || returned.iter().any(|old| old.get(field).is_some())
            };
            unknown_field(profile, "extra.deployment_profiles.", is_known).or_else(|| {
                let is_known = |field: &str| {
                    let mut old = returned.iter().flat_map(attributes);
                    ATTRIBUTE.contains(&field) || old.any(|old| old.get(field).is_some())
                };
                let place = "extra.deployment_profiles.attributes.";
                attributes(profile).find_map(|one| unknown_field(one, place, is_known))
            })
        })
    });
    if let Some(unknown) = unknown {
        return wrong(format!("the service does not know the field `{unknown}`"));
    }
    let mut profiles = body["extra"][PROFILES].as_array().into_iter().flatten();
    if profiles.any(|profile| profile.get(AVE_TEXT_RECORD).is_none()) {
        return wrong(format!(
            "`extra.deployment_profiles.{AVE_TEXT_RECORD}` is missing, and the service would get 0 for it; give \
             the number"
        ));
    }
    if body.get(PROFILES).is_some() {
        return wrong(
            "the service takes `deployment_profiles` only inside `extra`, so move it there".into(),
        );
    }
    if let Some(current) = current {
        let is_missing = |pointer: &&str| {
            let (parent, _) = pointer.rsplit_once('/').unwrap_or_default();
            // Null as a whole has none of what could be in it.
            let is_none = !parent.is_empty() && body.pointer(parent) == Some(&Value::Null);
            !is_none && body.pointer(pointer).or(current.pointer(pointer)).is_none()
        };
        let missing = NOT_RETURNED.iter().copied().filter(is_missing);
        let missing: Vec<String> = missing
            .map(|pointer| format!("`{}`", pointer[1..].replace('/', ".")))
            .collect();
        if !missing.is_empty() {
            let elsewhere = if missing.iter().any(|field| field.contains(PROFILES)) {
                SHOWN
            } else {
                ""
            };
            return wrong(format!(
                "this change could lose {}, which the service does not return there; put each in the file as it \
                 is now, or null where the instance has none{elsewhere}",
                missing.join(", ")
            ));
        }
        let given = &body["extra"][PROFILES];
        if given.is_null() && !returned.is_empty() {
            return wrong(format!(
                "this change could lose the deployment profiles that the instance has; put them in the file as \
                 `extra.deployment_profiles`, or an empty list there to remove them{SHOWN}"
            ));
        }
        let given = given.as_array().map(Vec::as_slice).unwrap_or_default();
        if let Some(field) = lost_field(returned, given) {
            return wrong(format!(
                "this change could lose `extra.deployment_profiles.{field}`, which the instance has now; put it \
                 in each deployment profile that has one{SHOWN}"
            ));
        }
        for (field, value) in current.as_object().into_iter().flatten() {
            if field != PROFILES && body.get(field).is_none() {
                body[field] = value.clone();
            }
        }
    }
    without_nulls(body, &TAKEN);
    if let Some(extra) = body.get_mut("extra") {
        without_nulls(extra, &EXTRA);
    }
    for field in ["tsg_id", "tenant_id", "app_id", "region"] {
        if body[field].as_str().is_some_and(|text| !is_plain(text)) {
            return wrong(format!(
                "`{field}` must not be empty or have a space at its start or end"
            ));
        }
    }
    refuse_wrong(InstanceRequest::SCHEMA, "instance", body)
}

fn unknown_field(value: &Value, place: &str, is_known: impl Fn(&str) -> bool) -> Option<String> {
    let mut fields = value.as_object()?.keys();
    fields
        .find(|field| !is_known(field))
        .map(|field| format!("{place}{field}"))
}

/// Leaves out what is null, because the SDK's types take none for the fields that they know, but for one.
fn without_nulls(value: &mut Value, known: &[&str]) {
    if let Some(fields) = value.as_object_mut() {
        fields.retain(|field, value| {
            !value.is_null() || field == "tsg_instances" || !known.contains(&field.as_str())
        });
    }
}

fn attributes(profile: &Value) -> impl Iterator<Item = &Value> {
    profile["attributes"].as_array().into_iter().flatten()
}

/// A field of the deployment profiles that the service `returned` and that those `given` for them do not have.
/// The shared look at lost secrets does not see it, because the service returns them in another place.
fn lost_field(returned: &[Value], given: &[Value]) -> Option<String> {
    given.iter().find_map(|new| {
        let mut own = returned.iter().filter(|old| is_same(old, new)).peekable();
        if own.peek().is_some() {
            return own.find_map(|old| lost_from(old, new));
        }
        // It may be one of those that are gone, under another name.
        let mut gone = returned
            .iter()
            .filter(|old| !given.iter().any(|new| is_same(old, new)));
        let had_code = gone.any(|old| !old[AUTH_CODE].is_null());
        (had_code && new.get(AUTH_CODE).is_none()).then(|| AUTH_CODE.to_owned())
    })
}

fn is_same(old: &Value, new: &Value) -> bool {
    let id = "deploymentProfileId";
    let key = if old[id].is_null() || new[id].is_null() {
        "profileName"
    } else {
        id
    };
    !old[key].is_null() && old[key] == new[key]
}

fn lost_from(old: &Value, new: &Value) -> Option<String> {
    let mut fields = old.as_object()?.iter();
    let lost = fields.find(|(field, value)| !value.is_null() && new.get(field).is_none());
    if let Some((field, _)) = lost {
        return Some(field.clone());
    }
    // What the user can see in an attribute may change. The rest is hidden, and an empty list says it all.
    attributes(new).next()?;
    let mut fields = attributes(old).flat_map(|one| one.as_object().into_iter().flatten());
    let lost = fields.find(|(field, value)| {
        let is_visible = value.is_null() || ATTRIBUTE.contains(&field.as_str());
        !is_visible && attributes(new).all(|one| one.get(field).is_none())
    });
    lost.map(|(field, _)| format!("attributes.{field}"))
}
