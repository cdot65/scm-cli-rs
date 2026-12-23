//! `scm airs gateway`: the AI Gateway (DESIGN section 6). Its other resources come later.

mod ai_providers;
mod configs;
mod egress_allowlist;
mod inference;
mod integration_access;
mod integration_models;
mod integration_workspaces;
mod integrations;
mod providers;
mod telemetry;
mod telemetry_groups;
mod telemetry_logs;
mod telemetry_query;
mod workspaces;

use scm_sdk::airs::gateway::AIGatewayClient;
use scm_sdk::{Client, ErrorKind, Result as SdkResult};

use crate::connection::under;
use crate::resource::Area;
use crate::tenant::Service;

pub(crate) use workspaces::workspaces;

/// The host of both planes.
const HOST: Service = Service::Apps;

pub(super) fn area() -> Area {
    Area::new("gateway", "AI Gateway")
        .areas([telemetry::area(), inference::area()])
        .resource(ai_providers::ai_providers())
        .resource(configs::configs())
        .resource(egress_allowlist::egress_allowlist())
        .resource(integrations::integrations())
        .resource(providers::providers())
        .resource(workspaces())
}

/// What the calls of the AI Gateway share. Its own clients cannot act in a workspace, so take each from here.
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
