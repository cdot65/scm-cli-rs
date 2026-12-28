//! `scm browser pending-changes`: what is in the draft and not published.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, MOST, Place, own};
use super::{choices, filter, typed};
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

pub(super) const CHANGES: Place =
    Place::new("/seb-api/v1/configuration-management/draft/pending-changes");

const KINDS: &[&str] = &[
    "accessAndDataRule",
    "securityRule",
    "customizationRule",
    "signInRule",
    "accessAndDataSection",
    "securitySection",
    "customizationSection",
    "signInSection",
    "deviceGroup",
    "applicationGroup",
    "customApplication",
    "privateApplication",
    "praApplication",
    "nonwebApplication",
    "localDesktopApplication",
    "catalogApplication",
    "localDesktopCatalogApplication",
    "tag",
    "localUserGroup",
];

pub(super) fn pending_changes() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "pending-changes",
            one: "pending change",
            about: "Changes in the draft that are not published",
        },
        // Nobody says that an item is in the list only once.
        Identity::id(IdForm::Any, "/entityId")
            .named("/name")
            .told_apart_by(&["/entityType", "/operation"]),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("type").at("/entityType").in_list(),
        shown("operation").in_list(),
        shown("changed-by").at("/lastUpdatedBy").in_list(),
    ])
    .help_note("These are the changes of everybody in the tenant. Each has the ID and the name of what was changed.")
    .without_get()
    .filters([
        choices(
            "type",
            KINDS,
            "Show only changes of this kind of item; can be repeated",
        ),
        filter(
            "changed-by",
            "WHO",
            "Show only changes by this email address or service account, or by `me`",
        ),
    ])
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = typed(&query, &[("type", "entityTypes"), ("changed-by", "lastUpdatedBy")]);
        let page = raw::list(&browser, CHANGES, &query, cursor, filters).await;
        page.map_err(without_draft)
    })
}

/// What a failure to read the list means.
pub(super) fn without_draft(failure: Failure) -> Failure {
    match failure {
        Failure::Sdk(error) if error.status() == Some(501) => own(
            "this tenant has no draft (HTTP 501), so the service cannot say what is not published",
        ),
        other => other,
    }
}
