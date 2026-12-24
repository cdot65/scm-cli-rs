//! `scm airs supplychain`: the security of AI skills (DESIGN section 6). Two products are here: AI model security, in
//! whose API skills are one kind of artifact, and AgentGuard, which has an API and a client of its own.

mod agentguard;
mod group_members;
mod groups;
mod overrides;
mod rule_instances;
mod scan;
mod skill_scan_evaluations;
mod skill_scan_violations;
mod skill_scans;
mod skills;
mod upload_url;

use super::model_security::{HOST, PAGE, SOURCES, connect, settings};
use super::{id_of_filter, known};
use crate::resource::{Area, WorkspaceForm};

/// How a scan can be started. The service takes it as a label.
const CHANNELS: [&str; 4] = ["UI", "SDK", "CI_CD", "API"];

/// What the header `x-workspace-id` of AI model security takes, as seen with prisma-airs-cli on 2026-12-22.
const WORKSPACE: WorkspaceForm = WorkspaceForm::ScopeName;

pub(super) fn area() -> Area {
    let area = Area::new(
        "supplychain",
        "Security of AI skills: their scans, the groups with the rules, and what may pass",
    )
    .help_note(
        "Two products scan skills, and neither knows the scans of the other:\n\n\
         - AI model security: `scan`, `skills`, `skill-scans`, `skill-scan-evaluations`, `skill-scan-violations`, `groups`, \
         `group-members`, `rule-instances` and `overrides`. They act in a workspace. The groups also have the rules \
         for models, whose scans are in `model-security`.\n\
         - AgentGuard: the commands whose names start with `agentguard-`. They only read, and know no workspaces.",
    )
    .hand_written(scan::command(), scan::scan)
    .resource(skills::skills())
    .resource(skill_scans::skill_scans())
    .resource(skill_scan_evaluations::skill_scan_evaluations())
    .resource(skill_scan_violations::skill_scan_violations())
    .resource(groups::groups())
    .resource(group_members::members())
    .resource(rule_instances::rule_instances())
    .resource(overrides::overrides());
    agentguard::add_to(area)
}
