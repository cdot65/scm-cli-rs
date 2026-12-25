use scm_sdk::strata::identity::RadiusServerProfileClient;
use serde_json::Value;

use super::{
    NEEDS_SECRETS, NOT_TRIED, is_no_secret, kinds_of, needs_one, refuse_new_without_secrets,
    settle_kind,
};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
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
        protocol.one_of("protocol").only_if_there()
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
    .secret_at("/server/*/secret", WhenUnchanged::Refuse)
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(settle)
    .prepare(refuse_no_protocol)
    .help_note(NOT_TRIED)
    .update_note(NEEDS_SECRETS);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_new_without_secrets(before, given)?;
    settle_kind("protocol", &protocol_names(), before, after, given)
}

fn protocol_names() -> [&'static str; 5] {
    PROTOCOLS.map(|(_, pointer, _)| pointer.trim_start_matches("/protocol/"))
}

/// Not `Field::required`, which would not name a protocol that `scm` does not know, and would refuse one that the
/// service has.
fn refuse_no_protocol(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    if kinds_of("protocol", body).is_empty() {
        return Err(Error::Operational(needs_one("protocol", &protocol_names())));
    }
    Ok(())
}
