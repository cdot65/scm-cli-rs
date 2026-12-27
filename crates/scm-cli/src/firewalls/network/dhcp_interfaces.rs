use scm_sdk::strata::network::DhcpInterfaceClient;
use serde_json::Value;

use super::interfaces::NOTE;
use super::layers::refuse_other_kind;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

const KINDS: &[&str] = &["/server", "/relay"];

pub(super) fn dhcp_interfaces() -> Resource<DhcpInterfaceClient> {
    let kind = |name| Field::only_in_file(name).one_of("kind").only_in_json();
    let lease = |name, pointer| {
        let field = Field::only_in_file(name).at(pointer).only_in_json();
        field.one_of("lease")
    };
    let resource = Resource::new(
        Names {
            name: "dhcp-interfaces",
            one: "DHCP interface",
            about: "DHCP servers and relays on interfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DhcpInterfaceClient::new,
    )
    .fields([
        kind("server"),
        kind("relay"),
        Field::choice(
            "server-mode",
            &["auto", "enabled", "disabled"],
            "Whether the DHCP server runs",
        )
        .at("/server/mode")
        .file_takes_any()
        .in_list(),
        Field::texts(
            "ip-pool",
            "Addresses that the server gives out, as a range or a subnet",
        )
        .at("/server/ip_pool")
        .heading("IP pool")
        .without_commas()
        .only_if_there(),
        Field::boolean(
            "probe-ip",
            "Whether the server pings an address before it gives it out",
        )
        .at("/server/probe_ip")
        .heading("Probe IP")
        .only_if_there(),
        Field::only_in_file("reserved")
            .at("/server/reserved")
            .heading("Reserved addresses")
            .only_if_there(),
        // The lease shows in it.
        Field::only_in_file("server-option")
            .at("/server/option")
            .heading("Server options")
            .only_if_there(),
        lease("lease-unlimited", "/server/option/lease/unlimited"),
        lease("lease-timeout", "/server/option/lease/timeout"),
        Field::texts(
            "relay-server",
            "The address of a DHCP server that gets the requests",
        )
        .at("/relay/ip/server")
        .heading("Relay servers")
        .without_commas()
        .in_list(),
        Field::boolean("relay-enabled", "Whether the relay runs")
            .at("/relay/ip/enabled")
            .only_if_there(),
    ])
    .settle(settle)
    .check_flags(|before, given| refuse_other_kind(KINDS, before, given))
    .difference_note(|before, after| {
        let lease: &[&str] = &[
            "/server/option/lease/unlimited",
            "/server/option/lease/timeout",
        ];
        let lists = ["/server/ip_pool", "/server/reserved", "/relay/ip/server"];
        super::what_is_taken_out(before, after, &[KINDS, lease], &lists)
    })
    .create_note(
        "The name is that of the interface, and scm does not check whether it is there. It is a server or a relay. A \
         relay needs `--relay-server`, and the vendor's documents ask for `--relay-enabled` too. Reserved addresses \
         and the options of the server, such as the lease, come only from a file. Put a name that begins with `$` in \
         single quotes, as in `--name '$lan'`.",
    )
    .update_note(
        "A flag for a list has the whole list. Reserved addresses and the options of the server come from a file: use \
         `replace` or `import`. So does a relay in the place of a server, or the other way round: a flag for that is \
         refused. A real tenant refused `--relay-enabled false` with HTTP 400, and took it with `replace`.",
    )
    .change_help(
        "A change can cut off the devices on the interface, which then get no address, once it is pushed. Put a name \
         that begins with `$` in single quotes, as in `'$lan'`.",
    )
    .delete_help(
        "This can cut off the devices on the interface, which then get no address, once it is pushed. The interface \
         itself stays. Put a name that begins with `$` in single quotes, as in `delete '$lan'`.",
    )
    .help_note(NOTE);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)).delete_warning(
        async |_, _| {
            Ok(Some(
                "which can cut off the devices that get their address there".into(),
            ))
        },
    )
}

fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    let relay = &after["relay"];
    // The SDK takes nothing else, and does not say why.
    if before != after && !relay.is_null() && !relay["ip"]["server"].is_array() {
        return Err(Error::Operational("`relay.ip.server` is required".into()));
    }
    Ok(())
}
