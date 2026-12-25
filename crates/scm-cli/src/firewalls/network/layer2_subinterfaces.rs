use scm_sdk::strata::network::Layer2SubinterfaceClient;

use super::interfaces::{comment, interface};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

/// The types of the SDK (0.13.0) need both.
const CAUSE: &str = "known causes are an item without an ID, such as one of the vendor's, and one without `vlan_tag`, \
                     which scm cannot read here yet";

pub(super) fn layer2_subinterfaces() -> Resource<Layer2SubinterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "layer2-subinterfaces",
            one: "layer 2 subinterface",
            about: "Layer 2 subinterfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        Layer2SubinterfaceClient::new,
    )
    .fields([
        Field::text("vlan-tag", "The VLAN tag, from 1 to 4096")
            .heading("VLAN tag")
            .required()
            .in_list(),
        Field::text(
            "parent-interface",
            "The name of the interface that it is a part of",
        )
        .in_list(),
        comment(),
        Field::only_in_file("vlan-object")
            .heading("VLAN object")
            .only_if_there(),
    ])
    // The vendor's specification has it, and the SDK sends it as it is.
    .untyped("/vlan_object")
    .create_note("Put a name that begins with `$` in single quotes, as in `--name '$lan.100'`.");
    interface(changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: CAUSE)
    ))
}
