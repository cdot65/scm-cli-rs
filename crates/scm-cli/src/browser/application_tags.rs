//! `scm browser application-tags`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::raw::{self, MOST, Place};
use super::written::{IN_DRAFT, at_most, in_draft};
use crate::error::Error;
use crate::resource::{Failure, IdForm, Identity, Names, Resource};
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
    .help_note(in_draft!(
        "A tag is only a name. The vendor calls this part of its service a preview."
    ))
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        raw::list(&browser, TAGS, &query, cursor, Vec::new()).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, TAGS, &id).await)
    .answers_with_receipt()
    .prepare(|body, _| at_most(body, "name", 127))
    .create_checked(async |browser, body: Value| {
        raw::change(&browser, "POST", TAGS, &[], &sent(&body)).await
    })
    .update_checked(async |browser, found, body: Value| {
        raw::change(&browser, "PUT", TAGS, &[&found.id], &sent(&body)).await
    })
    .delete_checked(async |browser, found| {
        let deleted = raw::delete(&browser, TAGS, &found.id).await;
        deleted.map_err(|failure| match failure {
            Failure::Sdk(error) if error.status() == Some(409) => Error::Operational(
                "nothing was deleted, because an application still has this tag (HTTP 409)".into(),
            ),
            other => other.into(),
        })
    })
    .delete_help("The service refuses to delete a tag that an application still has.")
    .done_note(IN_DRAFT)
}

/// What a request sends.
fn sent(body: &Value) -> Value {
    json!({"name": body["name"]})
}
