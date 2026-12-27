use scm_sdk::prisma_access::deployment::ServiceConnectionsClient;
use serde_json::Value;

use super::{NOT_LIVE, connections, page};
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

/// All of them live there, and the SDK asks for no other.
const FOLDER: &str = "Service Connections";

pub(super) fn service_connections() -> Resource<ServiceConnectionsClient> {
    let resource = Resource::new(
        Names {
            name: "service-connections",
            one: "service connection",
            about: "Service connections",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ServiceConnectionsClient::new,
    )
    .fields([
        Field::text(
            "location-region",
            "The region of a location, as `locations list` shows it",
        )
        .at("/region")
        .required()
        .in_list(),
        Field::text("ipsec-tunnel", "The name of the IPsec tunnel")
            .heading("IPsec tunnel")
            .required()
            .in_list(),
        Field::text(
            "secondary-ipsec-tunnel",
            "The name of the second IPsec tunnel",
        )
        .heading("Secondary IPsec tunnel"),
        Field::texts("subnet", "A subnet behind the service connection")
            .at("/subnets")
            .heading("Subnets")
            .without_commas()
            .in_list(),
        Field::text(
            "backup-sc",
            "The name of the service connection that takes over",
        )
        .at("/backup_SC")
        .heading("Backup"),
        Field::choice(
            "onboarding-type",
            &["classic"],
            "How the service connection is set up",
        )
        // An export has to come back, whatever the service has.
        .file_takes_any(),
        Field::text("nat-pool", "The addresses for NAT").heading("NAT pool"),
        Field::boolean("source-nat", "Whether to use source NAT").heading("Source NAT"),
        Field::choice(
            "no-export-community",
            &["Disabled", "Enabled-In", "Enabled-Out", "Enabled-Both"],
            "For which direction to use the BGP community no-export",
        )
        .file_takes_any(),
        Field::boolean("qos-enable", "Whether to use QoS")
            .at("/qos/enable")
            .heading("QoS enabled"),
        Field::text("qos-profile", "The name of a QoS profile")
            .at("/qos/qos_profile")
            .heading("QoS profile"),
        Field::only_in_file("bgp")
            .at("/protocol/bgp")
            .heading("BGP")
            .only_if_there(),
        Field::only_in_file("bgp-peer")
            .heading("Second BGP peer")
            .only_if_there(),
        Field::secret("bgp-secret", WhenUnchanged::Refuse, "the BGP secret")
            .at("/protocol/bgp/secret")
            .heading("BGP secret")
            .only_if_there(),
        Field::secret(
            "bgp-peer-secret",
            WhenUnchanged::Refuse,
            "the secret of the second BGP peer",
        )
        .at("/bgp_peer/secret")
        .heading("Second BGP peer secret")
        .only_if_there(),
        Field::read_only("in_folder").at("/folder").heading("Folder").only_if_there(),
    ])
    .secret_unless("/protocol/**", WhenUnchanged::Refuse, connections::is_no_secret)
    .secret_unless("/bgp_peer/**", WhenUnchanged::Refuse, connections::is_no_secret)
    .settle(settle)
    .help_note(
        "On a real tenant the list worked and was empty. Nobody has tried anything else yet, such as a change. All of them live in \
         the folder `Service Connections`, so there is no `--folder`. `--location-region` is the region of a \
         location, as `locations list` shows it. scm does not check whether the tunnels, the backup and the QoS \
         profile are there.",
    )
    .create_note(
        "BGP comes from a file, which needs its secrets, or null where there is none. So the flags for secrets are \
         only of use for `update`.",
    )
    .update_note(
        "BGP comes from a file: use `replace` or `import`. If it has BGP, each change needs every BGP secret again, \
         or null in a file where there is none.",
    )
    .change_help(
        "A change can cut off what is behind the service connection. A message names what changes.",
    )
    .delete_help(
        "What is behind it can no longer be reached. scm does not look whether another service connection has it as \
         its backup.",
    )
    .difference_note(|before, after| {
        connections::difference(before, after, "what is behind the service connection")
    });
    changing_calls!(reading_calls!(resource, &[], cause: NO_ID, page: page))
        .delete_warning(async |_, found| {
            Ok(Some(format!(
                "after which what is behind it can no longer be reached from Prisma Access{}",
                connections::with_subnets(&found.item)
            )))
        })
        .done_note(NOT_LIVE)
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if !matches!(given["folder"].as_str(), None | Some(FOLDER)) {
        return Err(Error::Operational(format!(
            "`folder` has to be `{FOLDER}`, where all service connections live, or left out"
        )));
    }
    connections::settle(&["/protocol/bgp", "/bgp_peer"], before, after, given)
}
