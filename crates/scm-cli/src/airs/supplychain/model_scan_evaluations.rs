//! `scm airs supplychain model-scan-evaluations`: what each rule said about a scanned model.

use clap::Arg;
use scm_sdk::airs::model_security::{ModelSecurityEvaluationListOptions, ModelSecurityScansClient};

use super::model_scans::model_scans;
use super::{HOST, PAGE, connect, id_of_filter, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) const RESULTS: [&str; 4] = ["PASSED", "FAILED", "ERROR", "SKIPPED"];

pub(super) fn model_scan_evaluations() -> Resource<(ModelSecurityScansClient, String)> {
    Resource::new(
        Names {
            name: "model-scan-evaluations",
            one: "model scan evaluation",
            about: "What each rule said in a scan of a model",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.scans(), String::new())),
    )
    .parent_only_to_list("model-scan-id", model_scans(), |(client, _), scan| {
        Ok((client, scan))
    })
    .fields([
        Field::read_only("rule-name").heading("Rule").in_list(),
        Field::read_only("result").in_list(),
        Field::read_only("violation-count")
            .heading("Violations")
            .in_list(),
        Field::read_only("rule-instance-state")
            .heading("State of the rule")
            .in_list(),
        Field::read_only("rule-description"),
        Field::read_only("rule-instance-id").at("/rule_instance_uuid"),
        Field::read_only("scan-id").at("/scan_uuid"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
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
        let mut page = ModelSecurityEvaluationListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.result = query.filter("result");
        page.rule_instance_uuid = query.filter("rule-instance-id");
        let options = without_response_defaults()?;
        let answer = client.get_evaluations(&scan, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.evaluations.len())?;
        Ok((answer.evaluations, more))
    })
    .get(async |(client, _), id| {
        client
            .get_evaluation(&id, Some(&without_response_defaults()?))
            .await
    })
}
