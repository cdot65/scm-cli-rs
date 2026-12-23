//! `scm airs gateway`: the AI Gateway (DESIGN section 6). Its other resources come later.

mod admin_guardrails;
mod ai_providers;
mod api_keys;
mod audit_logs;
mod configs;
mod deployments;
mod egress_allowlist;
mod guardrail_checks;
mod guardrail_mcp_servers;
mod guardrails;
mod inference;
mod integration_models;
mod integration_settings;
mod integration_workspaces;
mod integrations;
mod item_lists;
mod limits;
mod mcp_integration_capabilities;
mod mcp_integrations;
mod mcp_server_connections;
mod mcp_server_users;
mod mcp_servers;
mod providers;
mod rate_limits;
mod secret_references;
mod telemetry;
mod telemetry_groups;
mod telemetry_logs;
mod telemetry_query;
mod usage_limit_entities;
mod usage_limits;
mod workspaces;

use scm_sdk::airs::gateway::AIGatewayClient;
use scm_sdk::data::FiniteNumber;
use scm_sdk::{Client, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use super::goes_on;
use crate::connection::under;
use crate::error::Error;
use crate::resource::{Area, More};
use crate::tenant::Service;

pub(crate) use workspaces::workspaces;

/// The host of both planes.
const HOST: Service = Service::Apps;

pub(super) fn area() -> Area {
    Area::new("gateway", "AI Gateway")
        .areas([telemetry::area(), inference::area()])
        .areas([audit_logs::area()])
        .resource(admin_guardrails::admin_guardrails())
        .resource(ai_providers::ai_providers())
        .resource(configs::configs())
        .resource(deployments::deployments())
        .resource(egress_allowlist::egress_allowlist())
        .resource(guardrail_checks::guardrail_checks())
        .resource(guardrails::guardrails())
        .resource(integrations::integrations())
        .resource(mcp_integrations::mcp_integrations())
        .resource(mcp_servers::mcp_servers())
        .resource(providers::providers())
        .resource(rate_limits::rate_limits())
        .resource(secret_references::secret_references())
        .resource(api_keys::service_api_keys())
        .resource(usage_limits::usage_limits())
        .resource(api_keys::user_api_keys())
        .resource(workspaces())
}

/// What the calls of the AI Gateway share. Its own clients cannot act in a workspace, so take each from here.
#[derive(Clone)]
struct Gateway {
    client: AIGatewayClient,
    /// Many bodies need it as `organisation_id`: set it in `.prepare_with`. The login fixes it, so it is that of
    /// every token of this client.
    tsg_id: String,
    /// What a list of the tenant's items is filtered by: the UUID of a workspace.
    listed_in: Option<String>,
}

impl Gateway {
    /// Every part is on the host of `client`, so the token goes nowhere else. That is so for IAM too, which the
    /// SDK wants to know and no command uses here.
    fn connect(client: Client) -> SdkResult<Self> {
        let tsg_id = client
            .oauth_context()
            .map(|login| login.tsg_id().to_owned());
        let endpoint = |path| Ok::<_, scm_sdk::Error>(under(&client, path)?.endpoint().clone());
        Ok(Self {
            tsg_id: tsg_id.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Configuration))?,
            client: AIGatewayClient::new(
                under(&client, "/ai_gw/v2")?,
                endpoint("/ai_gw/admin/v2")?,
                endpoint("/iam/v1")?,
            )?,
            listed_in: None,
        })
    }

    /// Acts in the workspace with this UUID, for `.workspace` of a resource that belongs to one. A body gets the
    /// UUID in `.prepare_with`, from `client.workspace_id()`.
    fn in_workspace(self, id: &str) -> SdkResult<Self> {
        Ok(Self {
            client: self.client.with_workspace(id)?,
            ..self
        })
    }

    /// Fails if what was read by its ID is not in the workspace that this acts in. `one` is what it is called.
    fn refuse_other_workspace(&self, one: &str, workspace_id: &str) -> Result<(), Error> {
        let chosen = self.client.workspace_id().unwrap_or_default();
        if workspace_id.eq_ignore_ascii_case(chosen) {
            return Ok(());
        }
        Err(Error::Operational(format!(
            "the {one} with that ID belongs to another workspace than the one given"
        )))
    }
}

/// Fails if an item works only from some addresses. A service showed that in `allowed_ips`, but no document has it, and
/// the SDK takes it in no change. Without it, the item could work from everywhere.
fn refuse_lost_addresses(one: &str, current: &Value) -> Result<(), Error> {
    let addresses = &current["allowed_ips"];
    if addresses.is_null() || *addresses == json!([]) {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "the {one} has `allowed_ips`, which scm cannot send back, so the change could take that limit away; change \
         it in Strata Cloud Manager"
    )))
}

/// How much more a list has that comes in one answer without pages, by what the service says of it.
fn counted(total: u64, received: usize, has_more: Option<bool>) -> More {
    let received = received as u64;
    if total < received {
        More::Passed
    } else if has_more == Some(true) && total == received {
        More::Yes
    } else {
        More::Total(total)
    }
}

/// The same for an answer that need not have a total, although the vendor documents one.
fn told(answer: &Value, received: usize) -> SdkResult<More> {
    let received = received as u64;
    let total = match &answer["total"] {
        Value::Null => None,
        total => {
            let total = total.as_u64();
            Some(total.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Decode))?)
        }
    };
    Ok(match total {
        Some(total) if total < received => More::Passed,
        Some(total) if total > received => More::Total(total),
        _ if answer["has_more"] == true => More::Yes,
        _ => More::No,
    })
}

/// The same for a page of a list whose pages are numbered from zero. `size` is what was asked for.
fn paged(
    total: FiniteNumber,
    has_more: bool,
    (page, size): (u64, u32),
    received: usize,
) -> SdkResult<More> {
    let most = page
        .saturating_mul(size.into())
        .saturating_add(received as u64);
    Ok(match goes_on(Some(total), 0, received)? {
        // It says that there are more than its own total.
        More::Total(total) if has_more && total <= most => More::AtLeast(Some(total)),
        more => more,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use scm_sdk::auth::{AuthContext, Authentication, OAuthProvider};
    use scm_sdk::transport::ReqwestTransport;
    use scm_sdk::{Endpoint, OriginPolicy, Session};

    use super::*;
    use crate::secret::Secret;

    /// Sends nothing: only what the parts are made of is looked at.
    fn gateway() -> Gateway {
        let host = Endpoint::parse("https://apps.example").unwrap();
        let context = AuthContext::new(host.clone(), "svc@example", 1, "1234567890").unwrap();
        let session = Session::new();
        let transport = Arc::new(ReqwestTransport::new().unwrap());
        let login = OAuthProvider::new(
            context,
            Secret::new("unit-secret-gateway").unwrap().to_sdk(),
            transport.clone(),
            Arc::new(OriginPolicy::new([host.clone()])),
            session.clone(),
        );
        let client = Client::builder(host)
            .authentication(Authentication::oauth(Arc::new(login.unwrap()), false))
            .transport(transport)
            .session(session);
        Gateway::connect(client.build().unwrap()).unwrap()
    }

    #[test]
    fn every_part_is_on_the_one_host_that_gets_the_token() {
        let gateway = gateway();
        assert_eq!(gateway.tsg_id, "1234567890");
        let data = gateway.client.client().endpoint().url().clone();
        let iam = gateway.client.iam_scopes();
        let iam = iam.client().endpoint().url().clone();
        assert_eq!(
            data.as_str().trim_end_matches('/'),
            "https://apps.example/ai_gw/v2"
        );
        assert_eq!(
            iam.as_str().trim_end_matches('/'),
            "https://apps.example/iam/v1"
        );
    }

    #[test]
    fn a_workspace_is_chosen_by_its_uuid_alone() {
        let id = "00000000-0000-4000-8000-000000000003";
        assert_eq!(gateway().client.workspace_id(), None);
        let chosen = gateway().in_workspace(id).unwrap();
        assert_eq!(chosen.client.workspace_id(), Some(id));
        assert_eq!(chosen.tsg_id, "1234567890");
        assert!(gateway().in_workspace("web").is_err());
    }
}
