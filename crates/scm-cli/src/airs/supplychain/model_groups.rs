//! `scm airs supplychain model-groups`: the security groups for models. The service never shows the rule settings
//! of a group with the group, but as rule instances.

use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::models::{
    ModelSecurityGroupCreateRequest, ModelSecurityGroupUpdateRequest,
};
use scm_sdk::airs::model_security::{ModelSecurityGroupListOptions, ModelSecurityGroupsClient};
use serde_json::Value;

use super::settings::{self, RULES, rule_id};
use super::{HOST, PAGE, SOURCES, connect, known};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

/// What the service takes of a new group. A change has only [`CHANGED`].
const TAKEN: [&str; 4] = ["name", "description", "source_type", RULES];
const CHANGED: [&str; 2] = ["name", "description"];

/// What the SDK checks a new group and a change with before it sends one.
const CREATE_SCHEMA: &str = "ModelSecurityGroupCreateRequestSchema";
const UPDATE_SCHEMA: &str = "ModelSecurityGroupUpdateRequestSchema";

pub(super) fn model_groups() -> Resource<ModelSecurityGroupsClient> {
    Resource::new(
        Names {
            name: "model-groups",
            one: "security group",
            about: "Security groups for models, each with the rules for one source",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.security_groups()),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::choice("source-type", &SOURCES, "Where the models come from")
            .required()
            .only_on_create()
            .in_list(),
        Field::only_in_file("rule-configurations")
            .only_on_create()
            .only_in_json(),
        Field::read_only("state").in_list(),
        Field::read_only("artifact-type"),
        // Only a list has it.
        Field::read_only("enabled-rule-count").only_in_json(),
        Field::read_only("is-tombstone").heading("Deleted"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .help_note(
        "A security group is for models from one source. A group for models from several sources and for skills is \
         a supply chain group, in `groups`.\n\nEach security group is a member of a supply chain group. The service \
         makes a new one, with the same name and with rules for skills, for a security group that you create here, \
         and does not delete it with the security group. `groups delete` deletes both.",
    )
    .create_note(
        "A file can also have the settings of its rules, as `rule_configurations`: the ID of each rule with its \
         `state` (`DISABLED`, `ALLOWING` or `BLOCKING`) and its `field_values`. The service does not show them \
         with the group, so there is no `export` and no `import`. `model-rule-instances` shows and changes them.",
    )
    .update_note(
        "Only `create` can set the source type. The settings of the rules are changed with `model-rule-instances`.",
    )
    .without_export()
    .filters([
        Arg::new("source-type")
            .long("source-type")
            .value_name("SOURCE")
            .value_parser(SOURCES)
            .action(ArgAction::Append)
            .help("Show only groups for models from this source; can be repeated"),
        Arg::new("enabled-rule")
            .long("enabled-rule")
            .value_name("RULE_ID")
            .value_parser(rule_id)
            .action(ArgAction::Append)
            .help("Show only groups that have the rule with this ID switched on; can be repeated"),
    ])
    .prepare(prepare)
    .list_by_offset(PAGE, async |client, query, offset| {
        let some = |flag: &str| Some(query.filter_values::<String>(flag)).filter(|all| !all.is_empty());
        let mut page = ModelSecurityGroupListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.source_types = some("source-type");
        page.enabled_rules = some("enabled-rule");
        let options = without_response_defaults()?;
        let answer = client.list(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.security_groups.len())?;
        Ok((answer.security_groups, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
    .create(async |client, body: ModelSecurityGroupCreateRequest| {
        client.create(&body, Some(&without_response_defaults()?)).await
    })
    .update(async |client, found, body: ModelSecurityGroupUpdateRequest| {
        client
            .update(&found.id, &body, Some(&without_response_defaults()?))
            .await
    })
    .delete(async |client, found| {
        client
            .delete(&found.id, Some(&without_response_defaults()?))
            .await
    })
    .deleted_softly("/is_tombstone")
}

/// Completes a change with what the group has, because nobody says whether the service keeps what is left out.
/// Refuses what the SDK would send although the service does not know it.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let (taken, schema) = match current {
        Some(_) => (&CHANGED[..], UPDATE_SCHEMA),
        None => (&TAKEN[..], CREATE_SCHEMA),
    };
    settings::refuse_others(body, taken, "security group")?;
    if let Some(fields) = body.as_object_mut() {
        match current {
            Some(current) => {
                for field in CHANGED {
                    if let Some(value) = current.get(field) {
                        fields.entry(field).or_insert_with(|| value.clone());
                    }
                }
            }
            // The SDK sends an empty one, which is also what the service takes for none. A dry run says so.
            None => {
                fields.entry("description").or_insert_with(|| "".into());
            }
        }
    }
    settings::refuse_unknown_rules(body)?;
    refuse_wrong(schema, "security group", body)
}
