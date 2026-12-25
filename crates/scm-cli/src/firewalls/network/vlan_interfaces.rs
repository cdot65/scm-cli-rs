use scm_sdk::strata::network::VlanInterfaceClient;

use super::interfaces::{
    addresses, arp, comment, interface, settings, what_is_taken_out, with_ddns,
};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn vlan_interfaces() -> Resource<VlanInterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "vlan-interfaces",
            one: "VLAN interface",
            about: "VLAN interfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        VlanInterfaceClient::new,
    )
    .fields([
        Field::text(
            "default-value",
            "The interface that the name stands for, such as vlan.123",
        )
        .in_list(),
        Field::text("vlan-tag", "The VLAN tag, from 1 to 4096")
            .heading("VLAN tag")
            .one_of("vlan")
            .in_list(),
        Field::only_in_file("vlan-object")
            .heading("VLAN object")
            .one_of("vlan")
            .only_if_there(),
        comment(),
    ])
    .fields(addresses())
    .fields(settings())
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/vlan_object")
    .untyped("/netflow_profile")
    .fields([arp()])
    .difference_note(what_is_taken_out)
    .create_note(
        "The addresses, DHCP, ARP entries, dynamic DNS and `vlan_object` come only from a file. Put a name that begins \
         with `$` in single quotes, as in `--name '$office'`.",
    )
    .update_note(
        "The addresses, DHCP, ARP entries, dynamic DNS and `vlan_object` come from a file, which has each whole list: \
         use `replace` or `import`. `--vlan-tag` takes the place of `vlan_object`. `update` refuses an interface with dynamic DNS, \
         because each change needs its secret again.",
    );
    interface(with_ddns(changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)
    )))
}
