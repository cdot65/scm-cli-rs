use scm_sdk::strata::network::BgpRouteMapClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, not_tried_yet, reading_calls};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::tenant::Service;

const ENTRIES: &str = "/route_map";

/// The names of the service, which are those of the vendor's specification (a real tenant, 2026-12-29).
const SENT: Sent = Sent {
    fields: &["device", "description", "route_map"],
    inside: &[
        (
            "route_map",
            &["name", "description", "action", "match", "set"],
        ),
        (
            "match",
            &[
                "as_path_access_list",
                "interface",
                "regular_community",
                "origin",
                "large_community",
                "tag",
                "extended_community",
                "local_preference",
                "metric",
                "peer",
                "ipv4",
            ],
        ),
        ("match.ipv4", &["address", "next_hop", "route_source"]),
        ("address", super::LISTS),
        ("next_hop", super::LISTS),
        ("route_source", super::LISTS),
        (
            "set",
            &[
                "atomic_aggregate",
                "local_preference",
                "tag",
                "metric",
                "weight",
                "origin",
                "remove_regular_community",
                "remove_large_community",
                "originator_id",
                "aggregator",
                "ipv4",
                "aspath_exclude",
                "aspath_prepend",
                "regular_community",
                "overwrite_regular_community",
                "large_community",
                "overwrite_large_community",
            ],
        ),
        ("set.ipv4", &["source_address", "next_hop"]),
        ("metric", &["action", "value"]),
        ("aggregator", &["as", "router_id"]),
    ],
    wrong: &[],
};

/// For each command that sends something.
macro_rules! names {
    () => {
        concat!(not_tried_yet!(), " ",
        "In a file, the entries are in `route_map`, such as `{\"name\": 10, \"action\": \"permit\", \"match\": {\"ipv4\": \
         {\"address\": {\"prefix_list\": \"branches\"}}}, \"set\": {\"aspath_prepend\": [65001]}}`. `name` is the place in \
         the order, a whole number. Any field that scm does not know is an error, because the service could ignore it \
         without an error.")
    };
}

pub(super) fn bgp_route_maps() -> Resource<BgpRouteMapClient> {
    let resource = Resource::new(
        Names {
            name: "bgp-route-maps",
            one: "BGP route map",
            about: "Maps that choose and change BGP routes",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpRouteMapClient::new,
    )
    .fields([
        Field::text("description", "What it is for").only_if_there(),
        Field::only_in_file("route-map").heading("Entries"),
    ])
    // The SDK keeps it all the same.
    .untyped("/description")
    .settle(|before, after, _| {
        super::settle_as_numbers(before, after);
        SENT.refuse_change(before, after)
    })
    .prepare(|body, _| {
        SENT.refuse_others(body)?;
        refuse_other_than_objects(body, ENTRIES)
    })
    .create_note(concat!("The entries come only from a file. ", names!()))
    .update_note(
        "The entries come from a file, which has the whole list: use `replace` or `import`.",
    )
    .change_help(concat!(
        names!(),
        " A map that has such a field already cannot be changed. ",
        super::can_change_routes!()
    ))
    .delete_help("scm does not check which profiles and logical routers still name it.")
    .help_note(not_tried_yet!());
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
        .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}
