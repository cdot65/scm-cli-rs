//! What Ethernet and aggregate interfaces have in common: everything about the traffic is in `layer2` or `layer3`, and
//! an interface has one of them.

use serde_json::Value;

use super::interfaces::{addresses, arp, ddns, interface, refuse_untold_ddns, settings};
use super::{is_set, spell};
use crate::error::Error;
use crate::resource::{Field, Resource, WhenUnchanged};

const LAYER3: &str = "/layer3";

/// The kinds of interface. Only Ethernet interfaces have the last two.
pub(super) const KINDS: &[&str] = &["/layer2", LAYER3, "/tap", "/aggregate_group"];

/// Adds the two layers, with what both kinds of interface have in them. `kinds` are what an interface can have in
/// the place of a layer, and `ways` those in which layer 3 can get its address beside a fixed one and DHCP.
pub(super) fn with_layers<C: 'static>(
    resource: Resource<C>,
    kinds: impl IntoIterator<Item = Field>,
    ways: impl IntoIterator<Item = Field>,
) -> Resource<C> {
    let layer = |name| Field::only_in_file(name).one_of("kind").only_in_json();
    let ways = ways.into_iter().map(|way| way.one_of("address"));
    let layer3 = addresses().into_iter().chain(ways).chain(settings());
    let layer3 = layer3.chain([arp(), ddns()]);
    let resource = resource
        .fields([layer("layer2"), layer("layer3")])
        .fields(kinds.into_iter().map(|kind| kind.one_of("kind")))
        .fields([
            Field::text("vlan-tag", "The VLAN tag of layer 2, from 1 to 4096")
                .at("/layer2/vlan_tag")
                .heading("VLAN tag")
                .one_of("vlan")
                .only_if_there(),
            Field::only_in_file("vlan-object")
                .at("/layer2/vlan_object")
                .heading("VLAN object")
                .one_of("vlan")
                .only_if_there(),
            Field::only_in_file("layer2-netflow-profile")
                .at("/layer2/netflow_profile")
                .heading("Layer 2 NetFlow profile")
                .only_if_there(),
        ])
        .fields(layer3.map(|field| field.inside(LAYER3).only_if_there()))
        // The vendor's specification has them, and the SDK sends them as they are.
        .untyped("/layer2/vlan_object")
        .untyped("/layer2/netflow_profile")
        .untyped("/layer3/netflow_profile")
        .secret_at(
            "/layer3/ddns_config/ddns_vendor_config",
            WhenUnchanged::Refuse,
        )
        .check_flags(|before, given| refuse_other_kind(KINDS, before, given))
        .difference_note(what_is_taken_out);
    interface(resource)
}

/// To give to [`Resource::settle`].
pub(super) fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    // With the whole layer, dynamic DNS goes too, and the message says so.
    let has_other = KINDS.iter().any(|kind| is_set(after, kind));
    let is_wanted = has_other || given.get("layer3") == Some(&Value::Null);
    if is_wanted && !is_set(after, LAYER3) {
        return Ok(());
    }
    refuse_untold_ddns(LAYER3, before, after, given)
}

/// Whoever types a flag such as `--mtu` for an interface of layer 2 does not mean that everything about layer 2 goes.
/// To use with [`Resource::check_flags`].
pub(super) fn refuse_other_kind(
    kinds: &[&str],
    before: &Value,
    given: &Value,
) -> Result<(), Error> {
    let old = kinds.iter().find(|at| is_set(before, at));
    let new = kinds.iter().find(|at| is_set(given, at) && old != Some(at));
    match (old, new) {
        (Some(old), Some(new)) => {
            let (old, new) = (spell(old), spell(new));
            Err(Error::Operational(format!(
                "it has `{old}`, and `{new}` would take its place with everything in it; if you want that, use \
                 `replace` or `import` with a file that has `{new}` and the name as it is now"
            )))
        }
        _ => Ok(()),
    }
}

fn what_is_taken_out(before: &Value, after: &Value) -> Option<String> {
    let addresses: &[&str] = &["/layer3/ip", "/layer3/dhcp_client", "/layer3/pppoe"];
    let vlan: &[&str] = &["/layer2/vlan_tag", "/layer2/vlan_object"];
    super::what_is_taken_out(before, after, &[KINDS, addresses, vlan], &["/layer3/ip"])
}
