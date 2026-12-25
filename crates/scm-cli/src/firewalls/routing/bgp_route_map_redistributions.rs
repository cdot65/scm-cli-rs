use scm_sdk::strata::network::BgpRouteMapRedistributionClient;

use crate::firewalls::held_back::held_back_calls;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

pub(super) fn bgp_route_map_redistributions() -> Resource<BgpRouteMapRedistributionClient> {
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
        Field::read_only("description").only_if_there(),
        Field::read_only("bgp").heading("From BGP").only_if_there(),
        Field::read_only("ospf")
            .heading("From OSPF")
            .only_if_there(),
        Field::read_only("connected-static")
            .heading("From connected and static")
            .only_if_there(),
    ])
    // Only the vendor has it.
    .untyped("/description");
    held_back_calls!(resource)
}
