//! `scm airs model-security`: AI model security (DESIGN section 6). Each resource has a file of its own.

mod groups;
mod install;
mod model_version_files;
mod model_versions;
mod models;
mod pypi_auth;
mod rule_instances;
mod rules;
pub(super) mod scan_evaluations;
mod scan_files;
mod scan_label_keys;
mod scan_label_values;
mod scan_labels;
mod scan_violations;
mod scans;
pub(super) mod settings;

use scm_sdk::airs::model_security::ModelSecurityClient;
use scm_sdk::{Client, Result as SdkResult};

use crate::airs::{id_of_filter, known};
use crate::connection::under;
use crate::resource::Area;
use crate::tenant::Service;

/// The host of both planes. The vendor's documents name `Sase`, and the SDK `Apps`.
pub(super) const HOST: Service = Service::Apps;

/// Where a model can come from.
pub(super) const SOURCES: [&str; 8] = [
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
pub(super) const PAGE: u32 = 100;

pub(super) fn area() -> Area {
    Area::new(
        "model-security",
        "AI model security for models; for skills it is in `supplychain`",
    )
    .resource(groups::groups())
    .resource(rule_instances::rule_instances())
    .resource(rules::rules())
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
pub(super) fn connect(client: Client) -> SdkResult<ModelSecurityClient> {
    let plane = |path: &str| Ok(under(&client, path)?.endpoint().clone());
    let (data, management) = (plane("/aims/data")?, plane("/aims/mgmt")?);
    ModelSecurityClient::new(client, data, management)
}
