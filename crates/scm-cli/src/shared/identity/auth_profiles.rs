use scm_sdk::strata::identity::AuthenticationProfileClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::shared::settle::{is_untold, refuse_untold};
use crate::tenant::Service;

/// Each is an object of its own, and its key says how users sign in. The vendor's specification also takes a profile
/// without `method`, so none is required.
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
    .settle(settle)
    .create_needs_file()
    .help_note(ONLY_LISTED)
    .update_note(
        "The method, multi-factor authentication and single sign-on come from a file: use `replace` or `import`. A \
         profile with single sign-on needs its keytab again with each change that keeps single sign-on, or null if \
         it has none, so `update` refuses it.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    // With single sign-on there already, the rule for its secret asks for the keytab.
    if before["single_sign_on"].is_null()
        && given["single_sign_on"].is_object()
        && is_untold(&given["single_sign_on"], "kerberos_keytab")
    {
        return Err(refuse_untold("single_sign_on.kerberos_keytab"));
    }
    Ok(())
}
