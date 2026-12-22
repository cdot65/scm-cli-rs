//! `scm airs model-security rule-instances`: the settings of each rule in a security group. The service makes
//! and deletes them with the group.

use clap::Arg;
use scm_sdk::airs::model_security::models::ModelSecurityRuleInstanceUpdateRequest;
use scm_sdk::airs::model_security::{
    ModelSecurityGroupsClient, ModelSecurityRuleInstanceListOptions,
};
use serde_json::{Value, json};

use super::groups::groups;
use super::settings::{self, STATES, rule_id};
use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

/// What a change takes. It is sent whole.
const CHANGED: [&str; 2] = ["state", "field_values"];

/// The client, and the ID of the group.
type InGroup = (ModelSecurityGroupsClient, String);

pub(super) fn rule_instances() -> Resource<InGroup> {
    Resource::new(
        Names {
            name: "rule-instances",
            one: "rule instance",
            about: "Rule instances, each with the settings of one rule in a security group",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.security_groups(), String::new())),
    )
    .parent("group", groups(), |(client, _), group| Ok((client, group)))
    .parent_id_at("/security_group_uuid")
    .fields([
        // One of a custom rule has nothing in the first place.
        Field::read_only("rule")
            .at("/rule/name")
            .or_at("/custom_rule/name")
            .in_list(),
        Field::choice("state", &STATES, "What happens if a model fails the rule").in_list(),
        Field::only_in_file("field-values").in_list(),
        Field::read_only("rule-id")
            .at("/security_rule_uuid")
            .or_at("/custom_rule_uuid"),
        Field::read_only("vendor-rule").at("/rule").only_in_json(),
        Field::read_only("custom-rule").only_in_json(),
        Field::read_only("security-group-uuid").only_in_json(),
        Field::read_only("created-at"),
        Field::read_only("created-by"),
        Field::read_only("updated-at"),
        Field::read_only("updated-by"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .update_from_file()
    .update_note(
        "A file can have the `state` and the `field_values`, which are lists of texts with names such as \
         `deny_orgs`. A list that the file does not name stays as it is, and `[]` empties one. `rules get` shows \
         which lists a rule of the vendor takes.",
    )
    .filters([
        Arg::new("rule-id")
            .long("rule-id")
            .value_name("RULE_ID")
            .value_parser(rule_id)
            .help("Show only what the group has for the vendor's rule with this ID"),
        Arg::new("state")
            .long("state")
            .value_name("STATE")
            .value_parser(STATES)
            .help("Show only rules in this state"),
        Arg::new("custom")
            .long("custom")
            .value_name("BOOLEAN")
            .value_parser(["true", "false"])
            .help("Show only custom rules, or with `false` only those of the vendor"),
    ])
    .prepare(prepare)
    .list_by_offset(PAGE, async |(client, group), query, offset| {
        let mut page = ModelSecurityRuleInstanceListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.security_rule_uuid = query.filter("rule-id");
        page.state = query.filter("state");
        page.is_custom = query.filter::<String>("custom").map(|text| text == "true");
        let options = without_response_defaults()?;
        let answer = client.list_rule_instances(&group, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.rule_instances.len())?;
        Ok((answer.rule_instances, more))
    })
    .get(async |(client, group), id| {
        let options = without_response_defaults()?;
        client.get_rule_instance(&group, &id, Some(&options)).await
    })
    .update(
        async |(client, group), found, body: ModelSecurityRuleInstanceUpdateRequest| {
            let options = without_response_defaults()?;
            client
                .update_rule_instance(&group, &found.id, &body, Some(&options))
                .await
        },
    )
}

/// Completes a change with what the instance has, because nobody says whether the service keeps what is left
/// out. If that is not known, or is something that the service may refuse or drop, nothing is sent.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    settings::refuse_others(body, &CHANGED, "rule instance")?;
    if let (Some(fields), Some(current)) = (body.as_object_mut(), current) {
        for field in CHANGED {
            let now = current.get(field).filter(|now| !now.is_null());
            let now = now.ok_or_else(|| {
                Error::Operational(format!(
                    "the service did not say what `{field}` of the rule instance is, and a change could lose it"
                ))
            })?;
            if !settings::is_known(&json!({field: now})) {
                return Err(Error::Operational(format!(
                    "the service has something in `{field}` of the rule instance that scm does not know, and a \
                     change could lose it"
                )));
            }
            fields.entry(field).or_insert_with(|| now.clone());
        }
    }
    if body["state"].is_null() || !settings::is_known(body) {
        return Err(Error::Operational(format!(
            "with this change, the rule instance would have something else than a {}",
            settings::known()
        )));
    }
    Ok(())
}
