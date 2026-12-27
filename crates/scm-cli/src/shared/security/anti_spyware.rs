use scm_sdk::strata::security::AntiSpywareProfileClient;
use scm_sdk::strata::security::models::anti_spyware_profiles::AntiSpywareProfileUpdateModel;
use serde_json::Value;

use super::threats::{entries, refuse_incomplete, refuse_unclear_actions, threats_tried};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the vendor's specification does not.
const CAUSE: &str = "known causes are a profile without an ID, such as one of the vendor's, a rule without a `name`, a \
                     `severity` or a `category`, a threat exception without a `name` or a `packet_capture`, an entry \
                     in `exempt_ip` or `mica_engine_spyware_enabled` without a `name`, and an `inline_policy_action` \
                     that is null, which scm cannot read here yet";

/// What a real tenant said on 2026-12-26 (issue 270).
const TRIED: &str = concat!(
    threats_tried!(),
    " It took a change without the container, which is what scm sends now. It also refuses an empty list \
     of `rules` in a change, and a threat exception with the action `default`."
);

pub(super) fn anti_spyware() -> Resource<AntiSpywareProfileClient> {
    let resource = Resource::new(
        Names {
            name: "anti-spyware",
            one: "anti-spyware profile",
            about: "Profiles for traffic of spyware",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AntiSpywareProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::boolean(
            "cloud-inline-analysis",
            "Whether the cloud analyzes traffic while it passes",
        ),
        Field::texts(
            "inline-exception-edl-url",
            "An external dynamic list of URLs that this analysis leaves out",
        )
        .without_commas()
        .heading("Inline exception EDL URLs"),
        Field::texts(
            "inline-exception-ip-address",
            "An IP address that this analysis leaves out",
        )
        .without_commas()
        .heading("Inline exception IP addresses"),
        Field::only_in_file("mica-engine-spyware-enabled").heading("MICA engines"),
        Field::only_in_file("rules"),
        Field::only_in_file("threat-exception").heading("Threat exceptions"),
    ])
    // Nobody says whether it is the name of a list or its address.
    .address_or_name_at("/inline_exception_edl_url/*")
    .prepare(refuse_what_the_sdk_does)
    .settle(|before, _, given| refuse_unclear_actions(before, given))
    .help_note(TRIED)
    .create_note("Without a file, it has no rules.")
    .update_note(
        "The rules, the threat exceptions and `mica_engine_spyware_enabled` come from a file, which has each list as \
         a whole: use `replace` or `import`.",
    );
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    let resource = resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    });
    changing_calls!(resource, change_without_container: AntiSpywareProfileUpdateModel)
}

fn refuse_what_the_sdk_does(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    refuse_incomplete(body, "rules", &["name", "severity", "category"])?;
    refuse_incomplete(body, "threat_exception", &["name", "packet_capture"])?;
    refuse_incomplete(body, "mica_engine_spyware_enabled", &["name"])?;
    entries(body, "threat_exception")
        .try_for_each(|exception| refuse_incomplete(exception, "exempt_ip", &["name"]))
}
