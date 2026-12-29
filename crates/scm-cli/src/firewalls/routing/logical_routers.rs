use scm_sdk::strata::network::LogicalRouterClient;
use serde_json::Value;

use super::logical_router_fields::INSIDE;
use crate::error::Error;
use crate::firewalls::network::names_in;
use crate::resource::{
    ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged, is_encrypted,
};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::shared::settle::{DROPPED, is_untold, refuse_not_kept, refuse_untold};
use crate::tenant::Service;

/// The names of the vendor's specification. Only `routing_stack` is not in it: the service adds that to every router.
const SENT: Sent = Sent {
    fields: &[
        "device",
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
const ENCRYPTION_KEY: &str = "/vrf/*/ospfv3/auth_profile/*/esp/encryption/key";
/// The other keys of OSPFv3, for which the SDK has no type. Each algorithm has a place of its own, so another one has
/// another key.
const KEYS: [&str; 10] = [
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha1/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha256/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha384/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/sha512/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/md5/key",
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

/// For the help of every command (issue 351).
macro_rules! tried {
    () => {
        "On 2026-12-29, `create`, `update --routing-stack`, `replace` and `delete` worked with one real tenant in a \
         snippet, for a router with a BGP peer and OSPF. `export` and `import` were not tried, and nothing was pushed."
    };
}

/// For each command that sends something.
macro_rules! names {
    () => {
        concat!(tried!(), " ",
        "In a file, everything is in `vrf`, such as `{\"name\": \"default\", \"interface\": [\"$inside\"], \"routing_table\": \
         {\"ip\": {\"static_route\": [{\"name\": \"out\", \"destination\": \"0.0.0.0/0\", \"nexthop\": {\"ip_address\": \
         \"192.0.2.1\"}}]}}}`. `hold_time` and `keep_alive_interval` of a BGP peer are whole numbers. Any field that scm \
         does not know is an error, because the service could ignore it without an error. The service keeps no \
         `description` for a logical router, so scm refuses one in a file.")
    };
}

/// `description` is here only to be refused: the service drops it without an error (seen on 2026-12-29).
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
        Field::choice(
            "routing-stack",
            &["legacy", "advanced"],
            "Which routing engine it is for; the service puts in one if nobody says",
        )
        .file_takes_any()
        .in_list(),
        Field::only_in_file("vrf").heading("VRFs"),
        Field::only_in_file("description").only_if_there(),
    ])
    .untyped("/description")
    // A real tenant took the encrypted text back for the same secret of a router: an MD5 key (2026-12-28), and the
    // password, `ah.sha1.key`, `esp.authentication.sha1.key` and `esp.encryption.key` (2026-12-29). The keys of the
    // other algorithms were not tried, and are taken to be the same.
    .secret_at(MD5_KEY, WhenUnchanged::SendBackEncrypted(&[]))
    // A profile with MD5 keys has no password.
    .secret_unless(
        PASSWORD,
        WhenUnchanged::SendBackEncrypted(&[]),
        |profile, _| profile["password"].is_null() && has_entries(&profile["md5"]),
    );
    for pointer in KEYS {
        resource = resource.secret_at(pointer, WhenUnchanged::SendBackEncrypted(&["/spi"]));
    }
    resource = resource.secret_at(
        ENCRYPTION_KEY,
        WhenUnchanged::SendBackEncrypted(&["/spi", "/esp/encryption/algorithm"]),
    );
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
            "If nothing is said of a password or an MD5 key of OSPF or a key of OSPFv3, scm sends back the encrypted \
             text that the service shows for it, which begins with `-AQ==`. One real tenant kept each secret then, \
             but nobody has tried a sign-in with a neighbour. Of the keys in `ah` and `esp.authentication`, only \
             those of `sha1` were tried. A secret goes by the names of its profile and VRF, and an MD5 key also by \
             its own. A key of OSPFv3 is needed again if its `spi` or algorithm is another one. If the service shows \
             anything else, the change needs the secret again."
        ))
        .delete_help(concat!(
            "This ",
            can_cut_off!(),
            ". scm does not check what still names it."
        ))
        .help_note(tried!());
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
    refuse_not_kept("description", DROPPED, before, after, given)?;
    if before.is_null() {
        // For a router that is there already, the rules for its secrets ask for them.
        return refuse_untold_secrets(given);
    }
    drop_replaced_passwords(after, given);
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

/// By now, a profile of a file has the encrypted password that the router has, also if the file puts MD5 keys in its
/// place. Nobody can give such a text, so it is the old one.
fn drop_replaced_passwords(after: &mut Value, given: &Value) {
    if given.get("vrf").is_none() {
        return;
    }
    let vrfs = after.get_mut("vrf").and_then(Value::as_array_mut);
    for vrf in vrfs.into_iter().flatten() {
        let profiles = vrf.pointer_mut("/ospf/auth_profile");
        for profile in profiles.and_then(Value::as_array_mut).into_iter().flatten() {
            if has_entries(&profile["md5"])
                && profile["password"].as_str().is_some_and(is_encrypted)
                && let Some(profile) = profile.as_object_mut()
            {
                profile.remove("password");
            }
        }
    }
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

const VRFS: &str = "vrf";

/// Names everything with entries or fields of its own that a change takes out: VRFs, and in each other one the
/// protocols, interfaces, routes, peers and whatever else is gone, at any depth.
fn what_goes(before: &Value, after: &Value) -> Option<String> {
    let mut notes = Vec::new();
    add_what_goes("", VRFS, &before["vrf"], &after["vrf"], &mut notes);
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// Compares what is at `path` in the entry that `entry` says. Entries are the same if they have the same name.
fn add_what_goes(entry: &str, path: &str, before: &Value, after: &Value, notes: &mut Vec<String>) {
    match before {
        Value::Object(fields) => {
            for (name, old) in fields {
                let path = if path.is_empty() {
                    name.clone()
                } else {
                    format!("{path}.{name}")
                };
                let new = &after[name.as_str()];
                if has_content(old) && !has_content(new) {
                    notes.push(format!("{entry}this takes out `{path}`{}", had(old)));
                } else {
                    add_what_goes(entry, &path, old, new, notes);
                }
            }
        }
        Value::Array(entries) => {
            let new = after.as_array().map(Vec::as_slice).unwrap_or_default();
            let mut gone = names_in(Some(before));
            let stay = names_in(Some(after));
            gone.retain(|name| !stay.contains(name));
            if !gone.is_empty() {
                notes.push(format!(
                    "{entry}this takes {} out of `{path}`",
                    gone.join(", ")
                ));
            }
            for old in entries {
                let Some(name) = old["name"].as_str() else {
                    continue;
                };
                if let Some(new) = new.iter().find(|new| new["name"] == old["name"]) {
                    let entry = if path == VRFS {
                        format!("in the VRF `{name}`, ")
                    } else {
                        format!("{entry}in `{name}` of `{path}`, ")
                    };
                    add_what_goes(&entry, "", old, new, notes);
                }
            }
        }
        _ => {}
    }
}

fn has_content(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().any(|value| !value.is_null()),
        Value::Array(entries) => !entries.is_empty(),
        _ => false,
    }
}

/// The entries of a list, or the names of the fields of an object.
fn had(old: &Value) -> String {
    let parts = match old {
        Value::Object(fields) => {
            let fields = fields.iter().filter(|(_, value)| !value.is_null());
            fields.map(|(name, _)| format!("`{name}`")).collect()
        }
        list => names_in(Some(list)),
    };
    if parts.is_empty() {
        String::new()
    } else {
        format!(", which had {}", parts.join(", "))
    }
}
