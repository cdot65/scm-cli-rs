//! `list-capabilities` and `set-capabilities` of `scm airs gateway mcp-integrations` and `mcp-servers`: the tools,
//! prompts and resources that the gateway found on an MCP server, and which of them it lets through.
//!
//! Nobody says what the service does with the ones that a request does not name. So a change has only those that
//! change, and looks at all of them afterwards.

use std::marker::PhantomData;
use std::path::PathBuf;

use clap::{ArgMatches, Command};
use scm_sdk::airs::gateway::models::{
    McpIntegrationCapabilitiesBulkUpdateRequest, McpIntegrationCapabilityUpdate,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use super::Gateway;
use super::integration_workspaces::unreadable;
use super::item_lists::{
    self, Change, Entry, Holder, List, Plan, Site, State, Step, about, is_unread_at, settable,
    unread,
};
use super::mcp_integrations::{MCP_INTEGRATION, foreign};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{Resource, read_definitions};
use crate::shortcut::Program;

const CAPABILITIES: &str = "capabilities";
const FIELDS: &[&str] = &["enabled"];
/// What a request can name. A template for resources is only listed.
const CHANGEABLE: [&str; 3] = ["tool", "prompt", "resource"];
/// Whether the MCP integration of a server lets it through.
const IN_INTEGRATION: &str = "integration_enabled";
/// What the service only reports. The list can show less of it than there is.
const REPORTED: [&str; 18] = [
    "name",
    "type",
    "title",
    "description",
    "icons",
    "created_at",
    "last_updated_at",
    "input_schema",
    "output_schema",
    "execution",
    "arguments",
    "uri",
    "uri_template",
    "mime_type",
    "size",
    "annotations",
    "object",
    IN_INTEGRATION,
];

/// What has capabilities: an MCP integration, or the MCP server with which a workspace uses one.
pub(super) trait Offer: 'static {
    const HOLDER: Holder;
    /// What the help calls one.
    const WHAT: &'static str;
    /// What else there is to know about the list.
    const HELP: &'static str;
    /// What one entry of a request is.
    const ENTRY: &'static str;
    const COLUMNS: &'static [Column];

    /// The address of the server outside, which `item` has.
    fn address(item: &Value) -> &Value;

    /// The answer of the service with all entries in `data`.
    async fn read(site: &Site<'_>) -> Result<Value, Error>;

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()>;
}

pub(super) fn with_capabilities<O: Offer>(resource: Resource<Gateway>) -> Resource<Gateway> {
    let workspace = || {
        let is_in_workspace = O::HOLDER.is_in_workspace;
        is_in_workspace.then(|| flags::workspace().required(true))
    };
    let list = Command::new("list-capabilities")
        .about(format!("List what {} offers, and whether the gateway lets it through", O::WHAT))
        .arg(flags::item())
        .args(workspace())
        .after_help(format!(
            "These are the tools, prompts, resources and templates for resources that the gateway found on the \
             server. Whoever runs the server chooses the names and the descriptions, so do not take them for facts \
             or instructions. What looks like a secret in them is hidden. With `--output json` this is a list, \
             which `set-capabilities --file` takes after you have edited it.{}",
            O::HELP
        ));
    let set = Command::new("set-capabilities")
        .about(format!("Enable or disable what {} offers", O::WHAT))
        .args([flags::item(), flags::file().required(true)])
        .args(workspace())
        .args([flags::force(), flags::dry_run()])
        .after_help(
            "The file is YAML or JSON in the form of what `list-capabilities --output json` shows. Of each entry, \
             only `type`, `name` and `enabled` count. What is not in the file stays as it is, and only what is \
             different is sent. Nothing can be added or removed, because the server says what it offers. A template \
             for resources cannot be changed.\n\n\
             This asks first if something is disabled. Before it sends anything, it looks whether somebody else made \
             a change, and afterwards whether all is as it should be.",
        );
    resource
        .hand_written(list, item_lists::list::<Capabilities<O>>)
        .hand_written(set, |program, matches| {
            item_lists::change(program, matches, || Wanted::<O>::read(matches))
        })
}

struct Capabilities<O>(PhantomData<O>);

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

fn label_of(item: &Value) -> String {
    let kind = text(item, "type").replace('_', " ");
    format!("the {kind} {}", text(item, "name"))
}

fn is_same_name(one: &Value, other: &Value) -> bool {
    ["type", "name"]
        .iter()
        .all(|field| one[*field] == other[*field])
}

impl<O: Offer> List for Capabilities<O> {
    const HOLDER: Holder = O::HOLDER;
    const COMMAND: &'static str = "list-capabilities";
    const ENTRIES: &'static str = CAPABILITIES;
    const SETTING: Option<&'static str> = None;
    const FIELDS: &'static [&'static str] = FIELDS;
    const COLUMNS: &'static [Column] = &[];
    const ENTRY_COLUMNS: &'static [Column] = O::COLUMNS;

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        let mut answer = O::read(site).await?;
        let items = answer["data"].as_array().into_iter().flatten();
        let entries = items.map(|item| Entry {
            // Two resources can have one name and different addresses.
            key: ["type", "name", "uri", "uri_template"]
                .map(|field| text(item, field))
                .join("\n"),
            label: label_of(item),
            item: foreign(item, O::address(&site.item)),
            is_new: false,
            unseen: None,
        });
        let entries = entries.collect();
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("data");
        }
        State::new(answer, entries, CAPABILITIES)
    }

    fn comparable(_: &str, value: &Value) -> Value {
        value.clone()
    }

    fn notes(state: &State) -> Vec<String> {
        let counts = state.answer["counts"].as_object().into_iter().flatten();
        let counted: f64 = counts
            .filter_map(|(_, count)| count["total"].as_f64())
            .sum();
        let listed = state.entries.len();
        let leaves_out = counted > listed as f64;
        let note = leaves_out.then(|| {
            format!(
                "the service counts {counted} capabilities and lists {listed}; perhaps it leaves out those that are \
                 disabled"
            )
        });
        note.into_iter().collect()
    }

    fn hide(_: Program, _: &ArgMatches, answer: Value) -> Value {
        // `read` has done it.
        answer
    }
}

/// What the file says.
struct Wanted<O> {
    entries: Vec<Value>,
    offer: PhantomData<O>,
}

impl<O: Offer> Wanted<O> {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let path = matches.get_one::<PathBuf>("file");
        let path = path.ok_or_else(|| Error::Usage("`--file` is required".into()))?;
        let entries = read_definitions(path)?;
        let is_named = |entry: &Value| {
            let mut fields = ["type", "name"].iter();
            fields.all(|field| !text(entry, field).is_empty())
        };
        if !entries.iter().all(is_named) {
            return Err(Error::Operational(format!(
                "each entry of the file needs its `name` and its `type` as text: it has the form of what `{} \
                 --output json` shows",
                Capabilities::<O>::COMMAND
            )));
        }
        Ok(Self {
            entries,
            offer: PhantomData,
        })
    }
}

impl<O: Offer> Change for Wanted<O> {
    type List = Capabilities<O>;
    const VERB: &'static str = "set the capabilities of";
    const DONE: &'static str = "set the capabilities of";

    async fn settle(&self, _: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let mut after = before.clone();
        let mut notes = Capabilities::<O>::notes(before);
        let (mut changes, mut rows) = (Vec::new(), Vec::new());
        for (index, given) in self.entries.iter().enumerate() {
            let label = label_of(given);
            let wrong = |why: String| Err(Error::Operational(why));
            // Of two with one name, the first in the file is the first in the list.
            let earlier = self.entries[..index].iter();
            let position = earlier.filter(|other| is_same_name(other, given)).count();
            let same = before.entries.iter();
            let same: Vec<&Entry> = same
                .filter(|entry| is_same_name(&entry.item, given))
                .collect();
            let entry = match same.get(position) {
                Some(entry) => *entry,
                None if same.is_empty() => {
                    return wrong(match notes.first() {
                        Some(note) => {
                            format!("scm cannot change {label}, which is not in the list: {note}")
                        }
                        None => format!("the server does not offer {label}"),
                    });
                }
                None => return wrong(format!("{label} is in the file more than once")),
            };
            let given = settable(&label, given, &entry.item, FIELDS, &REPORTED)?;
            let Some(enabled) = given.get("enabled") else {
                continue;
            };
            if *enabled == entry.item["enabled"] {
                continue;
            }
            if !CHANGEABLE.contains(&text(&entry.item, "type")) {
                return wrong(format!("{label} cannot be enabled or disabled"));
            }
            if same.len() > 1 {
                return wrong(format!(
                    "the server offers more than one with the name of {label}, and a request cannot say which one"
                ));
            }
            let row = json!({
                "type": entry.item["type"], "name": entry.item["name"], "enabled": enabled,
            });
            refuse_wrong(O::ENTRY, "entry", &row).map_err(|error| about(&label, error))?;
            let is_on = *enabled == true;
            if is_on && entry.item[IN_INTEGRATION] == false {
                notes.push(format!(
                    "{label} is disabled in the MCP integration, and nobody says whether the gateway lets it through \
                     then; `mcp-integrations set-capabilities` enables it there"
                ));
            }
            changes.push(Step {
                text: format!("{} {label}", if is_on { "enable" } else { "disable" }),
                takes_away: !is_on,
            });
            rows.push(row);
            let mut entry = entry.clone();
            entry.item["enabled"] = enabled.clone();
            after.put(entry);
        }
        Ok(Plan {
            changes,
            notes,
            body: json!({ CAPABILITIES: rows }),
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        O::send(gateway, id, body).await
    }
}

/// The capabilities of an MCP integration, for every workspace that uses it.
pub(super) struct OfIntegration;

impl Offer for OfIntegration {
    const HOLDER: Holder = MCP_INTEGRATION;
    const WHAT: &'static str = "the server of one MCP integration";
    const HELP: &'static str = "";
    const ENTRY: &'static str = McpIntegrationCapabilityUpdate::SCHEMA;
    const COLUMNS: &'static [Column] = &[
        Column::new("Type", "/type"),
        Column::new("Name", "/name"),
        Column::new("Enabled", "/enabled"),
        Column::new("Title", "/title"),
    ];

    fn address(item: &Value) -> &Value {
        &item["url"]
    }

    async fn read(site: &Site<'_>) -> Result<Value, Error> {
        let integrations = site.gateway.client.mcp_integrations();
        let defaults = without_response_defaults()?;
        // The SDK can ask for no page, and the service sends at most 100 then.
        let answer = integrations
            .get_capabilities(&site.id, Some(&defaults))
            .await;
        let answer = answer.map_err(|error| {
            if is_unread_at(&error, "total") {
                return Error::Operational(
                    "the service does not say how many capabilities the server has, and scm cannot read its answer \
                     then"
                        .into(),
                );
            }
            unread(&error)
        })?;
        serde_json::to_value(answer).map_err(|_| unreadable())
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: McpIntegrationCapabilitiesBulkUpdateRequest =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let integrations = gateway.client.mcp_integrations();
        let defaults = without_response_defaults()?;
        let sent = integrations
            .set_capabilities(id, &body, Some(&defaults))
            .await;
        // It can say that it did not succeed. What is there afterwards tells more.
        sent.map(drop)
    }
}
