use scm_sdk::strata::security::DnsSecurityProfileClient;
use serde_json::Value;

use super::ONLY_LISTED;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the vendor's specification does not.
const CAUSE: &str = "known causes are a profile without an ID, such as one of the vendor's, a sinkhole with one address, and \
                     an entry in `lists` without an `action`, which scm cannot read here yet";

pub(super) fn dns_security() -> Resource<DnsSecurityProfileClient> {
    let domains = |name, pointer| Field::only_in_file(name).at(pointer);
    let resource = Resource::new(
        Names {
            name: "dns-security",
            one: "DNS security profile",
            about: "Profiles for DNS requests to malicious domains",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DnsSecurityProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::choice(
            "sinkhole-ipv4",
            &["pan-sinkhole-default-ip", "127.0.0.1"],
            "The IPv4 address that a sinkhole answers with",
        )
        .at("/botnet_domains/sinkhole/ipv4_address")
        .heading("Sinkhole IPv4")
        .file_takes_any(),
        Field::choice(
            "sinkhole-ipv6",
            &["::1"],
            "The IPv6 address that a sinkhole answers with",
        )
        .at("/botnet_domains/sinkhole/ipv6_address")
        .heading("Sinkhole IPv6")
        .file_takes_any(),
        domains(
            "dns-security-categories",
            "/botnet_domains/dns_security_categories",
        )
        .heading("DNS security categories"),
        domains("lists", "/botnet_domains/lists"),
        domains("whitelist", "/botnet_domains/whitelist"),
    ])
    .prepare(refuse_incomplete)
    .help_note(ONLY_LISTED)
    .create_note("A sinkhole needs both addresses.")
    .update_note(
        "A sinkhole needs both addresses. The categories, the lists and the whitelist come from a file, which has \
         each list as a whole: use `replace` or `import`.",
    );
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
}

/// The SDK refuses these too, but does not say why.
fn refuse_incomplete(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let domains = &body["botnet_domains"];
    let sinkhole = &domains["sinkhole"];
    let is_there = |name: &str| sinkhole[name].is_string();
    if !sinkhole.is_null() && !(is_there("ipv4_address") && is_there("ipv6_address")) {
        return Err(Error::Operational(
            "`botnet_domains.sinkhole` needs both `ipv4_address` and `ipv6_address`".into(),
        ));
    }
    let mut lists = domains["lists"].as_array().into_iter().flatten();
    if lists.any(|list| !list["action"].is_object()) {
        return Err(Error::Operational(
            "each entry in `botnet_domains.lists` needs an `action`, such as `block: {}`".into(),
        ));
    }
    Ok(())
}
