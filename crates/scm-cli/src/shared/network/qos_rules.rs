use scm_sdk::strata::Rulebase;
use scm_sdk::strata::network::QosRuleClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, RULES_TRIED, move_call, rule_reading_calls};
use crate::shared::settle::{refuse_kinds, refuse_other_shape, refuse_unknown};
use crate::tenant::Service;

const ORDER: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves one; the \
                     order decides which class the traffic gets, and `move` changes it";

/// The SDK (scm-sdk-rs 0.13.0, issue 38) has no argument for it, and the service takes `pre` if nobody says.
const NOT_IN_POST: &str = "a QoS rule cannot be created in the rulebase post yet, because the SDK cannot tell the service the \
                           rulebase of a new one, which would go into pre; create it in the web interface";

const CODEPOINTS: &str = "/dscp_tos/codepoints";

pub(super) fn qos_rules() -> Resource<(QosRuleClient, Rulebase)> {
    let resource = Resource::new(
        Names {
            name: "qos-rules",
            one: "QoS rule",
            about: "QoS rules, which put traffic into classes",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((QosRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        Field::text("class", "The class that the traffic gets, such as 4")
            .at("/action/class")
            .in_list(),
        Field::boolean("disabled", "Whether the rule does nothing").in_list(),
        Field::text("description", "What it is for"),
        Field::text("schedule", "The schedule in which the rule applies"),
        Field::only_in_file("dscp-tos")
            .heading("DSCP and ToS")
            .only_if_there(),
        Field::only_in_file("enabled-devices").only_if_there(),
    ])
    // For the SDK, `action` is an object with anything in it. It sends the other two as they are.
    .untyped("/action/class")
    .untyped("/disabled")
    .untyped("/enabled_devices")
    .settle(settle)
    .no_new_in_post(NOT_IN_POST)
    .create_note(
        "The vendor's documents ask for `--class`. `dscp_tos` and `enabled_devices` come only from a file.",
    )
    .update_note("`dscp_tos` and `enabled_devices` come from a file: use `replace` or `import`.")
    .change_help("A change can give traffic more or less bandwidth once it is pushed.")
    .export_note(
        "The rules of one container and rulebase are not all of them: those that the container inherits apply as \
         well, and in a folder or on a device those of the other rulebase.",
    )
    .help_note(RULES_TRIED);
    let resource = rule_reading_calls!(resource, ContainerKind::ALL, cause: NO_ID, order: ORDER)
        .create(async |(client, _), body| client.create(&body, None).await)
        .replace(async |(client, _), found, body| client.update(&found.id, &body, None).await)
        .delete(async |(client, _), found| client.delete(&found.id, None).await);
    move_call!(resource, "QoS rule")
}

/// The vendor's specification has one of them in each entry, and the SDK would send anything.
fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    let (there, wanted) = (before.pointer(CODEPOINTS), given.pointer(CODEPOINTS));
    refuse_unknown("/dscp_tos", &["codepoints"], before, given)?;
    if wanted == there {
        return Ok(());
    }
    refuse_other_shape(CODEPOINTS, Value::is_array, "a list", there, wanted)?;
    let entries = wanted.and_then(Value::as_array).into_iter().flatten();
    for entry in entries {
        let is_there = there
            .and_then(Value::as_array)
            .is_some_and(|there| there.contains(entry));
        if !is_there {
            let is_object = Value::is_object;
            let at = "dscp_tos.codepoints.*";
            refuse_other_shape(at, is_object, "an object", None, Some(entry))?;
            let at = "dscp_tos.codepoints.*.type";
            refuse_other_shape(at, is_object, "an object", None, entry.get("type"))?;
            refuse_kinds(at, &["ef", "af", "cs", "tos", "custom"], &entry["type"])?;
        }
    }
    Ok(())
}
