use scm_sdk::strata::objects::TagClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::reading_calls;
use crate::tenant::Service;

pub(super) fn tags() -> Resource<TagClient> {
    let resource = Resource::new(
        Names {
            name: "tags",
            one: "tag",
            about: "Tags, which mark other objects and rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        TagClient::new,
    )
    .fields([
        // Text and no choice: the service may have colours that the vendor's list lacks.
        Field::read_only("color").in_list(),
        Field::read_only("comments").in_list(),
    ]);
    reading_calls!(resource, ContainerKind::ALL)
}
