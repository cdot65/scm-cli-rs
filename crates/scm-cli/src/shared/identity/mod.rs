//! The area `identity`: how users sign in. Its paths have other names than the commands, such as
//! `authentication-profiles`, because the commands keep those of prisma-airs-cli (ADR 0002).

mod auth_profiles;
mod kerberos_profiles;
mod ldap_profiles;
mod radius_profiles;
mod saml_profiles;
mod tacacs_profiles;

use serde_json::Value;

use crate::error::Error;
use crate::resource::Area;

const NOT_TRIED: &str =
    "Nobody has tried this with a real tenant yet, neither to read nor to change something.";

/// For profiles whose servers each have a secret.
const NEEDS_SECRETS: &str = "The servers come from a file, which has the whole list with the secret of each: use \
                             `replace` or `import`. Each change needs these secrets again, so `update` refuses a \
                             profile that has a server.";

pub(crate) fn area() -> Area {
    Area::new("identity", "Profiles for how users sign in")
        .help_note(NOT_TRIED)
        .resource(auth_profiles::auth_profiles())
        .resource(kerberos_profiles::kerberos_profiles())
        .resource(ldap_profiles::ldap_profiles())
        .resource(radius_profiles::radius_profiles())
        .resource(saml_profiles::saml_profiles())
        .resource(tacacs_profiles::tacacs_profiles())
}

/// The texts of a server profile that are no secret, whichever kind it is. Every other one is hidden and never sent
/// back, because the service can have a password or a key under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(
        name,
        "id" | "name"
            | "folder"
            | "snippet"
            | "device"
            | "address"
            | "ip_address"
            | "protocol"
            | "radius_cert_profile"
            | "base"
            | "bind_dn"
            | "bind_timelimit"
            | "ldap_type"
    )
}

/// For a text at `at` that is one of a few. Refuses one that is not `known`, unless the service has it there already.
fn settle_choice(at: &str, known: &[&str], before: &Value, given: &Value) -> Result<(), Error> {
    match given[at].as_str() {
        Some(name) if !known.contains(&name) && before[at] != name => {
            Err(Error::Operational(format!(
                "`{at}` is `{name}`, which is not known; it needs one of `{}`",
                known.join("`, `")
            )))
        }
        _ => Ok(()),
    }
}

/// Refuses a new profile that has a server without a word on its secret, as [`refuse_untold`] says.
fn refuse_new_without_secrets(before: &Value, given: &Value) -> Result<(), Error> {
    let mut servers = given["server"].as_array().into_iter().flatten();
    match servers.find(|server| is_untold(server, "secret")) {
        Some(_) if before.is_null() => Err(refuse_untold("server.*.secret")),
        _ => Ok(()),
    }
}

/// Whether `holder` leaves the secret `name` out. Null says that there is none.
fn is_untold(holder: &Value, name: &str) -> bool {
    holder.get(name).is_none_or(|secret| secret == "")
}

/// The service may leave secrets out of its answers, and then an export lacks them. A copy of it in another folder
/// must not lose them without a word.
fn refuse_untold(at: &str) -> Error {
    Error::Operational(format!(
        "what is new here needs `{at}`, which an export can lack; put in the secret, or null where there is none"
    ))
}

/// For an object at `at` whose key says what kind it is. Refuses a kind that is not `known`, unless the service has
/// it there already. If the user gives one, nothing else stays, also no kind that only the service knows.
fn settle_kind(
    at: &str,
    known: &[&str],
    before: &Value,
    after: &mut Value,
    given: &Value,
) -> Result<(), Error> {
    let there = kinds_of(at, before);
    let wanted = kinds_of(at, given);
    if wanted.is_empty() {
        return Ok(());
    }
    if let Some(unknown) = wanted.iter().find(|name| !known.contains(name))
        && !wanted.iter().all(|name| there.contains(name))
    {
        return Err(Error::Operational(format!(
            "`{at}.{unknown}` is not known; {}",
            needs_one(at, known)
        )));
    }
    if let Some(kinds) = after.get_mut(at).and_then(Value::as_object_mut) {
        kinds.retain(|name, _| wanted.contains(&name.as_str()));
    }
    Ok(())
}

/// The names of the kinds that `item` has at `at`. A null is none.
fn kinds_of<'a>(at: &str, item: &'a Value) -> Vec<&'a str> {
    let kinds = item[at].as_object().into_iter().flatten();
    let kinds = kinds.filter(|(_, kind)| !kind.is_null());
    kinds.map(|(name, _)| name.as_str()).collect()
}

fn needs_one(at: &str, known: &[&str]) -> String {
    format!("`{at}` needs one of `{}`", known.join("`, `"))
}
