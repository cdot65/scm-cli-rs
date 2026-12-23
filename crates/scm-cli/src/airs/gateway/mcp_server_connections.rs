//! `list-connections` and `disconnect` of `scm airs gateway mcp-servers`: the sessions of people at a server.
//!
//! The vendor documents no request that ends the sessions of everybody: without a user, it is refused or means whoever
//! sends it. So every request of `disconnect` names a user, also with `--all-users`.

use clap::builder::ValueParser;
use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use scm_sdk::airs::gateway::models::{
    GatewayMcpServersClientDeleteConnectionsOptions, GatewayMcpServersClientGetConnectionsOptions,
};
use scm_sdk::data::Optional;
use serde_json::{Value, json};

use super::item_lists::{
    self, Entry, Holder, List, Site, State, all_pages, at, find, refuse_no_item, unchanged,
    unfinished,
};
use super::mcp_servers::{MCP_SERVER, request};
use super::{Gateway, or_with_nulls};
use crate::airs::{id_of_filter, is_refused};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::{Error, explain};
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::redact::HIDDEN;
use crate::resource::{IdForm, Resource};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

/// All that a connection shows. Anything else could be a token.
const KNOWN: [&str; 4] = ["user_id", "connected", "created_at", "last_updated_at"];

pub(super) fn with_connections(resource: Resource<Gateway>) -> Resource<Gateway> {
    let list = Command::new("list-connections")
        .about("List who is connected to one MCP server")
        .args([flags::item(), flags::workspace().required(true)])
        .after_help(
            "Each connection has the ID of a user, whose name `list-users` shows. What scm does not know in one is \
             hidden, because it could be a token.\n\n\
             The vendor's documents say that some credentials get only their own connections. Nobody says which kind \
             scm has, so others may be connected who are not in the list.",
        );
    let disconnect = Command::new("disconnect")
        .about("End the connections of one user, or of all, to one MCP server")
        .args([
            flags::item(),
            Arg::new("user")
                .long("user")
                .value_name("ID")
                .value_parser(ValueParser::new(id_of_filter))
                .help("End the connections of the user with this ID, as `list-connections` shows it"),
            Arg::new("all-users")
                .long("all-users")
                .action(ArgAction::SetTrue)
                .help("End the connections of every user that `list-connections` shows"),
        ])
        .group(ArgGroup::new("whose").args(["user", "all-users"]).required(true))
        .args([
            flags::workspace().required(true),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "This asks first, and says how many connections end. Whoever is disconnected has to sign in again, and \
             can do so: to keep somebody out, use `set-users` first. Afterwards scm looks whether the connections \
             are gone, and shows those that are there. A user without a connection is an error, and with \
             `--all-users` it is no error if there is none. One that `list-connections` shows with `connected: \
             false` counts as ended, and scm leaves it alone.\n\n\
             `--all-users` sends one request for each user in the list, and stops at the first that fails. Others may \
             be connected who are not in the list, as the help of `list-connections` says.",
        );
    resource
        .hand_written(list, item_lists::list::<Connections>)
        .hand_written(disconnect, self::disconnect)
}

struct Connections;

/// A connection without what `scm` does not know.
fn shown(connection: &Value) -> Value {
    let mut connection = connection.clone();
    for (name, value) in connection.as_object_mut().into_iter().flatten() {
        if !KNOWN.contains(&name.as_str()) && !value.is_null() {
            *value = HIDDEN.into();
        }
    }
    connection
}

impl List for Connections {
    const HOLDER: Holder = MCP_SERVER;
    const COMMAND: &'static str = "list-connections";
    const ENTRIES: &'static str = "connections";
    const SETTING: Option<&'static str> = None;
    const FIELDS: &'static [&'static str] = &[];
    const COLUMNS: &'static [Column] = &[];
    const ENTRY_COLUMNS: &'static [Column] = &[
        Column::new("User ID", "/user_id"),
        Column::new("Connected", "/connected"),
        Column::new("Created", "/created_at"),
        Column::new("Last updated", "/last_updated_at"),
    ];

    async fn read(site: &Site<'_>) -> Result<State, Error> {
        let id = site.id.clone();
        let answer = all_pages(&site.gateway, async move |gateway, size, page| {
            let options = GatewayMcpServersClientGetConnectionsOptions::builder()
                .current_page(Optional::Value(page.into()))
                .page_size(Optional::Value(size.into()))
                .build()?;
            let servers = gateway.client.mcp_servers();
            let defaults = without_response_defaults()?;
            let answer = servers.get_connections(&id, &options, Some(&defaults));
            let pages = [("current_page", page), ("page_size", size.into())];
            let pages = pages.map(|(name, number)| (name.to_owned(), number.to_string()));
            let request = request("GET", &gateway, &id, "connections")?.query(pages);
            or_with_nulls(gateway.client.client(), answer.await, request, "").await
        });
        let mut answer = answer.await?;
        let items = answer["data"].take();
        let entries = items.as_array().into_iter().flatten().enumerate();
        // Nothing tells two of one user apart for sure.
        let entries = entries.map(|(index, item)| Entry {
            key: index.to_string(),
            label: String::new(),
            item: shown(item),
            is_new: false,
            unseen: None,
        });
        State::new(
            json!({ "total": answer["total"] }),
            entries.collect(),
            "connections",
        )
    }

    fn comparable(_: &str, value: &Value) -> Value {
        value.clone()
    }

    fn hide(_: Program, _: &ArgMatches, answer: Value) -> Value {
        // `read` has done it.
        answer
    }
}

/// How many connections, in words.
fn count(connections: usize) -> String {
    match connections {
        1 => "1 connection".into(),
        many => format!("{many} connections"),
    }
}

fn disconnect(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    refuse_no_item(matches)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // First: somebody may select another tenant while a question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let user = matches.get_one::<String>("user");
    let is_meant = |entry: &Entry| {
        let id = entry.item["user_id"].as_str().unwrap_or_default();
        entry.item["connected"] != false && user.is_none_or(|user| IdForm::Uuid.is_same(id, user))
    };
    let mut found = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let site = find(&MCP_SERVER, program, matches, &connection).await;
        let (site, label) = site.map_err(unchanged)?;
        let before = Connections::read(&site).await.map_err(unchanged)?;
        found = Some((site.id, site.workspace, site.item, label, before));
        Ok(())
    })?;
    let (id, workspace, item, label, before) = found.ok_or_else(unfinished)?;
    let (ending, others): (Vec<Entry>, Vec<Entry>) =
        before.entries.iter().cloned().partition(is_meant);
    let users = users_of(&ending)?;
    if ending.is_empty() {
        if let Some(user) = user {
            let is_listed = before.entries.iter().any(|entry| {
                let id = entry.item["user_id"].as_str().unwrap_or_default();
                IdForm::Uuid.is_same(id, user)
            });
            let why = if is_listed {
                "is in the list, but is not connected"
            } else {
                "has no connection"
            };
            return Err(Error::Operational(format!(
                "the user {user} {why} to {label}; nothing changed"
            )));
        }
        output.status(&format!(
            "the list shows nobody who is connected to {label}; nothing changed"
        ));
        return before.show::<Connections>(program, matches);
    }
    let whose = user.map_or_else(
        || "of all listed users".to_owned(),
        |user| format!("of the user {user}"),
    );
    let what = format!("{} {whose} to {label}", count(ending.len()));
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would end {what}"));
        output.status("dry run: nothing changed");
        let answer = json!({});
        let after = State {
            answer,
            entries: others,
        };
        return after.show::<Connections>(program, matches);
    }
    confirm(&format!("End {what}?"), matches.get_flag("force"))?;

    let mut now = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let site = at(program, matches, &connection, id, workspace, item)?;
        now = Some(end(&site, &users, &ending).await?);
        Ok(())
    })?;
    output.status(&format!("ended {what}"));
    now.ok_or_else(unfinished)?
        .show::<Connections>(program, matches)
}

/// Each user who has one of the connections, once. Fails if a request could not name one of them.
fn users_of(ending: &[Entry]) -> Result<Vec<String>, Error> {
    let mut users: Vec<String> = Vec::new();
    for entry in ending {
        let id = entry.item["user_id"].as_str().unwrap_or_default();
        if !IdForm::Uuid.fits(id) {
            // What it is could be the address of a person.
            return Err(Error::Operational(
                "the service shows a connection without the UUID of its user, which no request can end; nothing \
                 changed"
                    .into(),
            ));
        }
        if !users.iter().any(|user| IdForm::Uuid.is_same(user, id)) {
            users.push(id.into());
        }
    }
    Ok(users)
}

/// Ends the connections of each of the users, and returns those that are there then.
async fn end(site: &Site<'_>, users: &[String], ending: &[Entry]) -> Result<State, Error> {
    let command = format!("airs gateway {} {}", MCP_SERVER.name, Connections::COMMAND);
    let look = format!("look at them with `{}`", site.program.spell(&command));
    let servers = site.gateway.client.mcp_servers();
    let defaults = without_response_defaults()?;
    for (done, user) in users.iter().enumerate() {
        let options = GatewayMcpServersClientDeleteConnectionsOptions::builder()
            .user_id(user.clone().into())
            .build()?;
        let sent = servers.delete_connections(&site.id, &options, Some(&defaults));
        let Err(error) = sent.await else {
            continue;
        };
        let mut why = explain(&error);
        if done > 0 {
            why = format!(
                "{why}; this was for the user {user}, after the service took the request for {done} of {} users",
                users.len()
            );
        }
        return Err(if !is_refused(&error) {
            Error::may_have_acted(&why).with_advice(&format!("{look} before you try again"))
        } else if done > 0 {
            Error::Operational(format!("{why}; {look}"))
        } else {
            Error::from(error)
        });
    }
    let now = Connections::read(site).await.map_err(|error| match error {
        Error::Operational(why) => Error::Operational(format!(
            "the service took the request, but the connections that are there now could not be read: {why}; {look}"
        )),
        other => other,
    })?;
    // Whoever connects again gets a new one.
    let is_there = |old: &&Entry| {
        now.entries.iter().any(|new| {
            let is_same = |field: &str| new.item[field] == old.item[field];
            new.item["connected"] != false && is_same("user_id") && is_same("created_at")
        })
    };
    let left = ending.iter().filter(is_there).count();
    if left > 0 {
        return Err(Error::Operational(format!(
            "the service took the request, but {left} of {} are still there; {look}",
            count(ending.len())
        )));
    }
    Ok(now)
}
