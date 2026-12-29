use scm_sdk::strata::objects::ExternalDynamicListsClient;
use serde_json::Value;

use crate::error::Error;
use crate::redact;
use crate::resource::{
    ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged, is_encrypted,
};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::shared::keep_only_given;
use crate::shared::settle::kept_secret;
use crate::tenant::Service;

/// The kinds that `scm` reads from a server of the customer, at an interval.
const WITH_INTERVAL: [&str; 5] = ["ip", "domain", "url", "imsi", "imei"];

pub(super) fn external_dynamic_lists() -> Resource<ExternalDynamicListsClient> {
    let kind = |name, pointer, heading| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.one_of("kind").required().only_if_there()
    };
    let only_shown = |name| Field::read_only(name).only_in_json();
    let resource = Resource::new(
        Names {
            name: "external-dynamic-lists",
            one: "external dynamic list",
            about: "External dynamic lists for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ExternalDynamicListsClient::new,
    )
    .short("edl")
    .fields([
        kind("predefined-ip", "/type/predefined_ip", "Predefined IP"),
        kind("predefined-url", "/type/predefined_url", "Predefined URL"),
        kind("ip", "/type/ip", "IP"),
        kind("domain", "/type/domain", "Domain"),
        kind("url", "/type/url", "URL"),
        kind("imsi", "/type/imsi", "IMSI"),
        kind("imei", "/type/imei", "IMEI"),
        only_shown("display-name"),
        only_shown("override-id"),
        only_shown("override-loc"),
        only_shown("override-type"),
    ])
    .secret_at(
        "/type/*/auth/password",
        WhenUnchanged::SendBackEncrypted(&["/type/*/url", "/type/*/certificate_profile"]),
    )
    .address_at("/type/*/url")
    // It goes back only to where it came from: it is the address.
    .secret_unless("/type/*/url", WhenUnchanged::SendBack, |settings, name| {
        let address = settings[name].as_str();
        !address.is_some_and(redact::has_key_in_path)
    })
    .settle(settle)
    .help_note(
        "The service refuses a list that signs in with a user name and a password and has no `certificate_profile` \
         beside its `auth`.",
    )
    .update_note(
        "Everything else comes from a file: use `replace` or `import`.",
    )
    .change_help(concat!(
        kept_secret!(),
        " A file with another `url`, another `certificate_profile` or another kind needs the password too. Null for `auth` says that the list is to \
         sign in no more, and a file for `replace` without `auth` is refused.\n\n",
        "If the list signs in and the service does not show that at all, scm cannot know: a change without `auth` in \
         the file can lose it.",
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}

/// The interval that a file has takes the place of the old one. A password goes only if the file says so.
fn settle(current: &mut Value, result: &mut Value, given: &Value) -> Result<(), Error> {
    for kind in WITH_INTERVAL {
        keep_only_given(&format!("/type/{kind}/recurring"), result, given);
    }
    if result == current {
        return Ok(());
    }
    let mut kinds = given["type"].as_object().into_iter().flatten();
    // An export has an empty one where the service shows that in place of the password. For a list that is there
    // already, the rule for its secrets asks for it.
    if current.is_null() && kinds.any(|(_, settings)| settings["auth"]["password"] == "") {
        return Err(Error::Operational(
            "`type.*.auth.password` is empty, as it can be in an export; put in the password, or leave out `auth` if \
             the list is not to sign in"
                .into(),
        ));
    }
    refuse_lost_password(current, result, given)?;
    for kind in WITH_INTERVAL {
        let settings = &result["type"][kind];
        let intervals = settings["recurring"].as_object();
        let count = intervals.map_or(0, |all| all.values().filter(|one| !one.is_null()).count());
        if !settings.is_null() && count != 1 {
            return Err(Error::Operational(format!(
                "`type.{kind}.recurring` needs exactly one of `five_minute`, `hourly`, `daily`, `weekly`, `monthly`"
            )));
        }
    }
    Ok(())
}

/// Also for another kind: the file then has to say in its settings how the list signs in, or null for the old kind.
fn refuse_lost_password(current: &Value, result: &Value, given: &Value) -> Result<(), Error> {
    let mut kinds = current["type"].as_object().into_iter().flatten();
    let Some((old, _)) = kinds.find(|(_, settings)| !settings["auth"].is_null()) else {
        return Ok(());
    };
    // The one that this list has goes back only in its encrypted form.
    let kept = result["type"][old]["auth"]["password"].as_str();
    if kept.is_some_and(is_encrypted) {
        return Ok(());
    }
    let given = &given["type"];
    let is_said = |settings: &Value| {
        settings.get("auth").is_some_and(Value::is_null) || settings["auth"]["password"].is_string()
    };
    if given.get(old).is_some_and(Value::is_null)
        || given
            .as_object()
            .is_some_and(|kinds| kinds.values().any(is_said))
    {
        return Ok(());
    }
    Err(Error::Operational(
        "this change would lose `type.*.auth.password`, a secret that the service does not give back or that the file \
         leaves out; use `import` or `replace` with a file that has it, or has null for `auth` if the list is to sign \
         in no more"
            .into(),
    ))
}
