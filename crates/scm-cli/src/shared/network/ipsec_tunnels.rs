use scm_sdk::strata::network::IpsecTunnelClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, TRIED, changing_calls, reading_calls};
use crate::tenant::Service;

const NOT_CHECKED: &str = "A tunnel names IKE gateways and an IPsec crypto profile, and its monitoring a proxy ID. scm \
                           does not check whether they are there.";

const PROTOCOLS: [&str; 3] = ["number", "tcp", "udp"];

pub(super) fn ipsec_tunnels() -> Resource<IpsecTunnelClient> {
    let resource = Resource::new(
        Names {
            name: "ipsec-tunnels",
            one: "IPsec tunnel",
            about: "IPsec tunnels to other sites",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        IpsecTunnelClient::new,
    )
    .fields([
        Field::only_in_file("ike-gateway")
            .at("/auto_key/ike_gateway")
            .heading("IKE gateways")
            .required(),
        Field::text(
            "ipsec-crypto-profile",
            "The name of the IPsec crypto profile",
        )
        .at("/auto_key/ipsec_crypto_profile")
        .heading("IPsec crypto profile")
        .required()
        .in_list(),
        Field::only_in_file("proxy-id")
            .at("/auto_key/proxy_id")
            .heading("Proxy IDs")
            .only_if_there(),
        Field::only_in_file("proxy-id-v6")
            .at("/auto_key/proxy_id_v6")
            .heading("Proxy IDs for IPv6")
            .only_if_there(),
        Field::boolean("anti-replay", "Whether packets that come again are dropped"),
        Field::boolean(
            "copy-tos",
            "Whether the type of service of a packet is copied to the outer one",
        )
        .heading("Copy ToS"),
        Field::boolean(
            "enable-gre-encapsulation",
            "Whether GRE goes through the tunnel",
        )
        .heading("Enable GRE encapsulation"),
        Field::boolean("monitor-enable", "Whether the tunnel is monitored")
            .at("/tunnel_monitor/enable")
            .only_if_there(),
        Field::text(
            "monitor-destination-ip",
            "The IP address that is asked whether the tunnel works",
        )
        .at("/tunnel_monitor/destination_ip")
        .only_if_there(),
        Field::text(
            "monitor-proxy-id",
            "The name of the proxy ID that monitoring uses",
        )
        .at("/tunnel_monitor/proxy_id")
        .only_if_there(),
        Field::only_in_file("ipv6").heading("IPv6").only_if_there(),
        Field::only_in_file("tunnel-interface").only_if_there(),
    ])
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/ipv6")
    .untyped("/tunnel_interface")
    .settle(settle)
    .prepare(refuse_no_destination)
    .create_note(NOT_CHECKED)
    .change_help(NOT_CHECKED)
    .delete_help(
        "The service refuses this for a few seconds after a remote network that used the tunnel is deleted.",
    )
    .update_note(
        "The IKE gateways and the proxy IDs come from a file, which has each whole list: use `replace` or `import`.",
    )
    .help_note(TRIED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// The vendor's specification has one of them for each proxy ID, and the SDK would send several.
fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    for list in ["proxy_id", "proxy_id_v6"] {
        let (there, wanted) = (&before["auto_key"][list], &given["auto_key"][list]);
        let has_several = |proxy: &Value| {
            let protocols = PROTOCOLS.iter();
            protocols
                .filter(|kind| !proxy["protocol"][**kind].is_null())
                .count()
                > 1
        };
        if wanted != there
            && wanted
                .as_array()
                .is_some_and(|all| all.iter().any(has_several))
        {
            return Err(Error::Operational(format!(
                "`auto_key.{list}.*.protocol` needs at most one of `{}`",
                PROTOCOLS.join("`, `")
            )));
        }
    }
    Ok(())
}

fn refuse_no_destination(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let monitor = &body["tunnel_monitor"];
    if monitor.is_object() && monitor["destination_ip"].is_null() {
        return Err(Error::Operational(
            "`tunnel_monitor.destination_ip` is required".into(),
        ));
    }
    Ok(())
}
