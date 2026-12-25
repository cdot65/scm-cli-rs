use scm_sdk::prisma_access::mobile_agent::ForwardingProfileSourceApplicationsClient;

use super::{DELETE_IN_RULES, DELETED_FROM_RULES, IN_RULES, with_id};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn forwarding_source_apps() -> Resource<ForwardingProfileSourceApplicationsClient> {
    let resource = Resource::new(
        Names {
            name: "forwarding-source-apps",
            one: "source application",
            about: "Source applications for the rules of forwarding profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ForwardingProfileSourceApplicationsClient::new,
    )
    .fields([
        Field::texts("application", "An application on the device of a user")
            .at("/applications")
            .heading("Applications")
            .without_commas()
            .required()
            .in_list(),
        Field::text("description", "What it is for"),
    ])
    .change_help(IN_RULES)
    .delete_help(DELETE_IN_RULES);
    with_id(changing_calls!(reading_calls!(resource, &[], cause: NO_ID)))
        .delete_warning(async |_, _| Ok(Some(DELETED_FROM_RULES.into())))
}
