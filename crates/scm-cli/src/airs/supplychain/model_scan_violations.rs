//! `scm airs supplychain model-scan-violations`: what a scan found in a model that breaks a rule.

use scm_sdk::airs::model_security::{ModelSecurityScansClient, ModelSecurityViolationListOptions};

use super::model_scans::model_scans;
use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn model_scan_violations() -> Resource<(ModelSecurityScansClient, String)> {
    Resource::new(
        Names {
            name: "model-scan-violations",
            one: "model scan violation",
            about: "What a scan found in a model that breaks a rule",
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
        Field::read_only("file").in_list(),
        Field::read_only("threat").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("threat-description"),
        Field::read_only("module"),
        Field::read_only("operator"),
        Field::read_only("hash"),
        Field::read_only("rule-description"),
        Field::read_only("rule-instance-state").heading("State of the rule"),
        Field::read_only("rule-instance-id").at("/rule_instance_uuid"),
        Field::read_only("remediation"),
        Field::read_only("insights-url"),
        Field::read_only("threat-kb-url").heading("Threat URL"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .list_by_offset(PAGE, async |(client, scan), query, offset| {
        let mut page = ModelSecurityViolationListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client.get_violations(&scan, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.violations.len())?;
        Ok((answer.violations, more))
    })
    .get(async |(client, _), id| {
        client
            .get_violation(&id, Some(&without_response_defaults()?))
            .await
    })
}
