use scm_sdk::strata::identity::RadiusServerProfileClient;

use super::{SECRETS_OF_SERVERS, SERVERS_FROM_FILE, is_no_secret, refuse_new_without_secrets};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, TRIED, changing_calls, reading_calls};
use crate::tenant::Service;

/// Each is an object of its own, and its key says how the password of a user is sent.
const PROTOCOLS: [(&str, &str, &str); 5] = [
    ("chap", "/protocol/CHAP", "CHAP"),
    (
        "eap-ttls-with-pap",
        "/protocol/EAP_TTLS_with_PAP",
        "EAP-TTLS with PAP",
    ),
    ("pap", "/protocol/PAP", "PAP"),
    ("peap-mschapv2", "/protocol/PEAP_MSCHAPv2", "PEAP-MSCHAPv2"),
    ("peap-with-gtc", "/protocol/PEAP_with_GTC", "PEAP with GTC"),
];

pub(super) fn radius_profiles() -> Resource<RadiusServerProfileClient> {
    let protocols = PROTOCOLS.map(|(name, pointer, heading)| {
        let protocol = Field::only_in_file(name).at(pointer).heading(heading);
        protocol.one_of("protocol").required().only_if_there()
    });
    let resource = Resource::new(
        Names {
            name: "radius-profiles",
            one: "RADIUS server profile",
            about: "Server profiles for RADIUS",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        RadiusServerProfileClient::new,
    )
    .fields([Field::only_in_file("server").required().heading("Servers")])
    .fields(protocols)
    .fields([
        Field::integer(
            "server-timeout",
            "For how many seconds a server may take to answer, from 1 to 120",
        )
        .at("/timeout"),
        Field::integer("retries", "How often a server is tried again, from 1 to 5"),
    ])
    .secret_at(
        "/server/*/secret",
        WhenUnchanged::SendBackEncrypted(&["/ip_address", "/port"]),
    )
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(|before, _, given| refuse_new_without_secrets(before, given))
    .help_note(TRIED)
    .update_note(SERVERS_FROM_FILE)
    .change_help(SECRETS_OF_SERVERS);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
