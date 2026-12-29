//! Which resources `deploy` takes, and in which order: what others name comes before them.
//!
//! The order is that of `docs/configuration/areas/foundation-changes.md`, section 5, with the places that the
//! descriptions of the resources give for the rest. Whether the service looks for a name when an item is saved, or only
//! at the push, is not known.

/// The resources by their words after the domain.
pub(super) const ORDER: &[&str] = &[
    // Named by nearly everything, and naming at most a tag.
    "objects tags",
    "objects regions",
    "objects schedules",
    "objects addresses",
    "objects services",
    "objects external-dynamic-lists",
    "objects applications",
    "objects application-filters",
    "objects address-groups",
    "objects service-groups",
    "objects application-groups",
    "objects dynamic-user-groups",
    "objects hip-objects",
    "objects hip-profiles",
    // Servers, and what sends something to them.
    "identity kerberos-profiles",
    "identity ldap-profiles",
    "identity radius-profiles",
    "identity saml-profiles",
    "identity tacacs-profiles",
    "objects http-profiles",
    "objects syslog-profiles",
    "identity auth-profiles",
    "objects log-forwarding-profiles",
    // Profiles for interfaces, tunnels and routers.
    "network ike-crypto-profiles",
    "network ipsec-crypto-profiles",
    "network qos-profiles",
    "network zone-protection-profiles",
    "network interface-management-profiles",
    "network bgp-auth-profiles",
    "network ospf-auth-profiles",
    "network route-access-lists",
    "network route-prefix-lists",
    "network bgp-route-maps",
    "network bgp-route-map-redistributions",
    "network bgp-filtering-profiles",
    "network bgp-address-family-profiles",
    "network bgp-redistribution-profiles",
    // An Ethernet interface can be a part of an aggregate one, and both have subinterfaces.
    "network aggregate-interfaces",
    "network ethernet-interfaces",
    "network layer2-subinterfaces",
    "network layer3-subinterfaces",
    "network loopback-interfaces",
    "network tunnel-interfaces",
    "network vlan-interfaces",
    "network dhcp-interfaces",
    "network dns-proxies",
    "network ike-gateways",
    "network ipsec-tunnels",
    "network zones",
    "network logical-routers",
    // What rules look for.
    "security url-categories",
    "security anti-spyware",
    "security decryption-profiles",
    "security dns-security",
    "security file-blocking",
    "security url-access",
    "security vulnerability-protection",
    "security wildfire-antivirus",
    "network qos-rules",
    "network nat-rules",
    "network pbf-rules",
    "security rules",
    "security decryption-rules",
    "security app-override-rules",
    "security auth-rules",
    // Prisma Access: its own settings, then what names a tunnel or a termination node.
    "deployment shared-infrastructure-settings",
    "deployment internal-dns-servers",
    "deployment bandwidth-allocations",
    "deployment service-connections",
    "deployment remote-networks",
    "deployment bgp-routing",
    // Mobile users, last what decides whether they can connect.
    "mobile-agent tunnel-profiles",
    "mobile-agent forwarding-source-apps",
    "mobile-agent forwarding-user-locations",
    "mobile-agent forwarding-destinations",
    "mobile-agent forwarding-proxies",
    "mobile-agent forwarding-profiles",
    "mobile-agent agent-profiles",
    "mobile-agent global-settings",
    "mobile-agent auth-settings",
    "mobile-agent locations",
];

/// The areas whose resources have an `import` that `deploy` does not run, and why.
pub(super) const LEFT_OUT: &[(&str, &str)] = &[
    (
        "setup",
        "folders and snippets are what everything else is in, and a mistake there can move firewalls",
    ),
    (
        "ztna",
        "nobody knows whether a change of ZTNA needs a push, and each needs a region",
    ),
];

/// These have no effect while mobile users are off for the tenant, and a push of them needs more than others.
pub(super) const OF_MOBILE_USERS: &[&str] =
    &["mobile-agent auth-settings", "mobile-agent locations"];

pub(super) fn why_left_out(area: &str) -> Option<&'static str> {
    let mut all = LEFT_OUT.iter();
    all.find(|(left_out, _)| *left_out == area)
        .map(|(_, why)| *why)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{firewalls, sase};

    /// A new resource with `import` has to get a place, or its area a reason.
    #[test]
    fn every_resource_with_import_has_a_place_or_is_left_out() {
        let domains = [firewalls::area(), sase::area()];
        let paths = domains.iter().flat_map(|domain| domain.importers());
        let paths: BTreeSet<String> = paths.map(|importer| importer.path).collect();
        let ordered: BTreeSet<&str> = ORDER.iter().copied().collect();
        assert_eq!(
            ordered.len(),
            ORDER.len(),
            "a resource is in the order twice"
        );
        let area = |path: &str| path.split(' ').next().unwrap_or_default().to_owned();
        for path in &paths {
            let is_left_out = why_left_out(&area(path)).is_some();
            assert!(
                ordered.contains(path.as_str()) != is_left_out,
                "{path}: put it into ORDER, or its area into LEFT_OUT with a reason"
            );
        }
        for path in ordered {
            assert!(paths.contains(path), "{path} has no `import`");
        }
        for (left_out, _) in LEFT_OUT {
            assert!(paths.iter().any(|path| area(path) == *left_out));
        }
        for path in OF_MOBILE_USERS {
            assert!(ORDER.contains(path), "{path}");
        }
    }

    /// The second names the first.
    #[test]
    fn what_others_name_comes_first() {
        let place = |path: &str| {
            let place = ORDER.iter().position(|ordered| *ordered == path);
            place.unwrap_or_else(|| panic!("no {path}"))
        };
        for (first, then) in [
            ("objects tags", "objects addresses"),
            ("objects tags", "objects services"),
            ("objects addresses", "objects address-groups"),
            ("objects services", "objects service-groups"),
            ("objects applications", "objects application-filters"),
            ("objects applications", "objects application-groups"),
            ("objects application-filters", "objects application-groups"),
            ("identity ldap-profiles", "identity auth-profiles"),
            ("identity saml-profiles", "identity auth-profiles"),
            ("objects http-profiles", "objects log-forwarding-profiles"),
            ("objects syslog-profiles", "objects log-forwarding-profiles"),
            ("objects log-forwarding-profiles", "network zones"),
            ("network zone-protection-profiles", "network zones"),
            (
                "network route-access-lists",
                "network bgp-filtering-profiles",
            ),
            (
                "network route-prefix-lists",
                "network bgp-filtering-profiles",
            ),
            (
                "network interface-management-profiles",
                "network aggregate-interfaces",
            ),
            ("network vlan-interfaces", "network dns-proxies"),
            (
                "network aggregate-interfaces",
                "network ethernet-interfaces",
            ),
            (
                "network ethernet-interfaces",
                "network layer3-subinterfaces",
            ),
            ("network layer3-subinterfaces", "network zones"),
            ("network vlan-interfaces", "network dhcp-interfaces"),
            ("network ike-crypto-profiles", "network ike-gateways"),
            ("network ethernet-interfaces", "network ike-gateways"),
            ("network ike-gateways", "network ipsec-tunnels"),
            ("network ipsec-crypto-profiles", "network ipsec-tunnels"),
            ("network tunnel-interfaces", "network ipsec-tunnels"),
            ("network zones", "security rules"),
            ("network qos-profiles", "network qos-rules"),
            ("network qos-profiles", "deployment bandwidth-allocations"),
            ("objects external-dynamic-lists", "security url-categories"),
            ("security url-categories", "security url-access"),
            ("security url-access", "security rules"),
            ("security decryption-profiles", "security decryption-rules"),
            ("objects hip-objects", "objects hip-profiles"),
            ("objects hip-profiles", "security rules"),
            ("objects schedules", "security rules"),
            ("network ipsec-tunnels", "deployment service-connections"),
            ("network ipsec-tunnels", "deployment remote-networks"),
            (
                "deployment bandwidth-allocations",
                "deployment remote-networks",
            ),
            ("identity auth-profiles", "mobile-agent auth-settings"),
            (
                "mobile-agent forwarding-destinations",
                "mobile-agent forwarding-profiles",
            ),
            (
                "mobile-agent forwarding-proxies",
                "mobile-agent forwarding-profiles",
            ),
        ] {
            assert!(place(first) < place(then), "{first} comes after {then}");
        }
    }
}
