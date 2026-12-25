use scm_sdk::prisma_access::mobile_agent::GlobalSettingsClient;

use super::{LAST_FOR_ALL, sort_regions};
use crate::resource::{Field, Names, Resource};
use crate::sase::deployment::refuse_empty;
use crate::tenant::Service;

const REGIONS: &str = "/manual_gateway/region";

pub(super) fn global_settings() -> Resource<GlobalSettingsClient, ()> {
    Resource::singleton(
        Names {
            name: "global-settings",
            one: "global settings",
            about: "Global settings for all mobile users of the tenant",
        },
        Service::Strata,
        GlobalSettingsClient::new,
    )
    .fields([
        Field::text(
            "agent-version",
            "The version of the agent for all mobile users, as `agent-versions list` shows it",
        ),
        Field::only_in_file("manual-gateway-regions")
            .at(REGIONS)
            .only_if_there(),
    ])
    .update_note(
        "The regions and locations of the manual gateways come from a file: use `replace` or `import`.",
    )
    .change_help(
        "They are for all mobile users of the tenant. scm does not look whether the version is one of \
         `agent-versions list`.",
    )
    .prepare(|body, _| refuse_empty(body))
    .get(async |client, ()| client.get(None).await)
    .replace(async |client, (), body| client.update(&body, None).await)
    // The vendor documents no body for the answer to a change.
    .answers_with_receipt()
    .settle_after(|before, result, now| {
        for item in [before, result, now] {
            sort_regions(item.pointer_mut(REGIONS));
        }
    })
    .done_note(LAST_FOR_ALL)
}
