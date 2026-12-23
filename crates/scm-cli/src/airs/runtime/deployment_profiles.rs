//! `scm airs runtime deployment-profiles`, which only shows them.

use clap::{Arg, ArgAction};
use scm_sdk::airs::management::{DeploymentProfileListOptions, DeploymentProfilesClient};

use super::connect;
use crate::resource::{Field, Identity, Names, Resource, WhenUnchanged};
use crate::tenant::Service;

pub(super) fn deployment_profiles() -> Resource<DeploymentProfilesClient> {
    Resource::new(
        Names {
            name: "deployment-profiles",
            one: "deployment profile",
            about: "Deployment profiles",
        },
        Identity::name("/dp_name"),
        Service::Apps,
        |client| Ok(connect(client)?.deployment_profiles()),
    )
    .fields([
        Field::read_only("status").in_list(),
        Field::read_only("expiration-date").in_list(),
        Field::read_only("ave-text-records").heading("AVE text records"),
        Field::read_only("tsg-id"),
    ])
    // It activates a licence. The service returns it, and nothing here sends it back.
    .secret_at("/auth_code", WhenUnchanged::SendBack)
    .filters([Arg::new("unactivated")
        .long("unactivated")
        .action(ArgAction::SetTrue)
        .help(
            "Ask the service for those that are not activated, and activated ones without an app or a key",
        )])
    // With one tenant, the two lists were equal. Whether this one can lack any is not known.
    .finds_only("those that `deployment-profiles list` shows without `--unactivated`")
    // The SDK refuses an answer without the list.
    .list(async |client, query| {
        let mut options = DeploymentProfileListOptions::default();
        options.unactivated = query.filter("unactivated");
        Ok(client.list(options, None).await?.deployment_profiles)
    })
}
