//! What the kinds of interface have in common.

use serde_json::Value;

use crate::error::Error;
use crate::resource::{Field, Resource, WhenUnchanged};
use crate::shared::calls::tried;

/// The end of the help of each kind.
pub(super) const NOTE: &str = concat!(
    tried!(),
    " The name of an interface can begin with `$`, which a shell takes away: put it in single quotes, as in \
     `get '$lan'`."
);

/// The help of each change of an interface, for a note that goes on after it with `concat!`.
macro_rules! can_cut_off {
    () => {
        "A change can cut off the traffic of the interface once it is pushed, and with it the firewall's own way to \
         the management service. Zones and other items name an interface by its name, and nobody knows whether they \
         follow a new one. Put a name that begins with `$` in single quotes, as in `'$lan'`."
    };
}
pub(super) use can_cut_off;

/// Adds what holds for every kind to its description.
pub(super) fn interface<C: 'static>(resource: Resource<C>) -> Resource<C> {
    resource
        .help_note(NOTE)
        .change_help(can_cut_off!())
        .delete_help(
            "This can cut off the traffic of the interface once it is pushed, and with it the firewall's own way to the \
             management service. scm does not look for zones and other items that still name it. Put a name that \
             begins with `$` in single quotes, as in `delete '$lan'`.",
        )
        .delete_warning(async |_, _| Ok(Some(
                "which can cut off its traffic, and with it the firewall's own way to the management service".into(),
            )))
}

pub(super) fn comment() -> Field {
    Field::text("comment", "What it is for")
}

/// A list of objects that each have a `name`, which a flag cannot say.
pub(super) fn ip() -> Field {
    Field::only_in_file("ip").heading("IP addresses")
}

/// A fixed address or DHCP, one at a time.
pub(super) fn addresses() -> [Field; 2] {
    [
        ip(),
        Field::only_in_file("dhcp-client").heading("DHCP client"),
    ]
    .map(|field| field.one_of("address").only_if_there())
}

/// What a change takes out of a kind that has [`addresses`], or one of the two forms of a VLAN.
pub(super) fn what_is_taken_out(before: &Value, after: &Value) -> Option<String> {
    let groups: [&[&str]; 2] = [&["/ip", "/dhcp_client"], &["/vlan_tag", "/vlan_object"]];
    super::what_is_taken_out(before, after, &groups, &["/ip"])
}

pub(super) fn arp() -> Field {
    Field::only_in_file("arp")
        .heading("ARP entries")
        .only_if_there()
}

/// What each kind but the one of layer 2 has. The vendor's specification has the last one, and the SDK sends it as it
/// is, so it needs `.untyped("/netflow_profile")`.
pub(super) fn settings() -> [Field; 3] {
    [
        Field::integer(
            "mtu",
            "The largest packet that goes through in one piece, from 576 to 9216 bytes",
        )
        .heading("MTU"),
        Field::text(
            "management-profile",
            "The name of the interface management profile",
        )
        .at("/interface_management_profile"),
        Field::only_in_file("netflow-profile")
            .heading("NetFlow profile")
            .only_if_there(),
    ]
}

/// Adds dynamic DNS. The specification says of `ddns_vendor_config` only that it is a text, which could as well be a
/// token. Nobody knows what the service shows in its place.
pub(super) fn with_ddns<C: 'static>(resource: Resource<C>) -> Resource<C> {
    resource
        .fields([ddns()])
        .secret_at("/ddns_config/ddns_vendor_config", WhenUnchanged::Refuse)
        .settle(|before, after, given| refuse_untold_ddns("", before, after, given))
}

pub(super) fn ddns() -> Field {
    Field::only_in_file("ddns-config")
        .heading("Dynamic DNS")
        .only_if_there()
}

/// The specification requires `ddns_vendor_config`, so the service hides it if it is not there. A change would then
/// lose it. `holder` is the pointer of the object that has `ddns_config`, or nothing for the item itself.
pub(super) fn refuse_untold_ddns(
    holder: &str,
    before: &Value,
    after: &Value,
    given: &Value,
) -> Result<(), Error> {
    let at = format!("{holder}/ddns_config");
    let secret = format!("{at}/ddns_vendor_config");
    let spell = |at: &str| at.trim_start_matches('/').replace('/', ".");
    let is_object = |item: &Value| item.pointer(&at).is_some_and(Value::is_object);
    // Null says that it is to go.
    if is_object(before) && !super::is_set(after, &at) && given.pointer(&at).is_none() {
        let at = spell(&at);
        return Err(Error::Operational(format!(
            "this change would lose `{at}`, which the file leaves out, and with it a secret that the service does not \
             give back; use a file that has it, or has null for `{at}` if dynamic DNS is to go"
        )));
    }
    let is_untold =
        is_object(after) && after.pointer(&secret).is_none() && given.pointer(&secret).is_none();
    if before != after && is_untold {
        return Err(Error::Operational(format!(
            "this change would lose `{}`, which the service does not show or the file leaves out; use a file that has \
             it, or has null where there is none",
            spell(&secret)
        )));
    }
    Ok(())
}
