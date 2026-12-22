//! `scm airs runtime`: runtime security (DESIGN section 6). Each resource has a file of its own.

mod deployment_profiles;
mod exception_patterns;

use scm_sdk::airs::management::ManagementClient;
use scm_sdk::{Client, Result as SdkResult};

use crate::connection::under;
use crate::resource::Area;

pub(super) fn area() -> Area {
    Area::new("runtime", "Runtime security")
        .resource(deployment_profiles::deployment_profiles())
        .resource(exception_patterns::exception_patterns())
}

/// The clients of the management API, for a client of `Service::Apps`. Those that have a workspace send
/// `workspace_default`, because nobody knows yet which form of another one the service takes.
fn connect(client: Client) -> SdkResult<ManagementClient> {
    ManagementClient::new(under(&client, "/aisec")?)
}
