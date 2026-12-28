//! `scm browser users`.

use clap::{Arg, ArgAction};
use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, MOST, Place, own};
use super::{choice, filter, typed};
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

pub(super) const USERS: Place = Place::new("/seb-api/v1/users");

pub(super) fn users() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "users",
            one: "user",
            about: "Users",
        },
        // People type the address, and two of them can have the same name.
        Identity::id(IdForm::Pulid, "/id").named("/email"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("person").at("/name").in_list(),
        shown("status").in_list(),
        shown("provider").in_list(),
        shown("last-seen").at("/lastSeen").in_list(),
        shown("first-seen").at("/firstSeen"),
        shown("external-id").at("/externalId").heading("External ID"),
        shown("user-groups").at("/userGroups").only_in_json(),
        shown("device-ids").at("/deviceIds").only_in_json(),
        // An account that is not deleted has a time there too: the first day of the year 1.
        shown("deleted-time").at("/deletedTime").only_in_json(),
    ])
    .address_at("/profilePictureURL")
    .help_note("The name of a user is the email address, for `get` and for `--name`; `--search` also looks at the name of the \
         person. This is personal data, so take care who gets the output.")
    .name_is_private()
    .finds_only("users that are not deleted")
    .filters([
        choice(
            "status",
            &["active", "suspended"],
            "Show only users with this status",
        ),
        filter(
            "user-group-id",
            "ID",
            "Show only the members of the user group with this ID, as it is published",
        ),
        Arg::new("with-deleted")
            .long("with-deleted")
            .action(ArgAction::SetTrue)
            .help("Show deleted users too"),
    ])
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let mut filters = typed(&query, &[("status", "user.status"), ("user-group-id", "groupId")]);
        if query.filter("with-deleted") == Some(true) {
            filters.push(("includeDeleted".into(), "true".into()));
        }
        raw::list(&browser, USERS, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, USERS, &id).await)
}

/// Requests and evidence want the external ID of a user, which only `users` has.
pub(super) async fn external_id(
    browser: &PrismaBrowserClient,
    user: &str,
) -> Result<String, Failure> {
    let user = raw::get(browser, USERS, user).await?;
    let external = user["externalId"].as_str().filter(|id| !id.is_empty());
    let Some(external) = external else {
        return Err(own(
            "the service has no external ID for this user, and lists nothing without one",
        ));
    };
    Ok(external.to_owned())
}
