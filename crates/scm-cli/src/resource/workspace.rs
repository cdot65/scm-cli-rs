//! Turns what was typed after `--workspace` into the form that a call takes (DESIGN section 3).
//!
//! The Workspace Service has the UUID and the name of a workspace, and the AI Gateway also its slug. The
//! UUID joins the two.

use std::collections::HashMap;

use serde_json::Value;

use super::api::Link;
use super::describe::{IdForm, WorkspaceForm};
use super::item;
use super::page::Want;
use super::run::{Call, several};
use crate::airs;
use crate::connection::Connection;
use crate::error::Error;

/// Why the gateway may not list a workspace that exists.
const ONLY_ACTIVE: &str = "it lists only active workspaces that the service account may use";

/// The way to the default workspace, for somebody who typed the word that the API has for it.
const DEFAULT_HINT: &str = "; without `--workspace`, this acts in the default workspace";

/// What the help of a command says if the API has a word for the default workspace.
pub(crate) const WITHOUT_THE_FLAG: &str =
    "Without `--workspace`, this acts in the default workspace.";

/// The workspace that a command acts in.
#[derive(Clone)]
pub(crate) struct Workspace {
    /// What the calls take.
    pub(crate) value: String,
    /// What to call it in a sentence, such as `the workspace web (ID 7)`.
    pub(crate) label: String,
}

impl Workspace {
    /// The one that a command without `--workspace` acts in, if the API has a word for it.
    pub(super) fn without_the_flag(form: WorkspaceForm) -> Option<Self> {
        let WorkspaceForm::UuidUnlessDefault(word) = form else {
            return None;
        };
        Some(Self {
            value: word.into(),
            label: "the default workspace".into(),
        })
    }
}

/// The one workspace that `typed` names, in this `form`. A UUID is never taken for a name or a slug. Any
/// other word can be either, so both services are asked before it counts as unique or missing.
pub(super) async fn find(
    call: &Call<'_>,
    connection: &Connection,
    typed: &str,
    form: WorkspaceForm,
) -> Result<Workspace, Error> {
    look_up(call, connection, typed, form).await?
}

/// The same, but the inner error says that the gateway lists no such workspace, and nothing else went wrong.
pub(super) async fn look_up(
    call: &Call<'_>,
    connection: &Connection,
    typed: &str,
    form: WorkspaceForm,
) -> Result<Result<Workspace, Error>, Error> {
    let is_uuid = IdForm::Uuid.fits(typed);
    if is_uuid && form == WorkspaceForm::Uuid {
        return Ok(Ok(Workspace {
            value: typed.to_owned(),
            label: format!("the workspace {typed}"),
        }));
    }
    let service = airs::workspaces();
    let service = call.of(&service.spec, &service.calls);
    let gateway = airs::gateway::workspaces();
    let gateway = call.of(&gateway.spec, &gateway.calls);
    if is_uuid && let WorkspaceForm::UuidUnlessDefault(word) = form {
        let item = read(&service, connection, typed).await?;
        let item = item.ok_or_else(|| {
            Error::Operational(format!("there is no workspace with that ID{DEFAULT_HINT}"))
        })?;
        return unless_default(&service, &item, word).map(Ok);
    }

    let mut found = Vec::new();
    if !is_uuid {
        let is_named = |item: &Value| service.is_called(item, typed);
        let want = Want {
            name: Some(typed.to_owned()),
            filter: Some(&is_named),
            ..Want::all(None)
        };
        found = list(&service, connection, want).await?;
    }
    let is_from_service = !found.is_empty();
    let listed = list(&gateway, connection, Want::all(None)).await?;
    for item in &listed {
        let is_match = if is_uuid {
            has_id(item, typed)
        } else {
            gateway.is_called(item, typed)
        };
        let id = item::text(item, "/id").unwrap_or_default();
        if is_match && !found.iter().any(|known| has_id(known, &id)) {
            found.push(item.clone());
        }
    }
    let [workspace] = found.as_slice() else {
        if !found.is_empty() {
            let labels = found.iter().map(|item| gateway.label(item));
            return Err(several("an ID", labels));
        }
        return Ok(Err(if is_uuid {
            Error::Operational(format!(
                "the AI Gateway lists no workspace with that ID; {ONLY_ACTIVE}"
            ))
        } else {
            Error::Operational(format!(
                "there is no workspace with that name, ID or slug; the slugs come from the AI Gateway, \
                 and {ONLY_ACTIVE}{}",
                match form {
                    WorkspaceForm::UuidUnlessDefault(_) => DEFAULT_HINT,
                    WorkspaceForm::Uuid | WorkspaceForm::Slug => "",
                }
            ))
        }));
    };
    let label = gateway.label(workspace);
    let id = item::text(workspace, "/id").unwrap_or_default();
    let value = match form {
        WorkspaceForm::Uuid => id,
        WorkspaceForm::Slug => {
            let same = listed.iter().find(|item| has_id(item, &id));
            let slug = same.and_then(|item| item::text(item, "/slug"));
            let Some(slug) = slug else {
                return Ok(Err(Error::Operational(format!(
                    "the AI Gateway does not list {label}, so its slug is not known; {ONLY_ACTIVE}"
                ))));
            };
            slug
        }
        WorkspaceForm::UuidUnlessDefault(word) if is_from_service => {
            return unless_default(&service, workspace, word).map(Ok);
        }
        WorkspaceForm::UuidUnlessDefault(word) => {
            let item = read(&service, connection, &id).await?;
            let item = item.ok_or_else(|| {
                Error::Operational(format!(
                    "the Workspace Service does not have {label}, which the AI Gateway lists, so nothing \
                     says whether it is the default one"
                ))
            })?;
            return unless_default(&service, &item, word).map(Ok);
        }
    };
    Ok(Ok(Workspace { value, label }))
}

/// The slug of each workspace that the AI Gateway lists, by its UUID in lower case.
pub(super) async fn slugs(
    call: &Call<'_>,
    connection: &Connection,
) -> Result<HashMap<String, String>, Error> {
    let gateway = airs::gateway::workspaces();
    let gateway = call.of(&gateway.spec, &gateway.calls);
    let listed = list(&gateway, connection, Want::all(None)).await?;
    let pair = |item: &Value| {
        let id = item::text(item, "/id")?;
        Some((id.to_ascii_lowercase(), item::text(item, "/slug")?))
    };
    Ok(listed.iter().filter_map(pair).collect())
}

/// The UUID of `item`, or `word` if it is the default workspace. Only what the Workspace Service sent says
/// that: the wrong one of the two would make the API answer with nothing.
fn unless_default(service: &Call<'_>, item: &Value, word: &str) -> Result<Workspace, Error> {
    let label = service.label(item);
    let value = match (item["is_default"].as_bool(), item["status"].as_str()) {
        (Some(true), _) => word.to_owned(),
        (Some(false), status) => {
            // Not refused: the runtime service showed the items of one that was `broken`.
            if status != Some("active") {
                service.output.status(&format!(
                    "{label} has the status `{}`, so what the service answers for it may not be complete",
                    status.unwrap_or("unknown")
                ));
            }
            item::text(item, "/id").unwrap_or_default()
        }
        (None, _) => {
            return Err(Error::Operational(format!(
                "the Workspace Service does not say whether {label} is the default one"
            )));
        }
    };
    Ok(Workspace { value, label })
}

fn has_id(item: &Value, id: &str) -> bool {
    item::text(item, "/id").is_some_and(|own| IdForm::Uuid.is_same(&own, id))
}

async fn list(
    call: &Call<'_>,
    connection: &Connection,
    want: Want<'_>,
) -> Result<Vec<Value>, Error> {
    let link = link(call, connection)?;
    let listed = call.read(&link, want).await.map_err(of_the_lookup)?;
    Ok(listed.items)
}

/// The workspace with this UUID, or nothing if there is none.
async fn read(call: &Call<'_>, connection: &Connection, id: &str) -> Result<Option<Value>, Error> {
    let link = link(call, connection)?;
    call.read_whole(&link, id).await.map_err(of_the_lookup)
}

fn link(call: &Call<'_>, connection: &Connection) -> Result<Link, Error> {
    Ok(Link {
        client: connection.client(call.spec.service)?,
        scopes: HashMap::new(),
    })
}

/// It is not about what the command itself asks for.
fn of_the_lookup(error: Error) -> Error {
    match error {
        Error::Operational(why) => {
            Error::Operational(format!("the workspace could not be looked up: {why}"))
        }
        other => other,
    }
}
