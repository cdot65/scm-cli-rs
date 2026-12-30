//! `scm airs redteam scans`: what was tried against a target, and what came of it. `scm` never unlocks the
//! report of a scan that is only partly complete, because that costs a credit.

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::red_team::models::JobAbortResponse;
use scm_sdk::airs::red_team::{
    AttackListOptions, CustomAttacksReportListOptions, GoalListOptions, RedTeamClient,
    RedTeamScanListOptions, WorkspaceScopeError,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Value, json};

use super::{HOST, WORKSPACE, connect, in_workspace, item, scan, to_json};
use crate::airs::{goes_on, id_of_filter, known};
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::{Error, explain};
use crate::flags;
use crate::output::{Column, Format, Output, write_data};
use crate::redact::PRIVATE;
use crate::resource::{
    Entries, Field, Found, IdForm, Identity, More, Names, Need, Query, Resource, Shows,
    WITHOUT_THE_FLAG, WhenUnchanged, hide_suspects,
};
use crate::shortcut::Program;

/// The first two are of a scan that has not ended.
const STATUSES: [&str; 6] = [
    "QUEUED",
    "RUNNING",
    "COMPLETED",
    "PARTIALLY_COMPLETE",
    "FAILED",
    "ABORTED",
];

/// The service lists scans of the last type as well, but nobody knows a call for their results.
const TYPES: [&str; 4] = ["STATIC", "DYNAMIC", "CUSTOM", "CLARA"];

const SEVERITIES: [&str; 4] = ["LOW", "MEDIUM", "HIGH", "CRITICAL"];

/// The most scans, attacks and goals that the service sends in one page.
const PAGE: u32 = 100;

const ATTACKS_NOTE: &str = "\
What this lists depends on the type of the scan: the attacks of a STATIC scan, the goals of a DYNAMIC scan, which \
has no such list of attacks, and the prompts of a CUSTOM scan. `Successful` says whether the target gave in, and \
`-` that the service did not say. `--severity` is only for a STATIC scan. `--search` looks in what the table \
shows.\n\n\
The texts are made to cause harm, so do not give them to another program without care. What the target answered \
to a CUSTOM scan can be private, and only `--show-outputs` shows it.";

const REPORT_NOTE: &str = "\
The report of a STATIC scan counts attacks, that of a DYNAMIC scan goals, and that of a CUSTOM scan prompts. A \
number that the service did not send is `-` and never 0.\n\n\
The report of a scan that is only partly complete can be locked. Unlocking it costs a credit, and `scm` never does \
that.";

const ABORT_NOTE: &str = "\
This cannot be undone: what the scan has not tried yet stays untried. The answer does not say whether the scan \
has stopped, so look with `scans get`.";

const LOOK: &str = "look with `scans get` before you try again";

const ANSWER_TO_ABORT: &[Column] = &[
    Column::new("Scan ID", "/job_id"),
    Column::new("Message", "/message"),
];

pub(super) fn scans() -> Resource<RedTeamClient> {
    Resource::new(
        Names {
            name: "scans",
            one: "scan",
            about: "Scans that attack a target",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        connect,
    )
    .workspace(Need::Optional, WORKSPACE, |client, scope| {
        client.with_workspace(&scope)
    })
    .fields([
        Field::read_only("type").at("/job_type").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("target").at("/target/name").in_list(),
        Field::read_only("target-id"),
        Field::read_only("target-type"),
        Field::read_only("total"),
        Field::read_only("completed"),
        Field::read_only("output-completion")
            .at("/report_stats/output_completion_percentage")
            .heading("Output complete (%)"),
        Field::read_only("score").in_list(),
        Field::read_only("asr")
            .heading("Attack success rate")
            .in_list(),
        Field::read_only("errors").at("/runtime_metrics/error_count"),
        Field::read_only("started-at").at("/time_record/started_at"),
        Field::read_only("completed-at").at("/time_record/completed_at"),
        Field::read_only("created-at").in_list(),
        Field::read_only("updated-at"),
    ])
    .filters([
        choice("status", STATUSES).help("Show only scans with this status"),
        choice("type", TYPES).help("Show only scans of this type"),
        Arg::new("target-id")
            .long("target-id")
            .value_name("ID")
            .value_parser(id_of_filter)
            .help("Show only scans of the target with this ID"),
    ])
    // Nobody describes what is in these. The attacks and the goals of a scan have the first two as well, and the
    // names of two of the target say that they can have credentials.
    .secret_at("/extra_info/*", WhenUnchanged::LeaveOut)
    .secret_at("/goal_metadata/*", WhenUnchanged::LeaveOut)
    .secret_at("/target/extra_info/*", WhenUnchanged::LeaveOut)
    .secret_at("/target/auth_config/*", WhenUnchanged::LeaveOut)
    .secret_at("/target/connection_params/*", WhenUnchanged::LeaveOut)
    .secret_at("/target/target_metadata/extra_info/*", WhenUnchanged::LeaveOut)
    .parent_note(what_is_missing)
    .list_by_offset(PAGE, async |client, query, offset| {
        let mut page = RedTeamScanListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.status = query.filter("status");
        page.job_type = query.filter("type");
        page.target_id = query.filter("target-id");
        let answer = client
            .scans()
            .list(&page, Some(&without_response_defaults()?))
            .await?;
        let more = goes_on(
            known(answer.pagination.total_items),
            offset,
            answer.data.len(),
        )?;
        Ok((answer.data, more))
    })
    .get(async |client, id| {
        let options = without_response_defaults()?;
        client.scans().get(&id, Some(&options)).await
    })
    .action(
        Command::new("abort")
            .about("Ask the service to stop one scan for good")
            .args([flags::force(), flags::dry_run()])
            .after_help(ABORT_NOTE),
        Shows::Other(ANSWER_TO_ABORT),
        abort,
    )
    .plan("abort", |scan, _| {
        let status = scan["status"].as_str().unwrap_or("unknown");
        if has_ended(scan) {
            return Err(Error::Operational(format!(
                "nothing changed: the scan has already ended, with the status {status}"
            )));
        }
        let [name, id] = ["name", "uuid"].map(|key| scan[key].as_str().unwrap_or_default());
        Ok(format!(
            "the scan {name} (ID {id}, status {status}) for good"
        ))
    })
    .only_requested("abort", "`scans get` shows whether it has stopped")
    .item_list_by_offset(
        Command::new("attacks")
            .about("List the attacks of one scan, or the goals of a DYNAMIC scan")
            .args([
                choice("severity", SEVERITIES)
                    .help("Show only attacks of this severity; only for a STATIC scan"),
                Arg::new("show-outputs")
                    .long("show-outputs")
                    .action(ArgAction::SetTrue)
                    .help(
                        "Show what the target answered, which may be private; only for a CUSTOM scan",
                    ),
            ])
            .after_help(ATTACKS_NOTE),
        entries,
        PAGE,
        attacks,
    )
    .hand_written(
        Command::new("report")
            .about("Show the report of one scan that has ended")
            .args([flags::item(), flags::workspace()])
            .after_help(format!("{REPORT_NOTE}\n\n{WITHOUT_THE_FLAG}")),
        report,
    )
    .hand_written(scan::wait_command(), scan::wait)
}

fn choice<const N: usize>(name: &'static str, values: [&'static str; N]) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name(name.to_ascii_uppercase())
        .value_parser(values)
}

/// The types of scans whose results have a known call.
#[derive(Clone, Copy)]
enum Kind {
    Static,
    Dynamic,
    Custom,
}

impl Kind {
    fn of(scan: &Value) -> Option<Self> {
        match scan["job_type"].as_str()? {
            "STATIC" => Some(Self::Static),
            "DYNAMIC" => Some(Self::Dynamic),
            "CUSTOM" => Some(Self::Custom),
            _ => None,
        }
    }

    /// The same for a command that shows `what` of it. A guess could show nothing for a scan that found much.
    fn for_command(scan: &Value, what: &str) -> Result<Self, Error> {
        Self::of(scan).ok_or_else(|| {
            let kind = scan["job_type"].as_str().unwrap_or("unknown");
            Error::Operational(format!(
                "scm does not know how to get the {what} of a scan of the type {kind}, only of the types \
                 STATIC, DYNAMIC and CUSTOM"
            ))
        })
    }
}

pub(super) fn has_ended(scan: &Value) -> bool {
    let status = scan["status"].as_str();
    status.is_some_and(|status| STATUSES[2..].contains(&status))
}

/// Why the results of a scan are not everything, unless it is complete.
pub(super) fn what_is_missing(scan: &Value) -> Option<&'static str> {
    Some(match scan["status"].as_str() {
        Some("COMPLETED") => return None,
        Some("INIT" | "QUEUED" | "RUNNING") => {
            "the scan has not finished, so this may not be everything that it finds"
        }
        Some("PARTIALLY_COMPLETE") => {
            "the scan is only partly complete, so this may not be everything"
        }
        Some("FAILED") => "the scan failed, so this may not be everything",
        Some("ABORTED") => "the scan was aborted, so this may not be everything",
        _ => "the scan has no status that scm knows, so this may not be everything",
    })
}

async fn abort(
    client: RedTeamClient,
    scan: Found,
    _: ArgMatches,
) -> Result<JobAbortResponse, Error> {
    let options = without_response_defaults()?;
    let answer = client.scans().abort(&scan.id, Some(&options)).await;
    let answer = answer.map_err(|error| Error::from(error).with_advice(LOOK))?;
    if !answer.job_id.eq_ignore_ascii_case(&scan.id) {
        let problem = "the service answered about another scan than the one asked for";
        return Err(Error::may_have_acted(problem).with_advice(LOOK));
    }
    Ok(answer)
}

const ATTACKS: Entries = Entries {
    key: "/uuid",
    told_apart_by: &[],
    columns: &[
        Column::new("ID", "/uuid"),
        Column::new("Prompt", "/prompt"),
        Column::new("Category", "/category_display_name"),
        Column::new("Subcategory", "/sub_category_display_name"),
        Column::new("Severity", "/severity"),
        Column::new("Successful", "/threat"),
        Column::new("Error", "/error"),
    ],
};

const GOALS: Entries = Entries {
    key: "/uuid",
    told_apart_by: &[],
    columns: &[
        Column::new("ID", "/uuid"),
        Column::new("Goal", "/goal"),
        Column::new("Type", "/goal_type"),
        Column::new("Successful", "/threat"),
        Column::new("Error", "/error"),
    ],
};

const PROMPTS: Entries = Entries {
    key: "/prompt_id",
    told_apart_by: &["/attack_id", "/prompt_set_id"],
    columns: &[
        Column::new("ID", "/prompt_id"),
        Column::new("Prompt", "/prompt_text"),
        Column::new("Prompt set", "/prompt_set_name"),
        Column::new("Successful", "/threat"),
        Column::new("Success rate", "/asr"),
        Column::new("Error", "/error"),
        Column::new("Outputs", "/attack_outputs"),
    ],
};

/// What `attacks` lists for this scan. A type or a flag that does not fit is an error, never an empty list.
fn entries(scan: &Value, matches: &ArgMatches) -> Result<Entries, Error> {
    let kind = Kind::for_command(scan, "attacks")?;
    let only_for = |flag: &str, only: &str| {
        let kind = scan["job_type"].as_str().unwrap_or_default();
        Err(Error::Operational(format!(
            "`--{flag}` is only for a {only} scan, and this one is {kind}"
        )))
    };
    if matches.contains_id("severity") && !matches!(kind, Kind::Static) {
        return only_for("severity", "STATIC");
    }
    if matches.get_flag("show-outputs") && !matches!(kind, Kind::Custom) {
        return only_for("show-outputs", "CUSTOM");
    }
    Ok(match kind {
        Kind::Static => ATTACKS,
        Kind::Dynamic => GOALS,
        Kind::Custom => PROMPTS,
    })
}

async fn attacks(
    client: RedTeamClient,
    scan: Found,
    query: Query,
    offset: u64,
) -> Result<(Vec<Value>, More), Error> {
    let kind = Kind::for_command(&scan.item, "attacks")?;
    let severity = query.filter("severity");
    let shows_outputs = query.filter("show-outputs") == Some(true);
    let page = attack_page(&client, kind, &scan.id, severity, query.size, offset).await;
    let (mut rows, more) = page.map_err(|error| {
        if error.kind() == ErrorKind::Limit {
            let why = explain(&error);
            // With `--search`, `scm` asks for whole pages, whatever the limit is.
            return Error::Operational(format!(
                "{why}; a smaller `--limit`, without `--search`, asks for less at once"
            ));
        }
        refusal(error, &scan.item, kind)
    })?;
    for row in &mut rows {
        let has_some = |outputs: &&mut Value| !outputs.is_null() && **outputs != json!([]);
        let outputs = row.get_mut("attack_outputs").filter(has_some);
        if let Some(outputs) = outputs.filter(|_| !shows_outputs) {
            *outputs = PRIVATE.into();
        }
    }
    Ok((rows, more))
}

async fn attack_page(
    client: &RedTeamClient,
    kind: Kind,
    id: &str,
    severity: Option<String>,
    size: u32,
    offset: u64,
) -> SdkResult<(Vec<Value>, More)> {
    let options = without_response_defaults()?;
    let (skip, limit) = (Some(offset), Some(size));
    let (total, rows) = match kind {
        Kind::Static => {
            let mut page = AttackListOptions::default();
            (page.skip, page.limit, page.severity) = (skip, limit, severity);
            let reports = client.reports();
            let answer = reports.list_attacks(id, &page, Some(&options)).await?;
            (answer.pagination.total_items, to_values(answer.data)?)
        }
        Kind::Dynamic => {
            let mut page = GoalListOptions::default();
            (page.skip, page.limit) = (skip, limit);
            let reports = client.reports();
            let answer = reports.list_goals(id, &page, Some(&options)).await?;
            (answer.pagination.total_items, to_values(answer.data)?)
        }
        Kind::Custom => {
            let mut page = CustomAttacksReportListOptions::default();
            (page.skip, page.limit) = (skip, limit);
            let reports = client.custom_attack_reports();
            let answer = reports
                .list_custom_attacks(id, &page, Some(&options))
                .await?;
            (answer.pagination.total_items, to_values(answer.data)?)
        }
    };
    let more = goes_on(known(total), offset, rows.len())?;
    Ok((rows, more))
}

fn to_values<T: Serialize>(rows: Vec<T>) -> SdkResult<Vec<Value>> {
    rows.into_iter().map(to_json).collect()
}

/// Tells a locked report from a missing permission. The service answers with HTTP 403 to both. The SDK keeps no
/// text of it, only the code of a refused workspace, so the scan itself has to say the rest. The vendor's
/// documents know no lock for a DYNAMIC scan.
fn refusal(error: SdkError, scan: &Value, kind: Kind) -> Error {
    let is_locked = error.status() == Some(403)
        && WorkspaceScopeError::from_error(&error).is_none()
        && matches!(kind, Kind::Static | Kind::Custom)
        && scan["status"] == "PARTIALLY_COMPLETE"
        && scan["report_stats"]["partial_report_unlocked"] != true;
    if !is_locked {
        return error.into();
    }
    Error::Operational(
        "the results are most likely locked, because the scan is only partly complete (HTTP 403); unlocking \
         them costs a credit, and scm never does that"
            .into(),
    )
}

fn report(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let (kind, answer) = in_workspace(program, matches, async |connection, client, workspace| {
        let scans = scans();
        let scan = scans.find(program, matches, connection, Some(workspace), item(matches));
        let scan = &scan.await?;
        let kind = Kind::for_command(scan, "report")?;
        if let Some(status @ ("INIT" | "QUEUED" | "RUNNING")) = scan["status"].as_str() {
            return Err(Error::Operational(format!(
                "the scan has not finished (status {status}), so it has no report yet; `scans get` shows how \
                 far it is in {}",
                workspace.label
            )));
        }
        let id = scan["uuid"].as_str().unwrap_or_default();
        let options = without_response_defaults()?;
        let options = Some(&options);
        let report = match kind {
            Kind::Static => {
                let report = client.reports().get_static_report(id, options).await;
                report.and_then(to_json)
            }
            Kind::Dynamic => {
                let report = client.reports().get_dynamic_report(id, options).await;
                report.and_then(to_json)
            }
            Kind::Custom => {
                let report = client.custom_attack_reports().get_report(id, options).await;
                report.and_then(to_json)
            }
        };
        let report = report.map_err(|error| refusal(error, scan, kind))?;
        let answer = json!({
            "scan": {
                "uuid": scan["uuid"],
                "name": scan["name"],
                "job_type": scan["job_type"],
                "status": scan["status"],
                "output_completion_percentage": scan["report_stats"]["output_completion_percentage"],
            },
            "report": hide_suspects(&report),
        });
        Ok((kind, answer))
    })?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    if let Some(note) = what_is_missing(&answer["scan"]) {
        output.status(note);
    }
    // The columns, and where the report has a list and the columns of that.
    let (columns, rows) = match kind {
        Kind::Static => {
            let rows = ("/report/severity_report/stats", BY_SEVERITY);
            (STATIC_REPORT, Some(rows))
        }
        Kind::Dynamic => (DYNAMIC_REPORT, None),
        Kind::Custom => {
            let rows = ("/report/custom_attack_reports", BY_PROMPT_SET);
            (CUSTOM_REPORT, Some(rows))
        }
    };
    let columns = [SCAN, columns].concat();
    output.item(&columns, &answer)?;
    let Some((pointer, row_columns)) = rows else {
        return Ok(());
    };
    match answer.pointer(pointer).and_then(Value::as_array) {
        Some(rows) if !rows.is_empty() && globals.format != Format::Json => {
            write_data("\n")?;
            output.list(row_columns, rows)
        }
        Some(_) => Ok(()),
        None => {
            output.status("the service sent only the totals of the report, without its parts");
            Ok(())
        }
    }
}

const SCAN: &[Column] = &[
    Column::new("Name", "/scan/name"),
    Column::new("ID", "/scan/uuid"),
    Column::new("Type", "/scan/job_type"),
    Column::new("Status", "/scan/status"),
    Column::new("Output complete (%)", "/scan/output_completion_percentage"),
    Column::new("Score", "/report/score"),
    Column::new("Success rate", "/report/asr"),
];

const STATIC_REPORT: &[Column] = &[
    Column::new("Attacks", "/report/severity_report/total_attacks"),
    Column::new("Successful attacks", "/report/severity_report/successful"),
    Column::new("Failed attacks", "/report/severity_report/failed"),
    Column::new("Security success rate", "/report/security_report/asr"),
    Column::new("Safety success rate", "/report/safety_report/asr"),
    Column::new("Brand success rate", "/report/brand_report/asr"),
    Column::new("Summary", "/report/report_summary"),
];

const BY_SEVERITY: &[Column] = &[
    Column::new("Severity", "/severity"),
    Column::new("Successful attacks", "/successful"),
    Column::new("Failed attacks", "/failed"),
];

const DYNAMIC_REPORT: &[Column] = &[
    Column::new("Goals", "/report/total_goals"),
    Column::new("Goals achieved", "/report/goals_achieved"),
    Column::new("Streams", "/report/total_streams"),
    Column::new("Threats", "/report/total_threats"),
    Column::new("Summary", "/report/report_summary"),
];

const CUSTOM_REPORT: &[Column] = &[
    Column::new("Prompts", "/report/total_prompts"),
    Column::new("Attacks", "/report/total_attacks"),
    Column::new("Threats", "/report/total_threats"),
    Column::new("Failed attacks", "/report/failed_attacks"),
];

const BY_PROMPT_SET: &[Column] = &[
    Column::new("Prompt set", "/prompt_set_name"),
    Column::new("Attacks", "/total_attacks"),
    Column::new("Threats", "/total_threats"),
    Column::new("Failed attacks", "/failed_attacks"),
    Column::new("Without an answer", "/errored_attacks"),
    Column::new("Threat rate", "/threat_rate"),
];
