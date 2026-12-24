//! `scm airs supplychain skill-scan-violations`: what a scan found in a skill that breaks a rule.

use scm_sdk::airs::model_security::{
    ArtifactScanViolationListOptions, ModelSecurityArtifactScansClient,
};

use super::skill_scans::skill_scans;
use super::{HOST, PAGE, WORKSPACE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};

pub(super) fn skill_scan_violations() -> Resource<(ModelSecurityArtifactScansClient, String)> {
    Resource::new(
        Names {
            name: "skill-scan-violations",
            one: "skill scan violation",
            about: "What a scan found in a skill that breaks a rule",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.artifact_scans(), String::new())),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .parent("skill-scan-id", skill_scans(), |(client, _), scan| {
        Ok((client, scan))
    })
    // No document says that the call for one violation knows those of a skill.
    .without_get()
    .fields([
        Field::read_only("rule-name").heading("Rule").in_list(),
        Field::read_only("rule-instance-state")
            .heading("State of the rule")
            .in_list(),
        Field::read_only("file").in_list(),
        Field::read_only("threat").in_list(),
        Field::read_only("description").in_list(),
    ])
    .list_by_offset(PAGE, async |(client, scan), query, offset| {
        let mut page = ArtifactScanViolationListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client.list_violations(&scan, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.violations.len())?;
        Ok((answer.violations, more))
    })
}
