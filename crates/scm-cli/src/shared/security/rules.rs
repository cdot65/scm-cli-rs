use scm_sdk::strata::Rulebase;
use scm_sdk::strata::security::SecurityRuleClient;
use serde_json::Value;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, move_call, rule_calls};
use crate::tenant::Service;

const ACTIONS: &[&str] = &[
    "allow",
    "deny",
    "drop",
    "reset-client",
    "reset-server",
    "reset-both",
];

/// What the vendor's specification has and the types of the SDK do not name in a change.
const UNTYPED: &[&str] = &[
    "/policy_type",
    "/enabled_devices",
    "/tenant_restrictions",
    "/negate_user",
    "/devices",
    "/log_settings",
    "/security_settings",
    "/block_web_application",
    "/block_url_category",
    "/allow_web_application",
    "/allow_url_category",
    "/default_profile_settings",
];

pub(super) const ORDER: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves \
                                one; the order decides which rule a firewall uses, and `move` changes it";

/// What a list says that the SDK cannot read, and what to do then.
pub(super) const OTHER_CAUSE: &str = "one known cause is a rule without an ID, such as one of the vendor's, which scm \
                                      cannot read here yet; look at it in the web interface; any other rule can still \
                                      be given by its name";

/// The help of `update`: what is said of the flags, and what holds for every kind of rule. A macro, because `concat!`
/// takes no constant.
macro_rules! update_note {
    ($flags:literal) => {
        concat!(
            $flags,
            " The last change wins: scm cannot notice that somebody else changed the rule in the meantime, and that \
             change can be lost."
        )
    };
}
pub(super) use update_note;

pub(super) const EXPORT_NOTE: &str = "The rules of one container and rulebase are not all that apply: those that the \
                                      container inherits apply as well, and in a folder or on a device those \
                                      of the other rulebase.";

pub(super) fn rules() -> Resource<(SecurityRuleClient, Rulebase)> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let in_file = |name| Field::only_in_file(name).only_if_there();
    let resource = Resource::new(
        Names {
            name: "rules",
            one: "security rule",
            about: "Security rules, which decide what traffic may pass",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((SecurityRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        Field::choice("action", ACTIONS, "What to do with the traffic")
            .file_takes_any()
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
        // The name of a user in a directory has commas.
        Field::texts(
            "source-user",
            "A user or a group that the traffic comes from, `any`, `pre-login`, `known-user` or `unknown`",
        ),
        names("source-hip", "A HIP profile of the source, or `any`").heading("Source HIP"),
        names("destination", "An address that the traffic goes to, or `any`"),
        Field::boolean(
            "negate-destination",
            "Whether it is for every address but those of `--destination`",
        ),
        names("destination-hip", "A HIP profile of the destination, or `any`")
            .heading("Destination HIP"),
        names("application", "An application, or `any`"),
        names("service", "A service, `application-default` or `any`"),
        names("category", "A URL category, or `any`"),
        names("profile-group", "A group of security profiles that check the traffic")
            .at("/profile_setting/group"),
        Field::text("schedule", "The schedule in which the rule applies"),
        Field::text("log-setting", "The log forwarding profile"),
        Field::boolean("log-start", "Whether the start of a session is logged"),
        Field::boolean("log-end", "Whether the end of a session is logged"),
        names("tag", "A tag of the rule"),
        in_file("policy-type").in_list(),
        in_file("enabled-devices"),
        in_file("tenant-restrictions"),
        // Only an internet rule has these.
        in_file("negate-user"),
        in_file("devices"),
        in_file("log-settings"),
        in_file("security-settings"),
        in_file("block-web-application").heading("Blocked web applications"),
        in_file("block-url-category").heading("Blocked URL categories"),
        in_file("allow-web-application").heading("Allowed web applications"),
        in_file("allow-url-category").heading("Allowed URL categories"),
        in_file("default-profile-settings"),
    ])
    .prepare(|body, _| {
        drop_odd_device(body);
        Ok(())
    })
    // `import` would refuse the whole file because of it.
    .settle_export(drop_odd_device)
    .help_note(
        "On 2026-12-26, `create`, `update`, `move` with `--before` and `--bottom`, `delete`, `export` and `import` \
         worked with one real tenant, for the rulebase pre of a snippet that no folder had. In a folder, \
         `create`, `delete`, `update` and `move` with `--before` worked, and changes of enabled rules that a firewall \
         had were delivered with the next push. `replace`, `move` with `--top` or `--after`, `move` with `--bottom` in \
         a folder, the rulebase post, a move past the places of snippets, and a rule that matches traffic were not \
         tried.",
    )
    .create_note(
        "The flags make an ordinary rule. For one, the vendor's documents ask for `--action`, `--from`, `--to`, \
         `--source`, `--source-user`, `--destination`, `--application`, `--service` and `--category`. An internet rule \
         has fields of its own and `policy_type: Internet`, and comes from a file.",
    )
    .update_note(update_note!(
        "Each flag for a list gives the whole list. No flag empties one, and that needs a file: use `replace` or \
         `import`. So do the fields that only an internet rule has."
    ))
    .export_note(
        "The rules of one container and rulebase are not the whole policy: those that the container inherits apply \
         as well, and in a folder or on a device those of the other rulebase.",
    );
    let resource = UNTYPED
        .iter()
        .fold(resource, |resource, pointer| resource.untyped(pointer));
    let resource = rule_calls!(resource, ContainerKind::ALL, cause: NO_ID, order: ORDER);
    move_call!(resource, "security rule")
}

/// The types of the SDK take a `device` that is no text in an answer, and not in a change. It names no device.
pub(super) fn drop_odd_device(rule: &mut Value) {
    if let Some(fields) = rule.as_object_mut()
        && fields
            .get("device")
            .is_some_and(|device| !device.is_string())
    {
        fields.remove("device");
    }
}
