use scm_sdk::strata::network::AggregateInterfaceClient;

use super::interfaces::comment;
use super::layers::{settle, with_layers};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn aggregate_interfaces() -> Resource<AggregateInterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "aggregate-interfaces",
            one: "aggregate interface",
            about: "Aggregate interfaces, which join several Ethernet interfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AggregateInterfaceClient::new,
    )
    .fields([
        Field::text(
            "default-value",
            "The interface that the name stands for, such as ae1",
        )
        .in_list(),
        comment(),
    ]);
    let lacp = |name, pointer| {
        let field = Field::only_in_file(name).at(pointer);
        field.heading("LACP").only_if_there()
    };
    let resource = with_layers(resource, [], [])
        .fields([
            lacp("layer2-lacp", "/layer2/lacp"),
            lacp("layer3-lacp", "/layer3/lacp"),
        ])
        .settle(settle)
        .create_note(
            "`--vlan-tag` makes an interface of layer 2, and `--mtu` and `--management-profile` one of layer 3. The \
             addresses, DHCP, LACP, ARP entries, dynamic DNS and `vlan_object` come only from a file. Put a name that \
             begins with `$` in single quotes, as in `--name '$bundle'`.",
        )
        .update_note(
            "The addresses, DHCP, LACP, ARP entries, dynamic DNS and `vlan_object` come from a file, which has each \
             whole list: use `replace` or `import`. So does another layer: a flag for the layer that the interface \
             does not have is refused. `update` also refuses an interface with dynamic DNS, because each change needs \
             its secret again.",
        );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
