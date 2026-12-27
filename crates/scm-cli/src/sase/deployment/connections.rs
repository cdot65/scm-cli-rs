//! What remote networks and service connections have in common: where their secrets are, and what a change cuts off.

use serde_json::Value;

use super::quoted;
use crate::error::Error;
use crate::shared::settle::{is_untold, refuse_untold};

const TUNNELS: &str = "ecmp_tunnels";

/// The fields of BGP and of a tunnel that are no secret: those of the vendor's specification, and
/// `min_route_adv_interval`, which the service adds by itself (a real tenant, 2026-12-26). Every other text is hidden and
/// never sent back, because the service can have a password or a key under a name that nobody has seen.
pub(super) fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(
        name,
        "name"
            | "do_not_export_routes"
            | "enable"
            | "fast_failover"
            | "ipsec_tunnel"
            | "local_ip_address"
            | "local_ipv6_address"
            | "min_route_adv_interval"
            | "originate_default_route"
            | "peer_as"
            | "peer_ip_address"
            | "peer_ipv6_address"
            | "peering_type"
            | "same_as_primary"
            | "summarize_mobile_user_routes"
    )
}

/// Whether a tunnel can do without a word on its own secret: nothing in it is about BGP. The vendor's document has
/// that in `protocol`, whose secret has a rule of its own.
pub(super) fn is_tunnel_without_bgp(tunnel: &Value, _: &str) -> bool {
    let mut names = tunnel.as_object().into_iter().flat_map(|all| all.keys());
    names.all(|name| matches!(name.as_str(), "name" | "ipsec_tunnel" | "protocol"))
}

/// Checks BGP at each of `places`, such as `/protocol/bgp`, and in each tunnel. New BGP needs a word on its secret,
/// because an export can lack it, and the flag of the secret alone makes no BGP. A change of what is there already
/// is a matter of the rules for secrets, for which an empty text is no word either.
pub(super) fn settle(
    places: &[&str],
    before: &Value,
    after: &Value,
    given: &Value,
) -> Result<(), Error> {
    for place in places {
        let is_new = !before.pointer(place).is_some_and(Value::is_object);
        let spelled = place.trim_start_matches('/').replace('/', ".");
        if is_new && after.pointer(place).is_some_and(has_only_secret) {
            return Err(Error::Operational(format!(
                "`{spelled}` has only a secret, and nothing about BGP; use a file, which can have the rest"
            )));
        }
        let bgp = given.pointer(place).filter(|bgp| bgp.is_object());
        if is_new && bgp.is_some_and(|bgp| is_untold(bgp, "secret")) {
            return Err(refuse_untold(&format!("{spelled}.secret")));
        }
    }
    if before[TUNNELS]
        .as_array()
        .is_some_and(|all| !all.is_empty())
    {
        return Ok(());
    }
    for tunnel in given[TUNNELS].as_array().into_iter().flatten() {
        if !is_tunnel_without_bgp(tunnel, "") && is_untold(tunnel, "secret") {
            return Err(refuse_untold("ecmp_tunnels.*.secret"));
        }
        let bgp = &tunnel["protocol"]["bgp"];
        if bgp.is_object() && is_untold(bgp, "secret") {
            return Err(refuse_untold("ecmp_tunnels.*.protocol.bgp.secret"));
        }
    }
    Ok(())
}

fn has_only_secret(bgp: &Value) -> bool {
    let fields = bgp.as_object();
    fields.is_some_and(|fields| fields.len() == 1 && fields.contains_key("secret"))
}

/// Names what a change changes, unless that is only how the connection is called.
pub(super) fn difference(before: &Value, after: &Value, cut_off: &str) -> Option<String> {
    let names = [before, after].map(|item| item.as_object().into_iter().flat_map(|all| all.keys()));
    let mut names: Vec<&str> = names.into_iter().flatten().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    names.retain(|name| {
        !matches!(*name, "id" | "name" | "description" | "folder") && before[*name] != after[*name]
    });
    let names = quoted(&names.into())?;
    Some(format!("this changes {names}, which can cut off {cut_off}"))
}

/// The subnets of a connection that goes, for the question before its deletion.
pub(super) fn with_subnets(item: &Value) -> String {
    let subnets = quoted(&item["subnets"]);
    subnets.map_or(String::new(), |subnets| {
        format!(" with its subnets {subnets}")
    })
}
