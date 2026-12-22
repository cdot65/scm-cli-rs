//! `scm airs model-security rules`: the rules that a security group can use. The vendor makes them.

use clap::Arg;
use scm_sdk::airs::model_security::{ModelSecurityRuleListOptions, ModelSecurityRulesClient};

use super::{HOST, PAGE, SOURCES, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

/// The service lists the rules of one type, and those for models if it is not told which.
const ARTIFACTS: [&str; 2] = ["MODEL", "SKILL"];

pub(super) fn rules() -> Resource<ModelSecurityRulesClient> {
    Resource::new(
        Names {
            name: "rules",
            one: "model security rule",
            about: "Rules for models and for skills, which the vendor makes",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.security_rules()),
    )
    .fields([
        Field::read_only("artifact-type").in_list(),
        Field::read_only("rule-type").in_list(),
        Field::read_only("default-state").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("analysis-type"),
        Field::read_only("compatible-sources"),
        Field::read_only("editable-fields"),
        Field::read_only("constant-values"),
        Field::read_only("default-values"),
        Field::read_only("remediation"),
        // Only a list has it, so a row for it would look as if no group used the rule.
        Field::read_only("enabled-security-group-count").only_in_json(),
    ])
    .filters([
        Arg::new("artifact-type")
            .long("artifact-type")
            .value_name("TYPE")
            .value_parser(ARTIFACTS)
            .help("Show only rules for this type of artifact"),
        Arg::new("source-type")
            .long("source-type")
            .value_name("SOURCE")
            .value_parser(SOURCES)
            .help("Show only rules that can check models from this source"),
    ])
    .list_parts_by_offset(
        PAGE,
        |query| {
            let only: Option<String> = query.filter("artifact-type");
            let mut parts = ARTIFACTS.to_vec();
            parts.retain(|part| only.as_ref().is_none_or(|only| only == part));
            parts
        },
        async |client, artifact, query, offset| {
            let mut page = ModelSecurityRuleListOptions::default();
            (page.skip, page.limit) = (Some(offset), Some(query.size));
            page.artifact_type = Some(artifact.to_owned());
            page.source_type = query.filter("source-type");
            let options = without_response_defaults()?;
            let answer = client.list(&page, Some(&options)).await?;
            let total = known(answer.pagination.total_items);
            let more = goes_on(total, offset, answer.rules.len())?;
            Ok((answer.rules, more))
        },
    )
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
}
