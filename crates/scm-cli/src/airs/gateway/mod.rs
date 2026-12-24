//! `scm airs gateway`: the AI Gateway (DESIGN section 6). Its other resources come later.

mod admin_guardrails;
mod ai_providers;
mod api_keys;
mod audit_logs;
mod auth_settings;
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
mod onboarding;
mod organisation;
mod plugins;
mod providers;
mod rate_limits;
mod secret_references;
mod sign_in;
mod telemetry;
mod telemetry_groups;
mod telemetry_logs;
mod telemetry_query;
mod usage_limit_entities;
mod usage_limits;
mod workspaces;

use scm_sdk::airs::gateway::AIGatewayClient;
use scm_sdk::data::FiniteNumber;
use scm_sdk::{Client, ErrorKind, RawRequest, Result as SdkResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::goes_on;
use crate::connection::{under, without_response_defaults};
use crate::error::Error;
use crate::resource::{Area, Failure, More};
use crate::tenant::Service;

pub(crate) use onboarding::{Chosen, Onboarding, Settled, Use, check_new, question};
pub(crate) use workspaces::workspaces;

/// The host of both planes.
const HOST: Service = Service::Apps;

pub(super) fn area() -> Area {
    Area::new("gateway", "AI Gateway")
        .areas([telemetry::area(), inference::area()])
        .areas([audit_logs::area()])
        .resource(admin_guardrails::admin_guardrails())
        .resource(ai_providers::ai_providers())
        .resource(auth_settings::auth_settings())
        .resource(configs::configs())
        .resource(deployments::deployments())
        .resource(egress_allowlist::egress_allowlist())
        .resource(guardrail_checks::guardrail_checks())
        .resource(guardrails::guardrails())
        .resource(integrations::integrations())
        .resource(mcp_integrations::mcp_integrations())
        .resource(mcp_servers::mcp_servers())
        .resource(organisation::organisation())
        .resource(plugins::plugins())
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

    /// A request that reads `path` and the segments after it in the workspace that this acts in, as the SDK does.
    fn read_in_workspace(&self, path: &'static str, segments: &[&str]) -> SdkResult<RawRequest> {
        let workspace = self.client.workspace_id();
        let workspace = workspace.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Configuration))?;
        let query = [("workspace_id".to_owned(), workspace.to_owned())];
        Ok(read_of(path, segments)?.query(query))
    }

    /// The client for a request of our own to the admin plane. Only some of the SDK's clients give theirs away.
    fn admin(&self) -> Client {
        self.client.organisations().client().clone()
    }

    /// A request that reads a page of the tenant's integrations, or of its MCP integrations, with these filters.
    fn read_page_of_integrations(
        &self,
        path: &'static str,
        (page, size): (u64, u32),
        kind: Option<String>,
        tags: Option<String>,
    ) -> RawRequest {
        let filters = [
            ("workspace_id", self.listed_in.clone()),
            ("type", kind),
            ("tags", tags),
        ];
        let filters = filters.into_iter();
        let filters = filters.filter_map(|(name, value)| Some((name.to_owned(), value?)));
        let place = [
            ("current_page".to_owned(), page.to_string()),
            ("page_size".to_owned(), size.to_string()),
        ];
        RawRequest::read(path).query(place.into_iter().chain(filters))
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

/// A request that reads `path` and the segments after it, for [`or_raw`] and [`or_with_nulls`].
fn read_of(path: &'static str, segments: &[&str]) -> SdkResult<RawRequest> {
    let mut segments = segments.iter();
    segments.try_fold(RawRequest::read(path), |request, segment| {
        request.segment(segment)
    })
}

/// The answer to a read, which `request` makes once more without the SDK's types if the SDK could not read it. The SDK
/// insists on fields that the service leaves out if nobody has set them. `client` has to be one of the plane that
/// `request` is for: the other one answers with HTTP 404.
async fn or_raw(
    client: &Client,
    answer: SdkResult<impl Serialize>,
    request: RawRequest,
) -> SdkResult<Value> {
    match answer {
        Ok(answer) => {
            serde_json::to_value(answer).map_err(|_| scm_sdk::Error::new(ErrorKind::Decode))
        }
        Err(error) if error.kind() == ErrorKind::Decode => {
            let options = without_response_defaults()?;
            client.send_json(request, Some(&options)).await
        }
        Err(error) => Err(error),
    }
}

/// The error for an answer that the SDK or [`or_raw`] took, and `scm` cannot. `field` is what does not fit.
fn does_not_fit(field: &str) -> Failure {
    Failure::Own(Error::Operational(format!(
        "the service sent a response scm does not understand: `{field}` is missing or not what scm expects"
    )))
}

/// The answer to a read, which `request` makes once more if the SDK could not read it only because of a null: it takes
/// some fields only as missing. The nulls stay in the answer.
async fn or_with_nulls<T: Serialize + DeserializeOwned>(
    client: &Client,
    answer: SdkResult<T>,
    request: RawRequest,
) -> SdkResult<Value> {
    let error = match answer {
        Err(error) if error.kind() == ErrorKind::Decode => error,
        Err(error) => return Err(error),
        Ok(answer) => {
            return serde_json::to_value(answer)
                .map_err(|_| scm_sdk::Error::new(ErrorKind::Decode));
        }
    };
    let options = without_response_defaults()?;
    let answer: Value = client.send_json(request, Some(&options)).await?;
    match serde_json::from_value::<T>(without_nulls(answer.clone())) {
        Ok(_) => Ok(answer),
        Err(_) => Err(error),
    }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields.into_iter().filter(|(_, value)| !value.is_null());
            fields
                .map(|(name, value)| (name, without_nulls(value)))
                .collect()
        }
        Value::Array(values) => values.into_iter().map(without_nulls).collect(),
        value => value,
    }
}

/// The answer to a request that changes something, unless it says that it failed.
fn refuse_failed_change(answer: impl Serialize) -> Result<Value, Failure> {
    let answer =
        serde_json::to_value(answer).map_err(|_| scm_sdk::Error::new(ErrorKind::Decode))?;
    if answer["success"] == false {
        let failed =
            "the service says that it failed, although its HTTP status is that of a success";
        return Err(Error::may_have_acted(failed).into());
    }
    Ok(answer)
}

/// Fails if an item works only from some addresses. A service showed that in `allowed_ips`, but no document has it, and
/// the SDK takes it in no change. Without it, the item could work from everywhere.
fn refuse_lost_addresses(one: &str, current: &Value) -> Result<(), Error> {
    let addresses = &current["allowed_ips"];
    if addresses.is_null() || *addresses == json!([]) {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "scm cannot send back the `allowed_ips` of the {one}, so the change could take that limit away; change \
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

/// The items of a page, its total and whether it says that there are more, read as [`or_raw`] does. Without the first two
/// it is no list, and the error of the SDK names a field.
async fn page_or_raw(
    client: &Client,
    answer: SdkResult<impl Serialize>,
    request: RawRequest,
) -> SdkResult<(Vec<Value>, FiniteNumber, bool)> {
    let error = answer.as_ref().err().cloned();
    let mut answer = or_raw(client, answer, request).await?;
    let has_more = answer["has_more"] == true;
    let total = serde_json::from_value(answer["total"].take()).ok();
    match (answer["data"].take(), total) {
        (Value::Array(items), Some(total)) => Ok((items, total, has_more)),
        _ => Err(error.unwrap_or_else(|| scm_sdk::Error::new(ErrorKind::Decode))),
    }
}

/// How much more a list has whose pages are numbered from zero. `size` is what was asked for.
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
