//! `scm browser cloud-storage` and `idp-application-sync`.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::note;
use super::raw::{self, Place};
use crate::resource::{Failure, Field, IdForm, Identity, More, Names, Resource, WhenUnchanged};
use crate::tenant::Service;

const STORAGE: Place = Place::new("/seb-api/v1/integrations/cloud-storage");
const SYNC: Place = Place::new("/seb-api/v1/integrations/idp-application-sync");

pub(super) fn cloud_storage() -> Resource<PrismaBrowserClient> {
    let names = Names {
        name: "cloud-storage",
        one: "cloud storage",
        about: "Cloud storage where the browser can save files",
    };
    let shown = Field::read_only;
    providers(names, STORAGE)
        .fields([
            shown("type").in_list(),
            shown("status").in_list(),
            shown("microsoft-tenant-id")
                .at("/microsoft/tenantId")
                .only_if_there(),
            shown("microsoft-client-id")
                .at("/microsoft/clientId")
                .only_if_there(),
            shown("google-email").at("/google/emailAddress").only_if_there(),
        ])
        .secret_at("/microsoft/clientSecret", WhenUnchanged::Refuse)
        .secret_at("/google/serviceAccountKey", WhenUnchanged::Refuse)
        .help_note(note!(
            "The service tries each connection for these commands, so they can take a while. It never shows the credentials."
        ))
}

pub(super) fn idp_application_sync() -> Resource<PrismaBrowserClient> {
    let names = Names {
        name: "idp-application-sync",
        one: "IdP application sync",
        about: "Identity providers from which the browser takes applications",
    };
    let shown = Field::read_only;
    providers(names, SYNC)
        .fields([
            shown("type").in_list(),
            shown("status").in_list(),
            shown("entra-tenant-id").at("/entraId/tenantId").only_if_there(),
            shown("entra-client-id").at("/entraId/clientId").only_if_there(),
        ])
        .help_note(note!(
            "The service tries each connection for these commands, so they can take a while. It has no call that changes one."
        ))
}

/// Both lists are short and come in one answer. The vendor gives the form of an ID for only one of them.
fn providers(names: Names, place: Place) -> Resource<PrismaBrowserClient> {
    Resource::new(
        names,
        Identity::id(IdForm::Any, "/id").named("/displayName"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .list_with_total_checked(async move |browser, _| {
        let items = raw::whole_list(&browser, place, "providers").await?;
        Ok::<_, Failure>((items, More::No))
    })
    .get_checked(async move |browser, id: String| raw::get(&browser, place, &id).await)
}
