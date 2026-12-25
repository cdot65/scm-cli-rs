//! What only `firewalls` has in the area `network`, beside what `shared/network/` has for both domains.

mod bgp_auth_profiles;
mod interfaces;
mod layer2_subinterfaces;
mod layer3_subinterfaces;
mod loopback_interfaces;
mod ospf_auth_profiles;
mod tunnel_interfaces;
mod vlan_interfaces;
mod zone_protection_profiles;

use serde_json::Value;

use crate::resource::Area;
use crate::shared;

pub(super) fn area() -> Area {
    shared::network()
        .about("VPN tunnels, bandwidth, zones, interfaces and routing")
        .resource(bgp_auth_profiles::bgp_auth_profiles())
        .resource(ospf_auth_profiles::ospf_auth_profiles())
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
    let notes: Vec<String> = replaced
        .map(|(old, new)| {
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
        })
        .collect();
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// The texts of an authentication profile that are no secret. Every other one is hidden and never sent back, because
/// the service can have a key under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(name, "id" | "name" | "folder" | "snippet" | "device")
}
