use scm_sdk::strata::network::DnsProxyClient;

use crate::firewalls::held_back::held_back_calls;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

pub(super) fn dns_proxies() -> Resource<DnsProxyClient> {
    // The first place is that of the vendor, and the second that of the SDK.
    let either = |name, pointer, heading| Field::read_only(name).or_at(pointer).heading(heading);
    let resource = Resource::new(
        Names {
            name: "dns-proxies",
            one: "DNS proxy",
            about: "DNS proxies on the interfaces of a firewall",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DnsProxyClient::new,
    )
    .fields([
        Field::read_only("enabled").in_list(),
        Field::read_only("interface")
            .heading("Interfaces")
            .in_list(),
        Field::read_only("default").heading("Default servers"),
        either("domain-servers", "/domain-servers", "Domain servers"),
        either("static-entries", "/static-entries", "Static entries"),
        either("tcp-queries", "/tcp-queries", "TCP queries"),
        either("udp-queries", "/udp-queries", "UDP queries"),
        Field::read_only("cache").only_if_there(),
    ])
    .untyped("/domain_servers")
    .untyped("/static_entries")
    .untyped("/tcp_queries")
    .untyped("/udp_queries");
    held_back_calls!(resource)
}
