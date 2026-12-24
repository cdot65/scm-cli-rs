//! `scm airs supplychain skill-scan-evaluations`: what each rule said about a scanned skill.

use clap::Arg;
use scm_sdk::airs::model_security::{
    ArtifactScanEvaluationListOptions, ModelSecurityArtifactScansClient,
};

use super::skill_scans::skill_scans;
use super::{HOST, PAGE, WORKSPACE, connect, id_of_filter, known};
use crate::airs::goes_on;
use crate::airs::model_security::scan_evaluations::RESULTS;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};

pub(super) fn skill_scan_evaluations() -> Resource<(ModelSecurityArtifactScansClient, String)> {
    Resource::new(
        Names {
            name: "skill-scan-evaluations",
            one: "skill scan evaluation",
            about: "What each rule said in a scan of a skill",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.artifact_scans(), String::new())),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .parent("skill-scan-id", skill_scans(), |(client, _), scan| {
        Ok((client, scan))
    })
    // No document says that the call for one evaluation knows those of a skill.
    .without_get()
    .fields([
        Field::read_only("rule-name").heading("Rule").in_list(),
        Field::read_only("result").in_list(),
        Field::read_only("violation-count")
            .heading("Violations")
            .in_list(),
        Field::read_only("rule-instance-state")
            .heading("State of the rule")
            .in_list(),
        Field::read_only("rule-instance-id")
            .at("/rule_instance_uuid")
            .in_list(),
    ])
    .filters([
        Arg::new("result")
            .long("result")
            .value_name("RESULT")
            .value_parser(RESULTS)
            .help("Show only rules with this result"),
        Arg::new("rule-instance-id")
            .long("rule-instance-id")
            .value_name("ID")
            .value_parser(id_of_filter)
            .help("Show only the rule instance with this ID"),
    ])
    .list_by_offset(PAGE, async |(client, scan), query, offset| {
        let mut page = ArtifactScanEvaluationListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.result = query.filter("result");
        page.rule_instance_uuid = query.filter("rule-instance-id");
        let options = without_response_defaults()?;
        let answer = client
            .list_evaluations(&scan, &page, Some(&options))
            .await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.evaluations.len())?;
        Ok((answer.evaluations, more))
    })
}
