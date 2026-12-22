//! `scm airs gateway workspaces`: the gateway's own view of the workspaces, which only shows them. It is
//! the one place with their slugs.

use clap::Arg;
use scm_sdk::airs::gateway::{
    AIGatewayPlane, AIGatewayWorkspaceGetOptions, AIGatewayWorkspaceListOptions,
    AIGatewayWorkspaceStatus, AIGatewayWorkspacesClient,
};
use scm_sdk::{Client, ErrorKind, Result as SdkResult};

use crate::connection::under;
use crate::resource::{Field, IdForm, Identity, More, Names, Resource};
use crate::tenant::Service;

/// The data plane shows what the service account may use, and the admin plane the whole tenant.
pub(crate) struct Workspaces {
    client: AIGatewayWorkspacesClient,
    plane: AIGatewayPlane,
}

impl Workspaces {
    fn new(client: Client) -> SdkResult<Self> {
        let admin = under(&client, "/ai_gw/admin/v2")?.endpoint().clone();
        let client = under(&client, "/ai_gw/v2")?;
        Ok(Self {
            client: AIGatewayWorkspacesClient::new(client, admin)?,
            plane: AIGatewayPlane::Data,
        })
    }
}

/// Where Strata Cloud Manager manages the workspaces, the gateway refuses to change them.
pub(crate) fn workspaces() -> Resource<Workspaces> {
    Resource::new(
        Names {
            name: "workspaces",
            one: "workspace",
            about: "Workspaces",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        Service::Apps,
        Workspaces::new,
    )
    .all_in_tenant(|client| {
        Ok(Workspaces {
            plane: AIGatewayPlane::Admin,
            ..client
        })
    })
    .fields([
        Field::read_only("slug").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("scope-name").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("is-default"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
    ])
    .filters([Arg::new("status")
        .long("status")
        .value_name("STATUS")
        .value_parser(["active", "archived"])
        .help("Show only workspaces with this status; without it, only active ones")])
    .list_with_total(async |client, query| {
        let mut options = AIGatewayWorkspaceListOptions::default();
        options.plane = client.plane;
        options.status = query.filter::<String>("status").map(|status| {
            // Clap accepts only the two.
            if status == "archived" {
                AIGatewayWorkspaceStatus::Archived
            } else {
                AIGatewayWorkspaceStatus::Active
            }
        });
        let answer = client.client.list(&options, None).await?;
        let total = answer.total.as_u64();
        let total = total.ok_or_else(|| scm_sdk::Error::new(ErrorKind::Decode))?;
        let has_more = answer.has_more.into_option() == Some(true);
        if has_more || total > answer.data.len() as u64 {
            return Ok((answer.data, More::Yes));
        }
        Ok((answer.data, More::Total(total)))
    })
    .list_leaves_out_fields()
    .finds_only(
        "active workspaces, and without `--all-in-tenant` only those that the service account may use",
    )
    .get(async |client, id| {
        let mut options = AIGatewayWorkspaceGetOptions::default();
        options.plane = client.plane;
        client.client.get(&id, &options, None).await
    })
}
