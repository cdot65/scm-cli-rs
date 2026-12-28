//! `scm browser users`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::change::send;
use super::raw::{self, MOST, Place, own};
use super::{choice, filter, typed};
use crate::error::Error;
use crate::flags;
use crate::resource::{Failure, Field, Found, IdForm, Identity, Names, Resource, Shows};
use crate::tenant::Service;

const USERS_PATH: &str = "/seb-api/v1/users";
pub(super) const USERS: Place = Place::new(USERS_PATH);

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
         person. This is personal data, so take care who gets the output.\n\n`suspend`, `resume` and `force-reauth` act at \
         once and not in the draft.")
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
    .action(
        Command::new("suspend")
            .about("Take the browser away from one user, on every device")
            .args([flags::force(), flags::dry_run()])
            .after_help(
                "This acts at once and not in the draft. The user can still use the browser extension and mobile \
                 devices. `resume` undoes it.",
            ),
        Shows::Item,
        async |browser, found, _: ArgMatches| act(&browser, &found, "suspend").await,
    )
    .plan("suspend", |user, _| {
        Ok(format!(
            "{}, who then cannot use the browser on any device, but for its extension and mobile devices",
            label(user)
        ))
    })
    .only_requested("suspend", LOOK)
    .action(
        Command::new("resume")
            .about("Let one suspended user use the browser again")
            .arg(flags::dry_run()),
        Shows::Item,
        async |browser, found, _: ArgMatches| act(&browser, &found, "resume").await,
    )
    .only_requested("resume", LOOK)
    .action(
        Command::new("force-reauth")
            .about("Make one user sign in to the browser again, on every device")
            .args([flags::force(), flags::dry_run()])
            .after_help("This acts at once and not in the draft."),
        Shows::Item,
        async |browser, found, _: ArgMatches| act(&browser, &found, "force-reauth").await,
    )
    .plan("force-reauth", |user, _| {
        Ok(format!(
            "{}, who then has to sign in again on every device",
            label(user)
        ))
    })
    .only_requested("force-reauth", "the service does not say whether it did")
}

const LOOK: &str = "`users get` shows the status";

/// A user in a sentence: the ID, because the address says who it is.
fn label(user: &Value) -> String {
    format!(
        "the user (ID {})",
        user["id"].as_str().unwrap_or("not known")
    )
}

/// The answer has a message for people and nothing else. The vendor takes many users at once, and `scm` sends one.
async fn act(browser: &PrismaBrowserClient, found: &Found, action: &str) -> Result<(), Error> {
    let body = json!({"userIds": [found.id]});
    let look = "look at the user with `users get` before you try again";
    send(browser, ("POST", USERS_PATH, &[action]), &body, &[], look).await?;
    Ok(())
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
