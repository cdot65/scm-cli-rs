//! What the kinds of interface have in common.

use serde_json::Value;

use crate::error::Error;
use crate::resource::{Field, Resource, WhenUnchanged};
use crate::shared::calls::not_tried;

/// The end of the help of each kind.
const NOTE: &str = concat!(
    not_tried!(),
    " The name of an interface can begin with `$`, which a shell takes away: put it in single quotes, as in \
     `get '$lan'`."
);

const VENDOR_CONFIG: &str = "/ddns_config/ddns_vendor_config";

/// Adds what holds for every kind to its description.
pub(super) fn interface<C: 'static>(resource: Resource<C>) -> Resource<C> {
    resource
        .help_note(NOTE)
        .change_help(
            "A change can cut off the traffic of the interface once it is pushed. Zones and other items name an \
             interface by its name, and nobody knows whether they follow a new one. Put a name that begins with `$` \
             in single quotes, as in `'$lan'`.",
        )
        .delete_help(
            "This can cut off the traffic of the interface once it is pushed. scm does not look for zones and other \
             items that still name it. Put a name that begins with `$` in single quotes, as in `delete '$lan'`.",
        )
        .delete_warning(async |_, _| Ok(Some("which can cut off its traffic".into())))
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
pub(super) fn what_is_replaced(before: &Value, after: &Value) -> Option<String> {
    let forms = [["/ip", "/dhcp_client"], ["/vlan_tag", "/vlan_object"]];
    super::what_is_replaced(before, after, &forms)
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
        .fields([Field::only_in_file("ddns-config")
            .heading("Dynamic DNS")
            .only_if_there()])
        .secret_at(VENDOR_CONFIG, WhenUnchanged::Refuse)
        .settle(refuse_untold)
}

/// The specification requires it, so the service hides it if it is not there. A change would then lose it.
fn refuse_untold(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    // Null says that it is to go.
    if before["ddns_config"].is_object()
        && after["ddns_config"].is_null()
        && given.get("ddns_config").is_none()
    {
        return Err(Error::Operational(
            "this change would lose `ddns_config`, which the file leaves out, and with it a secret that the service \
             does not give back; use a file that has it, or has null for `ddns_config` if dynamic DNS is to go"
                .into(),
        ));
    }
    let is_untold = after["ddns_config"].is_object()
        && after.pointer(VENDOR_CONFIG).is_none()
        && given.pointer(VENDOR_CONFIG).is_none();
    if before != after && is_untold {
        return Err(Error::Operational(
            "this change would lose `ddns_config.ddns_vendor_config`, which the service does not show or the file \
             leaves out; use a file that has it, or has null where there is none"
                .into(),
        ));
    }
    Ok(())
}
