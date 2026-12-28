//! What `scm browser cloud-storage` and `idp-application-sync` read.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, Place};
use crate::resource::{Failure, Field, IdForm, Identity, More, Names, Resource};
use crate::tenant::Service;

pub(super) const STORAGE_PATH: &str = "/seb-api/v1/integrations/cloud-storage";
const SYNC: Place = Place::new("/seb-api/v1/integrations/idp-application-sync");

/// `cloud-storage` with what it reads.
pub(super) fn storage() -> Resource<PrismaBrowserClient> {
    let names = Names {
        name: "cloud-storage",
        one: "cloud storage",
        about: "Cloud storage where the browser can save files",
    };
    let identity = identity().name_is_fixed();
    providers(names, identity, Place::new(STORAGE_PATH))
}

pub(super) fn idp_application_sync() -> Resource<PrismaBrowserClient> {
    let names = Names {
        name: "idp-application-sync",
        one: "IdP application sync",
        about: "Identity providers from which the browser takes applications",
    };
    let shown = Field::read_only;
    providers(names, identity(), SYNC)
        .fields([
            shown("type").in_list(),
            shown("status").in_list(),
            shown("entra-tenant-id").at("/entraId/tenantId").only_if_there(),
            shown("entra-client-id").at("/entraId/clientId").only_if_there(),
        ])
        .help_note("The service tries each connection for these commands, so they can take a while. It has no call that changes one. No real one was seen yet.")
}

/// The vendor gives the form of an ID for only one of the two.
fn identity() -> Identity {
    Identity::id(IdForm::Any, "/id").named("/displayName")
}

/// Both lists are short and come in one answer.
fn providers(names: Names, identity: Identity, place: Place) -> Resource<PrismaBrowserClient> {
    Resource::new(names, identity, Service::Sase, PrismaBrowserClient::new)
        .list_with_total_checked(async move |browser, _| {
            let items = raw::whole_list(&browser, place, "providers").await?;
            Ok::<_, Failure>((items, More::No))
        })
        .get_checked(async move |browser, id: String| raw::get(&browser, place, &id).await)
}
