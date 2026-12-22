//! `scm airs runtime scan-results search`: the scans that the dashboard lists in sessions, with what the scanner
//! has for each. It only reads.
//!
//! Two services answer, each with credentials of its own. Nothing is shown unless both answered everything that
//! was asked, and what is left out, unclear or gone is said. The API has an older call for this, which can
//! answer with nothing at all where there are scans, so it is not used.

use std::collections::HashSet;

use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::management::DashboardClient;
use scm_sdk::airs::scan::Scanner;
use serde_json::{Value, json};

use super::applications::window;
use super::connect;
use super::scan::{ALLOW, BLOCK};
use super::scan_lookup::{GROUP, UNCLEAR_VERDICT, conceal, count_unclear, results_of};
use super::sessions::{ask_about, read_scans, read_sessions, text};
use crate::cli::Globals;
use crate::connection::{self, Connection};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::resource::IdForm;
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const NOTE: &str = "It looks at the sessions that the dashboard lists for the last `--days`, and asks the scanner \
                    for the result of each scan in them. So it needs the client ID and secret of the tenant and \
                    also an API key or token of the scanner, which `tenant update` saves. A scan that the \
                    dashboard does not list in a session is not found.\n\n\
                    Read `verdict`, which is `allow`, `block` or `unclear`, as `lookup` shows it. If the scanner \
                    has no result for a scan, the scan is shown all the same, as `unclear`. `--action` goes by \
                    this verdict, and a message counts what it leaves out. The exit code is 0 for each of them.\n\n\
                    `--limit` counts scans, after `--action`. A scan can have several results. The order is that \
                    of the dashboard, which need not be the newest first. A message says if there may be more.\n\n\
                    Each session takes at least one request, and so do every five scans. `--action` may have to \
                    look at every scan of these days to find enough. If a request fails, the command fails and \
                    shows nothing. Text that was scanned is hidden.";

const NO_RESULT: &str = "the scanner has no result for this scan";

pub(super) fn command() -> Command {
    Command::new("search")
        .about("Find scans in the sessions of the last days, and show their results")
        .args([
            flags::any_days("1"),
            Arg::new("app-name")
                .long("app-name")
                .value_name("NAME")
                .help("Show only scans of applications with exactly this name"),
            Arg::new("action")
                .long("action")
                .value_name("VERDICT")
                .value_parser([ALLOW, BLOCK, UNCLEAR_VERDICT])
                .help("Show only results with this verdict of the scanner"),
            flags::limit(),
        ])
        .after_help(NOTE)
}

pub(super) fn search(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let app_name = text(matches, "app-name")?;
    let action = text(matches, "action")?;
    // Clap always has both.
    let days = matches.get_one::<u32>("days").copied().unwrap_or_default();
    let limit = matches.get_one::<u64>("limit").copied().unwrap_or_default();
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut done = None;
    runtime::block_on(|session| async {
        // First, so that nothing is asked if the tenant has no credential for it.
        let scanner = connection::scanner(program, &tenant, session.clone())?;
        let client = Connection::new(&tenant, session)?.client(Service::Apps)?;
        let mut search = Search {
            program,
            scanner,
            dashboard: connect(client)?.dashboard(),
            action,
            limit,
            known: HashSet::new(),
            waiting: Vec::new(),
            found: Vec::new(),
            may_have_more: false,
            has_session: false,
            left_out: 0,
            unclear_left_out: 0,
            shows_part_of_a_scan: false,
        };
        search.run(days, app_name).await?;
        done = Some(search);
        Ok(())
    })?;
    let search = done.ok_or_else(|| Error::Operational("the search did not finish".into()))?;

    let output = Output::new(&globals);
    search.explain(&output, days, app_name.is_some());
    let mut rows: Vec<_> = search.found.into_iter().flatten().collect();
    conceal(&output, &mut rows);
    count_unclear(&output, &rows);
    output.list(
        &[
            Column::new("Scan ID", "/scan_id"),
            Column::new("Request", "/req_id"),
            Column::new("Start time", "/dashboard/start_time"),
            Column::new("Application", "/dashboard/application_name"),
            Column::new("Session ID", "/dashboard/session_id"),
            Column::new("Status", "/status"),
            Column::new("Verdict", "/verdict"),
            Column::new("Why unclear", "/unclear_because"),
            Column::new("Category", "/result/category"),
            Column::new("Profile", "/result/profile_name"),
            Column::new("Report ID", "/result/report_id"),
        ],
        &rows,
    )
}

struct Search<'a> {
    program: Program,
    scanner: Scanner,
    dashboard: DashboardClient,
    /// Only results with this verdict are wanted.
    action: Option<&'a str>,
    /// How many scans are wanted.
    limit: u64,
    /// The ID of each scan that was looked at, in lower case.
    known: HashSet<String>,
    /// Scans that the scanner was not asked about yet, each with what the dashboard says about it.
    waiting: Vec<(String, Value)>,
    /// The results of each scan that has any that is wanted.
    found: Vec<Vec<Value>>,
    /// The limit left something that nobody looked at, or that is not shown.
    may_have_more: bool,
    /// There was a session of the application.
    has_session: bool,
    /// Results that `action` left out, and those of them without a clear verdict.
    left_out: usize,
    unclear_left_out: usize,
    /// There is a scan with some results that are wanted and some that are not.
    shows_part_of_a_scan: bool,
}

impl Search<'_> {
    /// Reads each list to where it is needed before it asks for anything else. A list that changes between two of
    /// its pages is an error, so nothing slow may come between them.
    async fn run(&mut self, days: u32, app_name: Option<&str>) -> Result<(), Error> {
        if self.limit == 0 {
            self.may_have_more = true;
            return Ok(());
        }
        let mut known = HashSet::new();
        // Most often each session has a scan that counts. If too few have, all sessions are listed.
        for most in [self.limit, u64::MAX] {
            let (sessions, is_cut) = self.sessions(days, app_name, most).await?;
            self.has_session |= !sessions.is_empty();
            for session in &sessions {
                let keys = ["session_id", "application_id", "application_name"];
                if !known.insert(keys.map(|key| session[key].to_string())) {
                    continue;
                }
                if self.has_enough() {
                    self.may_have_more = true;
                    break;
                }
                self.read(session, days, app_name.is_some()).await?;
            }
            if !is_cut {
                break;
            }
            if self.has_enough() {
                self.may_have_more = true;
                break;
            }
        }
        self.ask(1).await?;
        self.may_have_more |= !self.waiting.is_empty();
        Ok(())
    }

    /// The sessions of the application, or of all, until there are `most`. Also returns whether there may be more.
    async fn sessions(
        &self,
        days: u32,
        app_name: Option<&str>,
        most: u64,
    ) -> Result<(Vec<Value>, bool), Error> {
        let is_wanted =
            |session: &&Value| app_name.is_none_or(|name| session["application_name"] == name);
        let mut sessions = Vec::new();
        let is_cut = read_sessions(&self.dashboard, days, async |page: &[Value]| {
            sessions.extend(page.iter().filter(is_wanted).cloned());
            Ok(sessions.len() as u64 >= most)
        })
        .await
        .map_err(|error| from("the dashboard", error))?;
        Ok((sessions, is_cut))
    }

    /// No other session is needed.
    fn has_enough(&self) -> bool {
        let has = if self.action.is_some() {
            self.found.len()
        } else {
            // Each of them will be shown.
            self.waiting.len()
        };
        has as u64 >= self.limit
    }

    /// Takes in the scans of one session.
    async fn read(&mut self, session: &Value, days: u32, by_name: bool) -> Result<(), Error> {
        let (app, name) = (&session["application_id"], &session["application_name"]);
        let query = ask_about(&session["session_id"], app, name).map_err(|error| match error {
            Error::Operational(why) if !by_name => Error::Operational(format!(
                "{why}, so nothing is shown; `--app-name` searches the sessions of one application and passes \
                 over all others"
            )),
            other => other,
        });
        let mut query = query.map_err(|error| from("the dashboard", error))?;
        (query.time_interval, query.time_unit) = window(days);
        let dashboard = self.dashboard.clone();
        let (_, is_cut) = read_scans(dashboard, query, async |scans: &[Value]| {
            for scan in scans {
                self.add(session, scan)?;
            }
            Ok(self.has_enough())
        })
        .await
        .map_err(|error| from("the dashboard", error))?;
        self.may_have_more |= is_cut;
        // Without an action, all of them are asked for at the end.
        if self.action.is_some() {
            self.ask(GROUP).await?;
        }
        Ok(())
    }

    /// The dashboard lists each sub-request of a scan. The first one counts.
    fn add(&mut self, session: &Value, scan: &Value) -> Result<(), Error> {
        let id = scan["scan_id"].as_str().unwrap_or_default();
        if self.known.contains(&id.to_ascii_lowercase()) {
            return Ok(());
        }
        if self.has_enough() {
            self.may_have_more = true;
            return Ok(());
        }
        if !IdForm::Uuid.fits(id) {
            return Err(Error::Operational(
                "it named a scan with an ID that the scanner does not take, so nothing is shown"
                    .into(),
            ));
        }
        self.known.insert(id.to_ascii_lowercase());
        let about = json!({
            "application_id": session["application_id"],
            "application_name": session["application_name"],
            "session_id": session["session_id"],
            "start_time": scan["start_time"],
        });
        self.waiting.push((id.to_owned(), about));
        Ok(())
    }

    /// Asks for the results of the scans that wait for them, five at a time, while there are at least `least` and
    /// the limit is not reached.
    async fn ask(&mut self, least: usize) -> Result<(), Error> {
        while self.waiting.len() >= least && (self.found.len() as u64) < self.limit {
            let group = self.waiting.len().min(GROUP);
            let group = self.waiting.drain(..group).collect();
            self.ask_for(group).await?;
        }
        Ok(())
    }

    /// Gets the results of at most five scans, and keeps those that are wanted.
    async fn ask_for(&mut self, group: Vec<(String, Value)>) -> Result<(), Error> {
        let (ids, about): (Vec<_>, Vec<_>) = group.into_iter().unzip();
        let results = results_of(self.program, &self.scanner, &ids).await;
        let results = results.map_err(|error| from("the scanner", error))?;
        for ((id, about), mut rows) in ids.into_iter().zip(about).zip(results) {
            if rows.is_empty() {
                rows.push(json!({
                    "scan_id": id, "verdict": UNCLEAR_VERDICT, "unclear_because": NO_RESULT,
                }));
            }
            let all = rows.len();
            let is_unclear = |rows: &[Value]| {
                let unclear = rows.iter().filter(|row| row["verdict"] == UNCLEAR_VERDICT);
                unclear.count()
            };
            let unclear = is_unclear(&rows);
            rows.retain(|row| self.action.is_none_or(|action| row["verdict"] == action));
            self.left_out += all - rows.len();
            self.unclear_left_out += unclear - is_unclear(&rows);
            for row in &mut rows {
                row["dashboard"] = about.clone();
            }
            if rows.is_empty() {
                continue;
            }
            if self.found.len() as u64 == self.limit {
                self.may_have_more = true;
            } else {
                self.shows_part_of_a_scan |= rows.len() < all;
                self.found.push(rows);
            }
        }
        Ok(())
    }

    /// Says what the rows do not show.
    fn explain(&self, output: &Output, days: u32, by_name: bool) {
        let count = self.found.len();
        if self.may_have_more {
            let scans = if count == 1 { "scan" } else { "scans" };
            output.status(&format!(
                "showing {count} {scans}, because `--limit` ended the search; there may be more, and newer ones \
                 too, which a higher `--limit` shows"
            ));
        } else if self.known.is_empty() {
            let unit = if days == 1 { "day" } else { "days" };
            let what = if by_name && !self.has_session {
                "no session of an application with exactly that name in"
            } else if by_name {
                "no scans in the sessions of that application of"
            } else {
                "no scans in sessions of"
            };
            output.status(&format!(
                "the dashboard has {what} the last {days} {unit}; a larger `--days` looks back further"
            ));
        }
        if self.left_out > 0 {
            let results = if self.left_out == 1 {
                "result"
            } else {
                "results"
            };
            let mut message = format!("`--action` left out {} {results}", self.left_out);
            if self.unclear_left_out > 0 {
                let have = if self.unclear_left_out == 1 {
                    "has"
                } else {
                    "have"
                };
                message.push_str(&format!(
                    "; {} of them {have} no clear verdict, or no result at the scanner, so do not take them as \
                     allowed; `--action unclear` shows those",
                    self.unclear_left_out
                ));
            }
            if self.shows_part_of_a_scan {
                message.push_str(
                    "; a scan that is shown has other results too, which `scan-results lookup` shows",
                );
            }
            output.status(&message);
        }
        let rows = self.found.iter().flatten();
        match rows.filter(|row| row["unclear_because"] == NO_RESULT).count() {
            0 => {}
            gone => output.status(&format!(
                "the scanner has no result for {gone} of these scans; it may not keep it for that long, or it is \
                 not the one that did the scan"
            )),
        }
    }
}

/// The error with the service that it is about.
fn from(service: &str, error: Error) -> Error {
    match error {
        Error::Operational(why) => {
            let so = if why.contains("nothing is shown") {
                ""
            } else {
                ", so nothing is shown"
            };
            Error::Operational(format!("{service}: {why}{so}"))
        }
        other => other,
    }
}
