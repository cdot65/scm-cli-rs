//! `scm browser user-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::raw::{self, MOST, Place, own};
use super::users::users;
use super::written::{IN_DRAFT, NAMES, align_ids, at_most, come_and_go, in_draft, only_ids};
use crate::error::Error;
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
        Field::texts(
            "user",
            "A member, by the email address or the ID",
        )
        .at("/userIds")
        .heading("User IDs")
        .without_commas()
        .one_by_one(),
        shown(NAMES),
        shown("created").at("/createdAt"),
        shown("updated").at("/lastUpdated"),
    ])
    .help_note(in_draft!(
        "`get` also shows the members: `userIds` has their IDs, and `names` the email address of each. The provider `sso` \
         means that the group and its members come from the directory, and `scm` changes none of these."
    ))
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        raw::list(&browser, GROUPS, &query, cursor, Vec::new()).await
    })
    .get_checked(get)
    .refers_to_several("/userIds", users())
    .only_shows(
        "one that comes from the directory",
        "ones that come from the directory",
        |group| {
            let provider = group["provider"].as_str();
            provider.is_some_and(|provider| provider.eq_ignore_ascii_case("sso"))
        },
    )
    .list_is_not_enough_to_change()
    .answers_with_receipt()
    .settle(|before, after, _| {
        align_ids(before, after, "userIds");
        Ok(())
    })
    .settle_after(|_, asked, now| align_ids(asked, now, "userIds"))
    .prepare(prepare)
    .create_checked(async |browser, body: Value| {
        raw::change(&browser, "POST", GROUPS, &[], &body).await
    })
    .update_checked(async |browser, found, body: Value| {
        raw::change(&browser, "PUT", GROUPS, &[&found.id], &body).await
    })
    .delete_checked(async |browser, found| Ok(raw::delete(&browser, GROUPS, &found.id).await?))
    .delete_help("`scm` does not know whether a rule still uses the group, so check that first.")
    .export_note(
        "The export has the members by their IDs, and their email addresses in `names`. For another tenant, put the email \
         addresses into `userIds`.",
    )
    .done_note(IN_DRAFT)
}

/// A change says who comes and who goes, and not who is in the group.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    at_most(body, "name", 255)?;
    let Some(current) = current else {
        return Ok(());
    };
    let fields = body.as_object_mut();
    let Some(users) = fields.and_then(|fields| fields.remove("userIds")) else {
        return Ok(());
    };
    let (come, go) = come_and_go(current, &json!({"userIds": users}), "userIds");
    let of = |users: Vec<Value>, action: &'static str| {
        let users = users.into_iter();
        users.map(move |user| json!({"userId": user, "action": action}))
    };
    body["users"] = of(come, "add").chain(of(go, "remove")).collect();
    Ok(())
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
