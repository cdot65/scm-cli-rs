use scm_sdk::prisma_access::mobile_agent::ForwardingProfileDestinationsClient;

use super::{DELETE_IN_RULES, DELETED_FROM_RULES, IN_RULES, with_id};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn forwarding_destinations() -> Resource<ForwardingProfileDestinationsClient> {
    let resource = Resource::new(
        Names {
            name: "forwarding-destinations",
            one: "forwarding destination",
            about: "Destinations for the rules of forwarding profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ForwardingProfileDestinationsClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::only_in_file("fqdn").heading("Domain names").in_list(),
        Field::only_in_file("ip-addresses")
            .heading("IP addresses")
            .in_list(),
    ])
    .update_note(
        "The domain names and addresses come from a file, which has the whole list: use `replace` or `import`.",
    )
    .change_help(IN_RULES)
    .delete_help(DELETE_IN_RULES);
    with_id(changing_calls!(reading_calls!(resource)))
        .delete_warning(async |_, _| Ok(Some(DELETED_FROM_RULES.into())))
}
