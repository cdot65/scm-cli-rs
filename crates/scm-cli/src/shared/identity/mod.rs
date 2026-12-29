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
use crate::shared::calls::TRIED;
use crate::shared::settle::{is_untold, kept_secret, refuse_untold};

/// For profiles whose servers each have a secret.
const SERVERS_FROM_FILE: &str =
    "The servers come from a file, which has the whole list: use `replace` or `import`.";

/// The same for `update`, `replace` and `import`.
const SECRETS_OF_SERVERS: &str = concat!(
    kept_secret!(),
    " A server in a file goes by its name. A new or renamed one, and one with another address or port, needs its \
     secret, or null where there is none."
);

pub(crate) fn area() -> Area {
    Area::new("identity", "Profiles for how users sign in")
        .help_note(TRIED)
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

/// Refuses a new profile that has a server without a word on its secret, as [`refuse_untold`] says.
fn refuse_new_without_secrets(before: &Value, given: &Value) -> Result<(), Error> {
    let mut servers = given["server"].as_array().into_iter().flatten();
    match servers.find(|server| is_untold(server, "secret")) {
        Some(_) if before.is_null() => Err(refuse_untold("server.*.secret")),
        _ => Ok(()),
    }
}
