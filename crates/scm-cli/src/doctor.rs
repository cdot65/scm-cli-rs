//! `scm doctor`: checks that this machine can use the tenant (DESIGN section 6). It changes nothing.

use std::time::Duration;

use clap::{ArgMatches, Command};
use scm_sdk::data::Patch;
use scm_sdk::shared::tenancy::TenantServiceGroupsClient;
use scm_sdk::{ErrorKind, RequestOptions, Session};
use serde_json::{Value, json};

use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, explain};
use crate::output::{Column, Output};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant, inspect_files};

const COLUMNS: &[Column] = &[
    Column::new("Check", "/name"),
    Column::new("Status", "/status"),
    Column::new("Detail", "/detail"),
];

/// How long to wait for each answer. Longer than the SDK waits for a connection, so that an address
/// that does not answer is reported as one.
const PATIENCE: Duration = Duration::from_secs(15);

const UNREACHABLE: &str =
    "; check the address, its certificate, and the network and proxy of this machine";

pub(crate) fn command() -> Command {
    Command::new("doctor")
        .about("Check that this machine can use the selected tenant")
        .after_help(
            "Checks the version, the configuration folder and the tenant, then gets an access token \
             and reads from the API. Changes nothing. Exits 1 if a check fails.",
        )
}

pub(crate) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let mut report = Report::default();
    // Cannot fail: whether a newer version exists is not known on this machine.
    report.add("version", Ok(env!("CARGO_PKG_VERSION").into()));
    let private = report.add("configuration", check_files(program));

    let tenant = match Tenant::for_command(program, &globals) {
        Ok(tenant) => {
            let detail = format!("{}, TSG {}", tenant.name(), tenant.tsg_id());
            report.add("tenant", Ok(detail));
            Some(tenant)
        }
        Err(error) if private => {
            report.add("tenant", Err(error.to_string()));
            None
        }
        // The check before this one has said why.
        Err(_) => {
            report.skip("tenant", "configuration");
            None
        }
    };
    match tenant {
        Some(tenant) => runtime::block_on(|session| async {
            check_services(program, &tenant, session, &mut report).await;
            Ok(())
        })?,
        None => {
            report.skip("token", "tenant");
            report.skip("api", "tenant");
        }
    }

    Output::new(&globals).list(COLUMNS, &report.checks)?;
    if report.failed.is_empty() {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "failed checks: {}",
        report.failed.join(", ")
    )))
}

/// The outcome of a check and what to tell the user about it.
type Outcome = Result<String, String>;

#[derive(Default)]
struct Report {
    checks: Vec<Value>,
    failed: Vec<&'static str>,
}

impl Report {
    /// Returns whether the check passed.
    fn add(&mut self, name: &'static str, outcome: Outcome) -> bool {
        let passed = outcome.is_ok();
        let (status, detail) = match outcome {
            Ok(detail) => ("ok", detail),
            Err(detail) => {
                self.failed.push(name);
                ("failed", detail)
            }
        };
        self.push(name, status, &detail);
        passed
    }

    fn skip(&mut self, name: &str, needed: &str) {
        self.push(
            name,
            "skipped",
            &format!("needs the check `{needed}` to pass"),
        );
    }

    fn push(&mut self, name: &str, status: &str, detail: &str) {
        self.checks
            .push(json!({ "name": name, "status": status, "detail": detail }));
    }
}

fn check_files(program: Program) -> Outcome {
    let (folder, problems) = inspect_files(program).map_err(|error| error.to_string())?;
    if problems.is_empty() {
        return Ok(format!("{} is private", folder.display()));
    }
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    Err(problems.join("; "))
}

/// The checks that contact the tenant's own endpoints, and nothing else.
async fn check_services(program: Program, tenant: &Tenant, session: Session, report: &mut Report) {
    match sign_in(program, tenant, session).await {
        Ok(connection) => {
            let token = tenant.url(Service::Token);
            report.add("token", Ok(format!("{token} gave an access token")));
            report.add("api", ask(program, tenant, &connection).await);
        }
        Err(why) => {
            report.add("token", Err(why));
            report.skip("api", "token");
        }
    }
}

async fn sign_in(
    program: Program,
    tenant: &Tenant,
    session: Session,
) -> Result<Connection, String> {
    let connect = || Ok((Connection::new(tenant, session)?, once()?));
    let (connection, options) = connect().map_err(|error: Error| error.to_string())?;
    let result = connection.sign_in(&options).await;
    result.map_err(|error| {
        let hint = match (error.kind(), error.status()) {
            (ErrorKind::Authentication, Some(400 | 401)) => {
                format!("; correct them with `{}`", program.spell("tenant update"))
            }
            (ErrorKind::Authentication, Some(404 | 405)) => {
                wrong_endpoint(program, "--token-endpoint")
            }
            (ErrorKind::Transport, _) => UNREACHABLE.into(),
            _ => String::new(),
        };
        format!("{}: {}{hint}", tenant.url(Service::Token), explain(&error))
    })?;
    Ok(connection)
}

/// Lists the tenants that the service account can see. Any service account may ask that, whichever
/// products the tenant has, and the answer is short.
async fn ask(program: Program, tenant: &Tenant, connection: &Connection) -> Outcome {
    let connect = || {
        let groups = TenantServiceGroupsClient::new(connection.client(Service::Sase)?)?;
        Ok((groups, once()?))
    };
    let (groups, options) = connect().map_err(|error: Error| error.to_string())?;
    let url = tenant.url(Service::Sase);
    let result = groups.list(None, Some(&options)).await;
    // The SDK takes any JSON object, or no body at all, for a list. Another service may send those.
    let result = result.and_then(|answer| match answer.items {
        Patch::Value(_) => Ok(()),
        _ => Err(scm_sdk::Error::new(ErrorKind::Decode)),
    });
    match result {
        Ok(()) => Ok(format!("{url} answered")),
        Err(error) => {
            let hint = match (error.kind(), error.status()) {
                (ErrorKind::Http, Some(401)) => {
                    "; the token endpoint and the SASE endpoint may not belong together".into()
                }
                (ErrorKind::Http, Some(403)) => {
                    "; ask who manages the tenant to give the service account access".into()
                }
                (ErrorKind::Http, Some(404 | 405)) => wrong_endpoint(program, "--sase-endpoint"),
                (ErrorKind::Transport, _) => UNREACHABLE.into(),
                _ => String::new(),
            };
            Err(format!("{url}: {}{hint}", explain(&error)))
        }
    }
}

/// The hint for a server that answers but does not know the request.
fn wrong_endpoint(program: Program, flag: &str) -> String {
    let update = program.spell("tenant update");
    format!("; the endpoint may be wrong; `{update} {flag}` changes it")
}

/// One attempt, so that the report says what happened and not what a retry hid.
fn once() -> Result<RequestOptions, Error> {
    Ok(RequestOptions::with_timeout(PATIENCE)?.with_retries(0)?)
}
