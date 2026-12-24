//! `snippets associate` and `disassociate`. No call attaches a snippet to a folder: the names of the snippets are a
//! list in the folder. So the folder changes and not the snippet, and all of the folder is sent.

use clap::{ArgMatches, Command};
use scm_sdk::strata::setup::models::folder::FolderUpdateModel;
use scm_sdk::strata::setup::{FolderClient, SnippetClient};
use serde_json::{Value, json};

use super::folders::{folders, is_firewall};
use super::snippets::snippets;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::Output;
use crate::prompt::confirm;
use crate::resource::{IdForm, Resource};
use crate::shared::below::Reached;
use crate::shared::calls::NOT_LIVE;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

const HELP_OF_BOTH: &str = "\
`--folder` takes the name or ID of a folder that is there. The names of its snippets are a list in the folder, so this \
changes the folder and not the snippet, and the vendor's snippets work too. The rest of the folder stays as it is, and \
the other snippets keep their order. It may reach every folder and firewall below, and says which before the change, \
with `--dry-run` and after it. If there is nothing to do, nothing is sent.";

pub(super) fn with_commands(resource: Resource<SnippetClient>) -> Resource<SnippetClient> {
    let command = |name: &'static str, about: &'static str, note: &str| {
        Command::new(name)
            .about(about)
            .args([
                flags::item(),
                flags::folder().required(true),
                flags::dry_run(),
            ])
            .after_help(format!("{HELP_OF_BOTH}\n\n{note}"))
    };
    let associate = command(
        "associate",
        "Attach one snippet to a folder",
        "The snippet goes to the end of the list. What the order means is not known, so scm cannot say which snippet \
         counts if two have the same setting.",
    );
    let disassociate = command(
        "disassociate",
        "Detach one snippet from a folder",
        "It asks first, because the folder and everything below can lose what is in the snippet with the next push. The \
         snippet itself stays.",
    )
    .arg(flags::force());
    resource
        .hand_written(associate, |program, matches| run(program, matches, true))
        .hand_written(disassociate, |program, matches| {
            run(program, matches, false)
        })
}

/// `attaches` is false for `disassociate`.
fn run(program: Program, matches: &ArgMatches, attaches: bool) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let mut seen = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        seen = Some(look(program, matches, &connection, attaches).await?);
        Ok(())
    })?;
    let Some(seen) = seen else {
        return Err(Error::Operational("the command did not finish".into()));
    };
    let show = |folder: &Value| folders().show(program, matches, folder);
    let snippet = &seen.snippet;
    let Some(change) = &seen.change else {
        let is = if attaches {
            "already has"
        } else {
            "does not have"
        };
        output.status(&format!(
            "no change needed: the folder {} {is} the snippet {snippet}; nothing changed",
            text(&seen.folder, "name")
        ));
        return show(&seen.folder);
    };
    let (verb, asked, to) = if attaches {
        ("attach", "Attach", "to")
    } else {
        ("detach", "Detach", "from")
    };
    let what = format!("the snippet {snippet} {to} the {}", change.reach.line());
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would {verb} {what}; nothing changed"));
        output.status(NOT_LIVE);
        let mut folder = seen.folder;
        folder["snippets"] = json!(change.names);
        return show(&folder);
    }
    let asks = !attaches && !matches.get_flag("force");
    if asks {
        confirm(&format!("{asked} {what}?"), false)?;
    } else {
        output.status(&format!("this {verb}es {what}"));
    }

    let mut has_changed = false;
    let mut now = Value::Null;
    let ended = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        if asks && look(program, matches, &connection, attaches).await? != seen {
            return Err(Error::Operational(
                "the snippet, the folder or what is below it has changed since the question, so nothing changed; run \
                 the command again"
                    .into(),
            ));
        }
        let client = FolderClient::new(connection.client(Service::Strata)?)?;
        client
            .update(text(&seen.folder, "id"), &change.body, None)
            .await?;
        has_changed = true;
        now = read(&client, text(&seen.folder, "id")).await?;
        let names = names_in(&now)?;
        if sorted(&names) != sorted(&change.names) {
            return Err(Error::Operational(
                "the folder now has other snippets than scm sent".into(),
            ));
        }
        let (lost, different) = other_changes(&seen.folder, &now);
        if !lost.is_empty() {
            return Err(Error::Operational(format!(
                "the folder has lost what was in {}",
                lost.join(", ")
            )));
        }
        output.status(&format!("{verb}ed {what}"));
        if !different.is_empty() {
            output.status(&format!(
                "the folder now has something else in {}, which scm did not change",
                different.join(", ")
            ));
        }
        if names != change.names {
            output.status(&format!(
                "the service has the snippets in another order: {}",
                names.join(", ")
            ));
        }
        Ok(())
    });
    if has_changed {
        output.status(NOT_LIVE);
    }
    ended.map_err(|error| match error {
        Error::Operational(why) if has_changed => Error::Operational(format!(
            "the service took the change, but {why}; look at the folder with `setup folders get`"
        )),
        Error::Interrupted(signal, None) if has_changed => {
            let done = Error::Operational("the service took the change".into());
            Error::Interrupted(signal, Some(Box::new(done)))
        }
        other => other,
    })?;
    show(&now)
}

/// What there is and what is to do. Two that are equal lead to the same change with the same reach.
#[derive(PartialEq)]
struct Seen {
    snippet: String,
    folder: Value,
    /// Nothing if the folder is as asked.
    change: Option<Change>,
}

#[derive(PartialEq)]
struct Change {
    names: Vec<String>,
    body: FolderUpdateModel,
    reach: Reached,
}

/// Reads all that the change needs, and sends nothing.
async fn look(
    program: Program,
    matches: &ArgMatches,
    connection: &Connection,
    attaches: bool,
) -> Result<Seen, Error> {
    let typed = |flag: &str| {
        let value = matches.get_one::<String>(flag);
        value.map(String::as_str).unwrap_or_default()
    };
    let find = async |word: &str| {
        snippets()
            .find(program, matches, connection, None, word)
            .await
    };
    let found = find(typed("item")).await?;
    let snippet = text(&found, "name").to_owned();
    if !is_name(&snippet) {
        return Err(Error::Operational(
            "the snippet has no name, or one that reads like an ID, and a folder has its snippets by name".into(),
        ));
    }
    if snippet != typed("item") {
        // It was found by its ID. If the answer has two of its name, `find` fails.
        let named = find(&snippet).await?;
        if !IdForm::Uuid.is_same(text(&named, "id"), text(&found, "id")) {
            return Err(Error::Operational(
                "another snippet has the same name, and a folder has its snippets by name, so scm does not know which \
                 one it would get"
                    .into(),
            ));
        }
    }

    let folders = folders();
    let found = folders.find(program, matches, connection, None, typed("folder"));
    let found = found.await?;
    let client = FolderClient::new(connection.client(Service::Strata)?)?;
    // A list may leave something out that would then be lost.
    let folder = read(&client, text(&found, "id")).await?;
    if is_firewall(&folder) {
        return Err(Error::Operational(
            "`--folder` is a firewall, and no command here changes one".into(),
        ));
    }
    let before = names_in(&folder)?;
    let mut names = before.clone();
    if !attaches {
        names.retain(|name| *name != snippet);
    } else if !names.contains(&snippet) {
        names.push(snippet.clone());
    }
    let body = if names == before {
        None
    } else {
        folders.changed(program, matches, &folder, &json!({ "snippets": names }))?
    };
    let change = match body {
        None => None,
        Some(body) => {
            let body = serde_json::from_value(body).map_err(|_| {
                Error::Operational("the SDK cannot send the folder as it is".into())
            })?;
            let all = folders.all(program, matches, connection, None).await?;
            Some(Change {
                names,
                body,
                reach: Reached::new(&all, &folder),
            })
        }
    };
    Ok(Seen {
        snippet,
        folder,
        change,
    })
}

async fn read(client: &FolderClient, id: &str) -> Result<Value, Error> {
    let unusable =
        || Error::Operational("the service answered with something else than the folder".into());
    let folder = client.get(id, None).await?;
    let folder = serde_json::to_value(folder).map_err(|_| unusable())?;
    if !IdForm::Uuid.is_same(text(&folder, "id"), id) {
        return Err(unusable());
    }
    Ok(folder)
}

/// The names of the snippets of a folder. Something else in the list could be the snippet that was asked for.
fn names_in(folder: &Value) -> Result<Vec<String>, Error> {
    let wrong = || {
        Error::Operational(
            "something in the `snippets` of the folder is no name of a snippet, so scm does not know what to change"
                .into(),
        )
    };
    let list = match &folder["snippets"] {
        Value::Null => return Ok(Vec::new()),
        list => list.as_array().ok_or_else(wrong)?,
    };
    let names = list.iter().map(|entry| {
        let name = entry.as_str().filter(|name| is_name(name));
        name.map(str::to_owned).ok_or_else(wrong)
    });
    names.collect()
}

/// The fields that were sent as they were, and that are now empty or gone, and those with something else in them. The
/// service may set a field itself, such as a time, so only the first are surely a loss.
fn other_changes(before: &Value, now: &Value) -> (Vec<String>, Vec<String>) {
    let is_empty = |value: &Value| match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    };
    let (mut lost, mut different) = (Vec::new(), Vec::new());
    for (name, value) in before.as_object().into_iter().flatten() {
        // The first two are not sent, and the snippets are compared on their own.
        if ["id", "children", "snippets"].contains(&name.as_str()) || is_empty(value) {
            continue;
        }
        if is_empty(&now[name]) {
            lost.push(format!("`{name}`"));
        } else if now[name] != *value {
            different.push(format!("`{name}`"));
        }
    }
    (lost, different)
}

/// A real tenant has names in the list. An ID there would mean that it is not always so.
fn is_name(text: &str) -> bool {
    !text.trim().is_empty() && !IdForm::Uuid.fits(text)
}

fn sorted(names: &[String]) -> Vec<&String> {
    let mut names: Vec<_> = names.iter().collect();
    names.sort();
    names
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}
