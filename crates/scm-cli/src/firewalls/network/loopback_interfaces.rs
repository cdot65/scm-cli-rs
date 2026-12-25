use scm_sdk::strata::network::LoopbackInterfaceClient;
use serde_json::Value;

use super::interfaces::{comment, interface, ip, settings};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn loopback_interfaces() -> Resource<LoopbackInterfaceClient> {
    let resource = Resource::new(
        Names {
            name: "loopback-interfaces",
            one: "loopback interface",
            about: "Loopback interfaces",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LoopbackInterfaceClient::new,
    )
    .fields([
        Field::text(
            "default-value",
            "The interface that the name stands for, such as loopback.123",
        )
        .in_list(),
        comment(),
        ip().only_if_there(),
        Field::boolean("ipv6-enabled", "Whether it has IPv6")
            .at("/ipv6/enabled")
            .heading("IPv6 enabled")
            .only_if_there(),
        Field::only_in_file("ipv6-address")
            .at("/ipv6/address")
            .heading("IPv6 addresses")
            .only_if_there(),
        Field::only_in_file("ipv6-interface-id")
            .at("/ipv6/interface_id")
            .heading("IPv6 interface ID")
            .only_if_there(),
    ])
    .fields(settings())
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/ipv6/interface_id")
    .untyped("/netflow_profile")
    .settle(refuse_other_name)
    .create_note(
        "The name begins with `$`: put it in single quotes, as in `--name '$loop'`. The addresses come only from a \
         file.",
    )
    .update_note(
        "The addresses come from a file, which has each whole list: use `replace` or `import`.",
    );
    interface(changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)
    ))
}

/// The vendor's specification has the `$` in the pattern of the name. Without quotes, a shell makes `-one` of
/// `$lo-one`.
fn refuse_other_name(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    let name = &after["name"];
    if *name != before["name"] && !name.as_str().is_some_and(|name| name.starts_with('$')) {
        return Err(Error::Operational(
            "the name of a loopback interface begins with `$`; in a shell, put it in single quotes, as in `'$lan'`"
                .into(),
        ));
    }
    Ok(())
}
