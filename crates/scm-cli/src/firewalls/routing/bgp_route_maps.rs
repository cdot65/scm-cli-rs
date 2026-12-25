use scm_sdk::strata::network::BgpRouteMapClient;

use crate::firewalls::held_back::held_back_calls;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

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
        Field::read_only("description").only_if_there(),
        Field::read_only("route-map").heading("Entries"),
    ])
    // Only the vendor has it.
    .untyped("/description");
    held_back_calls!(resource)
}
