//! The area `mobile-agent`: how mobile users sign in and connect, and which of their traffic goes through the tunnel.
//! Firewalls have none of it.

mod agent_profiles;
mod agent_versions;
mod auth_settings;
mod enablement;
mod forwarding_destinations;
mod forwarding_profiles;
mod forwarding_proxies;
mod forwarding_source_apps;
mod forwarding_user_locations;
mod global_settings;
mod infrastructure_settings;
mod locations;
mod tunnel_profiles;

use serde_json::Value;

use crate::error::Error;
use crate::resource::{Area, Field, Resource};
use crate::shared::calls::ONLY_LISTED;

/// What every change ends with. The second half is that of `sase deployment`.
const LAST: &str = "this can change which traffic of mobile users goes through the tunnel; a change is not live before \
                    it is pushed, with `scm sase commit`";

/// The same for what decides how users sign in and connect.
const LAST_OF_SIGN_IN: &str = "this can change how mobile users sign in and connect; a change is not live before it is \
                               pushed, with `scm sase commit`";

/// The same for settings of which a tenant has one set.
const LAST_FOR_ALL: &str = "this is for all mobile users of the tenant; a change is not live before it is pushed, with \
                            `scm sase commit`";

/// All systems that the vendor names for a profile.
const SYSTEMS: [&str; 8] = [
    "Android",
    "Chrome",
    "IoT",
    "Linux",
    "Mac",
    "Windows",
    "WindowsUWP",
    "iOS",
];

/// For what forwarding profiles name.
const IN_RULES: &str = "Rules of forwarding profiles name it, and so decide which traffic of mobile users goes through \
                        the tunnel. Nobody knows whether they follow a new name.";
const DELETE_IN_RULES: &str = "scm does not look which rules of forwarding profiles name it. They may then send the \
                               traffic of mobile users another way, or not work.";
const DELETED_FROM_RULES: &str = "after which rules of forwarding profiles that name it may send the traffic of mobile \
                                  users another way, or not work";

/// The only folder with these items. The SDK adds it to each request that needs one.
const FOLDER: &str = "Mobile Users";

pub(crate) use enablement::has_mobile_users;

pub(crate) fn area() -> Area {
    Area::new(
        "mobile-agent",
        "Mobile users: how they sign in and connect, and which traffic goes through the tunnel",
    )
    .help_note(ONLY_LISTED)
    .resource(agent_profiles::agent_profiles())
    .resource(agent_versions::agent_versions())
    .resource(auth_settings::auth_settings())
    .resource(enablement::enablement())
    .resource(forwarding_destinations::forwarding_destinations())
    .resource(forwarding_profiles::forwarding_profiles())
    .resource(forwarding_proxies::forwarding_proxies())
    .resource(forwarding_source_apps::forwarding_source_apps())
    .resource(forwarding_user_locations::forwarding_user_locations())
    .resource(global_settings::global_settings())
    .resource(infrastructure_settings::infrastructure_settings())
    .resource(locations::locations())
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

/// The same for items with only a name, which every request for a change or a deletion has.
fn by_name<C: 'static>(resource: Resource<C>) -> Resource<C> {
    in_mobile_users(resource).only_shows(
        "from outside the folder `Mobile Users`",
        "from outside the folder `Mobile Users`",
        is_from_elsewhere,
    )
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

/// The SDK sends any system. One that the profile has already can stay, because the service may know more than the
/// vendor's list.
fn refuse_unknown_system(before: &Value, given: &Value) -> Result<(), Error> {
    let is_known = |system: &Value| {
        let has = |list: &Value| list.as_array().is_some_and(|list| list.contains(system));
        SYSTEMS.iter().any(|known| system == known) || has(&before["os"])
    };
    if given["os"]
        .as_array()
        .is_some_and(|systems| !systems.iter().all(is_known))
    {
        return Err(Error::Operational(format!(
            "each `os` must be one of {}",
            SYSTEMS.join(", ")
        )));
    }
    Ok(())
}

/// Puts regions and their locations in one order. Nothing says that the service keeps the one that it was sent.
fn sort_regions(regions: Option<&mut Value>) {
    let sort = |list: &mut Vec<Value>| list.sort_by_cached_key(Value::to_string);
    let Some(regions) = regions.and_then(Value::as_array_mut) else {
        return;
    };
    for region in regions.iter_mut() {
        if let Some(locations) = region.get_mut("locations").and_then(Value::as_array_mut) {
            sort(locations);
        }
    }
    sort(regions);
}
