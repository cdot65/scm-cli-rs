use scm_sdk::prisma_access::deployment::RemoteNetworksClient;
use serde_json::Value;

use super::{NOT_LIVE, connections, page};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

/// The most characters of a name, by the vendor's specification.
const LONGEST_NAME: usize = 63;

/// The only resource of `deployment` on the `sase` endpoint, and the only one with a folder.
pub(super) fn remote_networks() -> Resource<RemoteNetworksClient> {
    let resource = Resource::new(
        Names {
            name: "remote-networks",
            one: "remote network",
            about: "Remote networks",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Sase,
        RemoteNetworksClient::new,
    )
    .fields([
        Field::text("description", "What the remote network is for"),
        Field::text(
            "location-region",
            "The region of a location, as `locations list` shows it",
        )
        .at("/region")
        .required()
        .in_list(),
        Field::text(
            "license-type",
            "The kind of license, such as FWAAS-AGGREGATE",
        ),
        Field::text("spn-name", "The name of a termination node")
            .heading("Termination node")
            .in_list(),
        Field::text("ipsec-tunnel", "The name of the IPsec tunnel")
            .heading("IPsec tunnel")
            .in_list(),
        Field::text(
            "secondary-ipsec-tunnel",
            "The name of the second IPsec tunnel",
        )
        .heading("Secondary IPsec tunnel"),
        Field::texts("subnet", "A subnet of the site")
            .at("/subnets")
            .heading("Subnets")
            .without_commas()
            .in_list(),
        Field::choice(
            "ecmp-load-balancing",
            &["enable", "disable"],
            "Whether several tunnels share the traffic",
        )
        // An export has to come back, whatever the service has.
        .file_takes_any()
        .heading("ECMP load balancing"),
        // Nobody knows in which form the service takes the BGP of a tunnel.
        Field::only_in_file("ecmp-tunnels")
            .heading("ECMP tunnels")
            .only_if_there(),
        Field::only_in_file("rn-ipv6").heading("IPv6").only_if_there(),
        Field::only_in_file("bgp")
            .at("/protocol/bgp")
            .heading("BGP")
            .only_if_there(),
        Field::only_in_file("bgp-peer")
            .at("/protocol/bgp_peer")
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
        .at("/protocol/bgp_peer/secret")
        .heading("Second BGP peer secret")
        .only_if_there(),
    ])
    .untyped("/rn_ipv6")
    // The SDK has BGP in the tunnel itself, the vendor's specification below `protocol`. Either stays as it is.
    .secret_unless(
        "/ecmp_tunnels/*/secret",
        WhenUnchanged::Refuse,
        connections::is_tunnel_without_bgp,
    )
    .secret_at("/ecmp_tunnels/*/protocol/bgp/secret", WhenUnchanged::Refuse)
    .untyped("/ecmp_tunnels/*/protocol/bgp/secret")
    .secret_unless("/ecmp_tunnels/**", WhenUnchanged::Refuse, connections::is_no_secret)
    .secret_unless("/protocol/**", WhenUnchanged::Refuse, connections::is_no_secret)
    .settle(settle)
    .help_note(
        "On 2026-12-26, remote networks with static routes and with BGP were created, changed and deleted with one real \
         tenant. It refused one with ECMP load balancing with HTTP 400. The vendor documents only the folder `Remote Networks`. A remote network needs a license type, and with FWAAS-AGGREGATE also a \
         termination node, from `bandwidth-allocations list`. It needs an IPsec tunnel, or with ECMP load balancing \
         `ecmp_tunnels` in a file. scm does not check this. `--location-region` is the region of a location, as \
         `locations list` shows it. scm does not check either whether the tunnels are there.",
    )
    .create_note(
        "BGP comes from a file, which needs its secrets, or null where there is none. So the flags for secrets are \
         only of use for `update`.",
    )
    .update_note(
        "BGP and `ecmp_tunnels` come from a file: use `replace` or `import`. If it has BGP, each change needs every \
         BGP secret again, or null in a file where there is none.",
    )
    .change_help("A change can cut off the site. A message names what changes.")
    .delete_help("The site behind it loses its connection to Prisma Access.")
    .difference_note(|before, after| connections::difference(before, after, "the site"));
    changing_calls!(reading_calls!(resource, &[ContainerKind::Folder], cause: NO_ID, page: page))
        .delete_warning(async |_, found| {
            Ok(Some(format!(
                "after which the site behind it loses its connection to Prisma Access{}",
                connections::with_subnets(&found.item)
            )))
        })
        .done_note(NOT_LIVE)
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if let Some(name) = given["name"].as_str()
        && name.chars().count() > LONGEST_NAME
        && before["name"] != name
    {
        return Err(Error::Operational(format!(
            "`name` has more than {LONGEST_NAME} characters, which the service does not take"
        )));
    }
    connections::settle(
        &["/protocol/bgp", "/protocol/bgp_peer"],
        before,
        after,
        given,
    )
}
