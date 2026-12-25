use scm_sdk::strata::network::TunnelInterfaceClient;

use super::interfaces::{comment, interface, ip, settings};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn tunnel_interfaces() -> Resource<TunnelInterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "tunnel-interfaces",
            one: "tunnel interface",
            about: "Tunnel interfaces for VPN tunnels",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        TunnelInterfaceClient::new,
    )
    .fields([
        Field::text(
            "default-value",
            "The interface that the name stands for, such as tunnel.123",
        )
        .in_list(),
        comment(),
        ip().only_if_there(),
        Field::only_in_file("ipv6").heading("IPv6").only_if_there(),
    ])
    .fields(settings())
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/ipv6")
    .untyped("/netflow_profile")
    .create_note(
        "The addresses come only from a file. Put a name that begins with `$` in single quotes, as in \
         `--name '$branch'`.",
    )
    .update_note(
        "The addresses come from a file, which has each whole list: use `replace` or `import`.",
    );
    interface(changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)
    ))
}
