use scm_sdk::strata::network::ZoneProtectionProfileClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, tried};
use crate::tenant::Service;

const ACTIONS: [&str; 4] = ["allow", "alert", "block", "block_ip"];
const VERSIONS: [&str; 2] = ["ipv4", "ipv6"];

pub(super) fn zone_protection_profiles() -> Resource<ZoneProtectionProfileClient> {
    let part = |name| Field::only_in_file(name).only_if_there();
    // Both show in `flood`.
    let syn = |name, pointer| {
        let field = Field::only_in_file(name).at(pointer).only_in_json();
        field.one_of("tcp-syn")
    };
    let choice = |flag, values, help| {
        let field = Field::choice(flag, values, help).file_takes_any();
        field.only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "zone-protection-profiles",
            one: "zone protection profile",
            about: "Zone protection profiles against floods and scans",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ZoneProtectionProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        part("flood").heading("Flood protection"),
        // Without it, the shared implementation would take `enable` for another kind.
        Field::only_in_file("flood-tcp-syn-enable")
            .at("/flood/tcp_syn/enable")
            .only_in_json(),
        syn("flood-tcp-syn-red", "/flood/tcp_syn/red"),
        syn("flood-tcp-syn-cookies", "/flood/tcp_syn/syn_cookies"),
        part("scan").heading("Scan protection"),
        part("scan-white-list"),
        part("non-ip-protocol").heading("Non-IP protocols"),
        part("l2-sec-group-tag-protection").heading("Layer 2 security group tags"),
        part("ipv6").heading("IPv6"),
        choice(
            "reject-non-syn-tcp",
            &["global", "yes", "no"],
            "Whether a TCP session has to begin with a SYN packet; `global` is the setting of the firewall",
        )
        .heading("Reject non-SYN TCP"),
        choice(
            "asymmetric-path",
            &["global", "drop", "bypass"],
            "What happens to packets with an ACK or a sequence number that does not fit; `global` is the setting of the \
             firewall",
        ),
        choice(
            "mptcp-option-strip",
            &["global", "yes", "no"],
            "Whether the MPTCP option is taken out; `global` is the setting of the firewall",
        )
        .heading("MPTCP option strip"),
    ])
    .fields(switches())
    .settle(settle)
    .difference_note(|before, after| {
        let syn: &[&str] = &["/flood/tcp_syn/red", "/flood/tcp_syn/syn_cookies"];
        super::what_is_taken_out(before, after, &[syn], &[])
    })
    .create_note(
        "Flood and scan protection, the lists and IPv6 come only from a file. What you leave out is for the service to \
         decide.",
    )
    .update_note(
        "Flood and scan protection, the lists and IPv6 come from a file, which has each whole list: use `replace` or \
         `import`.",
    )
    .change_help(
        "It holds in every zone that names the profile, and can cut off good traffic there once it is pushed: look at \
         the rates and at what is dropped.",
    )
    .delete_help("scm does not look for zones that still name the profile.")
    .help_note(concat!(
        tried!(),
        " The service takes `list_type` in `non_ip_protocol` and does not send it back."
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn switches() -> [Field; 23] {
    [
        (
            "spoofed-ip-discard",
            "Spoofed IP discard",
            "Whether packets are dropped whose source address belongs to another zone",
        ),
        (
            "strict-ip-check",
            "Strict IP check",
            "Whether packets are dropped whose source address is a broadcast address or belongs to another interface",
        ),
        (
            "fragmented-traffic-discard",
            "Fragmented traffic discard",
            "Whether IP fragments are dropped",
        ),
        (
            "strict-source-routing-discard",
            "Strict source routing discard",
            "Whether packets with the option for strict source routing are dropped",
        ),
        (
            "loose-source-routing-discard",
            "Loose source routing discard",
            "Whether packets with the option for loose source routing are dropped",
        ),
        (
            "timestamp-discard",
            "Timestamp discard",
            "Whether packets with the IP option for a timestamp are dropped",
        ),
        (
            "record-route-discard",
            "Record route discard",
            "Whether packets that record their route are dropped",
        ),
        (
            "security-discard",
            "Security discard",
            "Whether packets with the security option are dropped",
        ),
        (
            "stream-id-discard",
            "Stream ID discard",
            "Whether packets with a stream ID are dropped",
        ),
        (
            "unknown-option-discard",
            "Unknown option discard",
            "Whether packets with an unknown IP option are dropped",
        ),
        (
            "malformed-option-discard",
            "Malformed option discard",
            "Whether packets with a malformed IP option are dropped",
        ),
        (
            "mismatched-overlapping-tcp-segment-discard",
            "Mismatched overlapping TCP segment discard",
            "Whether TCP segments that overlap and do not match are dropped",
        ),
        (
            "tcp-handshake-discard",
            "TCP handshake discard",
            "Whether a split TCP handshake is dropped",
        ),
        (
            "tcp-syn-with-data-discard",
            "TCP SYN with data discard",
            "Whether a SYN packet with data in it is dropped",
        ),
        (
            "tcp-synack-with-data-discard",
            "TCP SYN-ACK with data discard",
            "Whether a SYN-ACK packet with data in it is dropped",
        ),
        (
            "tcp-timestamp-strip",
            "TCP timestamp strip",
            "Whether the TCP timestamp is taken out",
        ),
        (
            "tcp-fast-open-and-data-strip",
            "TCP Fast Open and data strip",
            "Whether TCP Fast Open and its data are taken out",
        ),
        (
            "icmp-ping-zero-id-discard",
            "ICMP ping zero ID discard",
            "Whether a ping with the ID 0 is dropped",
        ),
        (
            "icmp-frag-discard",
            "ICMP fragment discard",
            "Whether ICMP fragments are dropped",
        ),
        (
            "icmp-large-packet-discard",
            "ICMP large packet discard",
            "Whether ICMP packets larger than 1024 bytes are dropped",
        ),
        (
            "discard-icmp-embedded-error",
            "Discard ICMP embedded error",
            "Whether ICMP packets with an error message in them are dropped",
        ),
        (
            "suppress-icmp-timeexceeded",
            "Suppress ICMP time exceeded",
            "Whether no ICMP message says that the TTL of a packet has expired",
        ),
        (
            "suppress-icmp-needfrag",
            "Suppress ICMP fragmentation needed",
            "Whether no ICMP message says that a packet is too large, which hosts need to find the right size",
        ),
    ]
    .map(|(flag, heading, help)| Field::boolean(flag, help).heading(heading).only_if_there())
}

/// The vendor's specification has one of them in each entry, and the SDK would send several.
fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_actions(&before["scan"], &given["scan"])?;
    let list = "scan_white_list";
    let has_both = |entry: &Value| VERSIONS.iter().all(|version| !entry[version].is_null());
    let mut entries = given[list].as_array().into_iter().flatten();
    if given[list] != before[list] && entries.any(has_both) {
        return Err(Error::Operational(format!(
            "`{list}.*` needs at most one of `{}`",
            VERSIONS.join("`, `")
        )));
    }
    Ok(())
}

/// An action with a typo would make an entry that does not do what the user wants. What the service has can stay.
fn refuse_actions(before: &Value, given: &Value) -> Result<(), Error> {
    for entry in given.as_array().into_iter().flatten() {
        let mut there = before.as_array().into_iter().flatten();
        let there = there.find(|one| one["name"] == entry["name"]);
        let there = there.map_or(&Value::Null, |one| &one["action"]);
        let action = &entry["action"];
        if action == there {
            continue;
        }
        let kinds = || action.as_object().into_iter().flatten();
        let unknown = kinds().find(|(kind, _)| {
            !ACTIONS.contains(&kind.as_str()) && there.get(kind.as_str()).is_none()
        });
        let known = ACTIONS.join("`, `");
        if let Some((kind, _)) = unknown {
            return Err(Error::Operational(format!(
                "`scan.*.action.{kind}` is not known; an action is at most one of `{known}`"
            )));
        }
        if kinds().filter(|(_, value)| !value.is_null()).count() > 1 {
            return Err(Error::Operational(format!(
                "`scan.*.action` needs at most one of `{known}`"
            )));
        }
    }
    Ok(())
}
