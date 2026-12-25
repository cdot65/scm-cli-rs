use scm_sdk::strata::network::Layer3SubinterfaceClient;

use super::interfaces::{
    addresses, arp, comment, interface, settings, what_is_taken_out, with_ddns,
};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn layer3_subinterfaces() -> Resource<Layer3SubinterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "layer3-subinterfaces",
            one: "layer 3 subinterface",
            about: "Layer 3 subinterfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        Layer3SubinterfaceClient::new,
    )
    .fields([
        Field::integer("tag", "The VLAN tag, from 1 to 4096")
            .heading("VLAN tag")
            .in_list(),
        Field::text(
            "parent-interface",
            "The name of the interface that it is a part of",
        )
        .in_list(),
        comment(),
    ])
    .fields(addresses())
    .fields(settings())
    .untyped("/netflow_profile")
    .fields([arp()])
    .difference_note(what_is_taken_out)
    .create_note(
        "The addresses, DHCP, ARP entries and dynamic DNS come only from a file. Put a name that begins with `$` in \
         single quotes, as in `--name '$lan.100'`.",
    )
    .update_note(
        "The addresses, DHCP, ARP entries and dynamic DNS come from a file, which has each whole list: use `replace` \
         or `import`. `update` refuses an interface with dynamic DNS, \
         because each change needs its secret again.",
    );
    interface(with_ddns(changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)
    )))
}
