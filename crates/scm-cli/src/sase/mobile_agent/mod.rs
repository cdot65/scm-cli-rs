//! The area `mobile-agent`: which traffic of mobile users goes through the tunnel. Firewalls have none of it.

mod agent_versions;
mod forwarding_destinations;
mod forwarding_profiles;
mod forwarding_proxies;
mod forwarding_source_apps;
mod forwarding_user_locations;
mod tunnel_profiles;

use serde_json::Value;

use super::deployment::NOT_TRIED;
use crate::error::Error;
use crate::resource::{Area, Field, Resource};

/// What every change ends with. The second half is that of `sase deployment`.
const LAST: &str = "this can change which traffic of mobile users goes through the tunnel; a change is not live before \
                    it is pushed, with `scm sase commit`";

/// For what forwarding profiles name.
const IN_RULES: &str = "Rules of forwarding profiles name it, and so decide which traffic of mobile users goes through \
                        the tunnel. Nobody knows whether they follow a new name.";
const DELETE_IN_RULES: &str = "scm does not look which rules of forwarding profiles name it. They may then send the \
                               traffic of mobile users another way, or not work.";
const DELETED_FROM_RULES: &str = "after which rules of forwarding profiles that name it may send the traffic of mobile \
                                  users another way, or not work";

/// The only folder with these items. The SDK adds it to each request that needs one.
const FOLDER: &str = "Mobile Users";

pub(crate) fn area() -> Area {
    Area::new(
        "mobile-agent",
        "Mobile users: which traffic goes through the tunnel",
    )
    .help_note(NOT_TRIED)
    .resource(agent_versions::agent_versions())
    .resource(forwarding_destinations::forwarding_destinations())
    .resource(forwarding_profiles::forwarding_profiles())
    .resource(forwarding_proxies::forwarding_proxies())
    .resource(forwarding_source_apps::forwarding_source_apps())
    .resource(forwarding_user_locations::forwarding_user_locations())
    .resource(tunnel_profiles::tunnel_profiles())
}

/// What all items that can change have in common: they live in one folder, which no request has in its body.
fn in_mobile_users<C: 'static>(resource: Resource<C>) -> Resource<C> {
    resource
        // `folder` would look like the common flag.
        .fields([Field::read_only("in-folder")
            .at("/folder")
            .heading("Folder")
            .only_if_there()])
        .settle(refuse_from_elsewhere)
        .done_note(LAST)
}

/// The same for items with an ID.
fn with_id<C: 'static>(resource: Resource<C>) -> Resource<C> {
    in_mobile_users(resource)
        // Neither the SDK's types nor the vendor's document have it. prisma-airs-cli shows it.
        .untyped("/folder")
        .only_shows(
            "without an ID or from outside the folder `Mobile Users`",
            "without an ID or from outside the folder `Mobile Users`",
            |item| {
                item["id"].as_str().is_none_or(|id| id.trim().is_empty()) || is_from_elsewhere(item)
            },
        )
}

/// Another container that `item` names. Nobody knows whether the service lists what the folder inherits. A change of
/// that could reach more than the mobile users.
fn elsewhere(item: &Value) -> Option<&'static str> {
    let is_other = |kind: &&str| match &item[*kind] {
        Value::Null => false,
        name => *kind != "folder" || name != FOLDER,
    };
    ["folder", "snippet", "device"].into_iter().find(is_other)
}

fn is_from_elsewhere(item: &Value) -> bool {
    elsewhere(item).is_some()
}

fn refuse_from_elsewhere(_: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    elsewhere(given).map_or(Ok(()), |kind| {
        Err(Error::Operational(format!(
            "the definition is from elsewhere, by its `{kind}`, and here everything is in the folder `{FOLDER}`; remove \
             `{kind}` to use it there"
        )))
    })
}
