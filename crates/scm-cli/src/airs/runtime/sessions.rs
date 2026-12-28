//! `scm airs runtime sessions`: what was scanned in a session. It only reads.
//!
//! Prompts, responses and who sent them are no secrets, so nothing hides them by itself, but they are
//! private. They are shown only when asked for, and never in an error or a status message.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::management::models::{
    DashboardSessionOverviewItem, DashboardSessionTransaction,
};
use scm_sdk::airs::management::{
    DashboardClient, DashboardScanContentQuery, DashboardSessionQuery,
    DashboardSessionTransactionQuery, DashboardSessionsOverviewQuery, DashboardTimeRangeQuery,
};
use scm_sdk::validation::Mode;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Map, Value, json};

use super::applications::{VIOLATIONS, applications, json as to_json, typed_window, window};
use super::{connect, on_dashboard, show_with_rows};
use crate::airs::{goes_on, or_with_nulls};
use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Format, Output};
use crate::resource::{
    Field, IdForm, Identity, More, Names, NewFile, Resource, hide_suspects, read_while,
};
use crate::shortcut::Program;
use crate::tenant::Service;
use crate::terminal;

/// The window in which a session is looked for. The SDK takes any number of days for this list, but at most 60
/// for that of the applications.
const LONGEST: u32 = 60;

/// The largest whole number that the SDK sends.
const LARGEST: u64 = 9_007_199_254_740_991;

/// The same for what is asked about a session, so that one that was found is not shown without its older scans.
const DAYS: &str = "60";

const NOTE: &str = "The session is looked for among those of the last 60 days, whatever `--days` says. \
                    `--days` limits which of its scans are found. With `--app-id` the session is not looked \
                    for, but the application is, among those of the last 60 days. Use it if two applications \
                    have a session with the same ID, if there are very many sessions, or for an older session, \
                    together with a `--days` that goes back far enough. A session that is listed under two \
                    names of one application cannot be shown.";

const CONTENT_NOTE: &str = "A prompt and its response may be private: people write about themselves and others. \
                            Without `--show-content` or `--to-file`, this says only how much there is. In \
                            `pretty` and `table`, a very long text is cut. The file is JSON and has all of it, \
                            also characters that can control a terminal. Of content other than the prompt and \
                            the response, `pretty` and `table` show only how much there is.";

/// Fields with something private, wherever they are in an answer.
const WHO: &[&str] = &["user_id", "user_ip"];
const WHAT: &[&str] = &["prompt", "response", "scan_contents"];

const PRIVATE: &str = "[hidden]";

/// The most items that `scm` asks for in one page.
const PAGE: u32 = 100;

/// What tells sessions with the same ID apart.
const APPLICATION: &[&str] = &["/application_id", "/application_name"];

pub(super) fn sessions() -> Resource<DashboardClient> {
    Resource::new(
        Names {
            name: "sessions",
            one: "session",
            about: "Sessions in which prompts and responses were scanned",
        },
        Identity::id(IdForm::Any, "/session_id").told_apart_by(APPLICATION),
        Service::Apps,
        |client| Ok(connect(client)?.dashboard()),
    )
    .fields([
        Field::read_only("application-name")
            .heading("Application")
            .in_list(),
        Field::read_only("application-id").in_list(),
        Field::read_only("last-session-activity")
            .heading("Last activity")
            .in_list(),
        Field::read_only("violation-status").in_list(),
        Field::read_only("violations")
            .at("/violation_breakdown/total")
            .in_list(),
    ])
    .days(flags::any_days("1"))
    .finds_only("those of the last 60 days")
    .list_by_offset(PAGE, async |client, query, offset| {
        page(&client, query.days().unwrap_or(LONGEST), query.size, offset).await
    })
    // The service wants the ID of the session, the ID and the name of the application and a window.
    .without_get()
    .hand_written(
        Command::new("get")
            .about("Show one session and its scans within `--days`")
            .args([flags::item(), app_id(), flags::any_days(DAYS)])
            .after_help(NOTE),
        get,
    )
    .hand_written(
        Command::new("transaction")
            .about("Show one scan of a session, without its content")
            .args([flags::item(), app_id()])
            .args(one_scan())
            .args([
                flags::any_days(DAYS),
                switch("show-user").help(
                    "Show the user ID and the IP address that the prompt came from, which may be private",
                ),
            ])
            .after_help(NOTE),
        transaction,
    )
    .hand_written(
        Command::new("content")
            .about("Say how much of the prompt and the response of one scan is stored, or show them")
            .args(one_scan())
            .args([
                switch("show-content").help("Show the prompt and the response"),
                flags::to_file().conflicts_with("show-content"),
            ])
            .after_help(CONTENT_NOTE),
        content,
    )
    .hand_written(
        Command::new("chart")
            .about("Show the number of sessions over time")
            .arg(flags::any_days("1")),
        chart,
    )
}

/// One page of the sessions of the last `days`, without what is private.
async fn page(
    client: &DashboardClient,
    days: u32,
    size: u32,
    offset: u64,
) -> SdkResult<(Vec<DashboardSessionOverviewItem>, More)> {
    let mut page = DashboardSessionsOverviewQuery::default();
    (page.time_interval, page.time_unit) = window(days);
    (page.limit, page.offset) = (Some(size.into()), Some(offset));
    let answer = client.sessions_overview(&page, None).await?;
    let total = answer.pagination.total_items.into_option();
    let more = goes_on(total, offset, answer.items.len())?;
    let rows = answer.items.into_iter().map(|row| {
        let mut row = serde_json::to_value(row)?;
        hide(&mut row, &[WHO, WHAT]);
        serde_json::from_value::<DashboardSessionOverviewItem>(row)
    });
    let rows = rows.collect::<Result<Vec<_>, _>>();
    Ok((rows.map_err(|_| SdkError::new(ErrorKind::Decode))?, more))
}

/// Gives `work` the sessions of the last `days`, as [`read_while`] does.
pub(super) async fn read_sessions(
    client: &DashboardClient,
    days: u32,
    work: impl AsyncFnMut(&[Value]) -> Result<bool, Error>,
) -> Result<bool, Error> {
    let call =
        async move |client: DashboardClient, size, offset| page(&client, days, size, offset).await;
    let client = client.clone();
    read_while(client, PAGE, "/session_id", APPLICATION, call, work).await
}

/// Gives `work` the scans of one session, as [`read_while`] does, and also returns what the service says about
/// the session itself. Nothing in either is hidden. It fails if an answer is about another session.
pub(super) async fn read_scans(
    client: DashboardClient,
    query: DashboardSessionQuery,
    mut work: impl AsyncFnMut(&[Value]) -> Result<bool, Error>,
) -> Result<(Value, bool), Error> {
    let asked = [
        ("/id", query.session_id.clone().into()),
        ("/application/id", query.app_id.clone().into()),
        ("/application/name", query.app_name.clone().into()),
    ];
    let of_scan = [
        ("/session_id", query.session_id.clone().into()),
        ("/application_id", query.app_id.clone().into()),
    ];
    // What the last page says about the session itself.
    let page = Rc::new(RefCell::new(None));
    let seen = Rc::clone(&page);
    let mut session = Value::Null;
    let is_cut = read_while(
        client,
        PAGE,
        "/scan_id",
        &["/scan_sub_req_id"],
        async move |client: DashboardClient, size, offset| {
            let mut query = query.clone();
            (query.limit, query.offset) = (Some(size.into()), Some(offset));
            let mut answer = client.session(&query, None).await?;
            let scans = std::mem::take(&mut answer.session_actions);
            let total = answer.pagination.total_items.clone().into_option();
            let more = goes_on(total, offset, scans.len())?;
            seen.replace(Some(answer));
            Ok((scans, more))
        },
        async |scans: &[Value]| {
            let own = to_json(page.take())?;
            refuse_another(&own, "session", &asked)?;
            for scan in scans {
                refuse_another(scan, "session", &of_scan)?;
            }
            if session.is_null() {
                session = own;
            }
            work(scans).await
        },
    )
    .await?;
    Ok((session, is_cut))
}

fn app_id() -> Arg {
    Arg::new("app-id")
        .long("app-id")
        .value_name("ID")
        .help("ID of the application that the session belongs to")
}

fn one_scan() -> [Arg; 2] {
    [
        Arg::new("scan-id")
            .long("scan-id")
            .value_name("ID")
            .required(true)
            .help("ID of the scan, as `sessions get` shows it"),
        // 0 is a sub-request, so this has no default.
        Arg::new("scan-sub-req-id")
            .long("scan-sub-req-id")
            .value_name("N")
            .value_parser(value_parser!(u64).range(..=LARGEST))
            .required(true)
            .help("Number of the sub-request in the scan, which can be 0"),
    ]
}

fn switch(name: &'static str) -> Arg {
    Arg::new(name).long(name).action(ArgAction::SetTrue)
}

/// Runs `work` with the question about the session that was typed.
fn on_session<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(DashboardClient, DashboardSessionQuery) -> Result<T, Error>,
) -> Result<T, Error> {
    let session = text(matches, "item")?;
    match text(matches, "app-id")? {
        Some(app) => {
            applications().on_item_with_id(program, matches, app, async |client, found| {
                let session = session.unwrap_or_default().into();
                work(
                    client,
                    ask_about(&session, &found[0]["id"], &found[0]["name"])?,
                )
                .await
            })
        }
        None => sessions().on_items(program, matches, async |client, found| {
            let found = &found[0];
            let (app, name) = (&found["application_id"], &found["application_name"]);
            work(client, ask_about(&found["session_id"], app, name)?).await
        }),
    }
}

pub(super) fn ask_about(
    session: &Value,
    app: &Value,
    name: &Value,
) -> Result<DashboardSessionQuery, Error> {
    let text = |value: &Value| {
        let text = value.as_str().filter(|text| !text.trim().is_empty());
        text.map(str::to_owned)
    };
    match (text(session), text(app), text(name)) {
        (Some(session), Some(app), Some(name)) => {
            Ok(DashboardSessionQuery::new(session, app, name))
        }
        _ => Err(Error::Operational(
            "the service named a session without the ID or the name of its application, and needs both to \
             say more about it"
                .into(),
        )),
    }
}

/// What was typed after a flag, or for the item. The service gets no blank text.
pub(super) fn text<'a>(matches: &'a ArgMatches, name: &str) -> Result<Option<&'a str>, Error> {
    let text = matches.get_one::<String>(name).map(String::as_str);
    if text.is_some_and(|text| text.trim().is_empty()) {
        let what = if name == "item" {
            "the item".into()
        } else {
            format!("`--{name}`")
        };
        return Err(Error::Usage(format!("{what} needs a value")));
    }
    Ok(text)
}

fn scan(matches: &ArgMatches) -> Result<(String, u64), Error> {
    // Clap requires both.
    let id = text(matches, "scan-id")?.unwrap_or_default().to_owned();
    let number = matches.get_one("scan-sub-req-id").copied();
    Ok((id, number.unwrap_or_default()))
}

/// Fails if the answer is about another one than `asked`, which has the pointer of each part of its identity.
fn refuse_another(answer: &Value, one: &str, asked: &[(&str, Value)]) -> Result<(), Error> {
    let is_same = |(pointer, asked): &(&str, Value)| {
        let own = answer.pointer(pointer);
        // A number may come in another form, such as 0.0.
        own == Some(asked)
            || own
                .and_then(Value::as_f64)
                .is_some_and(|own| Some(own) == asked.as_f64())
    };
    if asked.iter().all(is_same) {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "the service answered with another {one} than the one asked for"
    )))
}

/// Puts a mark in the place of what is private, and returns whether there was any.
pub(super) fn hide(value: &mut Value, names: &[&[&str]]) -> bool {
    let mut any = false;
    match value {
        Value::Array(list) => {
            for value in list {
                any |= hide(value, names);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                if !names.iter().any(|names| names.contains(&key.as_str())) {
                    any |= hide(value, names);
                } else if !value.is_null() {
                    *value = PRIVATE.into();
                    any = true;
                }
            }
        }
        _ => {}
    }
    any
}

fn get(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut answer = on_session(program, matches, async |client, mut query| {
        (query.time_interval, query.time_unit) = typed_window(matches);
        let mut scans = Vec::new();
        let keep = async |page: &[Value]| {
            scans.extend_from_slice(page);
            Ok(false)
        };
        let (mut session, _) = read_scans(client, query, keep).await?;
        session["session_actions"] = scans.into();
        if let Some(fields) = session.as_object_mut() {
            // It was that of the first page.
            fields.remove("pagination");
        }
        Ok(session)
    })?;
    hide(&mut answer, &[WHO, WHAT]);
    let columns = [
        Column::new("ID", "/id"),
        Column::new("Application", "/application/name"),
        Column::new("Application ID", "/application/id"),
        Column::new("Cloud", "/cloud"),
        Column::new("Source", "/source"),
        Column::new("Start time", "/start_time"),
        Column::new("End time", "/end_time"),
        Column::new("Last activity", "/last_session_activity"),
        Column::new("Violation status", "/violation_status"),
    ];
    let scans = [
        Column::new("Scan ID", "/scan_id"),
        Column::new("Sub-request", "/scan_sub_req_id"),
        Column::new("Status", "/status"),
        Column::new("Start time", "/start_time"),
        Column::new("Profile", "/profile_name"),
        Column::new("Kind", "/kind"),
        Column::new("Violations", "/violation_breakdown/total"),
    ];
    show_with_rows(
        matches,
        &hide_suspects(&answer),
        &columns,
        "/session_actions",
        &scans,
    )?;
    if answer["session_actions"]
        .as_array()
        .is_some_and(Vec::is_empty)
    {
        // Clap always has a value.
        let days = matches.get_one::<u32>("days").copied().unwrap_or_default();
        let unit = if days == 1 { "day" } else { "days" };
        Output::new(&Globals::from_matches(matches)).status(&format!(
            "the service has no scans of this session in the last {days} {unit}; a larger `--days` looks \
             back further"
        ));
    }
    Ok(())
}

fn transaction(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let (id, number) = scan(matches)?;
    let mut answer = on_session(program, matches, async |client, session| {
        let asked = [
            ("/session_id", session.session_id.clone().into()),
            ("/application_id", session.app_id.clone().into()),
            ("/application_name", session.app_name.clone().into()),
            ("/scan_id", id.clone().into()),
            ("/scan_sub_req_id", number.into()),
        ];
        let mut query = DashboardSessionTransactionQuery::new(
            session.session_id,
            session.app_id,
            session.app_name,
            id,
            number,
        );
        (query.time_interval, query.time_unit) = typed_window(matches);
        let answer = client.session_transaction(&query, None).await;
        // A real tenant had null for the latency of a scan with a finding.
        let again = client.session_transaction_raw(&query, None);
        let answer = or_with_nulls(answer, again, |answer| {
            DashboardSessionTransaction::parse(answer, Mode::Response)
        })
        .await?;
        refuse_another(&answer, "scan", &asked)?;
        Ok(answer)
    })?;
    hide(&mut answer, &[WHAT]);
    if !matches.get_flag("show-user") && hide(&mut answer, &[WHO]) {
        Output::new(&Globals::from_matches(matches)).status(
            "who sent the prompt is hidden, because it may be private; `--show-user` shows it",
        );
    }
    let columns = [
        Column::new("Session ID", "/session_id"),
        Column::new("Application", "/application_name"),
        Column::new("Application ID", "/application_id"),
        Column::new("Scan ID", "/scan_id"),
        Column::new("Sub-request", "/scan_sub_req_id"),
        Column::new("Transaction ID", "/transaction_id"),
        Column::new("Status", "/status"),
        Column::new("Start time", "/start_time"),
        Column::new("End time", "/end_time"),
        Column::new("Timed out", "/timeout"),
        Column::new("Profile", "/profile_name"),
        Column::new("Kind", "/kind"),
        Column::new("Tokens", "/tokens"),
        Column::new("Latency in ms", "/ai_traffic_latency_ms"),
        Column::new("Environment", "/attributes/environment"),
        Column::new("Model", "/attributes/model_name"),
        Column::new("User ID", "/attributes/user_id"),
        Column::new("User IP", "/attributes/user_ip"),
        Column::new("Violations", "/violation_breakdown/total"),
    ];
    show_with_rows(
        matches,
        &hide_suspects(&answer),
        &columns,
        "/detection_type_violation_breakdown",
        &VIOLATIONS,
    )
}

fn content(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let (id, number) = scan(matches)?;
    // Before the request, so that a path that does not work costs nothing.
    let file = matches.get_one::<PathBuf>("to-file").map(|path| {
        NewFile::for_data(
            path,
            "`--show-content` shows the content on standard output",
        )
    });
    let file = file.transpose()?;
    let answer = on_dashboard(program, matches, async |client| {
        let asked = [
            ("/scan_id", id.clone().into()),
            ("/sub_scan_req_id", number.into()),
        ];
        let query = DashboardScanContentQuery::new(id, number);
        let answer = to_json(client.scan_content(&query, None).await?)?;
        refuse_another(&answer, "scan", &asked)?;
        Ok(answer)
    })?;
    let sizes = sizes(&answer["scan_contents"]);
    let is_there = sizes.values().any(|size| !size.is_null());
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    const NONE: &str = "the service has no content for this scan";

    if let Some(file) = file {
        if !is_there {
            return Err(Error::Operational(format!("{NONE}, so there is no file")));
        }
        // As it is: whoever reads the file wants to know what was really sent.
        let path = file.save(format!("{answer:#}\n"))?;
        output.status(&format!("wrote the content to {}", path.display()));
        return Ok(());
    }

    let mut columns = vec![
        Column::new("Report ID", "/report_id"),
        Column::new("Scan ID", "/scan_id"),
        Column::new("Sub-request", "/sub_scan_req_id"),
        Column::new("Transaction ID", "/transaction_id"),
        Column::new("Prompt characters", "/characters/prompt"),
        Column::new("Response characters", "/characters/response"),
    ];
    let has_other = sizes.contains_key("other");
    if has_other {
        columns.push(Column::new("Other characters", "/characters/other"));
    }
    let mut shown = if matches.get_flag("show-content") {
        columns.extend([
            Column::new("Prompt", "/scan_contents/prompt"),
            Column::new("Response", "/scan_contents/response"),
        ]);
        hide_suspects(&answer)
    } else {
        // Nobody knows what is in a field that is new.
        let known = ["report_id", "scan_id", "sub_scan_req_id", "transaction_id"];
        known
            .iter()
            .map(|key| ((*key).to_owned(), answer[*key].clone()))
            .collect()
    };
    shown["characters"] = sizes.into();
    output.item(&columns, &shown)?;
    let is_long = |key: &str| {
        let text = shown["scan_contents"][key].as_str();
        text.is_some_and(terminal::is_too_long)
    };
    if !is_there {
        output.status(NONE);
    } else if !matches.get_flag("show-content") {
        output.status(
            "the content is not shown, because it may be private; `--show-content` shows it, and `--to-file` \
             writes it to a new file that only you can read",
        );
    } else if globals.format != Format::Json {
        if is_long("prompt") || is_long("response") {
            output.status("a very long text is cut; `--to-file` writes all of it");
        }
        if has_other {
            output.status(
                "there is content other than the prompt and the response; `--output json` shows it, and \
                 `--to-file` writes it to a new file that only you can read",
            );
        }
    }
    Ok(())
}

/// How many characters the content has. Null is no text, which is not the same as an empty one. What is
/// neither the prompt nor the response counts together, because even its name could say something.
fn sizes(contents: &Value) -> Map<String, Value> {
    let size = |value: &Value| match value {
        Value::Null => None,
        Value::String(text) => Some(text.chars().count()),
        other => Some(other.to_string().chars().count()),
    };
    let mut sizes = Map::new();
    let mut others = None;
    for key in ["prompt", "response"] {
        sizes.insert(key.into(), json!(size(&contents[key])));
    }
    for (key, value) in contents.as_object().into_iter().flatten() {
        if !sizes.contains_key(key)
            && let Some(size) = size(value)
        {
            others = Some(others.unwrap_or(0) + size);
        }
    }
    if let Some(others) = others {
        sizes.insert("other".into(), json!(others));
    }
    sizes
}

fn chart(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut answer = on_dashboard(program, matches, async |client| {
        let mut query = DashboardTimeRangeQuery::default();
        (query.time_interval, query.time_unit) = typed_window(matches);
        to_json(client.sessions_chart(&query, None).await?)
    })?;
    hide(&mut answer, &[WHO, WHAT]);
    let mut columns = vec![
        Column::new("Time", "/time"),
        Column::new("Sessions", "/total"),
        Column::new("Violating sessions", "/violating"),
    ];
    // Without the detection type. The last is the number of violations.
    columns.extend_from_slice(&VIOLATIONS[1..5]);
    columns.push(Column::new("Violations", "/violation_breakdown/total"));
    show_with_rows(
        matches,
        &hide_suspects(&answer),
        &[Column::new("Seconds per row", "/bucket_size_seconds")],
        "/buckets",
        &columns,
    )
}
