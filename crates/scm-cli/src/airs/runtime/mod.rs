//! `scm airs runtime`: runtime security (DESIGN section 6). Each resource has a file of its own.

mod customer_apps;
mod deployment_profiles;
mod exception_patterns;
mod topics;

use scm_sdk::airs::management::ManagementClient;
use scm_sdk::{Client, RequestOptions, Result as SdkResult};

use crate::connection::{OPERATION_TIME, under};
use crate::resource::Area;

pub(super) fn area() -> Area {
    Area::new("runtime", "Runtime security")
        .resource(customer_apps::customer_apps())
        .resource(deployment_profiles::deployment_profiles())
        .resource(exception_patterns::exception_patterns())
        .resource(topics::topics())
}

/// The clients of the management API, for a client of `Service::Apps`. Those that have a workspace send
/// `workspace_default`, because nobody knows yet which form of another one the service takes.
fn connect(client: Client) -> SdkResult<ManagementClient> {
    ManagementClient::new(under(&client, "/aisec")?)
}

/// For one request whose answer may lack something that the SDK would otherwise fill in, such as an empty
/// list where the service sent none.
fn without_defaults() -> SdkResult<RequestOptions> {
    Ok(RequestOptions::with_timeout(OPERATION_TIME)?.without_response_defaults())
}
