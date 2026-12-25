use scm_sdk::prisma_access::mobile_agent::AgentVersionsClient;
use serde_json::json;

use crate::resource::{Identity, Names, Resource};
use crate::tenant::Service;

/// The service answers with plain texts. Nothing says whether they are all.
pub(super) fn agent_versions() -> Resource<AgentVersionsClient> {
    Resource::new(
        Names {
            name: "agent-versions",
            one: "agent version",
            about: "Versions of the GlobalProtect agent",
        },
        Identity::name("/version"),
        Service::Strata,
        AgentVersionsClient::new,
    )
    .list(async |client, _| {
        let versions = client.list(None).await?;
        Ok(versions
            .into_iter()
            .map(|version| json!({"version": version}))
            .collect())
    })
}
