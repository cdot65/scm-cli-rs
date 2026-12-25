//! What only `firewalls` has in the area `network`, beside what `shared/network/` has for both domains.

mod bgp_auth_profiles;
mod interfaces;
mod layer2_subinterfaces;
mod layer3_subinterfaces;
mod loopback_interfaces;
mod nat_rules;
mod ospf_auth_profiles;
mod pbf_rules;
mod tunnel_interfaces;
mod vlan_interfaces;
mod zone_protection_profiles;

use serde_json::Value;

use crate::resource::Area;
use crate::shared;

pub(super) fn area() -> Area {
    shared::network()
        .about("VPN tunnels, bandwidth, zones, interfaces, routing, and NAT and PBF rules")
        .resource(bgp_auth_profiles::bgp_auth_profiles())
        .resource(nat_rules::nat_rules())
        .resource(ospf_auth_profiles::ospf_auth_profiles())
        .resource(pbf_rules::pbf_rules())
        .resource(layer2_subinterfaces::layer2_subinterfaces())
        .resource(layer3_subinterfaces::layer3_subinterfaces())
        .resource(loopback_interfaces::loopback_interfaces())
        .resource(tunnel_interfaces::tunnel_interfaces())
        .resource(vlan_interfaces::vlan_interfaces())
        .resource(zone_protection_profiles::zone_protection_profiles())
}

/// Says which of two forms a change takes out for the other. A file for `import` need not name the one that goes.
fn what_is_replaced(before: &Value, after: &Value, forms: &[[&str; 2]]) -> Option<String> {
    let is_set = |item: &Value, at: &str| item.pointer(at).is_some_and(|value| !value.is_null());
    let spell = |at: &str| at.trim_start_matches('/').replace('/', ".");
    let both_ways = forms
        .iter()
        .flat_map(|&[one, other]| [(one, other), (other, one)]);
    let replaced = both_ways
        .filter(|(old, new)| is_set(before, old) && !is_set(after, old) && is_set(after, new));
    joined(replaced.map(|(old, new)| {
        let entries = before.pointer(old).and_then(Value::as_array);
        let names = entries.into_iter().flatten();
        let names = names.filter_map(|entry| entry["name"].as_str());
        let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
        let had = if names.is_empty() {
            String::new()
        } else {
            format!(", which had {}", names.join(", "))
        };
        format!("`{}` takes the place of `{}`{had}", spell(new), spell(old))
    }))
}

/// Names the fields of the object at the pointer `at` that a change takes out, and that `scm` refuses to set because
/// the SDK and the vendor's specification do not agree on them.
fn what_cannot_come_back(
    before: &Value,
    after: &Value,
    at: &str,
    is_held_back: fn(&str) -> bool,
) -> Option<String> {
    let after = after.pointer(at).unwrap_or(&Value::Null);
    let had = before.pointer(at).and_then(Value::as_object);
    let lost = had.into_iter().flatten().filter(|(name, value)| {
        is_held_back(name) && !value.is_null() && after[name.as_str()].is_null()
    });
    let names: Vec<String> = lost
        .map(|(name, _)| format!("{at}/{name}"))
        .map(|at| format!("`{}`", at.trim_start_matches('/').replace('/', ".")))
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "the change removes {}, which scm cannot set again yet",
            names.join(" and ")
        )
    })
}

/// One note of several, or none.
fn joined(notes: impl Iterator<Item = String>) -> Option<String> {
    let notes: Vec<String> = notes.collect();
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// The texts of an authentication profile that are no secret. Every other one is hidden and never sent back, because
/// the service can have a key under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(name, "id" | "name" | "folder" | "snippet" | "device")
}
