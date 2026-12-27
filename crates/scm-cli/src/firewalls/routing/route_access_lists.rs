use scm_sdk::strata::network::RouteAccessListClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, page_without_limit, reading_calls, tried};
use crate::tenant::Service;

/// What the service took on 2026-12-26 (issue 308). A macro, because `concat!` takes no constant.
macro_rules! address_form {
    () => {
        "In a file, `source_address` is `{\"address\": \"any\"}`, or for an address with its wildcard \
         `{\"entry\": {\"address\": \"192.0.2.0\", \"wildcard\": \"0.0.0.255\"}}`. The service refuses the two side by side \
         without `entry`."
    };
}

pub(super) fn route_access_lists() -> Resource<RouteAccessListClient> {
    let resource = Resource::new(
        Names {
            name: "route-access-lists",
            one: "route access list",
            about: "Lists of addresses whose routes are taken or refused",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        RouteAccessListClient::new,
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::only_in_file("entries")
            .at("/type/ipv4/ipv4_entry")
            .heading("IPv4 entries"),
    ])
    .create_note(concat!(
        "The entries come only from a file. Without one, the list has none. ",
        address_form!()
    ))
    .update_note(
        "The entries come from a file, which has the whole list: use `replace` or `import`.",
    )
    .change_help(address_form!())
    .help_note(concat!(super::in_one_answer!(), " ", tried!()));
    changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID, page: page_without_limit)
    )
}
