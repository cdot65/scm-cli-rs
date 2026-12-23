//! `list-mcp-servers`, `sync-mcp-servers` and `set-mcp-server` of `scm airs gateway guardrails` and
//! `admin-guardrails`: at which MCP servers a guardrail looks.
//!
//! The service does not say how many there are, and what a request leaves out gets a default. So a request always has
//! both fields of a mapping.

use std::marker::PhantomData;
use std::path::PathBuf;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::gateway::models::{
    GatewayBulkSyncMcpServerMappingsRequest, GatewayMcpServerListItem, GatewayMcpServerMapping,
    GatewayMcpServersClientListOptions, GatewayUpsertMcpServerMappingRequest,
};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::guardrails::{FOR_MCP, guardrails};
use super::item_lists::{
    self, Change, Entry, Holder, List, Plan, Site, State, Step, about, settable, unread,
};
use super::{Gateway, HOST};
use crate::airs::{refuse_wrong, whole};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{
    Field, FirstPage, IdForm, Identity, More, Names, Need, Resource, WorkspaceForm, hide_suspects,
    read_by_page, read_definitions,
};
use crate::shortcut::Program;

const SERVERS: &str = "mcp_servers";
const ID: &str = "mcp_server_id";
const RUN_ON: &str = "run_on";
const TOOLS: &str = "capability_ids";
/// What a request calls them.
const SENT_TOOLS: &str = "mcp_integration_capability_ids";
const FIELDS: &[&str] = &[RUN_ON, TOOLS];
/// The most servers on one page.
const MOST: u32 = 100;

const ONLY_IDS: &str = "An MCP server belongs to a workspace, and a guardrail of the whole tenant does not say which \
                        one to look in, so only the ID of a server works here.";

/// One of the two kinds of guardrail: that of a workspace, or that of the whole tenant. Their calls have types of
/// their own, with the same fields.
pub(super) trait Kind: 'static {
    const HOLDER: Holder;
    /// What a request for all mappings is, and one for a single one.
    const ALL: &'static str;
    const ONE: &'static str;

    async fn mappings(gateway: &Gateway, id: &str) -> SdkResult<Vec<GatewayMcpServerMapping>>;

    async fn sync(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()>;

    async fn set(gateway: &Gateway, id: &str, server: &str, mapping: Value) -> SdkResult<()>;
}

pub(super) struct OfWorkspace;

impl Kind for OfWorkspace {
    const HOLDER: Holder = Holder {
        one: "guardrail",
        name: "guardrails",
        resource: guardrails,
        is_in_workspace: true,
    };
    const ALL: &'static str = GatewayBulkSyncMcpServerMappingsRequest::SCHEMA;
    const ONE: &'static str = GatewayUpsertMcpServerMappingRequest::SCHEMA;

    async fn mappings(gateway: &Gateway, id: &str) -> SdkResult<Vec<GatewayMcpServerMapping>> {
        let guardrails = gateway.client.guardrails();
        let defaults = without_response_defaults()?;
        guardrails.get_mcp_servers(id, Some(&defaults)).await
    }

    async fn sync(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayBulkSyncMcpServerMappingsRequest = typed(body)?;
        let guardrails = gateway.client.guardrails();
        let defaults = without_response_defaults()?;
        let sent = guardrails.sync_mcp_servers(id, &body, Some(&defaults));
        sent.await.map(drop)
    }

    async fn set(gateway: &Gateway, id: &str, server: &str, mapping: Value) -> SdkResult<()> {
        let mapping: GatewayUpsertMcpServerMappingRequest = typed(mapping)?;
        let guardrails = gateway.client.guardrails();
        let defaults = without_response_defaults()?;
        let sent = guardrails.upsert_mcp_server(id, server, &mapping, Some(&defaults));
        sent.await.map(drop)
    }
}

pub(super) fn with_mcp_servers<K: Kind>(resource: Resource<Gateway>) -> Resource<Gateway> {
    let can_name = K::HOLDER.is_in_workspace;
    let workspace = || can_name.then(|| flags::workspace().required(true));
    let list = Command::new("list-mcp-servers")
        .about("List the MCP servers that one guardrail looks at")
        .arg(flags::item())
        .args(workspace())
        .after_help(
            "Only a guardrail with the target `mcp_tools` has any. One without capability IDs looks at every tool of \
             the server. With `--output json` this is a list, which `sync-mcp-servers --file` takes after you have \
             edited it.",
        );
    let sync = Command::new("sync-mcp-servers")
        .about("Replace all MCP servers that one guardrail looks at")
        .args([flags::item(), flags::file().required(true)])
        .args(workspace())
        .args([flags::force(), flags::dry_run()])
        .after_help(format!(
            "The file is YAML or JSON in the form of what `list-mcp-servers --output json` shows. It is the whole \
             list: a server that is not in it is removed from the guardrail, and `[]` removes all. {} A \
             field that is not there stays as it is. For a new server, `run_on` is then both `input` and `output`, \
             and the guardrail looks at every tool, which is also what an empty list of `capability_ids` means.\n\n\
             This asks first if a server is removed, or if the guardrail then looks at less of one. Before it sends \
             anything, it looks whether somebody else made a change, and afterwards whether all is as it should be.",
            if can_name {
                "`mcp_server_id` can also be the name or the slug of a server."
            } else {
                ONLY_IDS
            }
        ));
    let set = Command::new("set-mcp-server")
        .about("Add an MCP server that one guardrail looks at, or change how it does")
        .args([
            flags::item(),
            Arg::new("mcp-server")
                .long("mcp-server")
                .value_name("SERVER")
                .value_parser(NonEmptyStringValueParser::new())
                .required(true)
                .help(if can_name {
                    "The MCP server: its name, ID or slug"
                } else {
                    "The MCP server: its ID"
                }),
            Arg::new("run-on")
                .long("run-on")
                .value_name("WHEN")
                .value_parser(["input", "output"])
                .action(ArgAction::Append)
                .help("Look at what goes to a tool, or at what comes from it; repeat it for both"),
            Arg::new("capability-id")
                .long("capability-id")
                .value_name("ID")
                .value_parser(capability)
                .action(ArgAction::Append)
                .help("Look only at the tool with this capability ID; can be repeated"),
            Arg::new("all-capabilities")
                .long("all-capabilities")
                .action(ArgAction::SetTrue)
                .conflicts_with("capability-id")
                .help("Look at every tool of the server"),
        ])
        .args(workspace())
        .args([flags::force(), flags::dry_run()])
        .after_help(format!(
            "Every other server of the guardrail stays as it is, and so does what no flag names. The IDs that you \
             give are then all of them. A server that is new gets both `input` and `output`, and every tool, unless \
             a flag says otherwise.\n\n\
             This asks first if the guardrail then looks at less of the server than before.{}",
            if can_name {
                String::new()
            } else {
                format!("\n\n{ONLY_IDS}")
            }
        ));
    resource
        .hand_written(list, item_lists::list::<Servers<K>>)
        .hand_written(sync, |program, matches| {
            item_lists::change(program, matches, || Synced::<K>::read(matches))
        })
        .hand_written(set, |program, matches| {
            item_lists::change(program, matches, || Single::<K>::read(matches))
        })
}

/// Clap's text is never shown.
fn capability(text: &str) -> Result<String, &'static str> {
    let is_id = IdForm::Uuid.fits(text);
    is_id.then(|| text.to_owned()).ok_or("not an ID")
}

/// Only to find a server by its name. It is no command yet.
fn servers() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "mcp-servers",
            one: "MCP server",
            about: "MCP servers",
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
    .fields([Field::read_only("slug").in_list()])
    .list_by_page(FirstPage::Zero, MOST, async |gateway, query, page| {
        servers_on(&gateway, query.size, page).await
    })
}

type Page = (Vec<GatewayMcpServerListItem>, More);

async fn servers_on(gateway: &Gateway, size: u32, page: u64) -> SdkResult<Page> {
    let options = GatewayMcpServersClientListOptions::builder()
        .current_page(Optional::Value(page.into()))
        .page_size(Optional::Value(size.into()))
        .build()?;
    let servers = gateway.client.mcp_servers();
    let defaults = without_response_defaults()?;
    let answer = servers.list(&options, Some(&defaults)).await?;
    // A real tenant left totals out that the vendor documents.
    let total = answer.total.into_option().map(whole).transpose()?;
    Ok((answer.data.into_option().unwrap_or_default(), total.into()))
}

fn id_of(server: &Value) -> String {
    let id = server["id"].as_str().unwrap_or_default();
    id.to_ascii_lowercase()
}

fn label_of(server: &Value) -> String {
    let name = server["name"].as_str().unwrap_or_default();
    format!("the MCP server {name} (ID {})", id_of(server))
}

struct Servers<K>(PhantomData<K>);

impl<K: Kind> List for Servers<K> {
    const HOLDER: Holder = K::HOLDER;
    const COMMAND: &'static str = "list-mcp-servers";
    const ENTRIES: &'static str = SERVERS;
    const SETTING: Option<&'static str> = None;
    const FIELDS: &'static [&'static str] = FIELDS;
    const COLUMNS: &'static [Column] = &[];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("MCP server ID", "/mcp_server_id"),
        Column::new("Run on", "/run_on"),
        Column::new("Capability IDs", "/capability_ids"),
    ];

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        // The vendor documents that it is `llm` if nobody said otherwise, but not that the service always shows it.
        if site.item["target"] == "llm" {
            return Err(Error::Operational(format!(
                "only a guardrail with the target `{FOR_MCP}` can have MCP servers, and this one is for models"
            )));
        }
        let answer = K::mappings(&site.gateway, &site.id).await;
        let answer = answer.map_err(|error| unread(&error))?;
        let answer = serde_json::to_value(answer);
        let answer = answer.map_err(|_| unread(&SdkError::new(ErrorKind::Decode)))?;
        // From here on, no output has what looks like a secret in it.
        hide_suspects(&answer);
        let entries = answer.as_array().into_iter().flatten();
        let entries = entries.map(|item| {
            let id = item[ID].as_str().unwrap_or_default().to_ascii_lowercase();
            Entry {
                label: format!("the MCP server {id}"),
                key: id,
                item: item.clone(),
                is_new: false,
                unseen: None,
            }
        });
        let entries = entries.collect();
        State::new(json!({ SERVERS: answer }), entries, "MCP servers")
    }

    /// Neither has an order. No tools and an empty list both mean all.
    fn comparable(_: &str, value: &Value) -> Value {
        texts(value).into()
    }

    fn hide(_: Program, _: &ArgMatches, answer: Value) -> Value {
        hide_suspects(&answer)
    }
}

/// The texts of a list, in one form and order.
fn texts(list: &Value) -> Vec<String> {
    let texts = list.as_array().into_iter().flatten();
    let mut texts: Vec<String> = texts
        .filter_map(|text| Some(text.as_str()?.to_ascii_lowercase()))
        .collect();
    texts.sort_unstable();
    texts.dedup();
    texts
}

/// A mapping as a request has it.
fn row(item: &Value) -> Value {
    json!({ RUN_ON: item[RUN_ON], SENT_TOOLS: item[TOOLS] })
}

/// Puts what `given` says about a server into `after`, and returns what is different then.
fn put<K: Kind>(
    after: &mut State,
    id: &str,
    label: &str,
    given: &Map<String, Value>,
) -> Result<Vec<Step>, Error> {
    let old = after.entry(id).cloned();
    let mut item = old.as_ref().map_or_else(
        || json!({ ID: id, RUN_ON: ["input", "output"] }),
        |old| old.item.clone(),
    );
    if item[TOOLS].is_null() {
        item[TOOLS] = json!([]);
    }
    for (field, value) in given {
        item[field] = value.clone();
    }
    // With the names of the file. The SDK sends any text in both.
    for field in FIELDS {
        let is_list = item[*field].as_array().is_some_and(|list| {
            let fits = |text: &str| match *field {
                RUN_ON => ["input", "output"].contains(&text),
                _ => IdForm::Uuid.fits(text),
            };
            list.iter().all(|one| one.as_str().is_some_and(fits))
        });
        if !is_list {
            let wrong = format!("`{field}` is not a list that the service takes");
            return Err(about(label, Error::Operational(wrong)));
        }
    }
    refuse_wrong(K::ONE, "entry", &row(&item)).map_err(|error| about(label, error))?;
    let shown = |item: &Value, field: &str| match texts(&item[field]) {
        texts if texts.is_empty() => "every tool".into(),
        texts => texts.join(", "),
    };
    let mut steps = Vec::new();
    if let Some(old) = &old {
        for field in FIELDS {
            let (was, is) = (texts(&old.item[*field]), texts(&item[*field]));
            if was == is {
                continue;
            }
            // None of the tools means all.
            let is_all = |texts: &[String]| texts.is_empty();
            let takes_away =
                !is_all(&is) && (is_all(&was) || was.iter().any(|one| !is.contains(one)));
            steps.push(Step {
                text: format!(
                    "change `{field}` of {label} from {} to {}",
                    shown(&old.item, field),
                    shown(&item, field)
                ),
                takes_away,
            });
        }
    } else {
        let text = format!(
            "add {label} for {}, with {}",
            shown(&item, RUN_ON),
            shown(&item, TOOLS)
        );
        steps.push(Step {
            text,
            takes_away: false,
        });
    }
    after.put(Entry {
        key: id.into(),
        label: label.into(),
        item,
        is_new: old.is_none(),
        unseen: None,
    });
    Ok(steps)
}

/// The ID that was typed or is in the file, or that of the server with this name. An ID is not looked up: the
/// service knows whether it has such a server.
async fn chosen(site: &Site<'_>, typed: &str) -> Result<(String, String), Error> {
    if IdForm::Uuid.fits(typed) {
        let id = typed.to_ascii_lowercase();
        let label = format!("the MCP server {id}");
        return Ok((id, label));
    }
    let workspace = site.workspace.as_ref();
    let resource = servers();
    let found = resource.find(
        site.program,
        site.matches,
        site.connection,
        workspace,
        typed,
    );
    let found = found.await?;
    Ok((id_of(&found), label_of(&found)))
}

/// Says that `typed` is no ID, if this kind of guardrail can name a server by nothing else.
fn refuse_name<K: Kind>(typed: &str) -> Result<(), String> {
    if K::HOLDER.is_in_workspace || IdForm::Uuid.fits(typed) {
        return Ok(());
    }
    Err(format!(
        "`{typed}` is not the ID of an MCP server. {ONLY_IDS}"
    ))
}

/// The whole list from a file.
struct Synced<K> {
    entries: Vec<Value>,
    kind: PhantomData<K>,
}

impl<K: Kind> Synced<K> {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let path = matches.get_one::<PathBuf>("file");
        let path = path.ok_or_else(|| Error::Usage("`--file` is required".into()))?;
        let entries = read_definitions(path)?;
        let has_id = |entry: &Value| entry[ID].as_str().is_some_and(|id| !id.trim().is_empty());
        if !entries.iter().all(has_id) {
            return Err(Error::Operational(format!(
                "each entry of the file needs its `{ID}` as text: it has the form of what `{} --output json` shows",
                Servers::<K>::COMMAND
            )));
        }
        for entry in &entries {
            refuse_name::<K>(entry[ID].as_str().unwrap_or_default()).map_err(Error::Operational)?;
        }
        Ok(Self {
            entries,
            kind: PhantomData,
        })
    }
}

impl<K: Kind> Change for Synced<K> {
    type List = Servers<K>;
    const VERB: &'static str = "replace the MCP servers of";
    const DONE: &'static str = "replaced the MCP servers of";

    async fn settle(&self, site: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let mut after = before.clone();
        let mut changes = Vec::new();
        let mut named: Vec<String> = Vec::new();
        for entry in &self.entries {
            let typed = entry[ID].as_str().unwrap_or_default();
            let (id, label) = chosen(site, typed).await?;
            if named.contains(&id) {
                return Err(Error::Operational(format!(
                    "{label} is in the file more than once"
                )));
            }
            let current = before.entry(&id).map_or(&Value::Null, |entry| &entry.item);
            let given = settable(&label, entry, current, FIELDS, &["id", "guardrail_id", ID])?;
            changes.extend(put::<K>(&mut after, &id, &label, &given)?);
            named.push(id);
        }
        let others = before.entries.iter();
        let others: Vec<&Entry> = others.filter(|entry| !named.contains(&entry.key)).collect();
        let mut known = Vec::new();
        let can_name = K::HOLDER.is_in_workspace;
        let mut notes = Vec::new();
        if !others.is_empty() && !can_name {
            notes.push(
                "the MCP servers that this removes can belong to several workspaces, and scm cannot tell to which"
                    .into(),
            );
        }
        if !others.is_empty() && can_name {
            // Only for the names: the IDs do too.
            let gateway = site.gateway.clone();
            let call = async |gateway: Gateway, size, page| servers_on(&gateway, size, page).await;
            if let Ok((all, _)) = read_by_page(gateway, MOST, "/id", None, call).await {
                known = all;
            }
        }
        for other in others {
            let same = known.iter().find(|server| id_of(server) == other.key);
            let label = same.map_or_else(|| other.label.clone(), label_of);
            changes.push(Step {
                text: format!("remove {label}"),
                takes_away: true,
            });
        }
        after.entries.retain(|entry| named.contains(&entry.key));
        let rows = after.entries.iter();
        let rows = rows.map(|entry| (entry.key.clone(), row(&entry.item)));
        let body = json!({ SERVERS: rows.collect::<Map<_, _>>() });
        refuse_wrong(K::ALL, "list", &body)?;
        notes.push(
            "the service does not say how many MCP servers the guardrail has; if it left some out, this removes them \
             too"
                .into(),
        );
        Ok(Plan {
            changes,
            notes,
            body,
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        K::sync(gateway, id, body).await
    }
}

/// One server from flags.
struct Single<K> {
    server: String,
    given: Map<String, Value>,
    kind: PhantomData<K>,
}

impl<K: Kind> Single<K> {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let mut given = Map::new();
        for (flag, field) in [("run-on", RUN_ON), ("capability-id", TOOLS)] {
            if let Some(values) = matches.get_many::<String>(flag) {
                given.insert(field.into(), values.cloned().collect());
            }
        }
        if matches.get_flag("all-capabilities") {
            given.insert(TOOLS.into(), json!([]));
        }
        let server = matches.get_one::<String>("mcp-server").cloned();
        let server = server.unwrap_or_default();
        refuse_name::<K>(&server).map_err(Error::Usage)?;
        Ok(Self {
            server,
            given,
            kind: PhantomData,
        })
    }
}

impl<K: Kind> Change for Single<K> {
    type List = Servers<K>;
    const VERB: &'static str = "set an MCP server of";
    const DONE: &'static str = "set an MCP server of";

    async fn settle(&self, site: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let mut after = before.clone();
        let (id, label) = chosen(site, &self.server).await?;
        let changes = put::<K>(&mut after, &id, &label, &self.given)?;
        let item = after.entry(&id).map_or(&Value::Null, |entry| &entry.item);
        let body = json!({ ID: id, "mapping": row(item) });
        Ok(Plan {
            changes,
            notes: Vec::new(),
            body,
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let server = body[ID].as_str().unwrap_or_default();
        K::set(gateway, id, server, body["mapping"].clone()).await
    }
}

pub(super) fn typed<T: DeserializeOwned>(body: Value) -> SdkResult<T> {
    serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))
}
