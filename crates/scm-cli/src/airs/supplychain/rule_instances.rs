//! `scm airs supplychain rule-instances`: the settings of each rule for the members of a supply
//! chain group. The service makes and deletes them with the members.

use std::collections::BTreeMap;

use clap::Arg;
use scm_sdk::airs::model_security::models::management::{
    ScsgRuleInstancePatchItem, ScsgRuleInstancesBulkPatchRequest,
};
use scm_sdk::airs::model_security::{
    ModelSecuritySupplyChainGroupsClient, SupplyChainRuleInstanceListOptions,
};
use scm_sdk::validation::Mode;
use serde_json::{Value, json};

use super::group_members::TYPES;
use super::groups::{as_json, groups};
use super::{HOST, PAGE, WORKSPACE, connect, known};
use crate::airs::goes_on;
use crate::airs::model_security::settings::{self, STATES, rule_id};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, Found, IdForm, Identity, Names, Need, Resource};

/// The client, and the ID of the group.
type InGroup = (ModelSecuritySupplyChainGroupsClient, String);

pub(super) fn rule_instances() -> Resource<InGroup> {
    Resource::new(
        Names {
            name: "rule-instances",
            one: "supply chain rule instance",
            about: "Supply chain rule instances, each with the settings of one rule for a member of the group",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.supply_chain_security_groups(), String::new())),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .parent("group", groups(), |(client, _), group| {
        Ok((client, group))
    })
    .fields([
        // One of a custom rule has nothing in the first place.
        Field::read_only("rule")
            .at("/rule/name")
            .or_at("/custom_rule/name")
            .in_list(),
        Field::read_only("artifact-type").in_list(),
        Field::choice("state", &STATES, "What happens if a model or a skill fails the rule").in_list(),
        Field::only_in_file("field-values").in_list(),
        Field::read_only("rule-id")
            .at("/security_rule_uuid")
            .or_at("/custom_rule_uuid"),
        Field::read_only("member-id")
            .at("/security_group_uuid")
            .in_list(),
        Field::read_only("vendor-rule").at("/rule").only_in_json(),
        Field::read_only("custom-rule").only_in_json(),
        Field::read_only("created-at"),
        Field::read_only("created-by"),
        Field::read_only("updated-at"),
        Field::read_only("updated-by"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .update_from_file()
    .update_note(
        "A file can have the `state` and the `field_values`, which are lists of texts with names such as \
         `deny_orgs`. A list that the file does not name stays as it is, and `[]` empties one. \
         `model-security rules get` shows which lists a rule of the vendor takes.",
    )
    .filters([
        Arg::new("rule-id")
            .long("rule-id")
            .value_name("RULE_ID")
            .value_parser(rule_id)
            .help("Show only what the members have for the vendor's rule with this ID"),
        Arg::new("artifact-type")
            .long("artifact-type")
            .value_name("TYPE")
            .value_parser(TYPES)
            .help("Show only rules for models or only those for skills"),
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
        let mut page = SupplyChainRuleInstanceListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.security_rule_uuid = query.filter("rule-id");
        page.artifact_type = query.filter("artifact-type");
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
    .update_checked(update)
}

/// Completes the values, because the vendor's documents do not say whether the service keeps those that are
/// left out. They do say it of the state, so that is sent only if it changes: the one that `scm` has read may be
/// old by now.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let has_state = body.get("state").is_some();
    settings::complete(body, current)?;
    if !has_state && let Some(fields) = body.as_object_mut() {
        fields.remove("state");
    }
    Ok(())
}

/// The service takes a map of instances, and gets one.
async fn update(
    (client, group): InGroup,
    found: Found,
    change: ScsgRuleInstancePatchItem,
) -> Result<Value, Failure> {
    let sent = as_json(&change)?;
    let body = json!({"rule_instances": {&found.id: sent}});
    let body = ScsgRuleInstancesBulkPatchRequest::parse(body, Mode::Request)?;
    let options = without_response_defaults()?;
    let answer = client
        .update_rule_instances(&group, &body, Some(&options))
        .await?;
    let mut instances = answer.rule_instances.into_iter();
    let changed = instances.find(|instance| IdForm::Uuid.is_same(&instance.uuid, &found.id));
    let changed = changed.ok_or_else(|| {
        Error::may_have_acted(
            "the service answered without the rule instance that was to be changed",
        )
    })?;
    let changed = as_json(&changed)?;
    let is_same = [
        (
            "state",
            // One that is not sent should stay.
            changed["state"] == *sent.get("state").unwrap_or(&found.item["state"]),
        ),
        (
            "field_values",
            // An empty list is as good as none, but only if the service says what there is.
            changed["field_values"].is_object()
                && values(&changed["field_values"]) == values(&sent["field_values"]),
        ),
    ];
    match is_same.into_iter().find(|(_, is_same)| !is_same) {
        None => Ok(changed),
        Some((field, _)) => Err(Error::may_have_acted(&format!(
            "the service answered with a rule instance whose `{field}` is not what it should be"
        ))
        .into()),
    }
}

/// The lists in `field_values` that have something, each in an order of its own.
fn values(lists: &Value) -> BTreeMap<&str, Vec<String>> {
    let lists = lists.as_object().into_iter().flatten();
    lists
        .map(|(name, list)| {
            let texts = list.as_array().into_iter().flatten();
            let mut texts: Vec<String> = texts.map(ToString::to_string).collect();
            texts.sort();
            texts.dedup();
            (name.as_str(), texts)
        })
        .filter(|(_, texts)| !texts.is_empty())
        .collect()
}
