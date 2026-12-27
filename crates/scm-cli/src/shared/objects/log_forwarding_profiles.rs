use scm_sdk::strata::objects::LogForwardingProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

const NOT_CHECKED: &str = "A match names other profiles, such as HTTP and syslog profiles. scm does not check whether \
                           they are there: create or import them first. Put `send_to_panorama` in each match: the service \
                           sets it to true in a new one without it, and a change without it takes that away.";

/// `enhanced_application_logging`, and `quarantine` and `send_to_panorama` of a match, are in the SDK and not in the
/// vendor's specification. `send_snmptrap` and `send_email` of a match are only in the specification, and the SDK sends
/// them as they are.
pub(super) fn log_forwarding_profiles() -> Resource<LogForwardingProfileClient> {
    let resource = Resource::new(
        Names {
            name: "log-forwarding-profiles",
            one: "log forwarding profile",
            about: "Log forwarding profiles for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LogForwardingProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::only_in_file("match-list")
            .heading("Matches")
            .required(),
        Field::only_in_file("enhanced-application-logging").only_if_there(),
    ])
    .create_note(NOT_CHECKED)
    .change_help(NOT_CHECKED)
    .update_note(
        "The matches come from a file, which has the whole list: use `replace` or `import`.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
}
