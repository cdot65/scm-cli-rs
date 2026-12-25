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

const HELD_BACK: &str = "\
The vendor's documents and the SDK describe it in different ways, so `create`, `update`, `replace`, `export` and \
`import` are held back until somebody has seen a real one: a change could write fields that the service does not know. \
`list --folder <folder> --all --output json` has the data, with secrets hidden. Nobody has tried this with a real \
tenant yet, neither to read nor to change something.";

const DELETE: &str = "scm cannot make it again, and does not check what still names it.";

const CAUSE: &str = "known causes are an item without an ID, such as one of the vendor's, and a field in the form of the \
                     vendor's documents where the SDK has another one, which scm cannot read here yet";

/// The calls of what the vendor and the SDK describe in different ways (decision C8 of the PRD): nothing that could
/// lose or misspell a field.
macro_rules! held_back_calls {
    ($resource:expr) => {
        $crate::shared::calls::reading_calls!(
            $resource,
            $crate::resource::ContainerKind::ALL,
            cause: $crate::firewalls::routing::CAUSE
        )
        .get_checked(async |client, id| {
            let read = client.get(&id, None).await;
            read.map_err(|error| {
                $crate::shared::calls::with_cause(error.into(), $crate::firewalls::routing::CAUSE)
            })
        })
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_help($crate::firewalls::routing::DELETE)
        .delete_warning(async |_, _| Ok(Some("which scm cannot make again".into())))
        .done_note($crate::shared::calls::NOT_LIVE)
        .help_note($crate::firewalls::routing::HELD_BACK)
    };
}
use held_back_calls;
