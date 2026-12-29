//! The routing of firewalls: BGP profiles, lists and maps, and logical routers. They are in the area `network`, of
//! which only `firewalls` has this part.

mod bgp_address_family_profiles;
mod bgp_filtering_profiles;
mod bgp_redistribution_profiles;
mod bgp_route_map_redistributions;
mod bgp_route_maps;
mod logical_router_fields;
mod logical_routers;
mod route_access_lists;
mod route_prefix_lists;

use serde_json::{Number, Value};

use crate::resource::Area;

/// For the two lists of routes. A macro, because `concat!` takes no constant.
macro_rules! in_one_answer {
    () => {
        "The service gives this list only as one answer, which does not say whether it is complete: scm cannot notice if \
         an item is missing."
    };
}
use in_one_answer;

pub(super) fn add_to(network: Area) -> Area {
    network
        .resource(bgp_address_family_profiles::bgp_address_family_profiles())
        .resource(bgp_filtering_profiles::bgp_filtering_profiles())
        .resource(bgp_redistribution_profiles::bgp_redistribution_profiles())
        .resource(bgp_route_map_redistributions::bgp_route_map_redistributions())
        .resource(bgp_route_maps::bgp_route_maps())
        .resource(logical_routers::logical_routers())
        .resource(route_access_lists::route_access_lists())
        .resource(route_prefix_lists::route_prefix_lists())
}

/// For the help of each change of a route map.
macro_rules! can_change_routes {
    () => {
        "A change can move or cut off traffic once it is pushed, and it does not ask."
    };
}
use can_change_routes;

/// What names routes in the `match` of a route map: one of the two.
const LISTS: &[&str] = &["access_list", "prefix_list"];

/// The service takes the numbers of an AS path as numbers and as texts, and gives those of a redistribution back as texts
/// (2026-12-29). So `65001` and `"65001"` are the same, and the number goes to the service.
fn settle_as_numbers(before: &mut Value, after: &mut Value) {
    fn settle(value: &mut Value) {
        match value {
            Value::Array(entries) => entries.iter_mut().for_each(settle),
            Value::Object(fields) => {
                for (name, value) in fields {
                    match value {
                        Value::Array(path) if name.starts_with("aspath_") => {
                            path.iter_mut().for_each(to_number);
                        }
                        value => settle(value),
                    }
                }
            }
            _ => {}
        }
    }
    fn to_number(value: &mut Value) {
        let number = value.as_str().and_then(|text| {
            text.parse::<u32>()
                .ok()
                .filter(|number| number.to_string() == text)
        });
        if let Some(number) = number {
            *value = Number::from(number).into();
        }
    }
    settle(before);
    settle(after);
}

/// For the help of the profiles that name route maps and lists.
const NOT_CHECKED: &str =
    "scm does not check whether the route maps and lists that a profile names are there.";
