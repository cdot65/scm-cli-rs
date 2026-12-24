use scm_sdk::strata::objects::DynamicUserGroupClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn dynamic_user_groups() -> Resource<DynamicUserGroupClient> {
    let resource = Resource::new(
        Names {
            name: "dynamic-user-groups",
            one: "dynamic user group",
            about: "Dynamic user groups for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DynamicUserGroupClient::new,
    )
    .fields([
        Field::text(
            "filter",
            "Which tags a user needs to be in it, such as `risky`",
        )
        .required()
        .in_list(),
        Field::text("description", "What it is for"),
        Field::texts("tag", "The name of a tag").without_commas(),
    ]);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
