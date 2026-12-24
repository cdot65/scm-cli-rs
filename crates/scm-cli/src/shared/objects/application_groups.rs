use scm_sdk::strata::objects::ApplicationGroupClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn application_groups() -> Resource<ApplicationGroupClient> {
    let resource = Resource::new(
        Names {
            name: "application-groups",
            one: "application group",
            about: "Application groups for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ApplicationGroupClient::new,
    )
    .fields([Field::texts(
        "member",
        "The name of an application, application group or application filter in it",
    )
    .at("/members")
    .heading("Members")
    .without_commas()
    .one_by_one()
    .required()])
    .update_note(super::WHOLE_LIST);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
