//! `scm airs model-security`: AI model security (DESIGN section 6). Each resource has a file of its own.

mod artifact_overrides;
mod artifact_scan_evaluations;
mod artifact_scan_violations;
mod artifact_scans;
mod artifacts;
mod groups;
mod install;
mod model_version_files;
mod model_versions;
mod models;
mod pypi_auth;
mod rule_instances;
mod rules;
mod scan_evaluations;
mod scan_files;
mod scan_label_keys;
mod scan_label_values;
mod scan_labels;
mod scan_violations;
mod scans;
mod settings;
mod supply_chain_group_members;
mod supply_chain_groups;
mod supply_chain_rule_instances;
mod upload_url;

use scm_sdk::airs::model_security::ModelSecurityClient;
use scm_sdk::data::{FiniteNumber, Patch};
use scm_sdk::{Client, Result as SdkResult};

use crate::connection::under;
use crate::resource::{Area, IdForm};
use crate::tenant::Service;

/// The host of both planes. The vendor's documents name `Sase`, and the SDK `Apps`.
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

/// How a scan can be started. The service takes it as a label.
const CHANNELS: [&str; 4] = ["UI", "SDK", "CI_CD", "API"];

/// How many items to ask for at once.
const PAGE: u32 = 100;

pub(super) fn area() -> Area {
    Area::new(
        "model-security",
        "AI model security; its supply chain groups are no part of `supplychain`",
    )
    .resource(groups::groups())
    .resource(rule_instances::rule_instances())
    .resource(rules::rules())
    .resource(supply_chain_groups::groups())
    .resource(supply_chain_group_members::members())
    .resource(supply_chain_rule_instances::rule_instances())
    .resource(artifacts::artifacts())
    .resource(artifact_overrides::artifact_overrides())
    .resource(artifact_scans::artifact_scans())
    .resource(artifact_scan_evaluations::artifact_scan_evaluations())
    .resource(artifact_scan_violations::artifact_scan_violations())
    .resource(scans::scans())
    .resource(scan_evaluations::scan_evaluations())
    .resource(scan_violations::scan_violations())
    .resource(scan_files::scan_files())
    .resource(scan_label_keys::scan_label_keys())
    .resource(scan_label_values::scan_label_values())
    .resource(models::models())
    .resource(model_versions::model_versions())
    .resource(model_version_files::model_version_files())
    .hand_written(pypi_auth::command(), pypi_auth::run)
    .hand_written(install::command(), install::run)
}

/// The clients of both planes, for a client of [`HOST`].
fn connect(client: Client) -> SdkResult<ModelSecurityClient> {
    let plane = |path: &str| Ok(under(&client, path)?.endpoint().clone());
    let (data, management) = (plane("/aims/data")?, plane("/aims/mgmt")?);
    ModelSecurityClient::new(client, data, management)
}

/// Reads the value of a filter that takes only an ID. The service may answer to anything else as if there
/// were nothing.
pub(super) fn id_of_filter(text: &str) -> Result<String, &'static str> {
    let is_id = IdForm::Uuid.fits(text);
    is_id.then(|| text.to_owned()).ok_or("not an ID")
}

/// The service can leave the total out, or send null.
pub(super) fn known(total: Patch<FiniteNumber>) -> Option<FiniteNumber> {
    match total {
        Patch::Value(total) => Some(total),
        _ => None,
    }
}
