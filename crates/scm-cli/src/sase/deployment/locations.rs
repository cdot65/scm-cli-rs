use scm_sdk::prisma_access::deployment::NetworkLocationsClient;

use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

/// The service answers with a bare list, so nothing says whether it is whole.
pub(super) fn locations() -> Resource<NetworkLocationsClient> {
    Resource::new(
        Names {
            name: "locations",
            one: "location",
            about: "Locations of Prisma Access",
        },
        Identity::id(IdForm::Any, "/value").named("/display"),
        Service::Strata,
        NetworkLocationsClient::new,
    )
    .fields([
        Field::read_only("region").in_list(),
        Field::read_only("aggregate-region")
            .heading("Compute region")
            .in_list(),
        Field::read_only("continent").in_list(),
        Field::read_only("latitude"),
        Field::read_only("longitude"),
    ])
    .help_note("The compute region is what `bandwidth-allocations` takes as a name.")
    .list(async |client, _| client.list(None).await)
}
