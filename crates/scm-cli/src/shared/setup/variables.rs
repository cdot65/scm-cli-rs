use scm_sdk::ErrorKind;
use scm_sdk::strata::setup::VariableClient;

use crate::error::{Error, explain};
use crate::resource::{ContainerKind, Failure, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{PAGE, changing_calls, page};
use crate::tenant::Service;

/// The types in the vendor's specification, in its order.
const TYPES: &[&str] = &[
    "percent",
    "count",
    "ip-netmask",
    "zone",
    "ip-range",
    "ip-wildcard",
    "device-priority",
    "device-id",
    "egress-max",
    "as-number",
    "fqdn",
    "port",
    "link-tag",
    "group-id",
    "rate",
    "router-id",
    "qos-profile",
    "timer",
];

pub(super) fn variables() -> Resource<VariableClient> {
    // What the service sets, and what few people need of it.
    let detail = |name| Field::read_only(name).only_in_json();
    let resource = Resource::new(
        Names {
            name: "variables",
            one: "variable",
            about: "Variables for other configuration",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        VariableClient::new,
    )
    .help_note(
        "The name of a variable begins with `$`. Put it in single quotes, such as '$dns', or a shell takes it for one \
         of its own variables.",
    )
    .create_note("Put the name in single quotes, such as `--name '$dns'`. The value is not hidden.")
    .fields([
        Field::choice("type", TYPES, "What the value is; a file can also have another type")
            .file_takes_any()
            .required()
            .in_list(),
        Field::text("value", "The value, which is always shown")
            .required()
            .in_list(),
        Field::text("description", "What it is for"),
        Field::read_only("overridden").only_if_there(),
        Field::read_only("used_in").only_if_there(),
        detail("labels"),
        detail("parent"),
        detail("snippets"),
        detail("model"),
        detail("serial_number"),
        detail("device_only"),
    ])
    .untyped("/used_in")
    .containers(ContainerKind::ALL)
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let list = async |options| client.list(&options, None).await;
        page(&query, offset, list).await.map_err(name_a_cause)
    })
    .get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| name_a_cause(error.into()))
    });
    changing_calls!(resource)
}

/// The vendor's specification allows an object as a value, and the SDK reads only a text (scm-sdk-rs #40). Its error
/// does not say what in a list it could not read.
fn name_a_cause(failure: Failure) -> Failure {
    match failure {
        Failure::Sdk(error) if error.kind() == ErrorKind::Decode => Error::Operational(format!(
            "{}; one known cause is a variable whose `value` is an object and no text, which scm cannot read yet",
            explain(&error)
        ))
        .into(),
        failure => failure,
    }
}
