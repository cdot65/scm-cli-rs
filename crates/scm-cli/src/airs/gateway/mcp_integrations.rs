//! `scm airs gateway mcp-integrations`: an MCP server outside that the gateway can reach, with what it takes to sign
//! in there, for the whole tenant. A workspace uses it through an MCP server of its own.

use clap::{Arg, Command};
use scm_sdk::airs::gateway::models::{
    GatewayMcpIntegrationsClientListOptions, GatewayMcpIntegrationsClientListOptionsType,
    McpIntegrationCreateRequest, McpIntegrationUpdateRequest,
    McpIntegrationWorkspacesBulkUpdateRequest,
    McpIntegrationWorkspacesBulkUpdateRequestGlobalWorkspaceAccess,
    McpIntegrationWorkspacesBulkUpdateRequestWorkspacesItem,
};
use scm_sdk::airs::gateway::{McpIntegrationWorkspacesOptions, mcp_tags_filter};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Value, json};

use super::integration_settings::{Settings, Sign, has_parts, is_empty, read, settle};
use super::integration_workspaces::{Access, GLOBAL, unreadable, with_workspaces};
use super::item_lists::{Holder, Site, is_unread_at, unread};
use super::mcp_integration_capabilities::{OfIntegration, with_capabilities};
use super::{Gateway, HOST, does_not_fit, or_raw, page_or_raw, read_of};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags::{self, Pair};
use crate::output::Column;
use crate::redact::{self, HIDDEN, has_key_in_path, keys_in_path, without_keys};
use crate::resource::{
    Failure, Field, FirstPage, Found, IdForm, Identity, Names, Resource, Shows, WhenUnchanged,
    hide_suspects_in_place,
};

const ONE: &str = "MCP integration";
const PATH: &str = "/mcp-integrations";
/// The most on one page.
const MOST: u32 = 1000;
/// The settings with headers: those that the gateway adds, and those that it passes on. The vendor's documents have
/// `custom_headers` and `passthrough_header`, and a real tenant the other two.
const HEADERS: [&str; 4] = [
    "custom_headers",
    "headers",
    "passthrough_header",
    "passthrough_headers",
];

/// The two names of the same headers.
const NAMES_OF_HEADERS: [[&str; 2]; 2] = [
    ["custom_headers", "headers"],
    ["passthrough_header", "passthrough_headers"],
];

/// What the service takes in a change, and what says that there is a secret in `configurations`.
const SETTINGS: Settings = Settings {
    one: ONE,
    taken: &[
        "name",
        "description",
        "configurations",
        "url",
        "auth_type",
        "transport",
        "secret_mappings",
        "tags",
    ],
    // The IDs come first, because they say best where the secret belongs.
    signs: &[
        Sign::of(
            "/configurations/oauth_client_credentials/client_id",
            None,
            "oauth_client_credentials/client_secret",
        ),
        Sign::of(
            "/configurations/external_auth_config/client_id",
            None,
            "external_auth_config/client_secret",
        ),
        Sign::of("/configurations/client_id", None, "client_secret"),
        Sign::of(
            "/configurations/oauth_client_id",
            None,
            "oauth_client_secret",
        ),
        Sign::of("/auth_type", Some("headers"), "custom_headers")
            .also_at(&["headers"])
            .or(&["passthrough_header", "passthrough_headers"])
            .also_for_new(),
        Sign::of(
            "/auth_type",
            Some("oauth_client_credentials"),
            "client_secret",
        )
        // A real tenant has the first one, in the clear.
        .also_at(&[
            "oauth_client_credentials/client_secret",
            "oauth_client_secret",
        ]),
    ],
};

/// For the lists that an integration has.
pub(super) const MCP_INTEGRATION: Holder = Holder {
    one: ONE,
    name: "mcp-integrations",
    resource: mcp_integrations,
    is_in_workspace: false,
};

pub(super) fn mcp_integrations() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "mcp-integrations",
            one: ONE,
            about: "MCP integrations",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::text("slug", "A short word for it, which cannot change later")
            .required()
            .only_on_create()
            .in_list(),
        Field::text(
            "url",
            "Address of the MCP server; one with a key in it belongs in a file",
        )
        .required()
        .in_list(),
        // No choice: the service reports values that the vendor's documents have only for an answer, and an export
        // with one has to come back.
        Field::text(
            "auth-type",
            "How the gateway signs in there: `none`, `headers` or `oauth_auto`",
        )
        .required()
        .in_list(),
        Field::text("transport", "How it talks to the server: `http` or `sse`")
            .required()
            .in_list(),
        Field::text("description", "What it is for; an empty text removes it").in_list(),
        Field::only_in_file("workspace-id").only_on_create(),
        Field::only_in_file("configurations").only_in_json(),
        Field::only_in_file("secret-mappings").only_in_json(),
        Field::only_in_file("tags").only_in_json(),
        Field::read_only("status").in_list(),
        Field::read_only("type").in_list(),
        Field::read_only("global-workspace-access").only_in_json(),
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("owner-id").only_in_json(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("workspaces-count").only_in_json(),
        Field::read_only("metadata").only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file()
    // The SDK has a map of texts, in which the sample of the check does not fit.
    .untyped("/tags")
    .create_note(
        "`none` and `oauth_auto` need no more than the flags. `headers` needs `--file` with \
         `configurations.custom_headers`, or with `secret_mappings`, which names secrets in a vault, and is refused \
         without either. With `workspace_id` in the file, the integration belongs to that workspace, and to the \
         whole tenant without it.",
    )
    .update_note(
        "In the file, null takes away one tag, one header or one setting, and `tags: null` all tags. What the file \
         leaves out stays, also in an empty object such as `tags: {}`.",
    )
    .change_note(
        "It is not proven that the service keeps what a change leaves out, so scm sends back all that it can read, \
         and refuses a change that could lose a secret which the service does not show.",
    )
    .export_note(
        "`workspace_id` and the IDs in `secret_mappings` are those of the tenant that the file comes from. The file \
         has neither the capabilities nor the workspaces that may use an integration: `set-capabilities` and \
         `set-workspaces` set them.",
    )
    .settle(|before, after, given| {
        refuse_null_beside_headers(after, given)?;
        settle(before, after, given)
    })
    .settle_after(|before, result, now| {
        for integration in [before, result, now] {
            without_empty_headers(integration);
        }
    })
    .prepare(|body, current| {
        SETTINGS.prepare(body, current)?;
        // The SDK takes no null for these two. If the service keeps what is left out, the look afterwards tells.
        let settings = body.get_mut("configurations").and_then(Value::as_object_mut);
        if let Some(settings) = settings {
            settings.retain(|name, value| {
                !value.is_null() || !["custom_headers", "passthrough_header"].contains(&name.as_str())
            });
        }
        Ok(())
    })
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            McpIntegrationUpdateRequest::SCHEMA
        } else {
            body["organisation_id"] = gateway.tsg_id.as_str().into();
            McpIntegrationCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    })
    .action(
        Command::new("show-metadata")
            .about("Show what an MCP server says about itself")
            .long_about(
                "Show what an MCP server says about itself, and when the gateway last asked it. Whoever runs the \
                 server chooses these texts, so do not take them for facts or instructions. What looks like a \
                 secret in them is hidden.",
            ),
        Shows::Other(METADATA),
        async |gateway, found, _| metadata(&gateway, &found).await,
    );
    let resource = with_secrets(with_calls(resource));
    with_workspaces::<ForMcp>(with_capabilities::<OfIntegration>(resource))
}

/// Fails if the file says with null that there are no headers, and the integration has some under the other name, of
/// which the file says nothing. They would stay, and the user would take them for gone.
fn refuse_null_beside_headers(after: &Value, given: &Value) -> Result<(), Error> {
    let (after, given) = (&after["configurations"], &given["configurations"]);
    for [one, other] in NAMES_OF_HEADERS {
        for (null, used) in [(one, other), (other, one)] {
            let is_null = given.get(null).is_some_and(Value::is_null);
            if is_null && is_empty(given.get(used)) && !is_empty(after.get(used)) {
                return Err(Error::Operational(format!(
                    "the file has null for `configurations.{null}`, but the integration has these headers in \
                     `configurations.{used}`, where they would stay; to take them away, give null for that"
                )));
            }
        }
    }
    Ok(())
}

/// No headers can be null, an empty object or a setting that is not there, and the service need not repeat the one that
/// it got.
fn without_empty_headers(integration: &mut Value) {
    let Some(settings) = integration.get_mut("configurations") else {
        return;
    };
    if let Some(fields) = settings.as_object_mut() {
        fields.retain(|name, value| {
            !HEADERS.contains(&name.as_str()) || !(value.is_null() || *value == json!({}))
        });
        if fields.is_empty() {
            *settings = Value::Null;
        }
    }
}

/// What was read, with the texts of the server cleaned.
fn known(integration: &impl Serialize) -> SdkResult<Value> {
    let mut item = read(integration)?;
    if let Some(metadata) = item.get("metadata") {
        item["metadata"] = foreign(metadata, &item["url"]);
    }
    Ok(item)
}

pub(super) async fn get(gateway: &Gateway, id: &str) -> Result<Value, Failure> {
    let integrations = gateway.client.mcp_integrations();
    let defaults = without_response_defaults()?;
    let answer = integrations.get(id, Some(&defaults)).await;
    let integration = known(&or_raw(&gateway.admin(), answer, read_of(PATH, &[id])?).await?)?;
    // Nobody could find a secret in anything else, and what an MCP server says may repeat one.
    let settings = &integration["configurations"];
    if !(settings.is_null() || settings.is_object() || settings.is_string()) {
        return Err(does_not_fit("configurations"));
    }
    Ok(integration)
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([
            flags::tag(),
            Arg::new("type")
                .long("type")
                .value_name("TYPE")
                .value_parser(["workspace", "organisation"])
                .help("Show only those that belong to one workspace, or to the whole tenant"),
        ])
        .list_in_workspace(|gateway, id| {
            Ok(Gateway {
                listed_in: Some(id),
                ..gateway
            })
        })
        .list_by_page(FirstPage::Zero, MOST, async |gateway, query, page| {
            let mut options = GatewayMcpIntegrationsClientListOptions::builder()
                .current_page(Optional::Value(page.into()))
                .page_size(Optional::Value(query.size.into()));
            if let Some(workspace) = &gateway.listed_in {
                options = options.workspace_id(workspace.clone().into());
            }
            if let Some(kind) = query.filter::<String>("type") {
                options = options.r#type(Optional::Value(match &*kind {
                    "workspace" => GatewayMcpIntegrationsClientListOptionsType::Workspace,
                    _ => GatewayMcpIntegrationsClientListOptionsType::Organisation,
                }));
            }
            let tags = query.filter_values::<Pair>("tag").into_iter();
            let tags: Vec<_> = tags.map(|tag| (tag.key, tag.value)).collect();
            let tags = (!tags.is_empty()).then(|| mcp_tags_filter(tags)).transpose()?;
            if let Some(tags) = &tags {
                options = options.tags(tags.clone().into());
            }
            let options = options.build()?;
            let integrations = gateway.client.mcp_integrations();
            let defaults = without_response_defaults()?;
            let answer = integrations
                .list_with_options(&options, Some(&defaults))
                .await;
            let at = (page, query.size);
            let kind = query.filter::<String>("type");
            let request = gateway.read_page_of_integrations(PATH, at, kind, tags);
            let page = page_or_raw(&gateway.admin(), answer, request).await?;
            let (items, total, _) = page;
            let more = goes_on(Some(total), 0, items.len())?;
            Ok((items.iter().map(known).collect::<SdkResult<Vec<Value>>>()?, more))
        })
        // The service has it as a text there, and as an object only in the answer to `get`.
        .not_in_list("/configurations")
        .get_checked(async |gateway, id| get(&gateway, &id).await)
        .create(async |gateway, body: McpIntegrationCreateRequest| {
            let integrations = gateway.client.mcp_integrations();
            let defaults = without_response_defaults()?;
            integrations.create(&body, Some(&defaults)).await
        })
        .update(async |gateway, found, body: McpIntegrationUpdateRequest| {
            let integrations = gateway.client.mcp_integrations();
            let defaults = without_response_defaults()?;
            integrations.update(&found.id, &body, Some(&defaults)).await
        })
        .delete(async |gateway, found| {
            let integrations = gateway.client.mcp_integrations();
            integrations.delete(&found.id, None).await
        })
        .delete_help(
            "MCP servers of workspaces may still use the integration. The vendor does not say whether the service \
             then refuses the deletion, or what happens to them.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which MCP servers of workspaces may still use; nobody says what happens to them then"
                    .into(),
            ))
        })
}

/// The objects in which a real tenant has the settings for signing in. No document has them.
const SIGN_INS: [&str; 2] = ["oauth_client_credentials", "external_auth_config"];

/// Whether this setting for signing in is no secret: a name or an address that has nothing to hide.
fn is_open(settings: &Value, name: &str) -> bool {
    const ADDRESSES: [&str; 4] = [
        "authorization_endpoint",
        "issuer",
        "jwks_uri",
        "token_endpoint",
    ];
    settings[name].as_str().is_some_and(|text| {
        let is_plain = || redact::address(text) == text && !has_key_in_path(text);
        name == "client_id" || (ADDRESSES.contains(&name) && is_plain())
    })
}

fn with_secrets(resource: Resource<Gateway>) -> Resource<Gateway> {
    /// A real value goes back. Nobody knows what becomes of one that is left out.
    const KEEP: WhenUnchanged = WhenUnchanged::SendBack;
    let named = [
        "/configurations/client_secret",
        "/configurations/oauth_client_secret",
        "/configurations/custom_headers/*",
        "/configurations/headers/*",
        "/configurations/passthrough_header/*",
        "/configurations/passthrough_headers/*",
    ];
    let resource = named.into_iter().fold(resource, |resource, pointer| {
        resource.secret_at(pointer, KEEP)
    });
    resource
        .address_at("/url")
        .secret_unless("/url", KEEP, |item, name| {
            item[name].as_str().is_none_or(|url| !has_key_in_path(url))
        })
        // Nobody can look into a text.
        .secret_unless("/configurations", KEEP, |item, name| item[name].is_object())
        // The vendor documents only the headers, and real tenants have more.
        .secret_unless(
            "/configurations/*",
            KEEP,
            |configurations, name| match name {
                "client_id" | "oauth_client_id" => !has_parts(&configurations[name]),
                name => {
                    let has_known_parts = HEADERS.contains(&name) || SIGN_INS.contains(&name);
                    has_known_parts && configurations[name].is_object()
                }
            },
        )
        .secret_unless("/configurations/oauth_client_credentials/*", KEEP, is_open)
        .secret_unless("/configurations/external_auth_config/*", KEEP, is_open)
        // Only what the service has masked.
        .secret_unless("/configurations/**", KEEP, |_, _| true)
        // Its name in the vault.
        .public_at("/secret_mappings/*/secret_key")
}

/// What an MCP server says about itself, or about what it offers, without what looks like a secret. A name stays as
/// it is: it says which one is meant. Whoever runs the server chooses these texts, so nothing in them is hidden
/// anywhere else because of them. `url` is the address of the server, and what looks like a key in its path is
/// hidden here too.
pub(super) fn foreign(item: &Value, url: &Value) -> Value {
    const NAMES: [&str; 4] = ["name", "type", "server_name", "server_version"];
    fn clean(value: &mut Value, url: &str) {
        match value {
            Value::String(text) => {
                let mut left = redact::addresses_in_place(text);
                for key in keys_in_path(url) {
                    left = left.replace(key, HIDDEN);
                }
                *text = without_keys(&left);
            }
            Value::Array(values) => values.iter_mut().for_each(|value| clean(value, url)),
            Value::Object(fields) => fields.values_mut().for_each(|value| clean(value, url)),
            _ => {}
        }
    }
    let url = url.as_str().unwrap_or_default();
    let mut item = hide_suspects_in_place(item);
    let fields = item.as_object_mut().into_iter().flatten();
    let texts = fields.filter(|(name, _)| !NAMES.contains(&name.as_str()));
    texts.for_each(|(_, value)| clean(value, url));
    item
}

/// The same with each of several addresses.
pub(super) fn foreign_at(item: &Value, urls: &[Value]) -> Value {
    urls.iter()
        .fold(foreign(item, &Value::Null), |item, url| foreign(&item, url))
}

const METADATA: &[Column] = &[
    Column::new("Server name", "/server_name"),
    Column::new("Server version", "/server_version"),
    Column::new("Title", "/title"),
    Column::new("Description", "/description"),
    Column::new("Website", "/website_url"),
    Column::new("Protocol version", "/protocol_version"),
    Column::new("Capabilities", "/capability_flags"),
    Column::new("Instructions", "/instructions"),
    Column::new("Sync status", "/sync_status"),
    Column::new("Last synced", "/last_synced_at"),
    Column::new("Sync error", "/sync_error"),
];

async fn metadata(gateway: &Gateway, found: &Found) -> Result<Value, Error> {
    let integrations = gateway.client.mcp_integrations();
    let defaults = without_response_defaults()?;
    let answer = integrations.get_metadata(&found.id, Some(&defaults)).await;
    let answer = answer.map_err(|error| {
        // The vendor's documents allow null for each, and the SDK does not.
        let fields = [
            "server_name",
            "server_version",
            "capability_flags",
            "sync_status",
        ];
        let missing = fields.into_iter().find(|name| is_unread_at(&error, name));
        missing.map_or_else(
            || Error::from(error),
            |name| {
                Error::Operational(format!(
                    "the service does not say what the `{name}` of the server is, most likely because the gateway has \
                     not reached the server yet, and scm cannot read its answer then; `list --output json` may show \
                     more under `metadata`"
                ))
            },
        )
    })?;
    let answer = serde_json::to_value(answer).map_err(|_| unreadable())?;
    Ok(foreign(&answer, &found.item["url"]))
}

/// The workspaces that may use an MCP integration. The vendor documents no limits for them.
struct ForMcp;

impl Access for ForMcp {
    const HOLDER: Holder = MCP_INTEGRATION;
    const FIELDS: &'static [&'static str] = &["enabled"];
    const COLUMNS: &'static [Column] = &[
        Column::new("Global access", "/global_workspace_access/enabled"),
        Column::new("Workspaces", "/total"),
    ];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("Workspace ID", "/id"),
        Column::new("Enabled", "/enabled"),
        Column::new("Status", "/status"),
    ];
    const BINDING: &'static str = McpIntegrationWorkspacesBulkUpdateRequestWorkspacesItem::SCHEMA;
    const GLOBAL_ACCESS: &'static str =
        McpIntegrationWorkspacesBulkUpdateRequestGlobalWorkspaceAccess::SCHEMA;
    const MAKES_PROVIDER: bool = false;
    const HELP_OF_SET: &'static str = "Only the workspaces that are named change. Every other keeps its access, \
        unless `--remove-others` is given. Global access stays as it is too, unless it is named.\n\n\
        The file is YAML or JSON in the form of what `list-workspaces --output json` shows, with `workspaces`, \
        `global_workspace_access` or both. The `id` can also be the name or the slug of a workspace.\n\n\
        Global access that nobody has set stays out of the request, unless it is named here. Nobody knows yet \
        whether the service then sets it by itself. If it turns it off, a message says so, and anything else is an \
        error.\n\n\
        This asks first if a workspace that is enabled gets disabled or removed, or if global access is turned off. \
        Nobody says what becomes of the MCP servers that such a workspace has. Before it sends anything, it looks \
        whether somebody else made a change, and afterwards whether all is as it should be.";

    async fn read(site: &Site<'_>) -> Result<Value, Error> {
        let integrations = site.gateway.client.mcp_integrations();
        let defaults = without_response_defaults()?;
        let options = McpIntegrationWorkspacesOptions::default();
        let answer = integrations.get_workspaces(&site.id, &options, Some(&defaults));
        let answer = answer.await.map_err(|error| unread(&error))?;
        let mut answer = serde_json::to_value(answer).map_err(|_| unreadable())?;
        // The vendor documents two forms of the answer.
        if let Some(fields) = answer.as_object_mut()
            && !fields.contains_key("workspaces")
            && let Some(entries) = fields.remove("data")
        {
            fields.insert("workspaces".into(), entries);
        }
        if !answer["workspaces"].is_array() {
            return Err(Error::Operational(
                "the service sent no list of workspaces, so scm does not know which ones may use the integration"
                    .into(),
            ));
        }
        if answer.get(GLOBAL).is_none() {
            let whole = integrations.get(&site.id, Some(&defaults)).await;
            let request = read_of(PATH, &[&site.id]).map_err(|error| unread(&error))?;
            // The SDK insists on the field here.
            let whole = or_raw(&site.gateway.admin(), whole, request).await;
            let whole = whole.map_err(|error| unread(&error))?;
            if let Some(global) = whole.get(GLOBAL) {
                if !(global.is_null() || global.is_object()) {
                    return Err(unreadable());
                }
                answer[GLOBAL] = global.clone();
            }
        }
        Ok(answer)
    }

    async fn send(gateway: &Gateway, id: &str, mut body: Value) -> SdkResult<()> {
        if body.get("workspaces").is_none() {
            // The vendor's documents want the field, also when only global access changes.
            body["workspaces"] = json!([]);
        }
        let body: McpIntegrationWorkspacesBulkUpdateRequest =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let integrations = gateway.client.mcp_integrations();
        let defaults = without_response_defaults()?;
        let sent = integrations
            .set_workspaces(id, &body, Some(&defaults))
            .await;
        sent.map(drop)
    }
}
