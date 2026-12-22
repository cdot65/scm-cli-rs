//! `scm airs runtime`: runtime security (DESIGN section 6). Each resource has a file of its own.

mod api_keys;
mod applications;
mod consumption;
mod customer_apps;
mod deployment_profiles;
mod exception_patterns;
mod profile_prune;
mod profile_revisions;
mod profiles;
mod scan;
mod scan_batch_state;
mod scan_batches;
mod scan_lookup;
mod scan_search;
mod sessions;
mod topic_eval;
mod topic_rows;
mod topics;

use clap::ArgMatches;
use scm_sdk::airs::management::{DashboardClient, ManagementClient};
use scm_sdk::data::FiniteNumber;
use scm_sdk::{Client, Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::Value;

use crate::cli::Globals;
use crate::connection::{Connection, under};
use crate::error::Error;
use crate::output::{Column, Format, Output, write_data};
use crate::resource::{Area, More};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

pub(super) fn area() -> Area {
    Area::new("runtime", "Runtime security")
        .resource(api_keys::api_keys())
        .resource(applications::applications())
        .resource(customer_apps::customer_apps())
        .resource(deployment_profiles::deployment_profiles())
        .resource(exception_patterns::exception_patterns())
        .resource(profiles::profiles())
        .resource(sessions::sessions())
        .resource(topics::topics())
        .hand_written(scan::command(), scan::scan)
        .areas([scan_batches::area()])
        .areas(scan_lookup::areas())
}

/// The clients of the management API, for a client of `Service::Apps`. Those that have a workspace send
/// `workspace_default`, because nobody knows yet which form of another one the service takes.
fn connect(client: Client) -> SdkResult<ManagementClient> {
    ManagementClient::new(under(&client, "/aisec")?)
}

/// Runs `work` with the client of the dashboard, for a command that is not about an item.
fn on_dashboard<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(DashboardClient) -> Result<T, Error>,
) -> Result<T, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut result = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(Service::Apps)?;
        result = Some(work(connect(client)?.dashboard()).await?);
        Ok(())
    })?;
    result.ok_or_else(|| Error::Operational("the command did not finish".into()))
}

/// Whether a list of the dashboard goes on after a page that starts at `offset` and has `received` items.
fn goes_on(total: Option<FiniteNumber>, offset: u64, received: usize) -> SdkResult<More> {
    let Some(total) = total else {
        return Ok(More::Unknown);
    };
    // A total that these items already pass says nothing about what is left.
    let seen = offset.saturating_add(received as u64);
    let total = total.as_u64();
    let total = total.filter(|total| *total >= seen || received == 0);
    let total = total.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    Ok(More::Total(total))
}

/// Shows an answer that has a list in it at `rows`: first the answer itself, then a row for each. As JSON it
/// is the answer.
fn show_with_rows(
    matches: &ArgMatches,
    answer: &Value,
    columns: &[Column],
    rows: &str,
    row_columns: &[Column],
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    output.item(columns, answer)?;
    match answer[rows].as_array() {
        Some(rows) if !rows.is_empty() && globals.format != Format::Json => {
            write_data("\n")?;
            output.list(row_columns, rows)
        }
        _ => Ok(()),
    }
}
