//! `scm airs supplychain`: the security of AI models and skills (DESIGN section 6). Two products are here: AI model
//! security, in whose API skills are one kind of artifact, and AgentGuard, which has an API and a client of its own.
//! Each resource of the first has a file of its own. What is only about models has `model` in its name.

mod agentguard;
mod group_members;
mod groups;
mod install;
mod model_groups;
mod model_rule_instances;
mod model_scan_evaluations;
mod model_scan_files;
mod model_scan_label_keys;
mod model_scan_label_values;
mod model_scan_labels;
mod model_scan_violations;
mod model_scans;
mod model_version_files;
mod model_versions;
mod models;
mod overrides;
mod pypi_auth;
mod rule_instances;
mod rules;
mod scan;
mod settings;
mod skill_scan_evaluations;
mod skill_scan_violations;
mod skill_scans;
mod skills;
mod upload_url;

use scm_sdk::airs::model_security::ModelSecurityClient;
use scm_sdk::{Client, Result as SdkResult};

use super::{id_of_filter, known};
use crate::connection::under;
use crate::resource::{Area, ToldBy, WorkspaceForm};
use crate::tenant::Service;

/// The host of both planes of AI model security. The vendor's documents name `Sase`, and the SDK `Apps`.
const HOST: Service = Service::Apps;

/// Where a model can come from.
const SOURCES: [&str; 8] = [
    "LOCAL",
    "HUGGING_FACE",
    "S3",
    "GCS",
    "AZURE",
    "ARTIFACTORY",
    "GITLAB",
    "ALL",
];

/// How many items to ask for at once.
const PAGE: u32 = 100;

/// How a scan can be started. The service takes it as a label.
const CHANNELS: [&str; 4] = ["UI", "SDK", "CI_CD", "API"];

/// What the header `x-workspace-id` of AI model security takes, as seen with prisma-airs-cli on 2026-12-22.
const WORKSPACE: WorkspaceForm = WorkspaceForm::ScopeName(ToldBy::Transport);

pub(super) fn area() -> Area {
    let area = Area::new(
        "supplychain",
        "Security of AI models and skills: their scans, the groups with the rules, and what may pass",
    )
    .help_note(
        "Two products are here. Of AI model security, these commands are:\n\n\
         - For models: `models`, everything whose name starts with `model-`, and `pypi-auth` and `install` for the \
         vendor's Python package.\n\
         - For skills: `scan`, `skills`, `overrides`, and everything whose name starts with `skill-`.\n\
         - For both: `rules`, `groups`, `group-members` and `rule-instances`.\n\n\
         Of AgentGuard: the commands whose names start with `agentguard-`. It scans skills too, but neither product \
         knows the scans of the other. These commands only read.\n\n\
         A group in `groups` is a supply chain group, for models from several sources and for skills. One in \
         `model-groups` is a security group, for models from one source. Only the commands for skills, `groups`, \
         `group-members` and `rule-instances` have `--workspace`.",
    )
    .hand_written(scan::command(), scan::scan)
    .resource(skills::skills())
    .resource(skill_scans::skill_scans())
    .resource(skill_scan_evaluations::skill_scan_evaluations())
    .resource(skill_scan_violations::skill_scan_violations())
    .resource(overrides::overrides())
    .resource(groups::groups())
    .resource(group_members::members())
    .resource(rule_instances::rule_instances())
    .resource(rules::rules())
    .resource(models::models())
    .resource(model_versions::model_versions())
    .resource(model_version_files::model_version_files())
    .resource(model_scans::model_scans())
    .resource(model_scan_evaluations::model_scan_evaluations())
    .resource(model_scan_violations::model_scan_violations())
    .resource(model_scan_files::model_scan_files())
    .resource(model_scan_label_keys::model_scan_label_keys())
    .resource(model_scan_label_values::model_scan_label_values())
    .resource(model_groups::model_groups())
    .resource(model_rule_instances::model_rule_instances())
    .hand_written(pypi_auth::command(), pypi_auth::run)
    .hand_written(install::command(), install::run);
    agentguard::add_to(area)
}

/// The clients of both planes of AI model security, for a client of [`HOST`].
fn connect(client: Client) -> SdkResult<ModelSecurityClient> {
    let plane = |path: &str| Ok(under(&client, path)?.endpoint().clone());
    let (data, management) = (plane("/aims/data")?, plane("/aims/mgmt")?);
    ModelSecurityClient::new(client, data, management)
}
