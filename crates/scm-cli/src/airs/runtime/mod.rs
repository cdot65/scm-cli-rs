//! `scm airs runtime`: runtime security (DESIGN section 6). Each resource has a file of its own.

mod api_keys;
mod applications;
mod consumption;
mod customer_apps;
mod deployment_profiles;
mod exception_patterns;
mod profile_prune;
mod profile_revisions;
mod profiles;
mod topics;

use scm_sdk::airs::management::ManagementClient;
use scm_sdk::{Client, Result as SdkResult};

use crate::connection::under;
use crate::resource::Area;

pub(super) fn area() -> Area {
    Area::new("runtime", "Runtime security")
        .resource(api_keys::api_keys())
        .resource(applications::applications())
        .resource(customer_apps::customer_apps())
        .resource(deployment_profiles::deployment_profiles())
        .resource(exception_patterns::exception_patterns())
        .resource(profiles::profiles())
        .resource(topics::topics())
}

/// The clients of the management API, for a client of `Service::Apps`. Those that have a workspace send
/// `workspace_default`, because nobody knows yet which form of another one the service takes.
fn connect(client: Client) -> SdkResult<ManagementClient> {
    ManagementClient::new(under(&client, "/aisec")?)
}
