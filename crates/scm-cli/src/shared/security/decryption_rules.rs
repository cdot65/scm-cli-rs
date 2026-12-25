use scm_sdk::strata::Rulebase;
use scm_sdk::strata::security::DecryptionRuleClient;
use serde_json::Value;

use super::rules::{EXPORT_NOTE, ORDER, drop_odd_device, update_note};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{move_call, rule_calls, with_cause};
use crate::tenant::Service;

/// The SDK has a text where the vendor's specification has an object with `certificates` (scm-sdk-rs 0.13.0).
const CAUSE: &str = "known causes are a rule for inbound inspection and a rule without an ID, such as one of the \
                     vendor's, which scm cannot read here yet; look at such a rule in the web interface; any other rule \
                     can still be given by its name";

/// It begins with what `NOT_TRIED` says.
const HELP: &str = "Nobody has tried this with a real tenant yet, neither to read nor to change something. scm cannot \
                    read a rule for inbound inspection yet: one of them makes the whole list an error. Look at those \
                    rules in the web interface.";

pub(super) fn decryption_rules() -> Resource<(DecryptionRuleClient, Rulebase)> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let kind = |name, pointer| {
        Field::only_in_file(name)
            .at(pointer)
            .one_of("type")
            .only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "decryption-rules",
            one: "decryption rule",
            about: "Decryption rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((DecryptionRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        Field::choice(
            "action",
            &["decrypt", "no-decrypt"],
            "What to do with the traffic",
        )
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
        names("service", "A service, or `any`"),
        names("category", "A URL category, or `any`"),
        Field::text("profile", "The decryption profile"),
        Field::text("log-setting", "The log forwarding profile"),
        Field::boolean("log-success", "Whether a decryption that worked is logged"),
        Field::boolean("log-fail", "Whether a decryption that failed is logged"),
        names("tag", "A tag of the rule"),
        kind("ssl-forward-proxy", "/type/ssl_forward_proxy").heading("SSL forward proxy"),
        kind("ssl-inbound-inspection", INBOUND).heading("SSL inbound inspection"),
        Field::only_in_file("enabled-devices").only_if_there(),
    ])
    .untyped("/enabled_devices")
    .prepare(|body, _| {
        drop_odd_device(body);
        refuse_inbound(body)
    })
    .settle_export(drop_odd_device)
    .help_note(HELP)
    .create_note(
        "The vendor's documents ask for `--action`, `--from`, `--to`, `--source`, `--source-user`, `--destination`, \
         `--service` and `--category`. The `type` comes from a file, such as `type: {ssl_forward_proxy: {}}`.",
    )
    .update_note(update_note!(
        "Each flag for a list gives the whole list. No flag empties one or sets the `type`, and that needs a file: \
         use `replace` or `import`."
    ))
    .export_note(EXPORT_NOTE);
    let resource = rule_calls!(resource, ContainerKind::ALL, cause: CAUSE, order: ORDER)
        .get_checked(async |(client, _), id| {
            let read = client.get(&id, None).await;
            read.map_err(|error| with_cause(error.into(), CAUSE))
        });
    move_call!(resource, "decryption rule")
}

const INBOUND: &str = "/type/ssl_inbound_inspection";

/// The SDK refuses it too, but does not say why.
fn refuse_inbound(body: &Value) -> Result<(), Error> {
    if body
        .pointer(INBOUND)
        .is_none_or(|certificate| certificate.is_null() || certificate.is_string())
    {
        return Ok(());
    }
    Err(Error::Operational(
        "`type.ssl_inbound_inspection`: the vendor's documents have an object there, which scm cannot send yet; set up \
         inbound inspection in the web interface"
            .into(),
    ))
}
