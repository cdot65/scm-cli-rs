//! `scm browser user-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::note;
use super::raw::{self, MOST, Place, own};
use super::written::{NAMES, only_ids};
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const PATH: &str = "/seb-api/v1/user-groups";
const GROUPS: Place = Place::new(PATH);
const MEMBERS: Place = Place::preview(PATH, "user-group-members");

pub(super) fn user_groups() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "user-groups",
            one: "user group",
            about: "User groups",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("provider").in_list(),
        shown("user-ids").at("/userIds").heading("User IDs"),
        shown(NAMES),
        shown("created").at("/createdAt"),
        shown("updated").at("/lastUpdated"),
    ])
    .help_note(note!(
        "`get` also shows the members: `userIds` has their IDs, and `names` the email address of each. The provider `sso` \
         means that the group and its members come from the directory."
    ))
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        raw::list(&browser, GROUPS, &query, cursor, Vec::new()).await
    })
    .get_checked(get)
}

/// The group with its members in the form that a new group has them.
async fn get(browser: PrismaBrowserClient, id: String) -> Result<Value, Failure> {
    let mut group = raw::get(&browser, GROUPS, &id).await?;
    let members = raw::all_of(&browser, MEMBERS, &id, "members").await?;
    if !members.iter().all(|member| member["id"].is_string()) {
        return Err(own(
            "the service sent a member of the group without its ID, so scm does not show the group",
        ));
    }
    group["userIds"] = members.into();
    only_ids(&mut group, "/userIds");
    Ok(group)
}
