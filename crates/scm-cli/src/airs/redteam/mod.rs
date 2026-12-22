//! `scm airs redteam`: AI Red Teaming (DESIGN section 6). Each resource has a file of its own.

mod categories;
mod channels;
mod languages;

use scm_sdk::airs::red_team::RedTeamClient;
use scm_sdk::{Client, Result as SdkResult};

use crate::connection::under;
use crate::resource::Area;
use crate::tenant::Service;

/// The host of all three planes. The vendor's documents name `Sase`, and the SDK `Apps`.
const HOST: Service = Service::Apps;

pub(super) fn area() -> Area {
    Area::new("redteam", "AI Red Teaming")
        .resource(channels::channels())
        .resource(categories::categories())
        .resource(languages::languages())
}

/// The clients of the three planes, for a client of [`HOST`]. They name no workspace, because nobody knows yet
/// which form of one the service takes. It then uses the default one.
fn connect(client: Client) -> SdkResult<RedTeamClient> {
    let plane = |path: &str| under(&client, &format!("/ai-red-teaming{path}"));
    RedTeamClient::new(
        plane("/data-plane")?,
        plane("/mgmt-plane")?.endpoint().clone(),
        plane("/data-plane/network-broker")?.endpoint().clone(),
    )
}
