//! What only `firewalls` has in the area `network`, beside what `shared/network/` has for both domains.

mod aggregate_interfaces;
mod bgp_auth_profiles;
mod dhcp_interfaces;
mod dns_proxies;
mod ethernet_interfaces;
mod interface_management_profiles;
mod interfaces;
mod layer2_subinterfaces;
mod layer3_subinterfaces;
mod layers;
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
        .resource(ethernet_interfaces::ethernet_interfaces())
        .resource(aggregate_interfaces::aggregate_interfaces())
        .resource(dhcp_interfaces::dhcp_interfaces())
        .resource(interface_management_profiles::interface_management_profiles())
        .resource(dns_proxies::dns_proxies())
        .resource(layer2_subinterfaces::layer2_subinterfaces())
        .resource(layer3_subinterfaces::layer3_subinterfaces())
        .resource(loopback_interfaces::loopback_interfaces())
        .resource(tunnel_interfaces::tunnel_interfaces())
        .resource(vlan_interfaces::vlan_interfaces())
        .resource(zone_protection_profiles::zone_protection_profiles())
}

/// Says which of two forms a change takes out for the other. A file for `import` need not name the one that goes.
fn what_is_replaced(before: &Value, after: &Value, forms: &[[&str; 2]]) -> Option<String> {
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
        .map(|(name, _)| format!("`{}`", spell(&format!("{at}/{name}"))))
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

fn is_set(item: &Value, at: &str) -> bool {
    item.pointer(at).is_some_and(|value| !value.is_null())
}

fn spell(at: &str) -> String {
    at.trim_start_matches('/').replace('/', ".")
}

/// The entries of a list of texts, or of objects that each have a `name`.
pub(super) fn names_in(list: Option<&Value>) -> Vec<String> {
    let entries = list.and_then(Value::as_array).into_iter().flatten();
    let names = entries.filter_map(|entry| entry.as_str().or_else(|| entry["name"].as_str()));
    names.map(|name| format!("`{name}`")).collect()
}

/// Says what a change takes out: one of the forms of a group, of which an item has one at a time, with or without
/// another in its place, and what is no longer in one of `lists`, also if the whole list is gone. A file for `import`
/// need not name what goes.
pub(super) fn what_is_taken_out(
    before: &Value,
    after: &Value,
    groups: &[&[&str]],
    lists: &[&str],
) -> Option<String> {
    let mut notes = Vec::new();
    // A list that is in no group can go as a whole too.
    let alone = lists.iter().filter(|at| {
        let is_grouped = groups.iter().any(|group| group.contains(at));
        !is_grouped && !names_in(before.pointer(at)).is_empty()
    });
    let alone = alone.map(std::slice::from_ref);
    for group in groups.iter().copied().chain(alone) {
        let new = group
            .iter()
            .find(|at| is_set(after, at) && !is_set(before, at));
        for old in group.iter() {
            let holder = old.rsplit_once('/').map_or("", |(holder, _)| holder);
            // Without the holder, another note says it.
            if is_set(before, old) && !is_set(after, old) && is_set(after, holder) {
                let had = had(old, before);
                notes.push(match new {
                    Some(new) => {
                        format!("`{}` takes the place of `{}`{had}", spell(new), spell(old))
                    }
                    None => format!("this takes out `{}`{had}", spell(old)),
                });
            }
        }
    }
    for at in lists.iter().filter(|at| is_set(after, at)) {
        let stay = names_in(after.pointer(at));
        let mut gone = names_in(before.pointer(at));
        gone.retain(|name| !stay.contains(name));
        if !gone.is_empty() {
            notes.push(format!(
                "this takes {} out of `{}`",
                gone.join(", "),
                spell(at)
            ));
        }
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// What was at `at`: the entries of a list, a text, or the names of what a whole layer had, with its addresses.
fn had(at: &str, item: &Value) -> String {
    let parts = match item.pointer(at) {
        Some(Value::String(text)) => return format!(", which was `{text}`"),
        Some(Value::Object(fields)) if !at[1..].contains('/') => {
            let fields = fields.iter().filter(|(_, value)| !value.is_null());
            let part = |(name, value): (&String, &Value)| match names_in(Some(value)) {
                names if name == "ip" && !names.is_empty() => {
                    format!("`ip` ({})", names.join(", "))
                }
                _ => format!("`{name}`"),
            };
            fields.map(part).collect()
        }
        list => names_in(list),
    };
    if parts.is_empty() {
        String::new()
    } else {
        format!(", which had {}", parts.join(", "))
    }
}

/// The texts of an authentication profile that are no secret. Every other one is hidden and never sent back, because
/// the service can have a key under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(name, "id" | "name" | "folder" | "snippet" | "device")
}
