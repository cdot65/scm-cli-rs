//! `scm airs model-security`: AI model security (DESIGN section 6). Each resource has a file of its own.

mod groups;
mod rule_instances;
mod rules;
mod settings;

use scm_sdk::airs::model_security::ModelSecurityClient;
use scm_sdk::data::{FiniteNumber, Patch};
use scm_sdk::{Client, Result as SdkResult};

use crate::connection::under;
use crate::resource::Area;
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
}

/// The clients of both planes, for a client of [`HOST`].
fn connect(client: Client) -> SdkResult<ModelSecurityClient> {
    let plane = |path: &str| Ok(under(&client, path)?.endpoint().clone());
    let (data, management) = (plane("/aims/data")?, plane("/aims/mgmt")?);
    ModelSecurityClient::new(client, data, management)
}

/// The service can leave the total out, or send null.
fn known(total: Patch<FiniteNumber>) -> Option<FiniteNumber> {
    match total {
        Patch::Value(total) => Some(total),
        _ => None,
    }
}
