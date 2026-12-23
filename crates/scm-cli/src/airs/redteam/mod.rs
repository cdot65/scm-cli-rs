//! `scm airs redteam`: AI Red Teaming (DESIGN section 6). Each resource has a file of its own.

mod adapters;
mod categories;
mod channels;
mod devices;
mod eula;
mod instances;
mod languages;
mod prompt_set_files;
mod prompt_sets;
mod prompts;
mod properties;
mod registry_credentials;
mod scan;
mod scans;
mod targets;
mod targets_changes;
mod targets_probe;

use scm_sdk::airs::red_team::RedTeamClient;
use scm_sdk::airs::red_team::models::BaseResponse;
use scm_sdk::{Client, Result as SdkResult};
use serde_json::Value;

use crate::connection::under;
use crate::error::Error;
use crate::output::Column;
use crate::resource::Area;
use crate::tenant::Service;

/// The host of all three planes. The vendor's documents name `Sase`, and the SDK `Apps`.
const HOST: Service = Service::Apps;

/// What the service answers to a change that has no item to show.
const ANSWER: &[Column] = &[
    Column::new("Message", "/message"),
    Column::new("Status", "/status"),
];

pub(super) fn area() -> Area {
    Area::new("redteam", "AI Red Teaming")
        .resource(scans::scans())
        .resource(channels::channels())
        .resource(prompt_sets::prompt_sets())
        .resource(prompts::prompts())
        .resource(properties::properties())
        .resource(categories::categories())
        .resource(languages::languages())
        .resource(targets::targets())
        .resource(adapters::adapters())
        .resource(instances::instances())
        .areas([devices::area(), registry_credentials::area()])
        .resource(eula::eula())
        .hand_written(scan::command(), scan::scan)
}

/// The clients of the three planes, for a client of [`HOST`]. They name no workspace, because the service
/// took only `workspace_default` when it was tried. Without one, it uses the default one too.
fn connect(client: Client) -> SdkResult<RedTeamClient> {
    let plane = |path: &str| under(&client, &format!("/ai-red-teaming{path}"));
    RedTeamClient::new(
        plane("/data-plane")?,
        plane("/mgmt-plane")?.endpoint().clone(),
        plane("/data-plane/network-broker")?.endpoint().clone(),
    )
}

/// Whether a variable of an adapter, or a target's value for one, is no secret. One of a type that `scm` does not
/// know is a secret.
fn is_plain_variable(variable: &Value, _: &str) -> bool {
    variable["type"] == "VAR"
}

/// Fails if the service says that a change failed, although HTTP says that it did not. The message of the service
/// is left out, because it may have a prompt in it.
fn refuse_failure(answer: &BaseResponse) -> Result<(), Error> {
    let status = answer.status.as_f64();
    if status.is_some_and(|status| (200.0..300.0).contains(&status)) {
        return Ok(());
    }
    let status = status.unwrap_or_default();
    Err(Error::may_have_acted(&format!(
        "the service took the request, but its answer says that it failed, with the status {status}"
    )))
}
