use scm_sdk::strata::objects::SyslogServerProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

/// The SDK needs an ID in every profile and all six fields in every server (scm-sdk-rs 0.13.0). The vendor's
/// specification requires no field of a server.
const CAUSE: &str = "known causes are a profile without an ID, such as one of the vendor's, and a server without \
                     `name`, `server`, `transport`, `port`, `format` or `facility`, which scm cannot read here yet";

pub(super) fn syslog_profiles() -> Resource<SyslogServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "syslog-profiles",
            one: "syslog profile",
            about: "Syslog profiles for sending logs",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        SyslogServerProfileClient::new,
    )
    .fields([
        Field::only_in_file("server").heading("Servers").required(),
        Field::only_in_file("format")
            .heading("Formats")
            .only_if_there(),
    ])
    .address_at("/server/*/server")
    .update_note("The servers and the formats come from a file: use `replace` or `import`.");
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: CAUSE))
}
