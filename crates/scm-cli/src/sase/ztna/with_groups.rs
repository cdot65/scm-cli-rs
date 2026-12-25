//! What applications, subnets and wildcards have in common: connector groups lead to them.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};
use serde_json::Value;

use crate::error::Error;
use crate::resource::Field;

/// An item whose groups `scm` has as a list, while the service has one text with commas between their IDs.
pub(super) struct WithGroups<T>(pub(super) T);

impl<T: Serialize> Serialize for WithGroups<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut item = serde_json::to_value(&self.0).map_err(ser::Error::custom)?;
        if let Some(group) = item.get_mut("group")
            && let Some(ids) = group.as_str()
        {
            let ids = ids.split(',').map(str::trim).filter(|id| !id.is_empty());
            *group = ids.collect();
        }
        item.serialize(serializer)
    }
}

impl<'de, T: de::DeserializeOwned> Deserialize<'de> for WithGroups<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut item = Value::deserialize(deserializer)?;
        if let Some(group) = item.get_mut("group")
            && let Some(ids) = group.as_array()
        {
            let ids: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
            *group = ids.join(",").into();
        }
        serde_json::from_value(item)
            .map(Self)
            .map_err(de::Error::custom)
    }
}

pub(super) fn group_field(help: &'static str) -> Field {
    Field::texts("group", help)
        .heading("Connector groups")
        .without_commas()
        .required()
}

pub(super) const PROBE_TYPES: &[&str] = &["tcp_ping", "icmp_ping"];

/// Corrects the groups, and fails if `given` has a field that no request takes and that the item does not have like that:
/// it could be a misspelled one. `known` are all fields of the vendor's document.
pub(super) fn settle(
    before: &Value,
    after: &mut Value,
    given: &Value,
    known: &[&str],
) -> Result<(), Error> {
    let mut fields = given.as_object().into_iter().flatten();
    let unknown = fields
        .find(|(name, value)| !known.contains(&name.as_str()) && before.get(*name) != Some(value));
    if let Some((name, _)) = unknown {
        return Err(Error::Operational(format!(
            "it has `{name}`, a field that scm does not know"
        )));
    }
    if let Some(fields) = after.as_object_mut().filter(|_| before.is_null()) {
        // The SDK takes null only in a change.
        fields.retain(|_, value| !value.is_null());
    }
    let is_same = sorted(before) == sorted(after);
    if sorted(after).is_empty() && (before.is_null() || !is_same) {
        return Err(Error::Operational("`group` must not be empty".into()));
    }
    // The order says nothing.
    if let Some(group) = before.get("group").filter(|_| is_same) {
        after["group"] = group.clone();
    }
    Ok(())
}

/// The service may send the groups in another order than it got them, and fills in what a change left out.
pub(super) fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    for item in [&mut *before, &mut *result, &mut *now] {
        let ids = sorted(item);
        if !ids.is_empty() {
            item["group"] = ids.into();
        }
    }
    // A new item can have more than was asked for anyway.
    if before.is_null() {
        return;
    }
    for (name, default) in DEFAULTS {
        if result[name].is_null() && now[name] == default {
            result[name] = default.into();
        }
    }
    accept_port(result, now);
}

/// Takes TCP 443 for what was asked for, if `result` says no port and `now` has only that one.
pub(super) fn accept_port(result: &mut Value, now: &Value) {
    if result.is_object()
        && has_no_port(result)
        && now["tcp_port"] == PORT
        && is_nothing(&now["udp_port"])
    {
        result["tcp_port"] = PORT.into();
    }
}

fn sorted(item: &Value) -> Vec<String> {
    let ids = item["group"].as_array().into_iter().flatten();
    let mut ids: Vec<String> = ids.filter_map(Value::as_str).map(str::to_owned).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// What the service takes for a field that is left out, by the vendor's document.
const DEFAULTS: [(&str, bool); 4] = [
    ("app_enabled", false),
    ("icmp_allowed", true),
    ("use_dc_ip", false),
    ("enable_policy", false),
];
/// The TCP port that the service takes without a TCP and a UDP port.
pub(super) const PORT: &str = "443";

/// What the service takes for the fields that `item`, which is `one` such as "application", does not have. `portless`
/// are its FQDNs without a port.
pub(super) fn defaults(item: &Value, one: &str, portless: &[&str]) -> Option<String> {
    let is_off = item["app_enabled"] != true;
    let off = is_off.then(|| {
        format!(
            "`app_enabled` is not true, so the {one} is off: `update` with `--app-enabled true` turns it on"
        )
    });
    let icmp = item["icmp_allowed"].is_null();
    let icmp = icmp.then(|| "`icmp_allowed` is not given, so the service allows ICMP".to_owned());
    let has = if portless.len() == 1 { "has" } else { "have" };
    let ports = (!portless.is_empty()).then(|| {
        format!(
            "{} {has} no port, so the service takes TCP 443",
            portless.join(", ")
        )
    });
    let notes: Vec<String> = [off, icmp, ports].into_iter().flatten().collect();
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// Whether `item`, or an entry of it, says no port.
pub(super) fn has_no_port(item: &Value) -> bool {
    ["tcp_port", "udp_port"]
        .iter()
        .all(|port| is_nothing(&item[*port]))
}

pub(super) fn is_nothing(value: &Value) -> bool {
    value.is_null() || value == ""
}
