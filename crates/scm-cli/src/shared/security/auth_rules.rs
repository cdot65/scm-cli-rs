use scm_sdk::strata::Rulebase;
use scm_sdk::strata::security::AuthenticationRuleClient;

use super::ONLY_LISTED;
use super::rules::{EXPORT_NOTE, ORDER, OTHER_CAUSE, drop_odd_device, update_note};
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{move_call, rule_calls};
use crate::tenant::Service;

pub(super) fn auth_rules() -> Resource<(AuthenticationRuleClient, Rulebase)> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let resource = Resource::new(
        Names {
            name: "auth-rules",
            one: "authentication rule",
            about: "Authentication rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((AuthenticationRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        Field::text(
            "authentication-enforcement",
            "The authentication profile that says how to sign in",
        )
        .in_list(),
        // `--timeout` is a common flag with another meaning. The vendor's documents and prisma-airs-cli do not agree on
        // the unit.
        Field::integer(
            "auth-timeout",
            "How long a sign-in counts, from 1 to 1440; nobody has checked in which unit",
        )
        .at("/timeout"),
        Field::boolean("disabled", "Whether the rule does nothing").in_list(),
        Field::text("description", "What it is for"),
        names("from", "A zone that the traffic comes from, or `any`"),
        names("to", "A zone that the traffic goes to, or `any`"),
        names("source", "An address that the traffic comes from, or `any`"),
        Field::boolean(
            "negate-source",
            "Whether it is for every address but those of `--source`",
        ),
        // The name of a user in a directory has commas.
        Field::texts("source-user", "A user or a group that the traffic comes from, or `any`"),
        names("source-hip", "A HIP profile of the source, or `any`").heading("Source HIP"),
        names("hip-profiles", "A HIP profile, in the field `hip_profiles`").heading("HIP profiles"),
        names("destination", "An address that the traffic goes to, or `any`"),
        Field::boolean(
            "negate-destination",
            "Whether it is for every address but those of `--destination`",
        ),
        names("destination-hip", "A HIP profile of the destination, or `any`")
            .heading("Destination HIP"),
        names("service", "A service, or `any`"),
        names("category", "A URL category, or `any`"),
        Field::text("log-setting", "The log forwarding profile"),
        Field::boolean(
            "log-authentication-timeout",
            "Whether it is logged that a sign-in no longer counts",
        ),
        Field::text("group-tag", "The tag by which rules are grouped"),
        names("tag", "A tag of the rule"),
        Field::only_in_file("enabled-devices").only_if_there(),
    ])
    .untyped("/enabled_devices")
    .prepare(|body, _| {
        drop_odd_device(body);
        Ok(())
    })
    .settle_export(drop_odd_device)
    .help_note(ONLY_LISTED)
    .create_note(
        "The vendor's documents ask for `--from`, `--to`, `--source`, `--destination` and `--service`.",
    )
    .update_note(update_note!(
        "Each flag for a list gives the whole list. No flag empties one, and that needs a file: use `replace` or \
         `import`."
    ))
    .export_note(EXPORT_NOTE);
    let resource = rule_calls!(resource, ContainerKind::ALL, cause: OTHER_CAUSE, order: ORDER);
    move_call!(resource, "authentication rule")
}
