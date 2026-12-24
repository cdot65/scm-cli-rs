use scm_sdk::strata::objects::ServiceGroupClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn service_groups() -> Resource<ServiceGroupClient> {
    let resource = Resource::new(
        Names {
            name: "service-groups",
            one: "service group",
            about: "Service groups for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ServiceGroupClient::new,
    )
    .fields([
        Field::texts("member", "The name of a service or service group in it")
            .at("/members")
            .heading("Members")
            .without_commas()
            .one_by_one()
            .required(),
        Field::texts("tag", "The name of a tag").without_commas(),
    ])
    .update_note(super::WHOLE_LIST);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
