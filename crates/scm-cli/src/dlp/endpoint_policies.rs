//! `scm dlp endpoint-policies`.

use clap::{Arg, value_parser};
use scm_sdk::dlp::DlpClient;
use scm_sdk::dlp::models::api_v2::EndpointPolicyRequest;
use serde_json::Value;

use super::{ONE_OF_OTHERS, SEVERAL_OF_OTHERS, page, raw, without_nulls};
use crate::airs::refuse_wrong;
use crate::error::Error;
use crate::resource::{Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const PATH: &str = "/v2/api/endpoint-policies";
const ONE: &str = "endpoint policy";
const SEVERITIES: &[&str] = &["informational", "low", "medium", "high", "critical"];

pub(super) fn endpoint_policies() -> Resource<DlpClient> {
    let resource = Resource::new(
        Names {
            name: "endpoint-policies",
            one: ONE,
            about: "Endpoint policies",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::only_in_file("priority").in_list(),
        Field::text("description", "What the policy is for"),
        Field::only_in_file("type").required().in_list(),
        Field::choice("severity", SEVERITIES, "How severe a violation is")
            .required()
            .in_list(),
        Field::boolean("enabled", "Whether the policy is in force")
            .required()
            .in_list(),
        Field::only_in_file("action").at("/response/action").in_list(),
        Field::only_in_file("scope").required(),
        Field::only_in_file("response").required(),
        Field::only_in_file("classifiers"),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("tenant-id").heading("Tenant ID").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note("`scope` can have the names of users and groups. `scm` shows them.")
    .create_note(
        "The file needs `name`, `type`, `severity`, `enabled`, `scope` and `response`. With `enabled: true` the policy \
         counts at once, so begin with `enabled: false` and `--dry-run`.\n\n\
         In `scope.peripherals`, each of `usbs`, `printers` and `network_shares` needs both `any` and `none`, such as \
         `any: true` and `none: false`. The type `endpoint_data_in_motion` also needs `classifiers` with \
         `data_profile_id` and `file_types`. The service gives a policy its place in the order: `priority: 1` puts it \
         first and moves the others down.",
    )
    .change_help(
        "This can stop people from using their devices, so it always asks first. `--force` does not ask, and without \
         a terminal only `--force` works. A dry run asks nothing. \
         `replace` takes away what its file leaves out. The place in the order cannot be changed.",
    )
    .filters([Arg::new("enabled")
        .long("enabled")
        .value_name("BOOL")
        .value_parser(value_parser!(bool))
        .help("Only those that are enabled, or with `false` only the others")]);
    with_calls(resource)
}

fn with_calls(resource: Resource<DlpClient>) -> Resource<DlpClient> {
    resource
        .without_export()
        .id_needs_no_list()
        .only_shows(ONE_OF_OTHERS, SEVERAL_OF_OTHERS, |item| {
            item["is_parent_managed"] == true
        })
        .settle(settle)
        .settle_after(|_, wanted, now| {
            for item in [wanted, now] {
                without_empty(item);
            }
        })
        .answers_with_receipt()
        .list_is_not_enough_to_change()
        .asks_before_change(
            "decides what people can do on every computer in its scope",
            "look at the policy with `get`, because it may already count",
        )
        .difference_note(|before, after| {
            let word = |item: &Value| match item["enabled"].as_bool() {
                Some(true) => "enabled",
                Some(false) => "disabled",
                None => "unknown",
            };
            let (was, is) = (word(before), word(after));
            Some(if was == is {
                format!("it stays {is}")
            } else {
                format!("it goes from {was} to {is}")
            })
        })
        .prepare(prepare)
        .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
            let enabled: Option<bool> = query.filter("enabled");
            let enabled = enabled.map(|enabled| ("enabled".into(), enabled.to_string()));
            raw::list(&dlp, PATH, &query, number, enabled.into_iter().collect()).await
        })
        .get_checked(async |dlp, id: String| raw::get(&dlp, PATH, &id).await)
        .create_checked(async |dlp, body: EndpointPolicyRequest| {
            raw::create(&dlp, PATH, body).await
        })
        // Not the PUT, after which the policy has another ID and no place in the order.
        .replace_checked(async |dlp, found, mut body: Value| {
            body.as_object_mut()
                .and_then(|body| body.remove("priority"));
            let fields = ["scope", "response", "classifiers", "description"];
            raw::patch(&dlp, PATH, (&found.id, &found.item), &fields, body).await
        })
        .delete(async |dlp, found| dlp.endpoint_policies().delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which it no longer protects any computer in its scope".into(),
            ))
        })
}

/// The service sets the place in the order when it creates a policy, and then ignores another one.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if before.is_null() {
        return Ok(());
    }
    if after["priority"].is_null() {
        after["priority"] = before["priority"].clone();
    }
    if after["priority"] != before["priority"] {
        return Err(Error::Operational(
            "nothing changed: the service does not change the `priority` of a policy that is there; `delete` it and \
             `create` it with another one"
                .into(),
        ));
    }
    Ok(())
}

/// Takes out empty texts and lists, at any depth: the service does not show them.
fn without_empty(value: &mut Value) {
    if let Value::Object(fields) = value {
        fields.values_mut().for_each(without_empty);
        fields.retain(|_, value| {
            *value != "" && value.as_array().is_none_or(|list| !list.is_empty())
        });
    }
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    without_nulls(body);
    refuse_wrong(EndpointPolicyRequest::SCHEMA, ONE, body)?;
    // The SDK takes both, and nobody says whether the service then means everybody or nobody.
    for (field, why) in [
        ("scope", "must say for whom the policy is"),
        ("response", "must say what the policy does"),
    ] {
        if says_nothing(&body[field]) {
            return Err(Error::Operational(format!("`{field}` {why}")));
        }
    }
    Ok(())
}

/// Whether there are only objects and lists with nothing in them, at any depth.
fn says_nothing(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().all(says_nothing),
        Value::Array(list) => list.iter().all(says_nothing),
        _ => false,
    }
}
