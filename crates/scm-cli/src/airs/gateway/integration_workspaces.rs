//! `list-workspaces` and `set-workspaces` of `scm airs gateway integrations` and `mcp-integrations`: which
//! workspaces may use one. [`Access`] says what is not the same for the two.
//!
//! What the service does with a workspace that a request does not name depends on one field of it, and nobody says
//! what it does with limits that are left out. So the field is always sent, and the limits always go back.

use std::marker::PhantomData;
use std::path::PathBuf;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::gateway::AIGatewayWorkspaceListOptions;
use scm_sdk::airs::gateway::models::{
    GatewayGlobalWorkspaceAccessInput, GatewayIntegrationWorkspacesBulkUpdateRequest,
    GatewayWorkspaceBinding,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Map, Value, json};

use super::Gateway;
use super::integrations::INTEGRATION;
use super::item_lists::{
    self, Change, Entry, Holder, List, Plan, Site, State, Step, about, check_file, settable, unread,
};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{IdForm, Resource, WorkspaceForm, hide_suspects, is_same, read_definition};
use crate::shortcut::Program;

pub(super) const GLOBAL: &str = "global_workspace_access";
const LIMITS: [&str; 2] = ["usage_limits", "rate_limits"];
/// When the usage of a limit starts again at zero. It moves on by itself, and a request can set it too.
pub(super) const NEXT_RESET: &str = "next_usage_reset_at";
/// What the service only reports, of a workspace and of a limit.
const REPORTED: [&str; 6] = [
    "id",
    "object",
    "status",
    "created_at",
    "last_updated_at",
    "last_reset_at",
];
pub(super) const REPORTED_OF_LIMIT: [&str; 7] = [
    "id",
    "created_at",
    "current_usage",
    "is_exhausted_alerts_sent",
    "is_threshold_alerts_sent",
    "last_reset_at",
    "last_updated_at",
];

/// What is particular to one kind of integration.
pub(super) trait Access: 'static {
    const HOLDER: Holder;
    /// What a request has of a workspace and of global access.
    const FIELDS: &'static [&'static str];
    const COLUMNS: &'static [Column];
    const ENTRY_COLUMNS: &'static [Column];
    /// The schemas of the SDK for both.
    const BINDING: &'static str;
    const GLOBAL_ACCESS: &'static str;
    /// Whether the service can also make a provider for a workspace.
    const MAKES_PROVIDER: bool;
    const HELP_OF_SET: &'static str;

    /// The answer, with the entries in `workspaces` and with global access.
    async fn read(site: &Site<'_>) -> Result<Value, Error>;

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()>;
}

/// An integration with an AI provider.
pub(super) struct ForProviders;

impl Access for ForProviders {
    const HOLDER: Holder = INTEGRATION;
    const FIELDS: &'static [&'static str] = &["enabled", "usage_limits", "rate_limits"];
    const COLUMNS: &'static [Column] = &[
        Column::new("Global access", "/global_workspace_access/enabled"),
        Column::new(
            "Global usage limits",
            "/global_workspace_access/usage_limits",
        ),
        Column::new("Global rate limits", "/global_workspace_access/rate_limits"),
        Column::new("Workspaces", "/total"),
    ];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("Workspace ID", "/id"),
        Column::new("Enabled", "/enabled"),
        Column::new("Status", "/status"),
        Column::new("Usage limits", "/usage_limits"),
        Column::new("Rate limits", "/rate_limits"),
    ];
    const BINDING: &'static str = GatewayWorkspaceBinding::SCHEMA;
    const GLOBAL_ACCESS: &'static str = GatewayGlobalWorkspaceAccessInput::SCHEMA;
    const MAKES_PROVIDER: bool = true;
    const HELP_OF_SET: &'static str = "Only the workspaces that are named change. Every other keeps its access and its limits, unless \
             `--remove-others` is given. A workspace that is named keeps the limits that it has, and only a file can \
             change them. The same is true for global access and its limits.\n\n\
             The file is YAML or JSON in the form of what `list-workspaces --output json` shows, with `workspaces`, \
             `global_workspace_access` or both. The `id` can also be the name or the slug of a workspace. A field \
             that is not there stays as it is, and `null` takes a limit away.\n\n\
             Global access that nobody has set stays out of the request, unless it is named here. The service \
             leaves it as it is then, and scm looks afterwards. If it is off all the same, a message says so, and \
             anything else is an error.\n\n\
             This asks first if a workspace that is enabled gets disabled, removed or other limits, or if global \
             access is turned off or gets other limits while it is on. Nobody says what becomes of the providers \
             that such a workspace has. Before it sends anything, it looks whether somebody else made a change, and \
             afterwards whether all is as it should be.";

    async fn read(site: &Site<'_>) -> Result<Value, Error> {
        let defaults = without_response_defaults()?;
        let integrations = site.gateway.client.integrations();
        let answer = integrations.get_workspaces(&site.id, Some(&defaults)).await;
        let answer = answer.map_err(|error| unread(&error))?;
        serde_json::to_value(answer).map_err(|_| unreadable())
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayIntegrationWorkspacesBulkUpdateRequest =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let integrations = gateway.client.integrations();
        let defaults = without_response_defaults()?;
        let sent = integrations
            .set_workspaces(id, &body, Some(&defaults))
            .await;
        sent.map(drop)
    }
}

pub(super) fn with_workspaces<K: Access>(resource: Resource<Gateway>) -> Resource<Gateway> {
    let workspace = |name: &'static str, help: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("WORKSPACE")
            .value_parser(NonEmptyStringValueParser::new())
            .action(ArgAction::Append)
            .conflicts_with("file")
            .help(help)
    };
    let boolean = |name: &'static str, help: &'static str| {
        let flag = Arg::new(name).long(name).value_name("BOOLEAN");
        flag.value_parser(["true", "false"]).help(help)
    };
    let list = Command::new("list-workspaces")
        .about("List the workspaces that may use one integration")
        .arg(flags::item())
        .after_help(
            "Global access is what a workspace gets that is created later. As long as nobody has set it, a message \
             says so: that is not the same as off. With `--output json` this is one object, \
             which `set-workspaces --file` takes after you have edited it.",
        );
    let provider = [
        boolean(
            "create-default-provider",
            "Whether the service also makes a default provider, through which a workspace uses the integration; \
                 without the flag, scm asks it not to",
        ),
        Arg::new("default-provider-slug")
            .long("default-provider-slug")
            .value_name("TEXT")
            .value_parser(NonEmptyStringValueParser::new())
            .help("Slug of that provider"),
    ];
    let provider = provider.into_iter().filter(|_| K::MAKES_PROVIDER);
    let set = Command::new("set-workspaces")
        .about("Change which workspaces may use one integration")
        .args([
            flags::item(),
            flags::file(),
            workspace(
                "enable",
                "Let this workspace use the integration: its name, UUID or slug; can be repeated",
            ),
            workspace(
                "disable",
                if K::MAKES_PROVIDER {
                    "Take the access from this workspace, which keeps its entry and its limits; can be repeated"
                } else {
                    "Take the access from this workspace, which keeps its entry; can be repeated"
                },
            ),
            boolean(
                "global-access",
                "Whether a workspace that is created later may use the integration; it stays as it is without the flag",
            )
            .conflicts_with("file"),
            Arg::new("remove-others")
                .long("remove-others")
                .action(ArgAction::SetTrue)
                .help(if K::MAKES_PROVIDER {
                    "Also remove every workspace that is not named here, with its limits"
                } else {
                    "Also remove every workspace that is not named here"
                }),
        ])
        .args(provider)
        .args([
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            K::HELP_OF_SET,
        );
    resource
        .hand_written(list, item_lists::list::<Workspaces<K>>)
        .hand_written(set, |program, matches| {
            check_flags(matches)?;
            item_lists::change(program, matches, || Wanted::<K>::read(matches))
        })
}

fn check_flags(matches: &ArgMatches) -> Result<(), Error> {
    let usage = |message: &str| Err(Error::Usage(message.into()));
    let has = |name| matches.try_contains_id(name).unwrap_or_default();
    let names_some = has("enable") || has("disable") || has("file");
    if !names_some && matches.get_flag("remove-others") {
        return usage(
            "`--remove-others` needs a workspace to keep: `--enable`, `--disable` or `--file`",
        );
    }
    if !names_some && !has("global-access") {
        return usage(
            "there is nothing to set; give `--enable`, `--disable`, `--global-access` or `--file`",
        );
    }
    let creates = is_true(matches, "create-default-provider");
    if has("default-provider-slug") && creates != Some(true) {
        return usage("`--default-provider-slug` needs `--create-default-provider true`");
    }
    Ok(())
}

fn is_true(matches: &ArgMatches, name: &str) -> Option<bool> {
    let value = matches.try_get_one::<String>(name).ok().flatten();
    value.map(|value| value == "true")
}

pub(super) struct Workspaces<K>(PhantomData<K>);

impl<K: Access> List for Workspaces<K> {
    const HOLDER: Holder = K::HOLDER;
    const COMMAND: &'static str = "list-workspaces";
    const ENTRIES: &'static str = "workspaces";
    const SETTING: Option<&'static str> = Some(GLOBAL);
    const FIELDS: &'static [&'static str] = K::FIELDS;
    const COLUMNS: &'static [Column] = K::COLUMNS;
    const ENTRY_COLUMNS: &'static [Column] = K::ENTRY_COLUMNS;

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        let answer = K::read(site).await?;
        // From here on, no output has what looks like a secret in it.
        hide_suspects(&answer);
        let entries = entries(site, &answer).await?;
        State::new(answer, entries, Self::ENTRIES)
    }

    fn comparable(field: &str, value: &Value) -> Value {
        if field == GLOBAL {
            let fields = K::FIELDS
                .iter()
                .map(|field| ((*field).into(), Self::comparable(field, &value[*field])));
            return Value::Object(fields.collect());
        }
        if !LIMITS.contains(&field) {
            return value.clone();
        }
        let mut limits = sendable(value);
        for limit in limits.as_array_mut().into_iter().flatten() {
            if let Some(limit) = limit.as_object_mut() {
                limit.remove(NEXT_RESET);
            }
        }
        limits
    }

    fn comparable_to(field: &str, old: &Value, wanted: &Value, value: &Value) -> Value {
        if field == GLOBAL {
            let fields = K::FIELDS.iter().map(|field| {
                let of = |item: &Value| item[*field].clone();
                let value = Self::comparable_to(field, &of(old), &of(wanted), &of(value));
                ((*field).into(), value)
            });
            return Value::Object(fields.collect());
        }
        if LIMITS.contains(&field) && sets_reset(old, wanted) {
            return sendable(value);
        }
        Self::comparable(field, value)
    }

    fn unknown(item: &Value) -> Map<String, Value> {
        let fields = item.as_object().into_iter().flatten();
        let others = fields.filter(|(name, value)| {
            !K::FIELDS.contains(&&***name)
                && !REPORTED.contains(&&***name)
                && !sendable(value).is_null()
        });
        others
            .map(|(name, value)| (name.clone(), Self::comparable(name, value)))
            .collect()
    }

    fn notes(state: &State) -> Vec<String> {
        let note = "global access is not set, or the service does not say what it is; that is not the same as off";
        let is_unset = state.answer[GLOBAL]["enabled"].is_null();
        is_unset.then(|| note.into()).into_iter().collect()
    }

    /// Off gives access to nobody, so it is no fault. On would, and limits are more than anybody asked for.
    fn by_itself(wanted: &Value, now: &Value) -> Option<String> {
        let off = Self::comparable(GLOBAL, &json!({"enabled": false}));
        let is_off = Self::comparable(GLOBAL, now) == off;
        let has_more = [wanted, now]
            .map(Self::unknown)
            .iter()
            .any(|it| !it.is_empty());
        (wanted["enabled"].is_null() && is_off && !has_more).then(|| {
            "the service turned global access off by itself; it was not set before, and nobody asked for that".into()
        })
    }

    fn hide(_: Program, _: &ArgMatches, answer: Value) -> Value {
        hide_suspects(&answer)
    }
}

/// Whether one of the limits in `wanted` says something new about when it is reset. One that leaves it out does not.
fn sets_reset(old: &Value, wanted: &Value) -> bool {
    let mut limits = wanted.as_array().into_iter().flatten().enumerate();
    limits.any(|(index, limit)| {
        let reset = limit.get(NEXT_RESET);
        reset.is_some() && !is_same(reset, old[index].get(NEXT_RESET))
    })
}

pub(super) fn unreadable() -> Error {
    Error::Operational("the answer of the service cannot be read".into())
}

/// The vendor's documents have a slug as the ID of a workspace, and others a UUID. The key is the UUID wherever the
/// gateway tells it.
async fn entries(site: &Site<'_>, answer: &Value) -> Result<Vec<Entry>, Error> {
    let items = answer["workspaces"].as_array();
    let items = items.map(Vec::as_slice).unwrap_or_default();
    let is_uuid = |item: &Value| item["id"].as_str().is_some_and(|id| IdForm::Uuid.fits(id));
    let known = if items.iter().all(is_uuid) {
        Vec::new()
    } else {
        known(site).await?
    };
    let entry = |item: &Value| {
        let id = item["id"].as_str().ok_or_else(unreadable)?;
        let same = known.iter().find(|one| one["slug"] == id);
        let (key, label) = same.map_or_else(
            || (key_of(id), format!("the workspace {id}")),
            |one| (key_of(one["id"].as_str().unwrap_or(id)), label_of(one)),
        );
        Ok(Entry {
            key,
            label,
            item: item.clone(),
            is_new: false,
            unseen: None,
        })
    };
    items.iter().map(entry).collect()
}

fn key_of(id: &str) -> String {
    if IdForm::Uuid.fits(id) {
        id.to_ascii_lowercase()
    } else {
        id.into()
    }
}

fn label_of(workspace: &Value) -> String {
    let text = |field: &str| workspace[field].as_str().unwrap_or_default();
    format!("the workspace {} (ID {})", text("name"), text("id"))
}

/// The active workspaces that the service account may use, as the gateway has them.
async fn known(site: &Site<'_>) -> Result<Vec<Value>, Error> {
    let workspaces = site.gateway.client.workspaces();
    let options = AIGatewayWorkspaceListOptions::default();
    let answer = workspaces.list(&options, None).await;
    let answer =
        answer.map_err(|error| about("the workspaces of the AI Gateway", unread(&error)))?;
    let items = answer.data.iter().map(serde_json::to_value);
    items.collect::<Result<_, _>>().map_err(|_| unreadable())
}

/// Limits as a request takes them. Nothing, null and an empty list or object all mean that there is none.
fn sendable(limits: &Value) -> Value {
    match limits {
        Value::Array(list) if !list.is_empty() => {
            let mut list = list.clone();
            for limit in list.iter_mut().filter_map(Value::as_object_mut) {
                limit.retain(|field, value| {
                    !value.is_null() && !REPORTED_OF_LIMIT.contains(&field.as_str())
                });
            }
            Value::Array(list)
        }
        Value::Array(_) => Value::Null,
        Value::Object(fields) if fields.is_empty() => Value::Null,
        other => other.clone(),
    }
}

/// What a request has of a workspace, or of global access.
fn row<K: Access>(item: &Value) -> Value {
    let mut row = json!({});
    for field in K::FIELDS {
        if let Some(value) = item.get(*field) {
            row[*field] = if LIMITS.contains(field) {
                sendable(value)
            } else {
                value.clone()
            };
        }
    }
    row
}

pub(super) struct Wanted<K> {
    /// What was typed for each workspace, or is its ID in the file, and what it is to be.
    workspaces: Vec<(String, Value)>,
    global: Value,
    is_file: bool,
    removes_others: bool,
    creates_provider: bool,
    provider_slug: Option<String>,
    /// Whether the caller looks at the providers itself, so that there is nothing to say about them.
    knows_providers: bool,
    kind: PhantomData<K>,
}

impl<K: Access> Wanted<K> {
    /// Lets the workspace with this UUID use the integration, for a workflow. With a slug, the service is asked for
    /// a default provider there.
    pub(super) fn one(id: &str, global: Option<bool>, provider_slug: Option<&str>) -> Self {
        Self {
            workspaces: vec![(id.into(), json!({"enabled": true}))],
            global: global.map_or_else(|| json!({}), |enabled| json!({"enabled": enabled})),
            is_file: false,
            removes_others: false,
            creates_provider: provider_slug.is_some(),
            provider_slug: provider_slug.map(str::to_owned),
            knows_providers: true,
            kind: PhantomData,
        }
    }

    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let mut wanted = Self {
            workspaces: Vec::new(),
            global: json!({}),
            is_file: false,
            removes_others: matches.get_flag("remove-others"),
            creates_provider: is_true(matches, "create-default-provider") == Some(true),
            provider_slug: matches
                .try_get_one("default-provider-slug")
                .ok()
                .flatten()
                .cloned(),
            knows_providers: false,
            kind: PhantomData,
        };
        if let Some(path) = matches.get_one::<PathBuf>("file") {
            let file = read_definition(path)?;
            check_file::<Workspaces<K>>(&file, "id")?;
            let entries = file["workspaces"].as_array().into_iter().flatten();
            let entries = entries.map(|entry| {
                let id = entry["id"].as_str().unwrap_or_default();
                (id.to_owned(), entry.clone())
            });
            wanted.workspaces = entries.collect();
            if wanted.removes_others && wanted.workspaces.is_empty() {
                return Err(Error::Operational(
                    "the file has no workspace, and `--remove-others` would remove every one; nothing changed"
                        .into(),
                ));
            }
            // Null is what the list shows as long as nobody has set it.
            if let Some(global) = file.get(GLOBAL).filter(|global| !global.is_null()) {
                wanted.global = global.clone();
            }
            wanted.is_file = true;
            return Ok(wanted);
        }
        for (flag, enabled) in [("enable", true), ("disable", false)] {
            let typed = matches.get_many::<String>(flag).into_iter().flatten();
            let typed = typed.map(|typed| (typed.clone(), json!({"enabled": enabled})));
            wanted.workspaces.extend(typed);
        }
        if let Some(enabled) = is_true(matches, "global-access") {
            wanted.global = json!({"enabled": enabled});
        }
        Ok(wanted)
    }

    /// The entry that a workspace has or gets, and whether it is there.
    async fn entry(
        &self,
        site: &Site<'_>,
        before: &State,
        typed: &str,
    ) -> Result<(Entry, bool), Error> {
        let mut same = before.entries.iter();
        let same = same.find(|entry| {
            entry.item["id"] == typed && (self.is_file || !IdForm::Uuid.fits(&entry.key))
        });
        if let Some(entry) = same {
            return Ok((entry.clone(), true));
        }
        let resource = (K::HOLDER.resource)();
        let workspace = resource
            .workspace_called(
                site.program,
                site.matches,
                site.connection,
                typed,
                WorkspaceForm::Uuid,
            )
            .await?;
        let key = key_of(&workspace.value);
        if let Some(entry) = before.entry(&key) {
            let mut entry = entry.clone();
            if !IdForm::Uuid.fits(typed) {
                entry.label = workspace.label;
            }
            return Ok((entry, true));
        }
        let mut others = before.entries.iter();
        if let Some(other) = others.find(|entry| !IdForm::Uuid.fits(&entry.key)) {
            return Err(Error::Operational(format!(
                "the {} has an entry for {}, and the AI Gateway does not say which workspace that is, so it could be {}",
                K::HOLDER.one,
                other.label,
                workspace.label
            )));
        }
        let entry = Entry {
            item: json!({"id": key}),
            key,
            label: workspace.label,
            is_new: true,
            unseen: None,
        };
        Ok((entry, false))
    }
}

/// What the service has of something that a request sends, and that no request takes. A limit could get lost.
fn left_out<K: Access>(label: &str, item: &Value) -> Result<Option<String>, Error> {
    let others = Workspaces::<K>::unknown(item);
    let names: Vec<&str> = others.keys().map(String::as_str).collect();
    if let Some(limit) = names.iter().find(|name| LIMITS.contains(name)) {
        return Err(Error::Operational(format!(
            "{label} has `{limit}`, which scm cannot send back, so this change could take the limit away"
        )));
    }
    Ok((!names.is_empty()).then(|| {
        format!(
            "scm does not know `{}` of {label} and cannot send it; nobody says whether it stays",
            names.join("`, `")
        )
    }))
}

/// How the fields of something change, in words. `label` is a workspace or global access.
fn changes_of<K: Access>(label: &str, before: &Value, after: &Value) -> Vec<String> {
    let mut changes = Vec::new();
    for field in LIMITS {
        let (old, new) = (&before[field], &after[field]);
        let of = |limits: &Value| Workspaces::<K>::comparable_to(field, old, new, limits);
        if is_same(Some(&of(old)), Some(&of(new))) {
            continue;
        }
        let (old, new) = (hide_suspects(&sendable(old)), hide_suspects(&sendable(new)));
        changes.push(match (old.is_null(), new.is_null()) {
            (true, _) => format!("set `{field}` of {label} to {new}"),
            (_, true) => format!("remove `{field}` of {label}, now {old}"),
            _ => format!("change `{field}` of {label} from {old} to {new}"),
        });
    }
    changes
}

/// Whatever changes for something that has access counts as a loss.
fn steps(texts: Vec<String>, takes_away: bool) -> impl Iterator<Item = Step> {
    let step = move |text| Step { text, takes_away };
    texts.into_iter().map(step)
}

impl<K: Access> Change for Wanted<K> {
    type List = Workspaces<K>;
    const VERB: &'static str = "set the workspaces of";
    const DONE: &'static str = "set the workspaces of";

    async fn settle(&self, site: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let mut after = before.clone();
        let (mut changes, mut notes) = (Vec::new(), Vec::new());
        let mut gives = false;
        // Each that is named: its key, what a request has of it, and whether it changes.
        let mut rows: Vec<(String, Value, bool)> = Vec::new();
        for (typed, given) in &self.workspaces {
            let (mut entry, is_there) = self.entry(site, before, typed).await?;
            let label = entry.label.clone();
            if rows.iter().any(|(key, ..)| *key == entry.key) {
                let error = format!("{label} is named more than once");
                return Err(if self.is_file {
                    Error::Operational(error)
                } else {
                    Error::Usage(error)
                });
            }
            if !is_there && !self.is_file && given["enabled"] == false {
                return Err(Error::Operational(format!(
                    "{label} has no entry in the {}, so there is no access to take away",
                    K::HOLDER.one
                )));
            }
            let old = entry.item.clone();
            for (field, value) in settable(&label, given, &old, K::FIELDS, &REPORTED)? {
                entry.item[field] = value;
            }
            let mut own = Vec::new();
            let is_on = entry.item["enabled"] == true;
            let was_on = old["enabled"] == true;
            if !is_there && !is_on {
                own.push(format!("add {label} without access"));
            } else if is_on != was_on {
                let verb = if is_on { "enable" } else { "disable" };
                own.push(format!("{verb} {label}"));
            }
            own.extend(changes_of::<K>(&label, &old, &entry.item));
            gives |= is_on && !was_on;
            let mut row = row::<K>(&entry.item);
            row["id"] = entry.item["id"].clone();
            // A value that is neither true nor false is a change too, and refused here.
            let is_changed = !own.is_empty() || entry.item["enabled"] != old["enabled"];
            if is_changed || self.removes_others || self.creates_provider {
                let checked = refuse_wrong(K::BINDING, "entry", &row);
                checked.map_err(|error| about(&label, error))?;
                notes.extend(left_out::<K>(&label, &old)?);
            }
            changes.extend(steps(own, was_on));
            rows.push((entry.key.clone(), row, is_changed));
            after.put(entry);
        }

        let label = "global access";
        let old = &before.answer[GLOBAL];
        let mut global = old.clone();
        for (field, value) in settable(label, &self.global, old, K::FIELDS, &REPORTED)? {
            global[field] = value;
        }
        let (was_on, is_on) = (old["enabled"] == true, global["enabled"] == true);
        let mut own = changes_of::<K>(label, old, &global);
        // Off is not the same as never set. A value that is neither true nor false is refused below.
        if global["enabled"] != old["enabled"] {
            let step = match (was_on, is_on) {
                (_, true) => format!("turn on {label}"),
                (true, false) => format!("turn off {label}"),
                (false, false) => format!("set {label} to off"),
            };
            own.insert(0, step);
        }
        // Nobody has set it yet, and this change does not either.
        let is_left_out = own.is_empty() && old["enabled"].is_null();
        changes.extend(steps(own, was_on));
        let global_row = row::<K>(&global);
        if !is_left_out {
            after.answer[GLOBAL] = global;
        }

        let is_named = |entry: &Entry| rows.iter().any(|(key, ..)| *key == entry.key);
        let others = before.entries.iter().filter(|entry| !is_named(entry));
        let others: Vec<Entry> = others.filter(|_| self.removes_others).cloned().collect();
        if !others.is_empty() {
            // Only for the names: the IDs do too.
            let known = known(site).await.unwrap_or_default();
            for other in &others {
                let mut same = known.iter();
                let same =
                    same.find(|one| one["id"].as_str().map(key_of).as_ref() == Some(&other.key));
                let label = same.map_or(other.label.clone(), label_of);
                changes.extend(steps(vec![format!("remove {label}")], true));
            }
            after.entries.retain(|entry| is_named(entry));
            if !before.says_how_many() {
                notes.push(
                    "the service does not say how many workspaces there are; if it left some out, this removes them \
                     too"
                        .into(),
                );
            }
        }

        if self.creates_provider {
            let on = |key: &str| {
                after
                    .entry(key)
                    .is_some_and(|it| it.item["enabled"] == true)
            };
            let on = rows.iter().filter(|(key, ..)| on(key));
            let on: Vec<&str> = on
                .filter_map(|(key, ..)| Some(&*after.entry(key)?.label))
                .collect();
            if on.is_empty() {
                return Err(Error::Operational(
                    "a default provider is for a workspace that is enabled, and none that is named here is".into(),
                ));
            }
            let ask = format!("ask for a default provider for {}", on.join(", "));
            changes.extend(steps(vec![ask], false));
            if !self.knows_providers {
                notes.push(
                    "the request is for access with a default provider; the service does not show whether it makes \
                     one"
                        .into(),
                );
            }
        } else if gives && K::MAKES_PROVIDER && !self.knows_providers {
            notes.push(
                "access is given without a default provider, through which a workspace uses the integration; \
                 `--create-default-provider true` asks for one"
                    .into(),
            );
        }

        if !changes.is_empty() {
            if !is_left_out {
                refuse_wrong(K::GLOBAL_ACCESS, label, &global_row)
                    .map_err(|error| about(label, error))?;
            }
            notes.extend(left_out::<K>(label, old)?);
        }
        // The service drops what is not in the request, so then all that was named is in it.
        let is_whole = !others.is_empty();
        let rows = rows.into_iter().filter(|(_, row, is_changed)| {
            is_whole || *is_changed || (self.creates_provider && row["enabled"] == true)
        });
        let rows: Vec<Value> = rows.map(|(_, row, _)| row).collect();
        let mut body = json!({ "override_existing_workspace_access": is_whole });
        if !is_left_out {
            body[GLOBAL] = global_row;
        }
        if K::MAKES_PROVIDER {
            body["create_default_provider"] = self.creates_provider.into();
        }
        if !rows.is_empty() {
            body["workspaces"] = rows.into();
        }
        if let Some(slug) = &self.provider_slug {
            body["default_provider_slug"] = slug.as_str().into();
        }
        Ok(Plan {
            changes,
            notes,
            body,
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        K::send(gateway, id, body).await
    }
}
