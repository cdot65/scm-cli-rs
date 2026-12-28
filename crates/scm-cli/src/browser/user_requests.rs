//! `scm browser user-requests`: what people asked to be let through.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, Place};
use super::users::external_id;
use super::{choice, filter, typed};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const REQUESTS: Place = Place::new("/seb-api/v1/user-requests");

/// The vendor names no greatest size of a page here, and 100 is what its other lists have by themselves.
const MOST: u32 = 100;

pub(super) fn user_requests() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "user-requests",
            one: "user request",
            about: "Requests of users for access",
        },
        Identity::id(IdForm::Pulid, "/id"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("type").in_list(),
        shown("status").in_list(),
        shown("url").in_list(),
        shown("created").at("/createdAt").in_list(),
        shown("user-id").at("/userId"),
        shown("device-id").at("/deviceId"),
        shown("rule-id").at("/ruleId"),
        shown("reason"),
        shown("remote-application").at("/remoteApplication").only_if_there(),
        shown("responded-by").at("/respondedBy").only_if_there(),
        shown("response-time").at("/responseTime").only_if_there(),
        shown("admin-comment").at("/adminComment").only_if_there(),
        shown("revoked-by").at("/revokedBy").only_if_there(),
        shown("revoked").at("/revokedAt").only_if_there(),
        shown("revoker-comment").at("/revokerComment").only_if_there(),
    ])
    .address_at("/url")
    .help_note("A request says which page or application somebody wanted to open, and why. This is personal data, so take care \
         who gets the output. No real request was seen yet.")
    .filters([
        choice(
            "type",
            &["WebAccess", "AppLogin"],
            "Show only requests of this type",
        ),
        choice(
            "status",
            &["Pending", "Approved", "Declined", "Revoked"],
            "Show only requests with this status",
        ),
        filter("user-id", "ID", "Show only requests of the user with this ID, as `users list` shows it"),
    ])
    .unknown_id_is_bad_request()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = [
            ("type", "request.type"),
            ("status", "request.status"),
            ("user-id", "request.user_id"),
        ];
        let mut filters = typed(&query, &filters);
        for (name, value) in &mut filters {
            if name == "request.user_id" && IdForm::Pulid.fits(value) {
                *value = external_id(&browser, value).await?;
            }
        }
        raw::list(&browser, REQUESTS, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, REQUESTS, &id).await)
}
