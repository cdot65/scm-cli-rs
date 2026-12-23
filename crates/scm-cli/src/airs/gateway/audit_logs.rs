//! `scm airs gateway audit-logs list`: who managed what in the AI Gateway between two times.
//!
//! The service answers with the bodies and the headers of the requests as they were sent. `scm` shows only the fields
//! that it knows to be harmless. It sends the request with the SDK's client but not with the SDK's own call. That one
//! cannot ask for a page, and gets only the first 50 entries. It also insists on sixteen texts in every entry, and
//! fails if one of them is null.

use std::collections::HashSet;
use std::rc::Rc;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest, RemoteOutcome, Result as SdkResult};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::telemetry_query::Window;
use super::{Gateway, HOST};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::{HIDDEN, has_key};
use crate::resource::{Area, IdForm, More, read_by_page};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// The most entries on one page, by the vendor's documents.
const PAGE: u32 = 100;

/// Each keeps the entries whose field with the name of the flag, with `_` for `-`, is what was typed.
const FILTERS: [&str; 3] = ["user-id", "method", "action"];

const NOTE: &str = "The audit logs are those of the whole tenant. They have requests that only read something too: `--method` \
     tells them apart. The output has the user IDs, the network addresses and the \
     countries of people, and email addresses if the service uses them as user IDs, so take care who gets it.\n\n\
     The bodies, headers and query parameters of the requests can have secrets in them: `[redacted]` says that there \
     was one, and no flag shows them. The same mark hides what looks like a key in an address, which can also be a \
     long name or slug, and every field that scm does not know. `--output json` also has the IDs of the request, \
     the workspace and the tenant.\n\n\
     How far back the entries go is not known. If `--end` is not over yet, entries can be added while scm reads the \
     list. The command may then fail: try again, or use an earlier end.\n\n\
     The entries are in the order of the service, which need not be the newest first. `--user-id`, \
     `--method` and `--action` are applied by scm, which reads every entry of the window for that, and \
     `--limit` after them. The service leaves the action of most entries empty, so `--action` finds few.";

const COLUMNS: [Column; 13] = [
    Column::new("Time", "/timestamp"),
    Column::new("User", "/user_id"),
    Column::new("User type", "/user_type"),
    Column::new("Action", "/action"),
    Column::new("Resource type", "/resource_type"),
    Column::new("Method", "/method"),
    Column::new("Address", "/uri"),
    Column::new("Status code", "/response_status_code"),
    Column::new("Client IP", "/client_ip"),
    Column::new("Country", "/country"),
    Column::new("Body", "/request_body"),
    Column::new("Headers", "/request_headers"),
    Column::new("Query", "/query_params"),
];

pub(super) fn area() -> Area {
    let filter = |name: &'static str, value: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(value)
            .value_parser(NonEmptyStringValueParser::new())
    };
    let [user_id, method, action] = FILTERS;
    let list = Command::new("list")
        .visible_alias("ls")
        .about("List who managed what between two times")
        .args([
            flags::start().required(true),
            flags::end().required(true),
            filter(user_id, "ID").help("Show only what the user or the API key with this ID did"),
            filter(method, "METHOD")
                .help("Show only requests with this HTTP method, such as DELETE"),
            filter(action, "ACTION").help("Show only this action"),
            flags::limit(),
            flags::all().conflicts_with("limit"),
        ])
        .after_help(NOTE);
    Area::new("audit-logs", "Who managed what in the AI Gateway").hand_written(list, self::list)
}

fn list(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // First, so that nothing is sent if it is wrong.
    let window = Rc::new(Window::typed(matches)?);
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let is_filtered = FILTERS.iter().any(|flag| matches.contains_id(flag));
    let limit: Option<u64> = matches.get_one("limit").copied();
    let limit = limit.filter(|_| !matches.get_flag("all"));
    let (mut entries, mut is_cut) = (Vec::new(), false);
    let asked = Rc::clone(&window);
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let page = async move |gateway: Gateway, size, page| {
            let answer = ask(&gateway, &asked, size, page).await?;
            Ok::<_, Error>(read(answer, size)?)
        };
        // Nobody knows how many entries it takes to find enough.
        let most = limit.filter(|_| !is_filtered);
        // No document says that a request has only one entry, so one of an earlier page came again if all of it did.
        (entries, is_cut) = read_by_page(Gateway::connect(client)?, PAGE, "", most, page).await?;
        Ok(())
    })?;

    let received = entries.len();
    let repeated = repeated(&entries);
    for flag in FILTERS {
        if let Some(wanted) = matches.get_one::<String>(flag) {
            let field = flag.replace('-', "_");
            entries.retain(|entry| {
                let text = entry[&field].as_str();
                text.is_some_and(|text| text.eq_ignore_ascii_case(wanted))
            });
        }
    }
    let found = entries.len();
    if let Some(limit) = limit {
        entries.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    let is_outside = |entry: &&Value| {
        let time = entry["timestamp"].as_str();
        // Without a zone, nobody knows which time it is.
        let time = time.and_then(|time| OffsetDateTime::parse(time, &Rfc3339).ok());
        time.is_some_and(|time| !window.has(time))
    };
    let outside = entries.iter().filter(is_outside).count();
    let mut hidden = Hidden::default();
    for entry in &mut entries {
        hidden.conceal(entry);
    }

    let output = Output::new(&globals);
    output.list(&COLUMNS, &entries)?;
    if is_cut {
        output.status(&format!(
            "showing {received} audit log entries; there may be more, which `--all` shows"
        ));
    }
    if is_filtered {
        output.status(&format!(
            "{found} of the {received} audit log entries of the window match"
        ));
    }
    if entries.len() < found {
        output.status(&format!(
            "showing the first {} of {found} audit log entries, in the order of the service; `--all` shows the rest",
            entries.len()
        ));
    }
    if repeated > 0 {
        output.status(&format!(
            "{repeated} of the entries have the `request_id` of another one, so one may have come twice and another \
             one may be missing"
        ));
    }
    if outside > 0 {
        output.status(&format!(
            "{outside} of the entries shown are from outside the window that was asked for"
        ));
    }
    hidden.explain(&output);
    Ok(())
}

async fn ask(gateway: &Gateway, window: &Window, size: u32, page: u64) -> Result<Value, Error> {
    let [start, end] = window.in_milliseconds()?;
    let query = [
        ("start_time".into(), start),
        ("end_time".into(), end),
        ("current_page".into(), page.to_string()),
        ("page_size".into(), size.to_string()),
    ];
    let request = RawRequest::read("/audit-logs").query(query);
    // The SDK's client of the audit logs does not give out its connection. This one has the same, to the admin plane.
    let deployments = gateway.client.deployments();
    let answer = deployments.client().send_json(request, None).await;
    answer.map_err(|error| {
        // A slow sign-in and a refusal with a long body are not about the window.
        let is_too_much = matches!(error.kind(), ErrorKind::Limit | ErrorKind::Deadline)
            && error.remote_outcome() != RemoteOutcome::NotSent
            && error.status().is_none_or(|status| status < 300);
        match Error::of_gateway(error).before_the_change("nothing was changed") {
            Error::Operational(why) if is_too_much => {
                Error::Operational(format!("{why}; use a shorter window"))
            }
            other => other,
        }
    })
}

/// How many entries have the ID of an earlier one.
fn repeated(entries: &[Value]) -> usize {
    let mut seen = HashSet::new();
    let ids = entries
        .iter()
        .filter_map(|entry| entry["request_id"].as_str());
    ids.filter(|id| !id.is_empty() && !seen.insert(*id)).count()
}

/// The entries of one page of `size`, and whether there are more. The answer need not have a total.
fn read(mut answer: Value, size: u32) -> SdkResult<(Vec<Value>, More)> {
    let unreadable = || SdkError::new(ErrorKind::Decode);
    // An answer that is a list has no fields.
    let entries = match answer.get_mut("records").map(Value::take) {
        Some(Value::Array(entries)) if entries.iter().all(Value::is_object) => entries,
        _ => return Err(unreadable()),
    };
    let more = match &answer["total"] {
        Value::Null if answer["has_more"] == true => More::Yes,
        Value::Null => More::Unknown,
        total => match total.as_u64().ok_or_else(unreadable)? {
            total if total < entries.len() as u64 => More::Passed,
            // By the documents, the total is that of the page, and then a full one does not show whether it is the last.
            total if total == entries.len() as u64 && answer["has_more"] == true => More::Yes,
            total if total == entries.len() as u64 && total >= size.into() => More::Unknown,
            total => More::Total(total),
        },
    };
    Ok((entries, more))
}

/// What was hidden in any entry.
#[derive(Default)]
struct Hidden {
    request: bool,
    address: bool,
    unknown: bool,
}

impl Hidden {
    /// Leaves only what is known to be harmless. The mark takes the place of the whole value, so nothing shows what
    /// it was like.
    fn conceal(&mut self, entry: &mut Value) {
        for (name, value) in entry.as_object_mut().into_iter().flatten() {
            if value.is_null() || value == "" {
                continue;
            }
            // A list or an object in a field for a text could be a body.
            let is_plain = !value.is_array() && !value.is_object();
            match name.as_str() {
                "request_body" | "request_headers" | "query_params" if is_empty(value) => {}
                "request_body" | "request_headers" | "query_params" => {
                    self.request = true;
                    *value = HIDDEN.into();
                }
                "uri" if value.is_string() => {
                    let shown = address(value.as_str().unwrap_or_default());
                    self.address |= *value != shown;
                    *value = shown.into();
                }
                "timestamp"
                | "method"
                | "request_id"
                | "user_id"
                | "user_type"
                | "organisation_id"
                | "workspace_id"
                | "response_status_code"
                | "resource_type"
                | "action"
                | "client_ip"
                | "country"
                    if is_plain => {}
                _ => {
                    self.unknown = true;
                    *value = HIDDEN.into();
                }
            }
        }
    }

    fn explain(&self, output: &Output) {
        for (is_hidden, message) in [
            (
                self.request,
                "`request_body`, `request_headers` and `query_params` are always hidden, because they may have \
                 secrets in them",
            ),
            (
                self.address,
                "a part of an address that may be a secret is hidden",
            ),
            (
                self.unknown,
                "fields that scm does not know are hidden, because nobody knows what they contain",
            ),
        ] {
            if is_hidden {
                output.status(message);
            }
        }
    }
}

/// Whether there is nothing in it. The vendor describes what was sent with a request as JSON in a text.
fn is_empty(sent: &Value) -> bool {
    match sent {
        Value::String(text) => matches!(text.trim(), "{}" | "[]" | "null"),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

/// The address of a request without its query, and without each part of the path that could be a key. The ID of what
/// was changed stays, if it is a UUID, a slug that the service made, or short.
fn address(address: &str) -> String {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let (path, query) = address.split_at(end);
    let mut shown = String::new();
    let mut parts = path;
    for scheme in ["https://", "http://"] {
        if let Some(rest) = path.strip_prefix(scheme) {
            let (host, rest) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            shown.push_str(scheme);
            // The parts of a host are often long words.
            shown.push_str(match is_name(host) && !has_key(host) {
                true => host,
                false => HIDDEN,
            });
            parts = rest;
        }
    }
    let parts = parts.split('/').map(|part| match may_be_key(part) {
        true => HIDDEN,
        false => part,
    });
    shown.push_str(&parts.collect::<Vec<_>>().join("/"));
    if let Some(mark) = query.chars().next() {
        shown.push(mark);
        if query.len() > mark.len_utf8() {
            shown.push_str(HIDDEN);
        }
    }
    shown
}

/// Anything else can have a user name, a password or an encoded query in it.
fn is_name(part: &str) -> bool {
    let mut letters = part.chars();
    letters.all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

fn may_be_key(part: &str) -> bool {
    if IdForm::Uuid.fits(part) || is_slug(part) {
        return false;
    }
    // Some keys have dots in them.
    let whole = part.replace('.', "");
    let mut words = whole.split(['-', '_']);
    !is_name(part) || has_key(&whole) || words.any(|word| word.len() >= 16)
}

/// Whether it has the form of the slugs that the service makes, such as `ws-harbou-4f2a9c`: the kind, the start of
/// the name and six hexadecimal digits. They are as long as a short key.
fn is_slug(part: &str) -> bool {
    let is_small = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let Some((kind, rest)) = part.split_once('-') else {
        return false;
    };
    let Some((name, end)) = rest.rsplit_once('-') else {
        return false;
    };
    kind.len() == 2
        && kind.chars().all(|c| c.is_ascii_lowercase())
        && (1..=10).contains(&name.len())
        && name.chars().all(|c| is_small(c) || c == '-')
        && end.len() == 6
        && end.chars().all(|c| is_small(c) && c.is_ascii_hexdigit())
}
