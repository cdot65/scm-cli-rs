//! `scm airs gateway telemetry logs list`: a record of each request that the AI Gateway handled.
//!
//! No call gives one record, so there is no `get`.

use std::cell::Cell;
use std::rc::Rc;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::gateway::{AIGatewayLogsOptions, AIGatewayTelemetryClient};
use serde_json::Value;

use super::telemetry::{ask, failed, hide, hide_unknown, hide_unless_id, refused};
use super::telemetry_query::{ABOUT_WINDOW_OF_A_LIST, Window, note_quota, window_flags};
use crate::airs::whole;
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::PRIVATE;
use crate::resource::{Area, Failure, More, hide_suspects, read_by_page};
use crate::shortcut::Program;

/// The largest page is not documented.
const PAGE: u32 = 50;

/// The longest text that the SDK sends as a trace ID.
const LONGEST_TRACE: usize = 4096;

const NOTE: &str = "Costs are in cents, not in dollars. What people wrote or who they are may be private. So the user \
     is hidden without `--show-user`, and metadata values, request addresses and feedback always. Texts in fields \
     that scm does not know are hidden too. The records come in the order of the service. If the list changes while \
     scm reads it, the command fails: try again, or with an `--end` a few minutes ago.";

const COLUMNS: [Column; 7] = [
    Column::new("Time", "/created_at"),
    Column::new("Provider", "/ai_org"),
    Column::new("Model", "/ai_model"),
    Column::new("Status code", "/response_status_code"),
    Column::new("Tokens", "/total_units"),
    Column::new("Cost (cents)", "/cost"),
    Column::new("Trace ID", "/trace_id"),
];

pub(super) fn area() -> Area {
    let list = Command::new("list")
        .visible_alias("ls")
        .about("List the log records of requests")
        .arg(flags::workspace().required(true))
        .args(window_flags())
        .args([
            Arg::new("trace-id")
                .long("trace-id")
                .value_name("ID")
                .value_parser(trace_id)
                .help("Show only the records with this trace ID"),
            Arg::new("status-code")
                .long("status-code")
                .value_name("CODE")
                .value_parser(value_parser!(u32))
                .help("Show only the records with this HTTP status"),
            flags::limit(),
            flags::all().conflicts_with("limit"),
            show_user(),
        ])
        .after_help(format!("{ABOUT_WINDOW_OF_A_LIST} {NOTE}"));
    Area::new("logs", "Log records, one for each request").hand_written(list, self::list)
}

pub(super) fn show_user() -> Arg {
    Arg::new("show-user")
        .long("show-user")
        .action(ArgAction::SetTrue)
        .help("Show who sent the requests, which may be private")
}

pub(super) const USER_IS_HIDDEN: &str =
    "who sent the requests is hidden, because it may be private; `--show-user` shows it";

pub(super) const UNKNOWN_IS_HIDDEN: &str =
    "texts in fields that scm does not know are hidden, because nobody knows what they contain";

fn list(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let window = Window::typed_for_a_list(matches)?;
    let limit = matches.get_one("limit").copied();
    let limit: Option<u64> = limit.filter(|_| !matches.get_flag("all"));
    let trace_id = matches.get_one::<String>("trace-id").cloned();
    let status_code = matches.get_one::<u32>("status-code").copied();
    let shows_user = matches.get_flag("show-user");

    // What the pages say beside their records.
    let is_exceeded = Rc::new(Cell::new(false));
    let total = Rc::new(Cell::new(0));
    let (exceeded, last_total) = (Rc::clone(&is_exceeded), Rc::clone(&total));
    let (mut records, is_cut) = ask(program, matches, async |client, workspace| {
        // One for all pages. Without its two times, the SDK would read the clock for each.
        let mut asked = AIGatewayLogsOptions::new(window.of(workspace));
        asked.trace_id = trace_id;
        asked.status_code = status_code.map(Into::into);
        let page = async move |client: AIGatewayTelemetryClient, size: u32, page| {
            let mut asked = asked.clone();
            (asked.page_size, asked.current_page) = (Some(size.into()), Some(page));
            let options = without_response_defaults()?;
            let answer = client.logs(&asked, Some(&options)).await.map_err(refused)?;
            if !answer.success {
                return Err(failed().into());
            }
            exceeded.set(exceeded.get() || answer.data.is_quota_exceeded);
            let total = whole(answer.data.total)?;
            last_total.set(total);
            Ok::<_, Failure>((answer.data.records, More::Total(total)))
        };
        read_by_page(client, PAGE, "/id", limit, page).await
    })?;

    if records.len() as u64 > total.get() {
        return Err(Error::Operational(
            "the service sent more log records than it announced, so nothing is shown".into(),
        ));
    }

    let mut hidden = Hidden::default();
    for record in &mut records {
        *record = hidden.without_private(record, shows_user);
    }
    let output = Output::new(&Globals::from_matches(matches));
    let mut columns = COLUMNS.to_vec();
    if shows_user {
        columns.push(Column::new("User", "/_user"));
    }
    output.list(&columns, &records)?;
    if is_cut {
        output.status(&format!(
            "showing {} log records; there may be more, which `--all` shows",
            records.len()
        ));
    }
    note_quota(&output, is_exceeded.get(), "records may be missing");
    hidden.explain(&output);
    Ok(())
}

/// What was hidden in any record.
#[derive(Default)]
struct Hidden {
    user: bool,
    private: bool,
    key: bool,
    unknown: bool,
}

impl Hidden {
    fn without_private(&mut self, record: &Value, shows_user: bool) -> Value {
        let mut record = hide_suspects(record);
        for (name, value) in record.as_object_mut().into_iter().flatten() {
            match name.as_str() {
                "_user" => self.user |= !shows_user && hide(value, PRIVATE),
                // An address can have anything in its path, and a user can be in the metadata too.
                "metadataValue" | "request_url" | "feedback" => {
                    self.private |= hide(value, PRIVATE);
                }
                "api_key_id" | "license_id" => self.key |= hide_unless_id(value),
                "id"
                | "workspace_slug"
                | "ai_model"
                | "ai_org"
                | "total_units"
                | "cost"
                | "cost_unit"
                | "trace_id"
                | "is_proxy_call"
                | "created_at"
                | "is_success"
                | "cache_status"
                | "retry_success_count"
                | "mode"
                | "last_used_option_index"
                | "response_status_code"
                | "request_method"
                | "log_store_file_path_format"
                | "metadataKey"
                | "prompt_slug" => {}
                _ => self.unknown |= hide_unknown(value),
            }
        }
        record
    }

    fn explain(&self, output: &Output) {
        for (is_hidden, message) in [
            (self.user, USER_IS_HIDDEN),
            (
                self.private,
                "metadata values, request addresses and feedback are hidden, because they may be private",
            ),
            (
                self.key,
                "an API key ID or license ID that is no UUID is hidden, because it may be a key",
            ),
            (self.unknown, UNKNOWN_IS_HIDDEN),
        ] {
            if is_hidden {
                output.status(message);
            }
        }
    }
}

/// What the SDK would refuse after the sign-in, without saying what is wrong.
fn trace_id(text: &str) -> Result<String, &'static str> {
    let is_blank = text.chars().all(|c| c.is_whitespace() || c == '\u{feff}');
    let is_right = !is_blank && text.len() <= LONGEST_TRACE && !text.chars().any(char::is_control);
    is_right.then(|| text.to_owned()).ok_or("not a trace ID")
}
