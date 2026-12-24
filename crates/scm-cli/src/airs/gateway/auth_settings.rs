//! `scm airs gateway auth-settings`: who can sign in to the AI Gateway, for the whole tenant.
//!
//! A wrong change can lock everybody out, so it asks first. The vendor's documents do not have these calls: what is
//! known of them is the SDK's, and no change was tried. So nobody has proven that a change keeps what it leaves out.
//! `scm` sends everything back, and refuses a change if the service does not show all of it.

use scm_sdk::airs::gateway::models::GatewayOrganisationAuthSettingsUpdateRequest;
use serde_json::Value;

use super::organisation::{mark_changes, refuse_unknown, unwrapped};
use super::sign_in::{drop_untold, is_nothing, is_other, unmask_names, untold_secret};
use super::{Gateway, HOST, or_raw, read_of, refuse_failed_change, refuse_lost_addresses};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::redact::looks_random;
use crate::resource::guess::is_suspect;
use crate::resource::{Failure, Field, Names, Resource, WhenUnchanged, has_mask, is_same};

const ONE: &str = "auth settings";
const SETTINGS: &str = "auth_settings";
const DOMAINS: &str = "domains";
const TOKEN: &str = "scim_token";
const CLIENT_SECRET: &str = "client_secret";

/// All that a request takes.
const TAKEN: [&str; 3] = [SETTINGS, DOMAINS, TOKEN];

/// What a change must not lose, where it is, and the flags for it.
const KEPT: [(&str, &str, &str); 4] = [
    ("auth_settings", "/auth_settings", ""),
    ("domains", "/domains", "`--domain`, once for each, or "),
    (
        "scim_token",
        "/scim_token",
        "`--scim-token-file`, `--scim-token-stdin` or ",
    ),
    (
        "auth_settings.client_secret",
        "/auth_settings/client_secret",
        "`--client-secret-file`, `--client-secret-stdin` or ",
    ),
];

const DANGER: &str =
    "decide who can sign in, so that a wrong value can lock people out, and scm too";

const LOCKED_OUT: &str = "the change may have locked people out, and the service account that scm uses too; then \
                          somebody who can still sign in has to put it right in Strata Cloud Manager";

pub(super) fn auth_settings() -> Resource<Gateway, ()> {
    let resource = Resource::singleton(
        Names {
            name: "auth-settings",
            one: ONE,
            about: "Who can sign in to the AI Gateway",
        },
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::texts(
            "domain",
            "A domain whose people can sign in; these take the place of all that were there",
        )
        .at("/domains")
        .heading("Domains"),
        Field::only_in_file("auth-settings").only_in_json(),
        Field::secret(
            "client-secret",
            WhenUnchanged::SendBack,
            "the client secret for the identity provider",
        )
        .at("/auth_settings/client_secret"),
        Field::secret("scim-token", WhenUnchanged::SendBack, "the SCIM token")
            .heading("SCIM token"),
        Field::read_only("id").only_in_json(),
        Field::read_only("organisation-id").only_in_json(),
        Field::read_only("created-at").only_if_there(),
        Field::read_only("last-updated-at").only_if_there(),
        Field::read_only("object").only_in_json(),
    ])
    // The SDK takes any object there.
    .untyped("/auth_settings/client_secret")
    .hides_unknown_fields()
    // An entry should be a text.
    .hides_unknown_parts("/domains".into(), [])
    // Nobody can look into a text, and nobody says what is in the object.
    .secret_unless("/auth_settings", WhenUnchanged::SendBack, |item, name| {
        item[name].is_object()
    })
    .secret_unless("/auth_settings/**", WhenUnchanged::SendBack, is_public)
    .address_or_name_at("/auth_settings/**");
    with_calls(with_notes(resource))
}

/// An address is shown without what may be a secret in it.
fn is_public(holder: &Value, name: &str) -> bool {
    let value = holder
        .get(name)
        .or_else(|| holder.get(name.parse::<usize>().ok()?));
    let text = value.and_then(Value::as_str);
    text.is_some_and(is_public_text)
}

fn is_public_text(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://") || !looks_random(text)
}

/// Whether the service may leave out what was given, because it can be a secret or because it is empty.
fn may_hide(place: &str, value: &Value) -> bool {
    match value {
        Value::Bool(_) => false,
        Value::Number(_) => is_suspect(place),
        Value::String(text) => is_suspect(place) || !is_public_text(text),
        _ => true,
    }
}

fn with_notes(resource: Resource<Gateway, ()>) -> Resource<Gateway, ()> {
    resource
        .help_note(
            "They decide who can sign in to the AI Gateway of the whole tenant: the settings of the identity provider \
             in `auth_settings`, the domains whose people can sign in, and the SCIM token with which the identity provider manages the \
             accounts. No document of the vendor describes them. A text in `auth_settings` that looks like a key is \
             hidden, and so is every field that scm does not know.",
        )
        .update_note(
            "A wrong value can lock people out, and scm too, so this always asks first and says what changes. \
             `--force` does not ask, and without a terminal only `--force` works. A dry run asks nothing.\n\n\
             What is given for `--domain` takes the place of the whole list. Everything else in `auth_settings` than \
             the client secret needs a file, and what the file leaves out stays. If the service shows a secret only \
             as a mask or as null, or leaves out the client secret or the SCIM token, every change needs that secret. \
             If there is none, say so with null in the file, such as `scim_token: null`.",
        )
        .change_note(
            "It is not proven that the service keeps what a change leaves out, so scm sends back all that it can read \
             and a request takes, and refuses a change that could lose a secret. It looks afterwards whether \
             everything else is as before.",
        )
        .export_note(
            "The file has no secrets. `import` keeps those that the service shows, after you remove their marks from \
             the file. The export leaves out each secret that the service shows as null or empty, because nobody knows \
             whether there is one. Before a change, `import` then wants the secret, or null if there is none. It asks \
             before a change, like `update`.",
        )
}

fn with_calls(resource: Resource<Gateway, ()>) -> Resource<Gateway, ()> {
    resource
        .answers_with_receipt()
        .update_from_file()
        .asks_before_change(DANGER, LOCKED_OUT)
        .settle(settle)
        .settle_after(settle_after)
        .settle_export(settle_export)
        .prepare(prepare)
        .prepare_with(|_, body, _| {
            refuse_wrong(
                GatewayOrganisationAuthSettingsUpdateRequest::SCHEMA,
                ONE,
                body,
            )
        })
        .difference_note(changes)
        .get_checked(async |gateway, ()| read(&gateway).await)
        .update_checked(
            async |gateway, (), body: GatewayOrganisationAuthSettingsUpdateRequest| {
                let options = without_response_defaults()?;
                let organisations = gateway.client.organisations();
                let tenant = &gateway.tsg_id;
                let answer = organisations
                    .update_auth_settings(tenant, &body, Some(&options))
                    .await?;
                refuse_failed_change(answer)
            },
        )
}

async fn read(gateway: &Gateway) -> Result<Value, Failure> {
    let organisations = gateway.client.organisations();
    let tenant = gateway.tsg_id.as_str();
    let options = without_response_defaults()?;
    let answer = organisations
        .get_auth_settings(tenant, Some(&options))
        .await;
    let segments = [tenant, "auth-settings"];
    let answer = or_raw(
        organisations.client(),
        answer,
        read_of("/organisations", &segments)?,
    )
    .await?;
    let mut item = unwrapped(answer)?;
    if let Some(settings) = item.get_mut(SETTINGS) {
        unmask_names(settings);
    }
    Ok(item.into())
}

/// The value there, if the service shows one that can go back.
fn shown<'a>(item: &'a Value, pointer: &str) -> Option<&'a Value> {
    let value = item.pointer(pointer)?;
    let is_masked = value.as_str().is_some_and(has_mask);
    (!is_masked && !is_nothing(Some(value))).then_some(value)
}

fn domains(item: &Value) -> Vec<String> {
    let domains = item[DOMAINS].as_array().into_iter().flatten();
    let domains = domains.map(|domain| match domain.as_str() {
        Some(domain) => domain.to_ascii_lowercase(),
        None => domain.to_string(),
    });
    let mut domains: Vec<String> = domains.collect();
    domains.sort();
    domains.dedup();
    domains
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let counted = [
        "id",
        "organisation_id",
        "created_at",
        "last_updated_at",
        "object",
    ];
    refuse_unknown(before, given, &TAKEN, &counted)?;
    for (name, pointer, _) in KEPT {
        // An empty text would erase what is there, or be left out of the request without a word.
        if let Some(value) = given
            .pointer(pointer)
            .filter(|value| is_nothing(Some(value)))
        {
            if !is_nothing(before.pointer(pointer)) {
                let what = if value.is_null() { "null" } else { "empty" };
                return Err(Error::Operational(format!(
                    "`{name}` is {what} in the file, but the service has something there, and no request can take it \
                     away; remove the field to keep it"
                )));
            }
            // It says that there is none, which changes nothing.
            put_back(after, before, pointer);
        }
    }
    // Neither their order nor capitals mean anything.
    if before[DOMAINS].is_array() && after[DOMAINS].is_array() && domains(before) == domains(after)
    {
        after[DOMAINS] = before[DOMAINS].clone();
    }
    if after == before {
        return Ok(());
    }
    for (name, pointer, flags) in KEPT {
        let is_shown = if pointer == "/domains" {
            before[DOMAINS].is_array()
        } else if pointer == "/auth_settings" {
            before[SETTINGS].is_object()
        } else {
            shown(before, pointer).is_some()
        };
        // Without settings, there is nothing that would need the secret.
        let is_needless = pointer.ends_with(CLIENT_SECRET)
            && after[SETTINGS]
                .as_object()
                .is_none_or(|settings| settings.is_empty());
        // A flag for the secret gives only a part of the settings.
        let is_part = pointer == "/auth_settings"
            && given[SETTINGS]
                .as_object()
                .is_some_and(|given| given.keys().all(|name| name == CLIENT_SECRET));
        if !is_shown && !is_needless && (is_part || given.pointer(pointer).is_none()) {
            return Err(could_lose(name, flags));
        }
    }
    // The mask of a deeper secret is refused later, for every resource. Null is not, although it can hide one too.
    let old = [&before[SETTINGS]];
    let place = format!("/{SETTINGS}");
    match untold_secret(&place, &old, after.get(SETTINGS), given.get(SETTINGS)) {
        Some(place) => Err(could_lose(&place[1..].replace('/', "."), "")),
        None => Ok(()),
    }
}

fn could_lose(name: &str, flags: &str) -> Error {
    Error::Operational(format!(
        "this change could lose `{name}`, because the service shows only a mask or nothing there, and nobody knows \
         whether it keeps what a change leaves out; give it with {flags}`--file`, where null says that there is none"
    ))
}

/// Gives `after` what `before` has there, or nothing.
fn put_back(after: &mut Value, before: &Value, pointer: &str) {
    let (holder, name) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(fields) = after.pointer_mut(holder).and_then(Value::as_object_mut) {
        match before.pointer(pointer) {
            Some(old) => {
                fields.insert(name.into(), old.clone());
            }
            None => {
                fields.remove(name);
            }
        }
    }
}

/// Leaves out what the service shows as nothing and a change must not lose. `import` would take null for the word of
/// the user that there is none.
fn settle_export(item: &mut Value) {
    if let Some(fields) = item.as_object_mut() {
        fields.retain(|name, value| !(TAKEN.contains(&name.as_str()) && is_nothing(Some(value))));
    }
    if let Some(settings) = item.get_mut(SETTINGS) {
        drop_untold(&format!("/{SETTINGS}"), settings);
    }
}

/// Adds everything else that a request takes.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let (Some(body), Some(current)) = (body.as_object_mut(), current) else {
        return Ok(());
    };
    refuse_lost_addresses(ONE, current)?;
    for name in TAKEN {
        let value = body.entry(name).or_insert_with(|| current[name].clone());
        // The service takes no null and no empty secret. `settle` has made sure that nothing is there then.
        if value.is_null() || value == "" {
            body.remove(name);
        }
    }
    Ok(())
}

/// What a change does, for the question. Never a secret.
fn changes(before: &Value, after: &Value) -> Option<String> {
    let mut parts = Vec::new();
    let (old, new) = (domains(before), domains(after));
    let only_in = |these: &[String], others: &[String]| {
        let own = these.iter().filter(|domain| !others.contains(domain));
        own.cloned().collect::<Vec<_>>()
    };
    for (what, domains) in [
        ("add", only_in(&new, &old)),
        ("remove", only_in(&old, &new)),
    ] {
        // Only the service can have one that is no text, and nobody knows what is in it.
        let is_odd = |domain: &String| domain.starts_with(['{', '[']);
        let (odd, domains): (Vec<_>, Vec<_>) = domains.into_iter().partition(is_odd);
        if !domains.is_empty() {
            let many = if domains.len() == 1 { "" } else { "s" };
            parts.push(format!("{what} the domain{many} {}", listed(&domains)));
        }
        if !odd.is_empty() {
            parts.push(format!("{what} the domain that is no text"));
        }
    }
    let is_shown = before[DOMAINS].is_array();
    if after[DOMAINS].is_array() && !is_shown {
        parts
            .push("replace any domains that are there now, which the service does not show".into());
    }
    if after[DOMAINS].is_array() && new.is_empty() && !(is_shown && old.is_empty()) {
        parts.push(
            "leave no domain, and nobody says whether that lets everybody or nobody in".into(),
        );
    }
    let settings = [before, after].map(|item| item[SETTINGS].as_object());
    let names = settings
        .into_iter()
        .flatten()
        .flat_map(|settings| settings.keys());
    let changed = names.filter(|name| {
        let name = name.as_str();
        name != CLIENT_SECRET && !is_same(before[SETTINGS].get(name), after[SETTINGS].get(name))
    });
    let mut changed: Vec<String> = changed.map(|name| format!("`{SETTINGS}.{name}`")).collect();
    changed.sort();
    changed.dedup();
    if !changed.is_empty() {
        parts.push(format!("change {}", listed(&changed)));
    }
    for (name, pointer, _) in &KEPT[2..] {
        if !is_same(before.pointer(pointer), after.pointer(pointer)) {
            parts.push(format!("set a new `{name}`"));
        }
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => names.concat(),
    }
}

/// Leaves only what can be compared. A mask says nothing, nor does what the service adds.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    for item in [&mut *before, &mut *result, &mut *now] {
        if item[DOMAINS].is_array() {
            item[DOMAINS] = domains(item).into();
        }
    }
    let known: Vec<&str> = TAKEN
        .into_iter()
        .chain(["id", "organisation_id", "object"])
        .collect();
    mark_changes(before, now, &known);
    let (old, wanted) = ([&before[SETTINGS]], result.get(SETTINGS));
    let is_other = is_other("", &old, wanted, now.get(SETTINGS), may_hide);
    now[SETTINGS] = if is_other {
        Value::Null
    } else {
        result[SETTINGS].clone()
    };
    // The comparison sees only that there is one.
    let is_clear = |item: &Value| shown(item, "/scim_token").is_some();
    if is_clear(now) && is_clear(result) && now[TOKEN] != result[TOKEN] {
        now[TOKEN] = Value::Null;
    }
}
