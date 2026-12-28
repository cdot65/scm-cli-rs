//! `scm browser application-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::applications::applications;
use super::raw::{self, MOST, Place};
use super::written::{IN_DRAFT, NAMES, align_ids, at_most, in_draft, only_ids, with_list};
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
        Field::text("description", "What the group is for").in_list(),
        Field::texts(
            "application",
            "An application in the group, by its name or ID",
        )
        .at("/applications")
        .heading("Application IDs")
        .without_commas()
        .one_by_one(),
        shown(NAMES),
        shown("metadata").only_in_json(),
    ])
    .help_note(in_draft!(
        "`applications` has the IDs of the applications in the group, and `names` their names. A flag and a file can name \
         one by either. A name has to have the same capital letters."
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
    .refers_to_several("/applications", applications())
    .looks_up_each("/applications")
    .answers_with_receipt()
    .settle(|before, after, _| {
        align_ids(before, after, "applications");
        Ok(())
    })
    .settle_after(|_, asked, now| align_ids(asked, now, "applications"))
    .prepare(|body, _| at_most(body, "name", 255))
    .create_checked(async |browser, body: Value| {
        raw::change(&browser, "POST", GROUPS, &[], &sent(body)).await
    })
    .update_checked(async |browser, found, body: Value| {
        raw::change(&browser, "PATCH", GROUPS, &[&found.id], &sent(body)).await
    })
    .delete_checked(async |browser, found| Ok(raw::delete(&browser, GROUPS, &found.id).await?))
    .delete_help("`scm` does not know whether a rule still uses the group, so check that first.")
    .export_note(
        "The export names the applications by their IDs. Another tenant has other IDs for its own applications.",
    )
    .done_note(IN_DRAFT)
}

/// What a request sends. The PATCH leaves alone what it does not name, and takes the whole list of applications.
fn sent(body: Value) -> Value {
    body
}

/// The applications in the form that a change takes.
fn written(mut group: Value) -> Value {
    with_list(&mut group, "applications");
    only_ids(&mut group, "/applications");
    group
}
