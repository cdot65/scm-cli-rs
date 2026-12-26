//! The routing of firewalls: BGP profiles, lists and maps, and logical routers. They are in the area `network`, of
//! which only `firewalls` has this part.

mod bgp_address_family_profiles;
mod bgp_filtering_profiles;
mod bgp_redistribution_profiles;
mod bgp_route_map_redistributions;
mod bgp_route_maps;
mod logical_routers;
mod route_access_lists;
mod route_prefix_lists;

use crate::resource::Area;

/// For the two lists of routes. A macro, because `concat!` takes no constant.
macro_rules! in_one_answer {
    () => {
        "The service gives this list only as one answer, which does not say whether it is complete: scm cannot notice if \
         an item is missing. With a real tenant, only an empty list was seen. Nobody has tried anything else yet, such \
         as a change."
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

/// For the help of the profiles that name route maps and lists.
const NOT_CHECKED: &str =
    "scm does not check whether the route maps and lists that a profile names are there.";
