use scm_sdk::strata::security::WildfireAntivirusProfileClient;
use serde_json::Value;

use super::ONLY_LISTED;
use super::threats::refuse_incomplete;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the vendor's specification does not.
const CAUSE: &str = "known causes are a profile without an ID, such as one of the vendor's, or without `rules`, a rule \
                     without a `name` or a `direction`, one whose `application` or `file_type` is null, an entry in \
                     `mlav_exception` without a `name` or a `filename`, and one in `threat_exception` without a \
                     `name`, which scm cannot read here yet";

pub(super) fn wildfire_antivirus() -> Resource<WildfireAntivirusProfileClient> {
    // Only the SDK knows these, and only in answers.
    let overrides = |name, heading| Field::read_only(name).heading(heading).only_if_there();
    let resource = Resource::new(
        Names {
            name: "wildfire-antivirus",
            one: "WildFire antivirus profile",
            about: "Profiles for files that WildFire checks for malware",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        WildfireAntivirusProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::boolean(
            "packet-capture",
            "Whether the packets of what was found are kept",
        ),
        // For the SDK, and not in the specification.
        Field::only_in_file("rules").required(),
        Field::only_in_file("mlav-exception").heading("MLAV exceptions"),
        Field::only_in_file("threat-exception").heading("Threat exceptions"),
        overrides("override-id", "Override ID"),
        overrides("override-loc", "Override location"),
        overrides("override-type", "Override type"),
    ])
    .prepare(refuse_what_the_sdk_does)
    .help_note(ONLY_LISTED)
    .update_note(
        "The rules and both kinds of exception come from a file, which has each list as a whole: use `replace` or \
         `import`.",
    );
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
}

fn refuse_what_the_sdk_does(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    refuse_incomplete(body, "rules", &["name", "direction"])?;
    refuse_incomplete(body, "mlav_exception", &["name", "filename"])?;
    refuse_incomplete(body, "threat_exception", &["name"])
}
