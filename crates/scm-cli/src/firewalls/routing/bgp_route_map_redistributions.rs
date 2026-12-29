use scm_sdk::strata::network::BgpRouteMapRedistributionClient;
use serde_json::Value;

use crate::error::Error;
use crate::firewalls::network::what_is_taken_out;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::tenant::Service;

/// Where the routes come from, and below it where they go. An item has one of these.
const WAYS: [&str; 7] = [
    "/bgp/ospf",
    "/bgp/rib",
    "/ospf/bgp",
    "/ospf/rib",
    "/connected_static/bgp",
    "/connected_static/ospf",
    "/connected_static/rib",
];

const ENTRY: &[&str] = &["name", "action", "description", "match", "set"];
const FROM_BGP: &[&str] = &[
    "as_path_access_list",
    "regular_community",
    "large_community",
    "extended_community",
    "interface",
    "origin",
    "metric",
    "tag",
    "local_preference",
    "peer",
    "ipv4",
];
const FROM_OSPF: &[&str] = &["interface", "metric", "tag", "address", "next_hop"];
const FROM_CONNECTED: &[&str] = &["interface", "metric", "ipv4"];
const TO_BGP: &[&str] = &[
    "atomic_aggregate",
    "local_preference",
    "tag",
    "metric",
    "weight",
    "origin",
    "originator_id",
    "aggregator",
    "ipv4",
    "aspath_prepend",
    "regular_community",
    "large_community",
];

/// The names of the service, which are those of the vendor's specification (a real tenant, 2026-12-29). What an entry can
/// have depends on where the routes come from and where they go.
const SENT: Sent = Sent {
    fields: &["device", "description", "bgp", "ospf", "connected_static"],
    inside: &[
        ("connected_static", &["bgp", "ospf", "rib"]),
        ("ospf.bgp", &["route_map"]),
        ("ospf.rib", &["route_map"]),
        ("bgp.ospf", &["route_map"]),
        ("bgp.rib", &["route_map"]),
        ("connected_static.bgp", &["route_map"]),
        ("connected_static.ospf", &["route_map"]),
        ("connected_static.rib", &["route_map"]),
        ("bgp", &["ospf", "rib"]),
        ("ospf", &["bgp", "rib"]),
        ("route_map", ENTRY),
        ("bgp.ospf.route_map.match", FROM_BGP),
        ("bgp.rib.route_map.match", FROM_BGP),
        ("ospf.bgp.route_map.match", FROM_OSPF),
        ("ospf.rib.route_map.match", FROM_OSPF),
        ("match", FROM_CONNECTED),
        (
            "connected_static.bgp.route_map.match.ipv4",
            &["address", "next_hop"],
        ),
        (
            "connected_static.ospf.route_map.match.ipv4",
            &["address", "next_hop"],
        ),
        (
            "connected_static.rib.route_map.match.ipv4",
            &["address", "next_hop"],
        ),
        ("match.ipv4", &["address", "next_hop", "route_source"]),
        ("address", super::LISTS),
        ("next_hop", super::LISTS),
        ("route_source", super::LISTS),
        ("bgp.route_map.set", TO_BGP),
        ("ospf.route_map.set", &["metric", "metric_type", "tag"]),
        ("rib.route_map.set", &["source_address"]),
        ("set.ipv4", &["source_address", "next_hop"]),
        ("metric", &["action", "value"]),
        ("aggregator", &["as", "router_id"]),
    ],
    wrong: &[
        ("ospf.bgp.route_map.match.ipv4", Some(IN_MATCH)),
        ("ospf.rib.route_map.match.ipv4", Some(IN_MATCH)),
        ("bgp.rib.route_map.set.ipv4", Some("set.source_address")),
        ("ospf.rib.route_map.set.ipv4", Some("set.source_address")),
        (
            "connected_static.rib.route_map.set.ipv4",
            Some("set.source_address"),
        ),
    ],
};

/// Two names, for a message that has one between the marks.
const IN_MATCH: &str = "match.address` and `match.next_hop";

/// For the help of every command (issue 351).
macro_rules! tried {
    () => {
        "On 2026-12-29, `create`, `replace`, `delete`, `export` and `import` worked with one real tenant in a snippet: \
         for routes from `ospf` and `connected_static` to `bgp`, and from `bgp` to `ospf` and `rib`. The three other \
         ways were tried only with raw requests, `update` was not tried, and nothing was pushed."
    };
}

/// For each command that sends something.
macro_rules! names {
    () => {
        concat!(tried!(), " ",
        "In a file, the entries are in `route_map` below where the routes come from and where they go, such as \
         `{\"connected_static\": {\"bgp\": {\"route_map\": [{\"name\": 10, \"action\": \"permit\", \"set\": \
         {\"aspath_prepend\": [65001]}}]}}}`. It has one of `bgp`, `ospf` and `connected_static`, and one target in it. \
         `match` has the prefix lists in `ipv4`, such as `{\"ipv4\": {\"address\": {\"prefix_list\": \"branches\"}}}`, but \
         for routes from OSPF without `ipv4` around them. The service gives `aspath_prepend` back as texts, which is \
         no change. Any field that scm does not know there is an error, because the service could ignore it without an \
         error.")
    };
}

pub(super) fn bgp_route_map_redistributions() -> Resource<BgpRouteMapRedistributionClient> {
    let from = |name| {
        let source = Field::only_in_file(name).one_of("source").required();
        // What is in it shows as one of the others.
        source.only_in_json()
    };
    let way = |name, at, source, heading| {
        let way = Field::only_in_file(name).at(at).one_of(source);
        way.heading(heading).only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "bgp-route-map-redistributions",
            one: "BGP route map redistribution",
            about: "Maps for routes that go from one protocol to another",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpRouteMapRedistributionClient::new,
    )
    .fields([
        Field::text("description", "What it is for").only_if_there(),
        from("bgp"),
        from("ospf"),
        from("connected-static"),
        way("bgp-to-ospf", WAYS[0], "bgp", "BGP to OSPF"),
        way("bgp-to-rib", WAYS[1], "bgp", "BGP to RIB"),
        way("ospf-to-bgp", WAYS[2], "ospf", "OSPF to BGP"),
        way("ospf-to-rib", WAYS[3], "ospf", "OSPF to RIB"),
        way(
            "connected-static-to-bgp",
            WAYS[4],
            "connected",
            "Connected and static to BGP",
        ),
        way(
            "connected-static-to-ospf",
            WAYS[5],
            "connected",
            "Connected and static to OSPF",
        ),
        way(
            "connected-static-to-rib",
            WAYS[6],
            "connected",
            "Connected and static to RIB",
        ),
    ])
    // The SDK keeps it all the same.
    .untyped("/description")
    .settle(|before, after, _| {
        super::settle_as_numbers(before, after);
        SENT.refuse_change(before, after)
    })
    .prepare(|body, _| {
        SENT.refuse_others(body)?;
        refuse_wrong_lists(body)
    })
    .difference_note(|before, after| {
        what_is_taken_out(
            before,
            after,
            &[
                &["/bgp", "/ospf", "/connected_static"],
                &WAYS[..2],
                &WAYS[2..4],
                &WAYS[4..],
            ],
            &[],
        )
    })
    .create_note(concat!("The entries come only from a file. ", names!()))
    .update_note(
        "The entries come from a file, which has the whole list: use `replace` or `import`.",
    )
    .change_help(concat!(
        names!(),
        " A redistribution that has such a field already cannot be changed. ",
        super::can_change_routes!()
    ))
    .delete_help("scm does not check which profiles and logical routers still name it.")
    .help_note(tried!());
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
        .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}

fn refuse_wrong_lists(body: &Value) -> Result<(), Error> {
    WAYS.iter()
        .try_for_each(|way| refuse_other_than_objects(body, &format!("{way}/route_map")))
}
