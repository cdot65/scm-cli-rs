//! `scm airs gateway admin-guardrails`: the guardrails of the whole tenant, on the admin plane. They have the fields
//! and the rules of those of a workspace, in `guardrails.rs`, and calls of their own.

use scm_sdk::Result as SdkResult;
use scm_sdk::airs::gateway::models::{
    GatewayAdminGuardrailCreateRequest, GatewayAdminGuardrailListOptions,
    GatewayAdminGuardrailMcpMappingRequest, GatewayAdminGuardrailMcpSyncRequest,
    GatewayGuardrailUpdateRequest, GatewayMcpServerMapping,
};
use scm_sdk::data::{JsonValue, Optional};
use serde_json::Value;

use super::guardrail_mcp_servers::{Kind, typed, with_mcp_servers};
use super::guardrails::{described, export_note, lost_with, refuse_unreadable};
use super::item_lists::Holder;
use super::{Gateway, or_raw, paged, read_of};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::resource::{Failure, Field, FirstPage, Names, Resource};

const ONE: &str = "admin guardrail";
const NAME: &str = "admin-guardrails";
/// The most guardrails on one page.
const MOST: u32 = 1000;

pub(super) fn admin_guardrails() -> Resource<Gateway> {
    let resource = described(
        Names {
            name: NAME,
            one: ONE,
            about: "Guardrails of the whole tenant",
        },
        Field::only_in_file("workspace-id")
            .heading("Workspace ID")
            .only_on_create()
            .in_list(),
    )
    // The vendor documents neither for these, and the service has both for the guardrails of a workspace.
    .untyped("/version_id")
    .untyped("/object")
    // The SDK reads no list without a total, and a real tenant left some out elsewhere.
    .id_needs_no_list()
    .help_note(
        "These belong to the whole tenant and need a grant at the tenant's root. Those of one workspace are \
         `guardrails`, for which a grant on that workspace is enough. Nobody says whether one kind also shows up in \
         the list of the other; on the one tenant where scm looked, it did not.\n\n\
         `list` does not show `checks`, `actions` and the MCP servers; `get` does. `list --in-workspace` asks the \
         service for the guardrails of one workspace. Nobody says whether that leaves out those that are for every \
         workspace. The service can refuse this with HTTP 403 although it allows `list` alone; then look with \
         `guardrails list --workspace`.",
    )
    .create_note(
        "The new guardrail is for the whole tenant, unless the file has the ID of a workspace as `workspace_id`, which \
         cannot change later. A guardrail for models needs `checks` and `actions`, so it needs a file. \
         `guardrail-checks` shows what there is to check, and with which parameters. The vendor says that the \
         guardrails in the settings of the tenant check every request, and not that a new one is among them.",
    )
    .export_note(export_note!(
        " `workspace_id` in the file says for which workspace a new one is, and null or nothing that it is for the \
         whole tenant. That holds for a file of `guardrails` too, and nobody says whether scm would find the ones \
         that it came from here. So look at `--dry-run` first, or a second one could be created. The ID of a \
         workspace is another one in another tenant."
    ))
    .prepare_with(|_, body, current| {
        let schema = if current.is_some() {
            GatewayGuardrailUpdateRequest::SCHEMA
        } else {
            // It can have no `organisation_id`: that is a UUID, and the login only has the TSG ID.
            GatewayAdminGuardrailCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    });
    with_mcp_servers::<OfTenant>(with_calls(resource))
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .list_in_workspace(|gateway, id| {
            Ok(Gateway {
                listed_in: Some(id),
                ..gateway
            })
        })
        .list_by_page(FirstPage::Zero, MOST, async |gateway, query, page| {
            let workspace = gateway.listed_in.clone();
            let options = GatewayAdminGuardrailListOptions::builder()
                .current_page(Optional::Value(page.into()))
                .page_size(Optional::Value(query.size.into()))
                .workspace_id(workspace.map_or(Optional::Unset, Optional::Value))
                .build()?;
            let guardrails = gateway.client.admin_guardrails();
            let defaults = without_response_defaults()?;
            let answer = guardrails.list(&options, Some(&defaults)).await?;
            // The vendor does not document it. One that comes anyway still counts.
            let has_more = answer.extensions.get("has_more") == Some(&JsonValue::new(true.into()));
            let at = (page, query.size);
            let more = paged(answer.total, has_more, at, answer.data.len())?;
            Ok((answer.data, more))
        })
        .get_checked(async |gateway, id| {
            let guardrails = gateway.client.admin_guardrails();
            let answer = guardrails
                .get(&id, Some(&without_response_defaults()?))
                .await;
            let request = read_of("/guardrails", &[&id])?;
            let guardrail = or_raw(&gateway.admin(), answer, request).await?;
            refuse_unreadable(&guardrail)?;
            Ok::<_, Failure>(guardrail)
        })
        .create(async |gateway, body: GatewayAdminGuardrailCreateRequest| {
            let guardrails = gateway.client.admin_guardrails();
            let defaults = without_response_defaults()?;
            guardrails.create(&body, Some(&defaults)).await
        })
        .update(
            async |gateway, found, body: GatewayGuardrailUpdateRequest| {
                let guardrails = gateway.client.admin_guardrails();
                let defaults = without_response_defaults()?;
                guardrails.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| {
            let guardrails = gateway.client.admin_guardrails();
            guardrails.delete(&found.id, None).await
        })
        .delete_warning(async |_, found| {
            let users = match found.item["workspace_id"].as_str() {
                Some(id) => format!("configs of the workspace {id}"),
                None => "configs of every workspace of the tenant".into(),
            };
            Ok(Some(lost_with(&found.item, &users)))
        })
}

struct OfTenant;

impl Kind for OfTenant {
    const HOLDER: Holder = Holder {
        one: ONE,
        name: NAME,
        resource: admin_guardrails,
        is_in_workspace: false,
    };
    const ALL: &'static str = GatewayAdminGuardrailMcpSyncRequest::SCHEMA;
    const ONE: &'static str = GatewayAdminGuardrailMcpMappingRequest::SCHEMA;

    async fn mappings(gateway: &Gateway, id: &str) -> SdkResult<Vec<GatewayMcpServerMapping>> {
        let guardrails = gateway.client.admin_guardrails();
        let defaults = without_response_defaults()?;
        guardrails.get_mcp_servers(id, Some(&defaults)).await
    }

    async fn sync(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayAdminGuardrailMcpSyncRequest = typed(body)?;
        let guardrails = gateway.client.admin_guardrails();
        let defaults = without_response_defaults()?;
        let sent = guardrails.sync_mcp_servers(id, &body, Some(&defaults));
        sent.await.map(drop)
    }

    async fn set(gateway: &Gateway, id: &str, server: &str, mapping: Value) -> SdkResult<()> {
        let mapping: GatewayAdminGuardrailMcpMappingRequest = typed(mapping)?;
        let guardrails = gateway.client.admin_guardrails();
        let defaults = without_response_defaults()?;
        let sent = guardrails.upsert_mcp_server(id, server, &mapping, Some(&defaults));
        sent.await.map(drop)
    }
}
