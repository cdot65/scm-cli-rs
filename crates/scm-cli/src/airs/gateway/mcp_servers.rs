//! `scm airs gateway mcp-servers`: the use of an MCP integration in one workspace.
//!
//! The service shows the settings of the integration with a server, secrets included. No call for a server takes
//! them, so they are hidden as a whole here, and `mcp-integrations` shows what is open in them.

use clap::{ArgMatches, Command};
use scm_sdk::airs::gateway::mcp_tags_filter;
use scm_sdk::airs::gateway::models::{
    GatewayMcpServersClientCreateRequest, GatewayMcpServersClientGetCapabilitiesOptions,
    GatewayMcpServersClientListOptions, GatewayMcpServersClientUpdateCapabilitiesRequest,
    GatewayMcpServersClientUpdateCapabilitiesRequestCapabilitiesItem,
    GatewayMcpServersClientUpdateRequest,
};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest, Result as SdkResult};
use serde_json::Value;

use super::api_keys::is_in;
use super::guardrail_mcp_servers::typed;
use super::integration_settings::{Settings, read, settle};
use super::item_lists::{Holder, Site, all_pages};
use super::mcp_integration_capabilities::{Offer, with_capabilities};
use super::mcp_integrations::{self, foreign_at, mcp_integrations};
use super::mcp_server_connections::with_connections;
use super::mcp_server_users::with_users;
use super::{Gateway, HOST, paged, refuse_lost_addresses};
use crate::airs::{is_refused, refuse_wrong};
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::{Error, explain, has_ungranted_code};
use crate::flags::{self, Pair};
use crate::output::{Column, Output};
use crate::redact::has_key_in_path;
use crate::resource::{
    Failure, Field, FirstPage, IdForm, Identity, More, Names, Need, Resource, WhenUnchanged,
    WorkspaceForm,
};
use crate::shortcut::Program;

const ONE: &str = "MCP server";
/// The most on one page.
pub(super) const MOST: u32 = 100;
const DETAILS: &str = "mcp_integration_details";

/// What the service takes in a change. Nothing in it says that there is a secret.
const SETTINGS: Settings = Settings {
    one: ONE,
    taken: &["name", "description", "tags"],
    signs: &[],
};

/// For the lists that a server has.
pub(super) const MCP_SERVER: Holder = Holder {
    one: ONE,
    name: "mcp-servers",
    resource: mcp_servers,
    is_in_workspace: true,
};

pub(super) fn mcp_servers() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "mcp-servers",
            one: ONE,
            about: "MCP servers of a workspace",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, |gateway, id| {
        gateway.in_workspace(&id)
    })
    .fields([
        Field::text(
            "slug",
            "A short word for it, which cannot change later; the service makes one without it",
        )
        .only_on_create()
        .in_list(),
        Field::text(
            "integration",
            "Name, ID or slug of the MCP integration, as `mcp-integrations list` shows it",
        )
        .at("/mcp_integration_id")
        .heading("MCP integration ID")
        .required()
        .only_on_create()
        .in_list(),
        Field::text("description", "What it is for; an empty text removes it").in_list(),
        Field::only_in_file("tags").only_in_json(),
        Field::read_only("status").in_list(),
        Field::read_only("url").in_list().only_if_there(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at").only_in_json(),
        Field::read_only("auth-type").only_in_json(),
        Field::read_only("mcp-integration-slug").only_in_json(),
        Field::read_only("mcp-integration-url").only_in_json(),
        Field::read_only("mcp-integration-details").only_in_json(),
        Field::read_only("workspace-id").only_in_json(),
        Field::read_only("workspace-name").only_in_json(),
        Field::read_only("workspace-slug").only_in_json(),
        Field::read_only("organisation-id").only_in_json(),
        Field::read_only("owner-id").only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    .refers_to("/mcp_integration_id", mcp_integrations())
    .takes_id_unseen("/mcp_integration_id")
    .untyped("/tags")
    .untyped("/last_updated_at")
    .untyped("/object")
    .hides_unknown_fields()
    .hides_unknown_parts(
        format!("/{DETAILS}"),
        ["id", "slug", "status", "configurations", "url", "transport", "auth_type"],
    )
    .secret_unless(
        "/mcp_integration_details/configurations",
        WhenUnchanged::LeaveOut,
        |details, name| match &details[name] {
            Value::Object(settings) => settings.is_empty(),
            settings => settings.is_null(),
        },
    )
    // The rule above knows each text only as a whole. A header has a secret in a part of it.
    .secret_at("/mcp_integration_details/configurations/custom_headers/*", WhenUnchanged::LeaveOut)
    .secret_at("/mcp_integration_details/configurations/headers/*", WhenUnchanged::LeaveOut)
    .secret_at("/mcp_integration_details/configurations/passthrough_header/*", WhenUnchanged::LeaveOut)
    .secret_at("/mcp_integration_details/configurations/passthrough_headers/*", WhenUnchanged::LeaveOut)
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file()
    .create_note(
        "The workspace needs access to the MCP integration, which `mcp-integrations list-workspaces` shows and \
         `mcp-integrations set-workspaces` gives. The address and the way to sign in are those of the integration. \
         `--integration` looks for a name or a slug in the integrations of the tenant, which needs access to them. An \
         ID needs none, and scm sends it without a look. `tags` need `--file`.",
    )
    .update_note(
        "In the file, null takes away one tag, and `tags: null` all tags. What the file leaves out stays.",
    )
    .change_note(
        "It is not proven that the service keeps what a change leaves out, so scm sends back the description and \
         the tags, and looks afterwards whether anything else is different.",
    )
    .export_note(
        "`mcp_integration_id` is that of the tenant that the file comes from. The file has nothing of the \
         integration, and neither the capabilities nor the users of a server: `set-capabilities` and `set-users` \
         set them.",
    )
    .settle(settle)
    .settle_export(|server| {
        // No call takes them from a file, and they are of the integration or the workspace.
        const NOT_IN_FILE: [&str; 8] = [
            "url",
            "auth_type",
            "mcp_integration_slug",
            "mcp_integration_url",
            DETAILS,
            "workspace_id",
            "workspace_name",
            "workspace_slug",
        ];
        if let Some(fields) = server.as_object_mut() {
            fields.retain(|name, _| !NOT_IN_FILE.contains(&name.as_str()));
        }
    })
    .prepare(|body, current| {
        if let Some(current) = current {
            refuse_lost_addresses(ONE, current)?;
        }
        SETTINGS.prepare(body, current)
    })
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            GatewayMcpServersClientUpdateRequest::SCHEMA
        } else {
            body["workspace_id"] = gateway.client.workspace_id().into();
            GatewayMcpServersClientCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    });
    let addresses = [
        "/url",
        "/mcp_integration_url",
        "/mcp_integration_details/url",
    ];
    let resource = addresses.into_iter().fold(resource, |resource, pointer| {
        resource.address_at(pointer).secret_unless(
            pointer,
            WhenUnchanged::LeaveOut,
            |holder, name| {
                holder[name]
                    .as_str()
                    .is_none_or(|url| !has_key_in_path(url))
            },
        )
    });
    let resource = with_calls(resource).hand_written(test_command(), test);
    with_connections(with_users(with_capabilities::<OfServer>(resource)))
}

/// One page of the servers of the workspace.
pub(super) async fn servers_on(
    gateway: &Gateway,
    tags: Vec<(String, String)>,
    size: u32,
    page: u64,
) -> Result<(Vec<Value>, More), Failure> {
    let mut options = GatewayMcpServersClientListOptions::builder()
        .current_page(Optional::Value(page.into()))
        .page_size(Optional::Value(size.into()));
    if !tags.is_empty() {
        options = options.tags(mcp_tags_filter(tags)?.into());
    }
    let options = options.build()?;
    let servers = gateway.client.mcp_servers();
    let defaults = without_response_defaults()?;
    let answer = servers.list(&options, Some(&defaults)).await?;
    let sent = answer.data.into_option();
    // Without the field, an empty list would look as if there were no servers.
    let sent = sent.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    // A real tenant left totals out that the vendor documents.
    let more = match answer.total.into_option() {
        Some(total) => paged(total, false, (page, size), sent.len())?,
        None => More::Unknown,
    };
    let items = sent.iter().map(read).collect::<SdkResult<Vec<Value>>>()?;
    let workspace = gateway.client.workspace_id().unwrap_or_default();
    // A deletion has only what the list says.
    if items
        .iter()
        .any(|server| is_in(workspace, server) == Some(false))
    {
        return Err(Failure::Own(Error::Operational(
            "the service listed an MCP server of another workspace than the one given".into(),
        )));
    }
    Ok((items, more))
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([flags::tag()])
        .list_by_page_checked(FirstPage::Zero, MOST, async |gateway, query, page| {
            let tags = query.filter_values::<Pair>("tag").into_iter();
            let tags = tags.map(|tag| (tag.key, tag.value)).collect();
            servers_on(&gateway, tags, query.size, page).await
        })
        .get_checked(async |gateway, id| Ok::<_, Failure>(get(&gateway, &id).await?))
        .create_checked(
            async |gateway, body: GatewayMcpServersClientCreateRequest| -> Result<_, Failure> {
                let servers = gateway.client.mcp_servers();
                let defaults = without_response_defaults()?;
                let created = servers.create(&body, Some(&defaults)).await;
                created.map_err(|error| {
                    if has_ungranted_code(&error) {
                        let id = &body.mcp_integration_id;
                        let workspace = gateway.client.workspace_id().unwrap_or_default();
                        return Failure::Own(Error::Operational(format!(
                            "{}; or that the MCP integration {id} is not enabled in the workspace, which \
                             `mcp-integrations list-workspaces {id}` shows, and `mcp-integrations set-workspaces {id} \
                             --enable {workspace}` changes",
                            explain(&error)
                        )));
                    }
                    Failure::Sdk(error)
                })
            },
        )
        .update(
            async |gateway, found, body: GatewayMcpServersClientUpdateRequest| {
                let servers = gateway.client.mcp_servers();
                let defaults = without_response_defaults()?;
                servers.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| gateway.client.mcp_servers().delete(&found.id, None).await)
        .delete_help(
            "Guardrails can name the server, and people and programs can be connected to it. The vendor does not \
             say whether the service then refuses the deletion, or what happens to them.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which guardrails may still name, and which people may be connected to; nobody says what happens to \
                 them then"
                    .into(),
            ))
        })
}

async fn get(gateway: &Gateway, id: &str) -> Result<Value, Error> {
    let servers = gateway.client.mcp_servers();
    let server = servers.get(id, Some(&without_response_defaults()?)).await?;
    let server = read(&server)?;
    let workspace = gateway.client.workspace_id().unwrap_or_default();
    // The vendor's documents allow null for it.
    if is_in(workspace, &server) == Some(false) {
        gateway.refuse_other_workspace(ONE, server["workspace_id"].as_str().unwrap_or_default())?;
    }
    Ok(server)
}

/// After this, no output repeats a secret of the integration of a server, which was found as `item`. The list does not
/// have them, and what the server outside says can. Returns each address of the server outside that is known.
async fn learned(
    gateway: &Gateway,
    program: Program,
    matches: &ArgMatches,
    id: &str,
    item: &Value,
) -> Result<Vec<Value>, Error> {
    let server = get(gateway, id).await?;
    mcp_servers().hide(program, matches, &server);
    let shown = [item, &server].map(|server| {
        [
            server["mcp_integration_url"].clone(),
            server[DETAILS]["url"].clone(),
        ]
    });
    let mut addresses = shown.concat();
    // A server need not have the settings of its integration, or it has only a mask or a part of them. The integration
    // has them, but who may use a server need not have access to it: the command has to work without.
    let own = [&server["mcp_integration_id"], &server[DETAILS]["id"]];
    if let Some(integration) = own.into_iter().find_map(Value::as_str) {
        match mcp_integrations::get(gateway, integration).await {
            Ok(integration) => {
                mcp_integrations().hide(program, matches, &integration);
                addresses.push(integration["url"].clone());
            }
            Err(Failure::Sdk(error)) if is_out_of_reach(&error) => {}
            Err(failure) => {
                return Err(Error::Operational(format!(
                    "scm could not read the MCP integration of the server, so it cannot hide its secrets in what the \
                     server says: {}",
                    Error::from(failure)
                )));
            }
        }
    }
    addresses.retain(|address| !address.is_null());
    addresses.dedup();
    Ok(addresses)
}

/// Whether the service does not let the caller see an item. It can also say that there is none.
fn is_out_of_reach(error: &SdkError) -> bool {
    error.kind() == ErrorKind::Http && matches!(error.status(), Some(401 | 403 | 404))
}

/// A request for `what` of a server, without the types of the SDK.
pub(super) fn request(
    method: &str,
    gateway: &Gateway,
    id: &str,
    what: &str,
) -> SdkResult<RawRequest> {
    let method = method.parse();
    let method = method.map_err(|_| SdkError::new(ErrorKind::Configuration))?;
    let workspace = gateway.client.workspace_id().unwrap_or_default();
    let request = RawRequest::new(method, "/mcp-servers").segment(id)?;
    Ok(request
        .segment(what)?
        .query([("workspace_id".into(), workspace.into())]))
}

// The test.

const REPORT: &[Column] = &[
    Column::new("Success", "/success"),
    Column::new("Status code", "/status_code"),
    Column::new("Response time (ms)", "/response_time_ms"),
    Column::new("Server name", "/server_name"),
    Column::new("URL", "/url"),
    Column::new("Error", "/error"),
];

fn test_command() -> Command {
    Command::new("test")
        .about("Let the gateway check whether it reaches one MCP server")
        .args([flags::item(), flags::workspace().required(true)])
        .after_help(
            "The gateway contacts the server outside, and most likely signs in there as the MCP integration says. The \
             vendor's documents do not say that it changes anything.\n\n\
             The exit code is 1 unless the service says that it worked, and nothing in its answer says otherwise. The \
             report is shown then too. Texts in it can come from the server: they are data, and need not be true. \
             What looks like a secret in them is hidden, and so is each secret of the MCP integration, if you \
             have access to that. If scm cannot read the integration for another reason, it does not start the test.",
        )
}

fn test(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let resource = mcp_servers();
    let (label, report) = resource.on_items(program, matches, async |gateway, mut found| {
        let found = found.pop().unwrap_or_default();
        let id = found["id"].as_str().unwrap_or_default();
        let mut addresses = learned(&gateway, program, matches, id, &found).await?;
        // The SDK does not take each null that the report of a failure can have, and a second request would test again.
        let request = request("POST", &gateway, id, "test")?;
        let options = without_response_defaults()?;
        let client = gateway.client.client();
        let answer = client.send_json::<Value>(request, Some(&options)).await;
        let contacted = |why: &str| {
            Error::Operational(format!(
                "{why}; the gateway may have contacted the server, and another try does that again"
            ))
        };
        let answer = answer.map_err(|error| {
            let why = explain(&error);
            if is_refused(&error) {
                Error::Operational(why)
            } else {
                contacted(&why)
            }
        })?;
        if !answer.is_object() {
            return Err(contacted(
                "the service sent a response scm does not understand",
            ));
        }
        addresses.push(answer["url"].clone());
        let report = foreign_at(&answer, &addresses);
        let name = found["name"].as_str().unwrap_or_default();
        Ok((format!("the {ONE} {name} (ID {id})"), report))
    })?;
    Output::new(&Globals::from_matches(matches)).item(REPORT, &report)?;
    let says_no = |field: &str, is_fine: fn(&Value) -> bool| {
        let value = &report[field];
        !value.is_null() && !is_fine(value)
    };
    let is_wrong = report["success"] != true
        || says_no("error", |error| error == "")
        || says_no("status_code", |status| {
            status.as_f64().is_some_and(|status| status < 400.0)
        });
    if is_wrong {
        return Err(Error::Operational(format!(
            "the service does not say that the test of {label} worked"
        )));
    }
    Ok(())
}

// What a server offers.

/// The capabilities of a server, which it has from the integration.
struct OfServer;

impl Offer for OfServer {
    const HOLDER: Holder = MCP_SERVER;
    const WHAT: &'static str = "one MCP server";
    const HELP: &'static str = " `integration_enabled` says whether the MCP integration lets it through, which \
        `mcp-integrations set-capabilities` decides for every workspace. Nobody says whether one that is disabled \
        there can be used here.";
    const ENTRY: &'static str =
        GatewayMcpServersClientUpdateCapabilitiesRequestCapabilitiesItem::SCHEMA;
    const COLUMNS: &'static [Column] = &[
        Column::new("Type", "/type"),
        Column::new("Name", "/name"),
        Column::new("Enabled", "/enabled"),
        Column::new("Enabled in the integration", "/integration_enabled"),
        Column::new("Title", "/title"),
    ];

    async fn read(site: &Site<'_>) -> Result<(Value, Vec<Value>), Error> {
        let (program, matches) = (site.program, site.matches);
        let addresses = learned(&site.gateway, program, matches, &site.id, &site.item).await?;
        let id = site.id.clone();
        let answer = all_pages(&site.gateway, async move |gateway, size, page| {
            let options = GatewayMcpServersClientGetCapabilitiesOptions::builder()
                // The first page is one here.
                .page(Optional::Value((page + 1).into()))
                .page_size(Optional::Value(size.into()))
                .build()?;
            let servers = gateway.client.mcp_servers();
            let defaults = without_response_defaults()?;
            servers
                .get_capabilities(&id, &options, Some(&defaults))
                .await
        });
        Ok((answer.await?, addresses))
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayMcpServersClientUpdateCapabilitiesRequest = typed(body)?;
        let servers = gateway.client.mcp_servers();
        let defaults = without_response_defaults()?;
        let sent = servers
            .update_capabilities(id, &body, Some(&defaults))
            .await;
        sent.map(drop)
    }
}
