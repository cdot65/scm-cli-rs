//! `list-users` and `set-users` of `scm airs gateway mcp-servers`: who may use a server.
//!
//! Somebody without a setting of their own follows the default access. Nobody says whether a request changes only
//! those that it names, or is the whole list. So a change also has the settings that others have of their own, which
//! means the same either way.
//!
//! Who people are is private: a message has the ID of a user and never the name.

use std::path::PathBuf;

use clap::{ArgMatches, Command};
use scm_sdk::Result as SdkResult;
use scm_sdk::airs::gateway::models::{
    GatewayMcpServersClientGetUserAccessOptions, GatewayMcpServersClientUpdateUserAccessRequest,
    GatewayMcpServersClientUpdateUserAccessRequestUserAccessItem,
};
use scm_sdk::data::Optional;
use serde_json::{Value, json};

use super::guardrail_mcp_servers::typed;
use super::item_lists::{
    self, Change, Entry, Holder, List, Plan, Site, State, Step, about, all_pages, check_file,
    settable,
};
use super::mcp_servers::{MCP_SERVER, request};
use super::{Gateway, or_with_nulls};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{IdForm, Resource, hide_suspects, read_definition};
use crate::shortcut::Program;

/// As a request calls it. An answer has the users in `data`.
const USERS: &str = "user_access";
const DEFAULT: &str = "default_user_access";
/// What a file sets.
const FIELDS: &[&str] = &["enabled"];
/// Whether somebody has a setting of their own.
const OWN: &str = "has_override";
const REPORTED: [&str; 5] = [
    "user_id",
    "first_name",
    "last_name",
    OWN,
    "connection_status",
];

pub(super) fn with_users(resource: Resource<Gateway>) -> Resource<Gateway> {
    let list = Command::new("list-users")
        .about("List who may use one MCP server")
        .args([flags::item(), flags::workspace().required(true)])
        .after_help(
            "Somebody without a setting of their own, for whom `has_override` is false, follows \
             `default_user_access`. With `--output json` this is one object, which `set-users --file` takes after \
             you have edited it. It has the names of people, so be careful with it.",
        );
    let set = Command::new("set-users")
        .about("Change who may use one MCP server")
        .args([
            flags::item(),
            flags::file().required(true),
            flags::workspace().required(true),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "The file is YAML or JSON in the form of what `list-users --output json` shows, with `user_access`, \
             `default_user_access` or both. Of each user, only `user_id` and `enabled` count. Who is not in the file \
             keeps the setting that they have. No request can take a setting away, so that somebody follows the \
             default again.\n\n\
             `default_user_access` is `allow` or `deny`. Another default is for everybody without a setting of their \
             own. Who is in the file gets what the file says, with a setting of their own if the new default says \
             otherwise: leave out whoever is to follow it.\n\n\
             This asks first if somebody loses access. Nobody says whether their connections end then: `disconnect` \
             ends them. Before it sends anything, it looks whether somebody else made a change, and afterwards \
             whether all is as it should be, also whether somebody has lost a setting of their own.",
        );
    resource
        .hand_written(list, item_lists::list::<Users>)
        .hand_written(set, |program, matches| {
            item_lists::change(program, matches, || Wanted::read(matches))
        })
}

struct Users;

fn key_of(id: &str) -> String {
    if IdForm::Uuid.fits(id) {
        id.to_ascii_lowercase()
    } else {
        id.into()
    }
}

impl List for Users {
    const HOLDER: Holder = MCP_SERVER;
    const COMMAND: &'static str = "list-users";
    const ENTRIES: &'static str = USERS;
    const SETTING: Option<&'static str> = Some(DEFAULT);
    // Whoever loses a setting of their own keeps the access only until the default changes.
    const FIELDS: &'static [&'static str] = &["enabled", OWN];
    const COLUMNS: &'static [Column] = &[
        Column::new("Default access", "/default_user_access"),
        Column::new("Users", "/total"),
    ];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("User ID", "/user_id"),
        Column::new("First name", "/first_name"),
        Column::new("Last name", "/last_name"),
        Column::new("Enabled", "/enabled"),
        Column::new("Own setting", "/has_override"),
        Column::new("Connection", "/connection_status"),
    ];

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        let id = site.id.clone();
        let answer = all_pages(&site.gateway, async move |gateway, size, page| {
            let options = GatewayMcpServersClientGetUserAccessOptions::builder()
                // The first page is one here.
                .page(Optional::Value((page + 1).into()))
                .page_size(Optional::Value(size.into()))
                .build()?;
            let servers = gateway.client.mcp_servers();
            let defaults = without_response_defaults()?;
            let answer = servers.get_user_access(&id, &options, Some(&defaults));
            let pages = [("page", page + 1), ("page_size", size.into())];
            let pages = pages.map(|(name, number)| (name.to_owned(), number.to_string()));
            let request = request("GET", &gateway, &id, "user-access")?.query(pages);
            or_with_nulls(gateway.client.client(), answer.await, request, "").await
        });
        let answer = answer.await?;
        // From here on, no output has what looks like a secret in it.
        hide_suspects(&answer);
        let items = answer["data"].as_array().into_iter().flatten();
        let entries = items.zip(1..).map(|(item, position)| {
            let id = item["user_id"].as_str().filter(|id| !id.trim().is_empty());
            let id = id.ok_or_else(|| {
                Error::Operational("the service sent a user without an ID".into())
            })?;
            Ok(Entry {
                key: key_of(id),
                // Another ID could be the address of a person.
                label: if IdForm::Uuid.fits(id) {
                    format!("the user {id}")
                } else {
                    format!("user {position} of the list")
                },
                item: item.clone(),
                is_new: false,
                unseen: None,
            })
        });
        let entries = entries.collect::<Result<_, Error>>()?;
        State::new(
            json!({ DEFAULT: answer[DEFAULT], "total": answer["total"] }),
            entries,
            "users",
        )
    }

    fn comparable(_: &str, value: &Value) -> Value {
        value.clone()
    }

    fn hide(_: Program, _: &ArgMatches, answer: Value) -> Value {
        hide_suspects(&answer)
    }
}

/// Whether somebody has a setting of their own. If the service does not say so, another access than the default one
/// does.
fn has_own(user: &Value, default: &Value) -> bool {
    user[OWN].as_bool().unwrap_or_else(|| {
        let by_default = default.as_str().map(|default| default == "allow");
        user["enabled"]
            .as_bool()
            .is_some_and(|enabled| by_default.is_some_and(|by_default| by_default != enabled))
    })
}

fn switch(enabled: bool, label: &str) -> String {
    format!("{} {label}", if enabled { "enable" } else { "disable" })
}

/// What the file says.
struct Wanted {
    users: Vec<Value>,
    default: Value,
}

impl Wanted {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let path = matches.get_one::<PathBuf>("file");
        let path = path.ok_or_else(|| Error::Usage("`--file` is required".into()))?;
        let file = read_definition(path)?;
        check_file::<Users>(&file, "user_id")?;
        Ok(Self {
            users: file[USERS].as_array().cloned().unwrap_or_default(),
            default: file[DEFAULT].clone(),
        })
    }
}

impl Change for Wanted {
    type List = Users;
    const VERB: &'static str = "set the users of";
    const DONE: &'static str = "set the users of";

    async fn settle(&self, _: &Site<'_>, before: &State) -> Result<Plan, Error> {
        let wrong = |why: String| Err(Error::Operational(why));
        let mut after = before.clone();
        let (mut changes, mut notes) = (Vec::new(), Vec::new());
        let old = &before.answer[DEFAULT];
        // Null is what the list shows if the service does not say it.
        let default = if self.default.is_null() {
            old
        } else {
            &self.default
        };
        if default != old {
            if !["allow", "deny"].iter().any(|known| default == known) {
                return wrong(format!("`{DEFAULT}` must be `allow` or `deny`"));
            }
            let to = default.as_str().unwrap_or_default();
            let text = match old.as_str() {
                Some(old) => format!("change the default access from `{old}` to `{to}`"),
                None => {
                    format!("set the default access, which the service does not say, to `{to}`")
                }
            };
            changes.push(Step {
                text,
                takes_away: to == "deny",
            });
            after.answer[DEFAULT] = default.clone();
            for user in &mut after.entries {
                if !has_own(&user.item, old) {
                    user.item["enabled"] = (to == "allow").into();
                }
            }
        }

        let mut named: Vec<String> = Vec::new();
        for (index, given) in self.users.iter().enumerate() {
            let typed = given["user_id"].as_str().unwrap_or_default();
            let key = key_of(typed);
            let there = after.entry(&key).cloned();
            if there.is_none() && !IdForm::Uuid.fits(typed) {
                // What it is could be the address of a person.
                return wrong(format!(
                    "the `user_id` of entry {} of `{USERS}` is not in the list, and it is no UUID",
                    index + 1
                ));
            }
            let mut user = there.unwrap_or_else(|| Entry {
                label: format!("the user {key}"),
                item: json!({ "user_id": key }),
                key: key.clone(),
                is_new: true,
                unseen: None,
            });
            let label = user.label.clone();
            if named.contains(&key) {
                return wrong(format!("{label} is in the file more than once"));
            }
            named.push(key.clone());
            let current = before.entry(&key).map_or(&user.item, |entry| &entry.item);
            if given.get("enabled").is_none() {
                // Another field could be a typing error then. Beside `enabled`, what a list says can be out of date,
                // or that of another server.
                settable(&label, given, current, FIELDS, &REPORTED)?;
            }
            // A list has null if the service does not say it.
            let enabled = given.get("enabled").filter(|enabled| !enabled.is_null());
            let row = json!({ "user_id": user.item["user_id"], "enabled": enabled });
            if !user.is_new && (enabled.is_none() || user.item.get("enabled") == enabled) {
                continue;
            }
            refuse_wrong(
                GatewayMcpServersClientUpdateUserAccessRequestUserAccessItem::SCHEMA,
                "entry",
                &row,
            )
            .map_err(|error| about(&label, error))?;
            if user.is_new {
                notes.push(format!(
                    "{label} is not in the list; if nobody has that ID, the service may still take it"
                ));
            }
            user.item["enabled"] = row["enabled"].clone();
            if user.item[OWN].is_null() {
                // The service need not show it afterwards either.
                user.unseen = Some(OWN);
            }
            user.item[OWN] = true.into();
            after.put(user);
        }

        // A request cannot have such a setting, and without it the service could drop it.
        let mut own = after.entries.iter().filter(|user| user.item[OWN] == true);
        if let Some(user) = own.find(|user| !user.item["enabled"].is_boolean()) {
            return wrong(format!(
                "the service says that {} has a setting of their own, but not which, so a change could lose it; say \
                 it in the file with `enabled`",
                user.label
            ));
        }
        let unclear = before.entries.iter();
        let unclear = unclear.filter(|user| user.item[OWN].is_null()).count();
        if unclear > 0 {
            notes.push(format!(
                "the service does not say of {unclear} of {} users whether they have a setting of their own; scm \
                 cannot tell one that is like the default, and does not send it, so it could get lost",
                before.entries.len()
            ));
        }

        // Against what was there, because the default has changed some of them already.
        for user in &after.entries {
            let was = before.entry(&user.key).map(|user| &user.item);
            let enabled = user.item["enabled"] == true;
            let is_same = was.is_some_and(|was| was["enabled"] == user.item["enabled"]);
            let gets_own = was.is_some_and(|was| was[OWN] != user.item[OWN]);
            let text = match (is_same, gets_own) {
                (true, false) => continue,
                (true, true) => {
                    let label = &user.label;
                    let kept = if enabled { "enabled" } else { "disabled" };
                    format!("keep {label} {kept}, with a setting of their own")
                }
                (false, _) => switch(enabled, &user.label),
            };
            changes.push(Step {
                text,
                takes_away: !is_same && !enabled,
            });
        }

        let is_named = |user: &Entry| {
            let was = before.entry(&user.key).map(|user| &user.item);
            let follows = was.is_some_and(|was| !has_own(was, old));
            let by_default = default.as_str().map(|default| default == "allow");
            let differs = user.item["enabled"].as_bool() != by_default;
            // Somebody who followed the default, and does not any more, was named.
            !follows || (named.contains(&user.key) && differs)
        };
        let rows = after.entries.iter().filter(|user| is_named(user));
        let rows = rows.filter(|user| user.item["enabled"].is_boolean());
        let rows: Vec<Value> = rows
            .map(|user| json!({ "user_id": user.item["user_id"], "enabled": user.item["enabled"] }))
            .collect();
        let mut body = json!({});
        if !rows.is_empty() {
            body[USERS] = rows.into();
        }
        if default.is_null() {
            notes.push(
                "the service does not say what the default access is, so scm does not send one; nobody says whether \
                 it stays"
                    .into(),
            );
        } else {
            body[DEFAULT] = default.clone();
        }
        Ok(Plan {
            changes,
            notes,
            body,
            after,
        })
    }

    async fn send(gateway: &Gateway, id: &str, body: Value) -> SdkResult<()> {
        let body: GatewayMcpServersClientUpdateUserAccessRequest = typed(body)?;
        let servers = gateway.client.mcp_servers();
        let defaults = without_response_defaults()?;
        let sent = servers.update_user_access(id, &body, Some(&defaults)).await;
        sent.map(drop)
    }
}
