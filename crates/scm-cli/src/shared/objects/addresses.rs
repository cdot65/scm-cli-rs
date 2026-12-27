use scm_sdk::strata::objects::AddressClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn addresses() -> Resource<AddressClient> {
    let kind = |flag, help| Field::text(flag, help).one_of("kind").required().in_list();
    let resource = Resource::new(
        Names {
            name: "addresses",
            one: "address",
            about: "Addresses for rules and address groups",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AddressClient::new,
    )
    .fields([
        kind(
            "ip-netmask",
            "An IP address, or a network such as 192.0.2.0/24",
        ),
        kind("ip-range", "A range such as 192.0.2.1-192.0.2.9"),
        kind(
            "ip-wildcard",
            "An IP address with a wildcard mask, such as 192.0.2.0/0.0.0.248",
        ),
        kind("fqdn", "A domain name"),
        Field::text("description", "What it is for"),
        Field::texts("tag", "The name of a tag").without_commas(),
    ])
    .update_note(
        "The service refuses an empty text for `--description`. To remove one, use `replace` with a file without it.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}
