//! `scm airs runtime scan-results lookup` and `scan-reports lookup`: what the scanner has for the IDs of
//! scans or reports. It only reads.
//!
//! The rows come in any order, and one ID can have several, so they are matched by their IDs. Either every ID
//! has its rows or nothing is shown. What a row has of what was scanned is private, as in [`super::scan`].

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::Result as SdkResult;
use scm_sdk::airs::scan::Scanner;
use scm_sdk::airs::scan::models::{ScanIdResult, ThreatScanReport};
use scm_sdk::data::Patch;
use serde_json::{Value, json};

use super::applications::json as to_json;
use super::scan::{ALLOW, BLOCK, PRIVATE, explain_scanner, problems};
use super::scan_search;
use super::sessions::hide;
use crate::cli::Globals;
use crate::connection;
use crate::error::Error;
use crate::output::{Column, Format, Output};
use crate::resource::{Area, IdForm, hide_suspects};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// The most IDs that the scanner takes in one request.
pub(super) const GROUP: usize = 5;

/// The longest ID that the SDK sends, in bytes.
const LONGEST_ID: usize = 1024;

/// More fields with what was scanned or who sent it, which reports have, or a scan that names its application.
const PIECES: &[&str] = &[
    "all_code_blocks",
    "app_user",
    "code_block",
    "dbs_snippets",
    "explanation",
    "input",
    "output",
    "pi_snippets",
    "snippets",
    "tc_snippets",
    "url",
];

/// The verdict of a result that has none that is clear.
pub(super) const UNCLEAR_VERDICT: &str = "unclear";

/// In the place of a word that could be taken for a clear verdict.
const UNCLEAR: &str = "[unclear]";

const RESULTS_NOTE: &str = "Read `verdict`: it is `allow` or `block` only if the scan is complete and the scanner \
                            clearly said so. For anything else, such as a scan that is not finished or a check \
                            that failed or timed out, it is `unclear`, and so it is if the scanner does not say \
                            whether one did. `unclear_because` says why: do not take it as allowed. The exit \
                            code is 0 for each of the three.\n\n\
                            One scan can have several results. If an ID has none, or a request fails, the \
                            command fails and shows nothing. Text that was scanned is hidden.";

const REPORTS_NOTE: &str = "A report says what each check found, and not whether the scan as a whole was \
                            allowed: `scan-results lookup` shows that.\n\n\
                            One ID can have several reports. If an ID has none, or a request fails, the \
                            command fails and shows nothing. Text that was scanned is hidden, also the \
                            snippets, code and web addresses in it.";

/// What is looked up.
struct Kind {
    flag: &'static str,
    /// What the ID belongs to.
    of: &'static str,
    /// What the scanner has for an ID.
    row: &'static str,
    form: IdForm,
}

const RESULTS: Kind = Kind {
    flag: "scan-id",
    of: "scan",
    row: "result",
    form: IdForm::Uuid,
};

const REPORTS: Kind = Kind {
    flag: "report-id",
    of: "report",
    row: "report",
    form: IdForm::Any,
};

pub(super) fn areas() -> [Area; 2] {
    let lookup = |about: &'static str, kind: &Kind, help: &'static str, note: &'static str| {
        Command::new("lookup")
            .about(about)
            .arg(
                Arg::new(kind.flag)
                    .long(kind.flag)
                    .value_name("ID")
                    .action(ArgAction::Append)
                    .required(true)
                    .help(help),
            )
            .after_help(note)
    };
    [
        Area::new("scan-results", "Results of earlier scans")
            .hand_written(
                lookup(
                    "Show the results of scans, by the IDs of the scans",
                    &RESULTS,
                    "ID of a scan, which is a UUID; can be repeated",
                    RESULTS_NOTE,
                ),
                results,
            )
            .hand_written(scan_search::command(), scan_search::search),
        Area::new(
            "scan-reports",
            "Reports on what the checks of earlier scans found",
        )
        .hand_written(
            lookup(
                "Show what each check found, by the IDs of the reports",
                &REPORTS,
                "ID of a report, as a scan and its result show it; can be repeated",
                REPORTS_NOTE,
            ),
            reports,
        ),
    ]
}

fn results(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut rows = look_up(program, matches, &RESULTS, results_of)?;
    let output = Output::new(&Globals::from_matches(matches));
    conceal(&output, &mut rows);
    count_unclear(&output, &rows);
    output.list(
        &[
            Column::new("Scan ID", "/scan_id"),
            Column::new("Request", "/req_id"),
            Column::new("Status", "/status"),
            Column::new("Verdict", "/verdict"),
            Column::new("Why unclear", "/unclear_because"),
            Column::new("Category", "/result/category"),
            Column::new("Found in prompt", "/result/prompt_detected"),
            Column::new("Found in response", "/result/response_detected"),
            Column::new("Profile", "/result/profile_name"),
            Column::new("Session ID", "/result/session_id"),
            Column::new("Report ID", "/result/report_id"),
        ],
        &rows,
    )
}

/// Says how many of the results are unclear.
pub(super) fn count_unclear(output: &Output, rows: &[Value]) {
    let unclear = rows.iter().filter(|row| row["verdict"] == UNCLEAR_VERDICT);
    match unclear.count() {
        0 => {}
        count => output.status(&format!(
            "{count} of {} results {} no clear verdict; do not take that as allowed",
            rows.len(),
            if count == 1 { "has" } else { "have" }
        )),
    }
}

/// The results of each scan in `ids`, as [`in_groups`] returns them, each with its verdict. What was scanned is
/// still in them.
pub(super) async fn results_of(
    program: Program,
    scanner: &Scanner,
    ids: &[String],
) -> Result<Vec<Vec<Value>>, Error> {
    let ask = async |ids: &[String]| scanner.query_by_scan_ids(ids, None).await;
    results_from(program, ids, ask).await
}

/// The same for a caller that has to see what kind of failure a request had.
pub(super) async fn results_from(
    program: Program,
    ids: &[String],
    ask: impl AsyncFn(&[String]) -> SdkResult<Vec<ScanIdResult>>,
) -> Result<Vec<Vec<Value>>, Error> {
    let own = |row: &ScanIdResult| {
        let of_result = match &row.result {
            // The SDK requires this ID, so an empty one is all that a missing one can be.
            Patch::Value(result) if !result.scan_id.is_empty() => Some(result.scan_id.clone()),
            _ => None,
        };
        [row.scan_id.clone().into_option(), of_result]
    };
    in_groups(program, &RESULTS, ids, ask, own, judged).await
}

/// The row with a verdict that nobody can take for another. If it is unclear, no other field says `allow`.
fn judged(row: ScanIdResult) -> Result<Value, Error> {
    let is_complete = row.status.clone().into_option().is_some_and(|status| {
        ["complete", "completed"]
            .iter()
            .any(|complete| status.eq_ignore_ascii_case(complete))
    });
    let mut why = Vec::new();
    if !is_complete {
        why.push("its status is not complete");
    }
    match &row.result {
        Patch::Value(result) => why.extend(problems(result)),
        Patch::Null | Patch::Unset => why.push("it has no result"),
    }
    let mut row = to_json(row)?;
    if why.is_empty() {
        row["verdict"] = row["result"]["action"].clone();
        return Ok(row);
    }
    row["verdict"] = UNCLEAR_VERDICT.into();
    row["unclear_because"] = why.join(", ").into();
    for pointer in ["/action", "/category", "/result/action", "/result/category"] {
        // That something was found stays true.
        if let Some(word) = row.pointer_mut(pointer)
            && *word != BLOCK
            && *word != "malicious"
        {
            *word = UNCLEAR.into();
        }
    }
    Ok(row)
}

fn reports(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut rows = look_up(program, matches, &REPORTS, reports_of)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    conceal(&output, &mut rows);
    if globals.format != Format::Json {
        rows = rows.into_iter().flat_map(by_detection).collect();
    }
    output.list(
        &[
            Column::new("Report ID", "/report_id"),
            Column::new("Scan ID", "/scan_id"),
            Column::new("Request", "/req_id"),
            Column::new("Scanned", "/detection/data_type"),
            Column::new("Check", "/detection/detection_service"),
            Column::new("Found", "/detection/verdict"),
            Column::new("Action", "/detection/action"),
        ],
        &rows,
    )
}

async fn reports_of(
    program: Program,
    scanner: &Scanner,
    ids: &[String],
) -> Result<Vec<Vec<Value>>, Error> {
    let own = |row: &ThreatScanReport| [row.report_id.clone().into_option(), None];
    let ask = async |ids: &[String]| scanner.query_by_report_ids(ids, None).await;
    let show = |row| {
        let mut row = to_json(row)?;
        for detection in detections(&mut row) {
            if let Some(action) = detection.get_mut("action")
                && *action != ALLOW
                && *action != BLOCK
            {
                *action = UNCLEAR.into();
            }
        }
        Ok(row)
    };
    in_groups(program, &REPORTS, ids, ask, own, show).await
}

fn detections(report: &mut Value) -> &mut [Value] {
    let list = report
        .get_mut("detection_results")
        .and_then(Value::as_array_mut);
    list.map(Vec::as_mut_slice).unwrap_or_default()
}

/// A row for each detection of the report, or one if it has none, so that each report is there.
fn by_detection(mut report: Value) -> Vec<Value> {
    let mut found: Vec<_> = detections(&mut report)
        .iter_mut()
        .map(Value::take)
        .collect();
    if found.is_empty() {
        found.push(Value::Null);
    }
    let row = |detection| {
        json!({
            "report_id": report["report_id"], "scan_id": report["scan_id"], "req_id": report["req_id"],
            "detection": detection,
        })
    };
    found.into_iter().map(row).collect()
}

/// Hides what is private or looks like a secret, and says so.
pub(super) fn conceal(output: &Output, rows: &mut [Value]) {
    let mut any = false;
    for row in rows {
        any |= hide(row, &[PRIVATE, PIECES]);
        *row = hide_suspects(row);
    }
    if any {
        output.status("there is text that was scanned, which is hidden because it may be private");
    }
}

/// Asks for everything that was typed. Returns the rows in the order of the flags, or an error that names each
/// ID without one.
fn look_up(
    program: Program,
    matches: &ArgMatches,
    kind: &Kind,
    ask: impl AsyncFn(Program, &Scanner, &[String]) -> Result<Vec<Vec<Value>>, Error>,
) -> Result<Vec<Value>, Error> {
    let ids = ids(matches, kind)?;
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut found = Vec::new();
    runtime::block_on(|session| async {
        let scanner = connection::scanner(program, &tenant, session)?;
        found = ask(program, &scanner, &ids).await?;
        Ok(())
    })?;
    let missing: Vec<_> = found
        .iter()
        .enumerate()
        .filter(|(_, rows)| rows.is_empty())
        .map(|(index, _)| name(&ids, index))
        .collect();
    if missing.is_empty() {
        return Ok(found.into_iter().flatten().collect());
    }
    Err(Error::Operational(format!(
        "the scanner has no {} for {}, so nothing is shown",
        kind.row,
        missing.join(", ")
    )))
}

/// The rows of each of `ids`, which has none twice, in the same order. Those of an ID that the scanner says
/// nothing about are empty. It fails if any request does. `own` returns every ID that a row says it is about,
/// and `show` what is made of it.
async fn in_groups<T>(
    program: Program,
    kind: &Kind,
    ids: &[String],
    ask: impl AsyncFn(&[String]) -> SdkResult<Vec<T>>,
    own: impl Fn(&T) -> [Option<String>; 2],
    show: impl Fn(T) -> Result<Value, Error>,
) -> Result<Vec<Vec<Value>>, Error> {
    let mut found = Vec::new();
    let groups = ids.chunks(GROUP);
    let count = groups.len();
    for (index, group) in groups.enumerate() {
        let rows = ask(group).await.map_err(|error| {
            let why = explain_scanner(program, &error);
            let which = match count {
                1 => "a request".into(),
                _ => format!("request {} of {count}", index + 1),
            };
            Error::Operational(format!("{which} failed, so nothing is shown: {why}"))
        })?;
        let mut of_group: Vec<_> = group.iter().map(|_| Vec::new()).collect();
        for row in rows {
            let own = own(&row);
            let is_about = |id: &String| {
                own.iter().any(Option::is_some)
                    && own.iter().flatten().all(|own| kind.form.is_same(own, id))
            };
            let place = group.iter().position(is_about).ok_or_else(|| {
                Error::Operational(format!(
                    "the scanner sent a {} that nobody asked for, so nothing is shown",
                    kind.row
                ))
            })?;
            of_group[place].push(show(row)?);
        }
        found.append(&mut of_group);
    }
    Ok(found)
}

/// What was typed, without an ID that is there already.
fn ids(matches: &ArgMatches, kind: &Kind) -> Result<Vec<String>, Error> {
    let mut ids: Vec<String> = Vec::new();
    for id in matches.get_many::<String>(kind.flag).into_iter().flatten() {
        if id.trim().is_empty() {
            return Err(Error::Usage(format!("`--{}` needs a value", kind.flag)));
        }
        // The SDK refuses the same, but does not say what is wrong.
        let is_one = id.len() <= LONGEST_ID && !id.contains(|c: char| c == ',' || c.is_control());
        if !is_one || !kind.form.fits(id) {
            let form = match kind.form {
                IdForm::Uuid => "which is a UUID",
                IdForm::Hex24 => "which has 24 hexadecimal digits",
                IdForm::Pulid => "which has 29 capital letters and digits",
                IdForm::Any => "without a comma",
            };
            return Err(Error::Usage(format!(
                "`--{}` takes the ID of one {}, {form}; repeat the flag for more",
                kind.flag, kind.of
            )));
        }
        if !ids.iter().any(|known| kind.form.is_same(known, id)) {
            ids.push(id.clone());
        }
    }
    Ok(ids)
}

/// How an error names one of `ids`. A text in another form than the scanner's could be anything, such as a key.
fn name(ids: &[String], index: usize) -> String {
    let id = &ids[index];
    if IdForm::Uuid.fits(id.strip_prefix('R').unwrap_or(id)) {
        return id.clone();
    }
    format!(
        "ID number {}, which does not look like one (an ID that is given twice counts once)",
        index + 1
    )
}
