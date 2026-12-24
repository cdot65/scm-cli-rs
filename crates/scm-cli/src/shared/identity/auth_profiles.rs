use scm_sdk::strata::identity::AuthenticationProfileClient;
use serde_json::Value;

use super::NOT_TRIED;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

/// Each is an object of its own, and its key says how users sign in.
const METHODS: [(&str, &str, &str); 7] = [
    ("local-database", "/method/local_database", "Local database"),
    ("saml-idp", "/method/saml_idp", "SAML"),
    ("ldap", "/method/ldap", "LDAP"),
    ("radius", "/method/radius", "RADIUS"),
    ("tacplus", "/method/tacplus", "TACACS+"),
    ("kerberos", "/method/kerberos", "Kerberos"),
    ("cloud", "/method/cloud", "Cloud"),
];

pub(super) fn auth_profiles() -> Resource<AuthenticationProfileClient> {
    let methods = METHODS.map(|(name, pointer, heading)| {
        let method = Field::only_in_file(name).at(pointer).heading(heading);
        method.one_of("method").only_if_there()
    });
    let resource = Resource::new(
        Names {
            name: "auth-profiles",
            one: "authentication profile",
            about: "Authentication profiles for signing in users",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AuthenticationProfileClient::new,
    )
    .fields(methods)
    .fields([
        Field::texts("allow-list", "A user or group that may sign in, or `all`").without_commas(),
        Field::text("user-domain", "The domain of the users").in_list(),
        Field::integer(
            "failed-attempts",
            "After how many failed attempts a user is locked out, from 0 to 10",
        )
        .at("/lockout/failed_attempts"),
        Field::integer(
            "lockout-time",
            "For how many minutes a user is locked out, from 0 to 60",
        )
        .at("/lockout/lockout_time"),
        Field::only_in_file("username-modifier").only_if_there(),
        Field::only_in_file("multi-factor-auth")
            .heading("Multi-factor authentication")
            .only_if_there(),
        Field::only_in_file("single-sign-on").only_if_there(),
    ])
    // Nobody knows in which form the service sends it, so it is never sent back.
    .secret_at("/single_sign_on/kerberos_keytab", WhenUnchanged::Refuse)
    // For the SDK, single sign-on is an object with anything in it.
    .untyped("/single_sign_on/kerberos_keytab")
    .settle(settle_method)
    .prepare(refuse_no_method)
    .create_needs_file()
    .help_note(NOT_TRIED)
    .update_note(
        "The method, multi-factor authentication and single sign-on come from a file: use `replace` or `import`. A \
         profile with single sign-on needs its keytab again with each change that keeps single sign-on, or null if \
         it has none, so `update` refuses it.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// Refuses a method that is none of the seven, such as `tacacs`, unless the service has it there already. If the
/// user gives one, nothing else stays, also no method that only the service knows.
fn settle_method(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let there = methods_of(before);
    let wanted = methods_of(given);
    if wanted.is_empty() {
        return Ok(());
    }
    let is_known = |name: &str| METHODS.iter().any(|(_, at, _)| method_name(at) == name);
    if let Some(unknown) = wanted.iter().find(|name| !is_known(name))
        && !wanted.iter().all(|name| there.contains(name))
    {
        return Err(Error::Operational(format!(
            "`method.{unknown}` is not known; {}",
            needs_one()
        )));
    }
    if let Some(methods) = after.get_mut("method").and_then(Value::as_object_mut) {
        methods.retain(|name, _| wanted.contains(&name.as_str()));
    }
    Ok(())
}

/// The names of the methods that `item` has. A null is none.
fn methods_of(item: &Value) -> Vec<&str> {
    let methods = item["method"].as_object().into_iter().flatten();
    let methods = methods.filter(|(_, method)| !method.is_null());
    methods.map(|(name, _)| name.as_str()).collect()
}

fn method_name(pointer: &str) -> &str {
    pointer.trim_start_matches("/method/")
}

fn needs_one() -> String {
    let names = METHODS.map(|(_, pointer, _)| method_name(pointer));
    format!("`method` needs one of `{}`", names.join("`, `"))
}

/// The vendor's specification takes a profile without `method`, and one kind in it if it is there.
fn refuse_no_method(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    if body["method"].is_object() && methods_of(body).is_empty() {
        return Err(Error::Operational(needs_one()));
    }
    Ok(())
}
