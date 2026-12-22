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

/// The `form` of the one workspace that `typed` names. A UUID is never taken for a name or a slug. Any
/// other word can be either, so both services are asked before it counts as unique or missing.
pub(super) async fn find(
    call: &Call<'_>,
    connection: &Connection,
    typed: &str,
    form: WorkspaceForm,
) -> Result<String, Error> {
    let is_uuid = IdForm::Uuid.fits(typed);
    if is_uuid && form == WorkspaceForm::Uuid {
        return Ok(typed.to_owned());
    }
    let service = airs::workspaces();
    let service = call.of(&service.spec, &service.calls);
    let gateway = airs::gateway::workspaces();
    let gateway = call.of(&gateway.spec, &gateway.calls);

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
        return Err(if !found.is_empty() {
            several("an ID", found.iter().map(|item| gateway.label(item)))
        } else if is_uuid {
            Error::Operational(format!(
                "the AI Gateway lists no workspace with that ID; {ONLY_ACTIVE}"
            ))
        } else {
            Error::Operational(format!(
                "there is no workspace with that name, ID or slug; the slugs come from the AI Gateway, \
                 and {ONLY_ACTIVE}"
            ))
        });
    };
    let id = item::text(workspace, "/id").unwrap_or_default();
    match form {
        WorkspaceForm::Uuid => Ok(id),
        WorkspaceForm::Slug => {
            let same = listed.iter().find(|item| has_id(item, &id));
            same.and_then(|item| item::text(item, "/slug"))
                .ok_or_else(|| {
                    Error::Operational(format!(
                        "the AI Gateway does not list {}, so its slug is not known; {ONLY_ACTIVE}",
                        gateway.label(workspace)
                    ))
                })
        }
    }
}

fn has_id(item: &Value, id: &str) -> bool {
    item::text(item, "/id").is_some_and(|own| IdForm::Uuid.is_same(&own, id))
}

async fn list(
    call: &Call<'_>,
    connection: &Connection,
    want: Want<'_>,
) -> Result<Vec<Value>, Error> {
    let link = Link {
        client: connection.client(call.spec.service)?,
        scopes: HashMap::new(),
    };
    match call.read(&link, want).await {
        Ok(listed) => Ok(listed.items),
        // It is not about what the command itself asks for.
        Err(Error::Operational(why)) => Err(Error::Operational(format!(
            "the workspace could not be looked up: {why}"
        ))),
        Err(other) => Err(other),
    }
}
