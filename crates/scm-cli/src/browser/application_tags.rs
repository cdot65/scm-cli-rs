//! `scm browser application-tags`.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::note;
use super::raw::{self, MOST, Place};
use crate::resource::{IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const TAGS: Place = Place::preview("/seb-api/v1/applications/tags", "application-tags");

pub(super) fn application_tags() -> Resource<PrismaBrowserClient> {
    Resource::new(
        Names {
            name: "application-tags",
            one: "application tag",
            about: "Tags of applications",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .help_note(note!(
        "A tag is only a name. The vendor calls this part of its service a preview."
    ))
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        raw::list(&browser, TAGS, &query, cursor, Vec::new()).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, TAGS, &id).await)
}
