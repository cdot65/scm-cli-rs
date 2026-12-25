use scm_sdk::strata::network::QosProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, NOT_TRIED, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn qos_profiles() -> Resource<QosProfileClient> {
    let classes = |name, pointer, heading| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.one_of("classes").only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "qos-profiles",
            one: "QoS profile",
            about: "QoS profiles for sharing out bandwidth",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        QosProfileClient::new,
    )
    .fields([
        Field::only_in_file("aggregate-bandwidth").only_if_there(),
        classes(
            "class-bandwidth-mbps",
            "/class_bandwidth_type/mbps",
            "Class bandwidth in Mbps",
        ),
        classes(
            "class-bandwidth-percentage",
            "/class_bandwidth_type/percentage",
            "Class bandwidth in percent",
        ),
    ])
    // For the SDK, this is an object with anything in it.
    .untyped("/class_bandwidth_type/mbps")
    .untyped("/class_bandwidth_type/percentage")
    .create_note("The bandwidths come only from a file. Without one, the profile has none.")
    .update_note("The bandwidths come from a file: use `replace` or `import`.")
    .help_note(NOT_TRIED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
