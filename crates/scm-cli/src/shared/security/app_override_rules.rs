use scm_sdk::strata::Rulebase;
use scm_sdk::strata::security::AppOverrideRuleClient;
use serde_json::Value;

use super::ONLY_LISTED;
use super::rules::{EXPORT_NOTE, ORDER, OTHER_CAUSE, drop_odd_device, update_note};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{move_call, rule_calls};
use crate::tenant::Service;

pub(super) fn app_override_rules() -> Resource<(AppOverrideRuleClient, Rulebase)> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let resource = Resource::new(
        Names {
            name: "app-override-rules",
            one: "application override rule",
            about: "Application override rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((AppOverrideRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        // The SDK needs these three for every change, and the vendor's specification only the name.
        Field::text("application", "The application that the traffic is taken for")
            .required()
            .in_list(),
        Field::text("port", "The port of the traffic, or a range such as `8000-8080`")
            .required()
            .in_list(),
        Field::choice("protocol", &["tcp", "udp"], "The protocol of the traffic")
            .file_takes_any()
            .required()
            .in_list(),
        Field::boolean("disabled", "Whether the rule does nothing").in_list(),
        Field::text("description", "What it is for"),
        names("from", "A zone that the traffic comes from, or `any`"),
        names("to", "A zone that the traffic goes to, or `any`"),
        names("source", "An address that the traffic comes from, or `any`"),
        Field::boolean(
            "negate-source",
            "Whether it is for every address but those of `--source`",
        ),
        names("destination", "An address that the traffic goes to, or `any`"),
        Field::boolean(
            "negate-destination",
            "Whether it is for every address but those of `--destination`",
        ),
        Field::text("group-tag", "The tag by which rules are grouped"),
        names("tag", "A tag of the rule"),
        Field::only_in_file("enabled-devices").only_if_there(),
    ])
    .untyped("/enabled_devices")
    .prepare(|body, _| {
        drop_odd_device(body);
        refuse_incomplete(body)
    })
    .settle_export(drop_odd_device)
    .help_note(ONLY_LISTED)
    .create_note(
        "scm needs `--application`, `--port` and `--protocol`, because it cannot send a rule without them.",
    )
    .update_note(update_note!(
        "Each flag for a list gives the whole list. No flag empties one, and that needs a file: use `replace` or \
         `import`."
    ))
    .export_note(EXPORT_NOTE);
    let resource = rule_calls!(resource, ContainerKind::ALL, cause: OTHER_CAUSE, order: ORDER);
    move_call!(resource, "application override rule")
}

/// The service may have a rule without them, says the SDK, and it then refuses every change without saying why.
fn refuse_incomplete(body: &Value) -> Result<(), Error> {
    let mut needed = ["application", "port", "protocol"].into_iter();
    needed
        .find(|name| !body[name].is_string())
        .map_or(Ok(()), |name| {
            let why = format!(
                "`{name}` is required: the rule has none, and scm cannot send it without one"
            );
            Err(Error::Operational(why))
        })
}
