use scm_sdk::prisma_access::mobile_agent::ForwardingProfileUserLocationsClient;

use super::{DELETE_IN_RULES, DELETED_FROM_RULES, IN_RULES, with_id};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn forwarding_user_locations() -> Resource<ForwardingProfileUserLocationsClient> {
    let way = |name| {
        Field::only_in_file(name)
            .one_of("way to find it")
            .required()
    };
    let resource = Resource::new(
        Names {
            name: "forwarding-user-locations",
            one: "user location",
            about: "User locations for the rules of forwarding profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ForwardingProfileUserLocationsClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        way("internal-host-detection")
            .at("/choice/internal_host_detection")
            .only_if_there(),
        way("ip-addresses")
            .at("/choice/ip_addresses")
            .heading("IP addresses")
            .only_if_there(),
    ])
    .help_note(
        "It says where a user is, such as in the office. It is not a location of Prisma Access.",
    )
    .update_note("The internal host or the addresses come from a file: use `replace` or `import`.")
    .change_help(IN_RULES)
    .delete_help(DELETE_IN_RULES);
    with_id(changing_calls!(reading_calls!(resource, &[], cause: NO_ID)))
        .delete_warning(async |_, _| Ok(Some(DELETED_FROM_RULES.into())))
}
