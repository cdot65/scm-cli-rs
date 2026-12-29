use scm_sdk::strata::network::RoutePrefixListClient;

use crate::firewalls::held_back::{held_back, held_back_calls};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::page_without_limit;
use crate::tenant::Service;

pub(super) fn route_prefix_lists() -> Resource<RoutePrefixListClient> {
    let resource = Resource::new(
        Names {
            name: "route-prefix-lists",
            one: "route prefix list",
            about: "Lists of networks that a route may lead to",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        RoutePrefixListClient::new,
    )
    .fields([
        Field::read_only("description").in_list(),
        // The first is the place of the vendor, and the second that of the SDK.
        Field::read_only("entries")
            .at("/type/ipv4/ipv4_entry")
            .or_at("/ipv4/ipv4_entry")
            .heading("IPv4 entries"),
    ])
    .untyped("/type/ipv4/ipv4_entry");
    held_back_calls!(resource, page: page_without_limit).help_note(concat!(
        held_back!(),
        " ",
        super::in_one_answer!(),
        " With a real tenant, scm has seen only an empty list."
    ))
}
