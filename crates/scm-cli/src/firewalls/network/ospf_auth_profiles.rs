use scm_sdk::strata::network::OspfAuthProfileClient;
use serde_json::Value;

use super::is_no_secret;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, TRIED, changing_calls, reading_calls};
use crate::shared::settle::{is_untold, kept_secret, refuse_untold};
use crate::tenant::Service;

pub(in crate::firewalls) fn ospf_auth_profiles() -> Resource<OspfAuthProfileClient> {
    let resource = Resource::new(
        Names {
            name: "ospf-auth-profiles",
            one: "OSPF authentication profile",
            about: "OSPF authentication profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        OspfAuthProfileClient::new,
    )
    .fields([
        Field::secret(
            "password",
            WhenUnchanged::SendBackEncrypted(&[]),
            "the password that both sides have",
        )
        .one_of("kind")
        .only_if_there(),
        Field::only_in_file("md5")
            .heading("MD5 keys")
            .one_of("kind")
            .only_if_there(),
    ])
    .secret_at("/md5/*/key", WhenUnchanged::SendBackEncrypted(&[]))
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(settle)
    .create_note(
        "It needs `--password-stdin` or `--password-file`, or a file with MD5 keys. A profile with neither comes from \
         a file with null for the password.",
    )
    .update_note(
        "A password takes the place of all MD5 keys. Those come from a file, which has the whole list: use `replace` \
         or `import`.",
    )
    .change_help(concat!(
        kept_secret!(),
        " An MD5 key in a file goes by its `name`, and a new one needs its `key`."
    ))
    .help_note(TRIED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// For a profile that is there already, the rules for its secrets ask for them.
fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    if !before.is_null() {
        return Ok(());
    }
    let keys = given["md5"].as_array().filter(|keys| !keys.is_empty());
    match keys {
        Some(keys) if keys.iter().any(|key| is_untold(key, "key")) => {
            Err(refuse_untold("md5.*.key"))
        }
        None if is_untold(given, "password") => Err(refuse_untold("password")),
        _ => Ok(()),
    }
}
