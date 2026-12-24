use scm_sdk::strata::objects::AddressGroupClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn address_groups() -> Resource<AddressGroupClient> {
    let resource = Resource::new(
        Names {
            name: "address-groups",
            one: "address group",
            about: "Address groups for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AddressGroupClient::new,
    )
    .fields([
        Field::texts("member", "The name of an address or address group in it")
            .at("/static")
            .heading("Members")
            .without_commas()
            .one_by_one()
            .one_of("kind")
            .required(),
        Field::text(
            "dynamic-filter",
            "Which tags an address needs to be in it, such as `web AND prod`",
        )
        .at("/dynamic/filter")
        .one_of("kind")
        .in_object("/dynamic")
        .required()
        .in_list(),
        Field::text("description", "What it is for"),
        Field::texts("tag", "The name of a tag").without_commas(),
    ])
    .update_note(super::WHOLE_LIST);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
