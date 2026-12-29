use scm_sdk::strata::network::LogicalRouterClient;
use serde_json::Value;

use super::logical_router_fields::INSIDE;
use crate::error::Error;
use crate::firewalls::network::what_is_taken_out;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, not_tried_yet, reading_calls};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::shared::settle::{is_untold, refuse_untold};
use crate::tenant::Service;

/// The names of the vendor's specification. Only `routing_stack` is not in it: the service adds that to every router.
const SENT: Sent = Sent {
    fields: &[
        "device",
        "description",
        "routing_stack",
        "snippet_location",
        "override",
        "vrf",
    ],
    inside: INSIDE,
    wrong: &[],
};

const PASSWORD: &str = "/vrf/*/ospf/auth_profile/*/password";
const MD5_KEY: &str = "/vrf/*/ospf/auth_profile/*/md5/*/key";
/// The keys of OSPFv3, for which the SDK has no type.
const KEYS: [&str; 11] = [
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha1/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha256/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha384/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha512/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/md5/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/encryption/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/sha1/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/sha256/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/sha384/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/sha512/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/md5/key",
];

/// What has settings for signing in below it. A text with one of these names is that of a profile.
const SIGN_IN: [&str; 7] = [
    "auth",
    "auth_profile",
    "authentication",
    "encryption",
    "esp",
    "ah",
    "md5",
];

/// For the help of whatever a push can make felt.
macro_rules! can_cut_off {
    () => {
        "can take the firewall off the network once it is pushed, and with it the firewall's own way to the management \
         service"
    };
}

/// For each command that sends something.
macro_rules! names {
    () => {
        concat!(not_tried_yet!(), " ",
        "In a file, everything is in `vrf`, such as `{\"name\": \"default\", \"interface\": [\"$inside\"], \"routing_table\": \
         {\"ip\": {\"static_route\": [{\"name\": \"out\", \"destination\": \"0.0.0.0/0\", \"nexthop\": {\"ip_address\": \
         \"192.0.2.1\"}}]}}}`. `hold_time` and `keep_alive_interval` of a BGP peer are whole numbers. Any field that scm \
         does not know is an error, because the service could ignore it without an error.")
    };
}

pub(super) fn logical_routers() -> Resource<LogicalRouterClient> {
    let mut resource = Resource::new(
        Names {
            name: "logical-routers",
            one: "logical router",
            about: "Logical routers with their routes, BGP and OSPF",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LogicalRouterClient::new,
    )
    .fields([
        Field::text("description", "What it is for").only_if_there(),
        Field::choice(
            "routing-stack",
            &["legacy", "advanced"],
            "Which routing engine it is for; the service puts in one if nobody says",
        )
        .file_takes_any()
        .in_list(),
        Field::only_in_file("vrf").heading("VRFs"),
    ])
    // The SDK keeps it all the same.
    .untyped("/description")
    // A real tenant took the encrypted text back for the same key of a router (2026-12-28).
    .secret_at(MD5_KEY, WhenUnchanged::SendBackEncrypted(&[]))
    // Nobody has tried that for these. A profile with MD5 keys has no password.
    .secret_unless(PASSWORD, WhenUnchanged::Refuse, |profile, _| {
        profile["password"].is_null() && has_entries(&profile["md5"])
    });
    for pointer in KEYS {
        resource = resource.secret_at(pointer, WhenUnchanged::Refuse);
    }
    // For what a newer service adds, which `SENT` does not send.
    let resource = resource
        .secret_text_unless("/**", WhenUnchanged::Refuse, is_public)
        .settle(settle)
        .prepare(|body, _| {
            SENT.refuse_others(body)?;
            refuse_other_than_objects(body, "/vrf")
        })
        .difference_note(what_goes)
        .create_note(concat!(
            "The routes and everything else of its VRFs come only from a file. ",
            names!(),
            " Two routers that have the same interface, or a wrong route, ",
            can_cut_off!(),
            "."
        ))
        .update_note(
            "The VRFs come from a file, which has the whole list: use `replace` or `import`, best with a file from \
             `export`.",
        )
        .change_help(concat!(
            "A change ",
            can_cut_off!(),
            ". It does not ask, so look first with `--dry-run`. A list in a file, such as the static routes, takes the \
             place of the whole old one. ",
            names!(),
            " A router that has such a field already cannot be changed.\n\n",
            "If nothing is said of an MD5 key of OSPF, scm sends back the encrypted text that the service shows for it, \
             which begins with `-AQ==`. The key goes by its `name` and those of its profile and VRF. If a router has a \
             password of OSPF or a key of OSPFv3, every change needs that again in a file, or null where there is \
             none, so `update` is refused."
        ))
        .delete_help(concat!(
            "This ",
            can_cut_off!(),
            ". scm does not check what still names it."
        ))
        .help_note(not_tried_yet!());
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)).delete_warning(
        async |_, found| {
            let mut notes = vec![concat!("which ", can_cut_off!()).to_owned()];
            notes.extend(SENT.cannot_make_again(&found.item));
            Ok(Some(notes.join(", and ")))
        },
    )
}

fn has_entries(list: &Value) -> bool {
    list.as_array().is_some_and(|entries| !entries.is_empty())
}

/// Much of a router has no type in the SDK, so a secret can be in places that nobody names. Whatever is called `key` is
/// one, and so is each text in settings for signing in that is not known to be none.
fn is_public(_: &Value, place: &str, _: &str) -> bool {
    let (around, name) = place.rsplit_once('/').unwrap_or_default();
    let signs_in = around.split('/').any(|part| SIGN_IN.contains(&part));
    name != "key" && (!signs_in || ["name", "spi", "algorithm"].contains(&name))
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if before.is_null() {
        // For a router that is there already, the rules for its secrets ask for them.
        return refuse_untold_secrets(given);
    }
    // The service adds it by itself, so a file for `replace` without it means no other one.
    if given.get("routing_stack").is_none()
        && let (Some(stack), Some(after)) = (before.get("routing_stack"), after.as_object_mut())
    {
        after
            .entry("routing_stack")
            .or_insert_with(|| stack.clone());
    }
    SENT.refuse_change(before, after)
}

/// An export lacks the secrets, and a copy of a router must not lose them without a word.
fn refuse_untold_secrets(router: &Value) -> Result<(), Error> {
    let entries = |list: &Value| list.as_array().cloned().unwrap_or_default();
    let has_untold = |holders: &Value| {
        let mut holders = holders.as_object().into_iter().flatten();
        holders
            .any(|(name, holder)| name != "none" && !holder.is_null() && is_untold(holder, "key"))
    };
    for vrf in entries(&router["vrf"]) {
        for profile in entries(&vrf["ospf"]["auth_profile"]) {
            if has_entries(&profile["md5"]) {
                if entries(&profile["md5"])
                    .iter()
                    .any(|key| is_untold(key, "key"))
                {
                    return Err(refuse_untold(&spell(MD5_KEY)));
                }
            } else if is_untold(&profile, "password") {
                return Err(refuse_untold(&spell(PASSWORD)));
            }
        }
        for profile in entries(&vrf["ospfv3"]["auth_profile"]) {
            let encryption = &profile["esp"]["encryption"];
            let at = if has_untold(&profile["esp"]["authentication"]) {
                "esp.authentication.*.key"
            } else if !encryption.is_null() && is_untold(encryption, "key") {
                "esp.encryption.key"
            } else if has_untold(&profile["ah"]) {
                "ah.*.key"
            } else {
                continue;
            };
            return Err(refuse_untold(&format!("vrf.*.ospfv3.auth_profile.*.{at}")));
        }
    }
    Ok(())
}

fn spell(at: &str) -> String {
    at.trim_start_matches('/').replace('/', ".")
}

/// Names the VRFs that a change takes out, and in each other one the protocols, interfaces, routes and peers.
fn what_goes(before: &Value, after: &Value) -> Option<String> {
    const PARTS: &[&[&str]] = &[
        &["/routing_table"],
        &["/bgp"],
        &["/ospf"],
        &["/ospfv3"],
        &["/rip"],
    ];
    const LISTS: &[&str] = &[
        "/interface",
        "/routing_table/ip/static_route",
        "/routing_table/ipv6/static_route",
        "/bgp/peer_group",
        "/ospf/area",
        "/ospfv3/area",
    ];
    let mut notes: Vec<String> = what_is_taken_out(before, after, &[], &["/vrf"])
        .into_iter()
        .collect();
    let vrfs = |router: &Value| router["vrf"].as_array().cloned().unwrap_or_default();
    let new = vrfs(after);
    for old in vrfs(before) {
        let same = new.iter().find(|vrf| vrf["name"] == old["name"]);
        if let Some(gone) = same.and_then(|same| what_is_taken_out(&old, same, PARTS, LISTS)) {
            let name = old["name"].as_str().unwrap_or_default();
            notes.push(format!("in the VRF `{name}`, {gone}"));
        }
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}
