//! `scm browser application-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::note;
use super::raw::{self, MOST, Place};
use super::written::{NAMES, only_ids};
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const GROUPS: Place = Place::new("/seb-api/v1/application-groups");

pub(super) fn application_groups() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "application-groups",
            one: "application group",
            about: "Application groups",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("description").in_list(),
        shown("applications").heading("Application IDs"),
        shown(NAMES),
        shown("metadata").only_in_json(),
    ])
    .help_note(note!(
        "`applications` has the IDs of the applications in the group, and `names` their names."
    ))
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let page = raw::list(&browser, GROUPS, &query, cursor, Vec::new()).await?;
        let (items, next, total) = page;
        let items: Vec<Value> = items.into_iter().map(written).collect();
        Ok::<_, Failure>((items, next, total))
    })
    .get_checked(async |browser, id: String| {
        Ok::<_, Failure>(written(raw::get(&browser, GROUPS, &id).await?))
    })
}

/// The applications in the form that a change takes.
fn written(mut group: Value) -> Value {
    only_ids(&mut group, "/applications");
    group
}
