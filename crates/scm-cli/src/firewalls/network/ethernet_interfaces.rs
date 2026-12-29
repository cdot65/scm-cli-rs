use scm_sdk::strata::network::EthernetInterfaceClient;
use serde_json::Value;

use super::interfaces::{can_cut_off, comment};
use super::layers::{self, with_layers};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::shared::settle::{is_untold, kept_secret};
use crate::tenant::Service;

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the service may leave out.
const CAUSE: &str = "known causes are an interface without an ID, such as one of the vendor's, and one without its PPPoE \
                     password, which scm cannot read here yet";

/// The same for the answer to a change.
const SAVED: &str = "the interface may be saved all the same, because one known cause is an answer without the PPPoE \
                     password, which scm cannot read here yet; look in the web interface before you try again";

pub(super) fn ethernet_interfaces() -> Resource<EthernetInterfaceClient> {
    let choice = |flag, values, help| Field::choice(flag, values, help).file_takes_any();
    let in_file = |name| Field::only_in_file(name).only_if_there();
    let resource = Resource::new(
        Names {
            name: "ethernet-interfaces",
            one: "Ethernet interface",
            about: "Ethernet interfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        EthernetInterfaceClient::new,
    )
    .fields([
        Field::text(
            "default-value",
            "The interface that the name stands for, such as ethernet1/1",
        )
        .in_list(),
        comment(),
        choice(
            "link-speed",
            &["auto", "10", "100", "1000", "10000", "40000", "100000"],
            "The speed in Mbit/s",
        ),
        choice(
            "link-duplex",
            &["auto", "half", "full"],
            "Whether both sides can send at once",
        ),
        choice(
            "link-state",
            &["auto", "up", "down"],
            "Whether the interface is up; `down` cuts off its traffic",
        ),
        in_file("poe").heading("Power over Ethernet"),
        Field::boolean("lldp-enable", "Whether layer 2 has LLDP")
            .at("/layer2/lldp/enable")
            .heading("LLDP")
            .only_if_there(),
        // `pppoe` shows them too.
        Field::text("pppoe-username", "The user name for PPPoE")
            .at("/layer3/pppoe/username")
            .only_in_json(),
        Field::secret(
            "pppoe-password",
            WhenUnchanged::SendBackEncrypted(&[]),
            "the password for PPPoE",
        )
        .at("/layer3/pppoe/password")
        .only_in_json(),
        // Only the SDK has these, and the vendor's specification does not.
        in_file("slot"),
        in_file("adjust-tcp-mss")
            .at("/layer3/adjust_tcp_mss")
            .heading("TCP MSS adjustment"),
        in_file("bonjour").at("/layer3/bonjour"),
        in_file("ipv6").at("/layer3/ipv6").heading("IPv6"),
        in_file("layer3-lldp")
            .at("/layer3/lldp")
            .heading("Layer 3 LLDP"),
        in_file("ndp-proxy")
            .at("/layer3/ndp_proxy")
            .heading("NDP proxy"),
        in_file("untagged-sub-interface").at("/layer3/untagged_sub_interface"),
    ])
    // Only the vendor's specification has it, and the SDK sends it as it is.
    .untyped("/aggregate_group");
    let kinds = [in_file("tap"), in_file("aggregate-group")];
    let resource = with_layers(resource, kinds, [in_file("pppoe").heading("PPPoE")])
        // Nobody knows what else the service can have there.
        .secret_unless("/layer3/pppoe/**", WhenUnchanged::Refuse, is_no_secret)
        .settle(settle)
        .create_note(
            "`--vlan-tag` and `--lldp-enable` make an interface of layer 2, and `--mtu`, `--management-profile` and the \
             flags for PPPoE one of layer 3. PPPoE needs a user name and a password. The addresses, DHCP, ARP entries, \
             dynamic DNS, `tap`, `aggregate_group` and what else has no flag come only from a file. Put a name that \
             begins with `$` in single quotes, as in `--name '$lan'`.",
        )
        .update_note(
            "The flags for PPPoE take the place of the addresses or DHCP. These, ARP entries, \
             dynamic DNS and what else has no flag come from a file, which has each whole list: use `replace` or \
             `import`. So does another layer: a flag for the layer that the interface does not have is refused. \
             `update` also refuses an interface with dynamic DNS, because each change needs its secret again.",
        )
        .change_help(concat!(
            can_cut_off!(),
            "\n\n",
            kept_secret!(),
            " That is only so for the PPPoE password. A file for `replace` without `pppoe` takes PPPoE out with its \
             password, and a message says so."
        ));
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    let resource = resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    });
    changing_calls!(resource)
        .create_checked(async |client, body| {
            let made = client.create(&body, None).await;
            made.map_err(|error| with_cause(error.into(), SAVED))
        })
        .replace_checked(async |client, found, body| {
            let changed = client.update(&found.id, &body, None).await;
            changed.map_err(|error| with_cause(error.into(), SAVED))
        })
}

/// The texts about PPPoE that are no secret. Every other one is hidden and never sent back, because the service can
/// have a password under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(
        name,
        "username" | "authentication" | "ip" | "access_concentrator" | "service"
    )
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    layers::settle(before, after, given)?;
    let pppoe = &after["layer3"]["pppoe"];
    // An export can have an empty password, and then it is no change.
    if pppoe.is_null() || before == after {
        return Ok(());
    }
    if !pppoe.is_object() {
        return Err(Error::Operational(
            "`layer3.pppoe` must be an object with `username` and `password`".into(),
        ));
    }
    for (name, flags) in [
        ("username", "`--pppoe-username`"),
        (
            "password",
            "`--pppoe-password-stdin` or `--pppoe-password-file`",
        ),
    ] {
        if pppoe[name].is_null() || is_untold(pppoe, name) {
            return Err(Error::Operational(format!(
                "`layer3.pppoe.{name}` is required; give it with {flags}, or in the file"
            )));
        }
    }
    Ok(())
}
