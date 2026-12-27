use scm_sdk::prisma_access::mobile_agent::ForwardingProfilesClient;
use scm_sdk::prisma_access::mobile_agent::models::forwarding_profiles::{
    ForwardingProfileGlobalProtectProxy, ForwardingProfilePacFile, ForwardingProfileZtnaAgent,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::with_id;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn forwarding_profiles() -> Resource<ForwardingProfilesClient> {
    let kind = |name| Field::only_in_file(name).one_of("kind").only_if_there();
    let resource = Resource::new(
        Names {
            name: "forwarding-profiles",
            one: "forwarding profile",
            about: "Forwarding profiles for mobile users",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ForwardingProfilesClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::choice(
            "definition-method",
            &["rules", "pac-file"],
            "Whether rules or a PAC file decide",
        )
        .in_list(),
        kind("pac-file").at("/type/pac_file").heading("PAC file"),
        kind("global-protect-proxy")
            .at("/type/global_protect_proxy")
            .heading("GlobalProtect proxy"),
        kind("ztna-agent")
            .at("/type/ztna_agent")
            .heading("ZTNA agent"),
    ])
    .help_note(
        "With one real tenant, the kinds `pac_file` and `global_protect_proxy` worked. It refused `ztna_agent` with \
         HTTP 400.",
    )
    .update_note(
        "The kind, with its rules, its block rule and `pac_upload`, comes from a file: use `replace` or `import`.",
    )
    .change_help(
        "The rules decide which traffic of mobile users goes through the tunnel. A file has the whole list of them, in \
         their order.",
    )
    .delete_help("Its rules decide which traffic of mobile users goes through the tunnel.")
    .prepare(check);
    with_id(changing_calls!(reading_calls!(resource))).delete_warning(async |_, _| {
        Ok(Some(
            "after which the agents that use it may send the traffic of mobile users another way than through the tunnel"
                .into(),
        ))
    })
}

/// If a kind does not have the form that the SDK knows, it takes it for an unknown one, and sends it.
fn check(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    fn fits<T: DeserializeOwned>(kind: &Value) -> bool {
        serde_json::from_value::<T>(kind.clone()).is_ok()
    }
    let kind = &body["type"];
    for (name, fits) in [
        (
            "pac_file",
            fits::<ForwardingProfilePacFile> as fn(&Value) -> bool,
        ),
        (
            "global_protect_proxy",
            fits::<ForwardingProfileGlobalProtectProxy>,
        ),
        ("ztna_agent", fits::<ForwardingProfileZtnaAgent>),
    ] {
        if !kind[name].is_null() && !fits(kind) {
            return Err(Error::Operational(format!(
                "`type.{name}` does not have the fields and types that the service takes"
            )));
        }
    }
    Ok(())
}
