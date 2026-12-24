use scm_sdk::strata::objects::ServiceClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn services() -> Resource<ServiceClient> {
    let port = |field: Field| field.one_of("protocol").required().in_list();
    let source_port = |name| Field::only_in_file(name).only_if_there();
    let resource = Resource::new(
        Names {
            name: "services",
            one: "service",
            about: "Services for rules and service groups",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ServiceClient::new,
    )
    .fields([
        port(
            Field::text(
                "tcp-port",
                "The TCP port, or several such as 80,443 or 8000-8080",
            )
            .at("/protocol/tcp/port")
            .in_object("/protocol/tcp")
            .heading("TCP port"),
        ),
        port(
            Field::text(
                "udp-port",
                "The UDP port, or several such as 53,123 or 5000-5010",
            )
            .at("/protocol/udp/port")
            .in_object("/protocol/udp")
            .heading("UDP port"),
        ),
        source_port("tcp-source-port")
            .at("/protocol/tcp/source_port")
            .heading("TCP source port"),
        source_port("udp-source-port")
            .at("/protocol/udp/source_port")
            .heading("UDP source port"),
        Field::text("description", "What it is for"),
        Field::texts("tag", "The name of a tag").without_commas(),
    ])
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/protocol/tcp/source_port")
    .untyped("/protocol/udp/source_port");
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}
