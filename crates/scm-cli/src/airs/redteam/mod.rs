//! `scm airs redteam`: AI Red Teaming (DESIGN section 6). Each resource has a file of its own.

mod adapters;
mod categories;
mod channels;
mod devices;
mod eula;
mod instances;
mod languages;
mod prompt_set_files;
mod prompt_sets;
mod prompts;
mod properties;
mod registry_credentials;
mod scan;
mod scans;
mod targets;
mod targets_changes;
mod targets_probe;

use std::path::{Path, PathBuf};

use clap::ArgMatches;
use scm_sdk::airs::red_team::RedTeamClient;
use scm_sdk::airs::red_team::models::BaseResponse;
use scm_sdk::{Client, Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::Value;

use crate::cli::Globals;
use crate::connection::{Connection, under};
use crate::error::Error;
use crate::output::Column;
use crate::resource::{Area, ToldBy, Workspace, WorkspaceForm};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

/// The host of all three planes. The vendor's documents name `Sase`, and the SDK `Apps`.
const HOST: Service = Service::Apps;

/// What the header `x-workspace-id` takes. In a live check on 2026-12-30, only reading, anything else that a workspace
/// is called got HTTP 404.
const WORKSPACE: WorkspaceForm = WorkspaceForm::ScopeName(ToldBy::Sdk);

/// What the service answers to a change that has no item to show.
const ANSWER: &[Column] = &[
    Column::new("Message", "/message"),
    Column::new("Status", "/status"),
];

/// In the order from a target to a report, which the documents have too.
pub(super) fn area() -> Area {
    Area::new("redteam", "AI Red Teaming")
        .resource(targets::targets())
        .resource(adapters::adapters())
        .resource(channels::channels())
        .resource(prompt_sets::prompt_sets())
        .resource(prompts::prompts())
        .resource(properties::properties())
        .resource(categories::categories())
        .resource(languages::languages())
        .hand_written(scan::command(), scan::scan)
        .resource(scans::scans())
        .resource(instances::instances())
        .areas([devices::area(), registry_credentials::area()])
        .resource(eula::eula())
        .help_note(
            "Targets, adapters, channels, prompt sets with their prompts and properties, and scans belong to a \
             workspace, so their commands have `--workspace`. The rest belongs to none: `categories`, `languages`, \
             `instances`, `devices`, `registry-credentials`, `eula`, `targets metadata` and `targets starter-file` do \
             not have the flag.",
        )
}

/// The clients of the three planes, for a client of [`HOST`]. They name no workspace, and the service then uses the
/// default one.
fn connect(client: Client) -> SdkResult<RedTeamClient> {
    let plane = |path: &str| under(&client, &format!("/ai-red-teaming{path}"));
    RedTeamClient::new(
        plane("/data-plane")?,
        plane("/mgmt-plane")?.endpoint().clone(),
        plane("/data-plane/network-broker")?.endpoint().clone(),
    )
}

/// The same clients for what is in `workspace`. The SDK leaves it out of the requests that do not take it.
fn connect_in(client: Client, workspace: &Workspace) -> SdkResult<RedTeamClient> {
    let client = connect(client)?;
    match workspace.value.as_str() {
        "" => Ok(client),
        scope => client.with_workspace(scope),
    }
}

/// Runs `work` of a hand-written command in the workspace that was typed, or in the default one. An error that says
/// that the service may have acted then says where.
fn in_workspace<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(&Connection, RedTeamClient, &Workspace) -> Result<T, Error>,
) -> Result<T, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut result = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        // Every resource with a workspace finds the same one.
        let workspace = scans::scans();
        let workspace = workspace.find_workspace(program, matches, &connection);
        let workspace = workspace.await?;
        let client = connect_in(connection.client(HOST)?, &workspace)?;
        let done = work(&connection, client, &workspace).await;
        result = Some(done.map_err(|error| error.in_place(&format!(" in {}", workspace.label)))?);
        Ok(())
    })?;
    result.ok_or_else(|| Error::Operational("the command did not finish".into()))
}

/// The item of a hand-written command. Clap requires it, or the command has looked whether it is there.
fn item(matches: &ArgMatches) -> &str {
    let item = matches.get_one::<String>("item");
    item.map(String::as_str).unwrap_or_default()
}

/// What the SDK sends or has read.
fn to_json(value: impl Serialize) -> SdkResult<Value> {
    serde_json::to_value(value).map_err(|_| SdkError::new(ErrorKind::Decode))
}

fn wrong<T>(what: impl Into<String>) -> Result<T, Error> {
    Err(Error::Operational(what.into()))
}

/// What `--file` names. Standard input is `-`.
fn file(matches: &ArgMatches) -> &Path {
    let path = matches.get_one::<PathBuf>("file");
    path.map_or("-".as_ref(), PathBuf::as_path)
}

/// Whether a variable of an adapter, or a target's value for one, is no secret. One of a type that `scm` does not
/// know is a secret.
fn is_plain_variable(variable: &Value, _: &str) -> bool {
    variable["type"] == "VAR"
}

/// Fails if the service says that a change failed, although HTTP says that it did not. The message of the service
/// is left out, because it may have a prompt in it.
fn refuse_failure(answer: &BaseResponse) -> Result<(), Error> {
    let status = answer.status.as_f64();
    if status.is_some_and(|status| (200.0..300.0).contains(&status)) {
        return Ok(());
    }
    let status = status.unwrap_or_default();
    Err(Error::may_have_acted(&format!(
        "the service took the request, but its answer says that it failed, with the status {status}"
    )))
}
