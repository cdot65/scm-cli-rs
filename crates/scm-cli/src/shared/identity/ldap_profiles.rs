use scm_sdk::strata::identity::LdapServerProfileClient;
use serde_json::Value;

use super::is_no_secret;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::shared::settle::{is_untold, refuse_untold, settle_choice};
use crate::tenant::Service;

const TYPES: &[&str] = &["active-directory", "e-directory", "sun", "other"];

pub(super) fn ldap_profiles() -> Resource<LdapServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "ldap-profiles",
            one: "LDAP server profile",
            about: "Server profiles for LDAP",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LdapServerProfileClient::new,
    )
    .fields([
        Field::only_in_file("server").required().heading("Servers"),
        Field::choice("ldap-type", TYPES, "The kind of directory")
            // `settle` looks at that of a file.
            .file_takes_any()
            .heading("LDAP type")
            .in_list(),
        Field::text("base", "The DN below which users are looked for").heading("Base DN"),
        Field::text("bind-dn", "The DN with which the firewall signs in").heading("Bind DN"),
        Field::secret(
            "bind-password",
            WhenUnchanged::Refuse,
            "the password for the bind DN",
        ),
        Field::text(
            "bind-timelimit",
            "For how many seconds signing in may take, from 1 to 30",
        )
        .heading("Bind time limit"),
        Field::integer(
            "timelimit",
            "For how many seconds a search may take, from 1 to 30",
        )
        .heading("Time limit"),
        Field::integer(
            "retry-interval",
            "After how many seconds a server is tried again, from 60 to 3600",
        ),
        Field::boolean("ssl", "Whether the connection needs SSL/TLS").heading("SSL"),
        Field::boolean(
            "verify-server-certificate",
            "Whether the certificate of the server is checked",
        ),
    ])
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(settle)
    .help_note(
        "On 2026-12-26, creating, changing and deleting a profile worked with one real tenant. The service gave the \
         bind password back as another text, probably encrypted.",
    )
    .update_note(
        "The servers come from a file, which has the whole list: use `replace` or `import`. Each change needs the \
         bind password again. If there is none, use `import` with a file that has null for it.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    // Without a bind DN nobody signs in, so there is no password to miss.
    if before.is_null() && given["bind_dn"].is_string() && is_untold(given, "bind_password") {
        return Err(refuse_untold("bind_password"));
    }
    settle_choice("/ldap_type", TYPES, before, given)
}
