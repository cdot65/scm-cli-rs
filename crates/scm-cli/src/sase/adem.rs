//! `scm sase adem <report> get`: what Autonomous Digital Experience Management (ADEM) measured.
//!
//! Each report is one answer, a singleton. One table has all 13, with what the vendor's document allows for each, and
//! one function asks for any of them. The one real tenant that was asked had no
//! data, so what nobody knows is said in the help.

use std::future::Future;
use std::pin::Pin;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::prisma_access::adem::{
    AdemClient, AdemEndpointType, AdemQueryOptions, AdemResponse, AdemResponseType,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::insights::{hide, own_columns};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Format, Output};
use crate::resource::Area;
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::trace;

/// The latest time that the vendor's document allows, in 2038.
const LATEST: i64 = 2_147_483_648;

const NOTE: &str = "\
With one real tenant, every report but `route-hops` gave an answer on 2026-12-26, without data. `route-hops` was always \
refused with HTTP 400.

The report is about the last day, unless `--days`, or `--start` and `--end`, say something else. Without `--start`, \
`--days` counts back from `--end`, and without `--end` the window ends now. Times are sent as whole seconds.

A tenant below the registered one can be chosen with `--sub-tenant`, which takes its TSG ID. scm cannot see whether it \
is below, or whether the service heeds it: `tenantServiceGroup` in the JSON says whose report it is. A tenant without a \
license for ADEM gets an error.

What you type after `--filter` and the other flags is sent as it is. A text in a filter needs double quotes, or the \
service refuses it: `--filter 'Entity.user==\"nobody\"'`. `--output json` has the whole answer. The other \
formats have a row for each point in time, group or hop, with the names of the service. A message says so if they leave \
out something, such as the counts of a time series. Whether an answer says that \
there is more is not known: a message says so if some may be missing.

A report can name people and their devices, so take care who gets the output. A text whose name looks like that of a \
secret is hidden.";

type Answer<'a> = Pin<Box<dyn Future<Output = SdkResult<AdemResponse>> + Send + 'a>>;

struct Report {
    name: &'static str,
    about: &'static str,
    /// What else help says of it.
    note: &'static str,
    /// The choices of `--endpoint-type` and of `--response-type`, both required. Without any, there is no flag.
    endpoints: &'static [&'static str],
    responses: &'static [&'static str],
    needs_filter: bool,
    /// Which of [`MORE`] it takes.
    takes: &'static [&'static str],
    ask: for<'a> fn(&'a AdemClient, &'a AdemQueryOptions) -> Answer<'a>,
}

macro_rules! ask {
    ($call:ident) => {
        |client, query| Box::pin(client.$call(query, None))
    };
}

const AGENTS: &[&str] = &["muAgent", "rnAgent"];
const ENDPOINTS: &[&str] = &["muAgent", "rnAgent", "muProbe", "rnProbe"];

const POINTS: &[&str] = &["summary", "timeseries"];
const GROUPED: &[&str] = &[
    "summary",
    "timeseries",
    "grouped-summary",
    "grouped-timeseries",
];
const NOT_GROUPED_DISTRIBUTION: &[&str] = &[
    "summary",
    "timeseries",
    "distribution",
    "grouped-summary",
    "grouped-timeseries",
];
const EVERY: &[&str] = &[
    "summary",
    "timeseries",
    "distribution",
    "grouped-summary",
    "grouped-timeseries",
    "grouped-distribution",
];

const INCLUDE: &str = "include";
const GROUP_BY: &str = "group-by";
const RESULT_FILTER: &str = "result-filter";
const PAGE: &str = "page";
const DISTRIBUTION_BY: &str = "distribution-by";
const DISTRIBUTION_SCORE: &str = "distribution-score";

static REPORTS: [Report; 13] = [
    Report {
        name: "agent-properties",
        about: "Devices with an agent, and who uses them",
        note: "It has the name of the user, that of the computer, its public address and its place.",
        endpoints: AGENTS,
        responses: POINTS,
        needs_filter: true,
        takes: &[INCLUDE],
        ask: ask!(agent_properties),
    },
    Report {
        name: "agent-metric",
        about: "Measurements of agents",
        note: "",
        endpoints: AGENTS,
        responses: &["timeseries", "grouped-summary"],
        needs_filter: false,
        takes: &[GROUP_BY],
        ask: ask!(agent_metric),
    },
    Report {
        name: "agent-score",
        about: "Scores of agents",
        note: "",
        endpoints: AGENTS,
        responses: NOT_GROUPED_DISTRIBUTION,
        needs_filter: false,
        takes: &[INCLUDE, GROUP_BY, RESULT_FILTER, PAGE, DISTRIBUTION_BY],
        ask: ask!(agent_score),
    },
    Report {
        name: "application-metric",
        about: "Measurements of applications",
        note: "",
        endpoints: ENDPOINTS,
        responses: GROUPED,
        needs_filter: false,
        takes: &[GROUP_BY, PAGE],
        ask: ask!(application_metric),
    },
    Report {
        name: "application-score",
        about: "Scores of applications",
        note: "",
        endpoints: ENDPOINTS,
        responses: EVERY,
        needs_filter: false,
        takes: &[INCLUDE, GROUP_BY, RESULT_FILTER, PAGE],
        ask: ask!(application_score),
    },
    Report {
        name: "internet-metric",
        about: "Measurements of the way through the internet",
        note: "",
        endpoints: ENDPOINTS,
        responses: GROUPED,
        needs_filter: false,
        takes: &[GROUP_BY, PAGE],
        ask: ask!(internet_metric),
    },
    Report {
        name: "nav-traffic",
        about: "Bytes and packets that were sent and received",
        note: "",
        endpoints: &[],
        responses: GROUPED,
        needs_filter: false,
        takes: &[GROUP_BY],
        ask: ask!(nav_traffic),
    },
    Report {
        name: "route-hops",
        about: "Hops on the way to a target, inside and outside the tunnel",
        note: "It has the network addresses and the places of the hops.",
        endpoints: ENDPOINTS,
        responses: &[],
        needs_filter: false,
        takes: &[],
        ask: ask!(route_hops),
    },
    Report {
        name: "rum-metric",
        about: "Measurements of what real users did (RUM)",
        note: "",
        endpoints: &[],
        responses: EVERY,
        needs_filter: false,
        takes: &[INCLUDE, GROUP_BY, RESULT_FILTER, PAGE],
        ask: ask!(rum_metric),
    },
    Report {
        name: "rum-score",
        about: "Scores of what real users did (RUM)",
        note: "",
        endpoints: &[],
        responses: EVERY,
        needs_filter: false,
        takes: &[
            INCLUDE,
            GROUP_BY,
            RESULT_FILTER,
            PAGE,
            DISTRIBUTION_BY,
            DISTRIBUTION_SCORE,
        ],
        ask: ask!(rum_score),
    },
    Report {
        name: "zoom-participant",
        about: "Who took part in Zoom meetings",
        note: "It has the names and email addresses of people, the addresses of their computers and the subjects of the \
               meetings.",
        endpoints: &[],
        responses: &[],
        needs_filter: false,
        takes: &[],
        ask: ask!(zoom_participant),
    },
    Report {
        name: "zoom-participant-score",
        about: "Scores of those who took part in Zoom meetings",
        note: "",
        endpoints: &[],
        responses: NOT_GROUPED_DISTRIBUTION,
        needs_filter: false,
        takes: &[INCLUDE, GROUP_BY],
        ask: ask!(zoom_participant_score),
    },
    Report {
        name: "zoom-qos",
        about: "Quality of Zoom meetings",
        note: "",
        endpoints: &[],
        responses: EVERY,
        needs_filter: false,
        takes: &[INCLUDE, GROUP_BY, RESULT_FILTER, PAGE],
        ask: ask!(zoom_qos),
    },
];

/// The flags that only some reports take: the one in [`Report::takes`], its value and its help.
const MORE: [(&str, &str, &str); 5] = [
    (
        INCLUDE,
        "FIELD",
        "Add this to the report, such as EntityCounts.user, or AgentProperties.disks for `agent-properties`; can be repeated",
    ),
    (
        GROUP_BY,
        "ENTITY",
        "Group the report by this, such as Entity.user; can be repeated",
    ),
    (
        RESULT_FILTER,
        "FILTER",
        "Show only results that fit, such as Score.application==poor,fair",
    ),
    (
        DISTRIBUTION_BY,
        "ENTITY",
        "Count this in a distribution, such as Entity.user",
    ),
    (
        DISTRIBUTION_SCORE,
        "SCORE",
        "Use this score for a distribution, such as endpointScore",
    ),
];

pub(super) fn area() -> Area {
    Area::new("adem", "Reports on the digital experience of users (ADEM)").areas(
        REPORTS.iter().map(|report| {
            let get = move |program, matches: &ArgMatches| get(report, program, matches);
            Area::new(report.name, report.about).hand_written(command(report), get)
        }),
    )
}

fn flag(name: &'static str, value: &'static str, help: &'static str) -> Arg {
    Arg::new(name).long(name).value_name(value).help(help)
}

fn command(report: &Report) -> Command {
    let choice = |name, help, choices: &'static [&'static str]| {
        let flag = flag(name, "TYPE", help).required(true);
        (!choices.is_empty()).then(|| flag.value_parser(choices.to_vec()))
    };
    let more = MORE.iter().filter(|(name, ..)| report.takes.contains(name));
    let more = more.map(|(name, value, help)| {
        let is_list = [INCLUDE, GROUP_BY].contains(name);
        let action = if is_list {
            ArgAction::Append
        } else {
            ArgAction::Set
        };
        flag(name, value, help).action(action)
    });
    let command = Command::new("get")
        .about(format!("Show this report: {}", report.about))
        .args(choice(
            "endpoint-type",
            "What measured it: agents or probes, of mobile users (mu) or remote networks (rn)",
            report.endpoints,
        ))
        .args(choice(
            "response-type",
            "Form of the report",
            report.responses,
        ))
        .arg(
            flag(
                "filter",
                "FILTER",
                "Show only what fits, such as application==zoom-meeting",
            )
            .required(report.needs_filter),
        )
        .args(more)
        .args([
            flags::any_days("1").conflicts_with("start"),
            flags::start(),
            flags::end(),
            flag(
                "truncate-timerange",
                "BOOLEAN",
                "Whether the service rounds times to its sample period, which it does without this flag",
            )
            .value_parser(["true", "false"]),
            flag(
                "sub-tenant",
                "TSG_ID",
                "Show the report of this tenant below the registered one",
            ),
        ])
        .after_help(format!("{NOTE} {}", report.note).trim_end().to_owned());
    if !report.takes.contains(&PAGE) {
        return command;
    }
    command.args([
        flag(
            PAGE,
            "N",
            "Show only this page of the report; the first one is 0",
        )
        .value_parser(value_parser!(u32))
        .requires("page-limit"),
        flag("page-limit", "N", "Show at most this much on one page")
            .value_parser(value_parser!(u32).range(1..)),
        flag("sort-by", "FIELD", "Sort the report by this field"),
        Arg::new("descending")
            .long("descending")
            .action(ArgAction::SetTrue)
            .requires("sort-by")
            .help("Sort from high to low"),
    ])
}

fn get(report: &Report, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // First, so that nothing is sent if something is wrong.
    let query = query(report, matches)?;
    let below = text(matches, "sub-tenant")?;
    if let Some(id) = &below
        && (id.len() > 32 || !id.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(Error::Usage("`--sub-tenant` must be 1 to 32 digits".into()));
    }
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    trace::event(
        "tenant",
        json!({"tsg_id": tenant.tsg_id(), "sub_tenant": below}),
    );
    let registered = format!("{} (registered as `{}`)", tenant.tsg_id(), tenant.name());
    let whose = match &below {
        Some(below) => format!("the tenant {below}, asked as one below {registered}"),
        None => format!("the tenant {registered}"),
    };

    let mut answer = None;
    runtime::block_on(|session| async {
        let ask = async {
            let mut client =
                AdemClient::new(Connection::new(&tenant, session)?.client(Service::Sase)?)?;
            if let Some(below) = &below {
                client = client.with_sub_tenant_id(below)?;
            }
            let report = (report.ask)(&client, &query).await.map_err(refused)?;
            if !report.as_value().is_object() && !report.as_value().is_array() {
                return Err(SdkError::new(ErrorKind::Decode).into());
            }
            Ok(report)
        };
        answer = Some(ask.await.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("{why}; this was about {whose}")),
            other => other,
        })?);
        Ok(())
    })?;
    let answer = answer.ok_or_else(|| Error::Operational("the command did not finish".into()))?;
    let answer = answer.as_value();

    let output = Output::new(&globals);
    let rows = rows(answer);
    if globals.format == Format::Json {
        output.item(&[], &hide(answer))?;
    } else if !rows.is_empty() {
        let rows: Vec<Value> = rows.iter().map(hide).collect();
        output.list(&own_columns(&rows, rank), &rows)?;
    }
    if below.is_some() {
        output.status(&format!("this report is about {whose}"));
    }
    let leaves_out = leaves_out(answer);
    if leaves_out && globals.format != Format::Json {
        output.status(
            "the answer has more than the rows show, such as counts from `--include`; `--output json` has all of it",
        );
    }
    let is_page = matches.try_contains_id("page-limit").unwrap_or(false);
    if is_page || may_be_cut(answer) {
        let but = if rows.is_empty() {
            "the service sent no rows, but "
        } else {
            ""
        };
        output.status(&format!(
            "{but}there may be more in this report about {whose}, because it is one page or the service did not send all"
        ));
    } else if rows.is_empty() && !leaves_out {
        output.status(&format!(
            "the service sent no data in this window for {whose}"
        ));
    }
    Ok(())
}

/// Both are what the service says to a tenant without ADEM. The first one alone reads as if the credentials were wrong.
fn refused(error: SdkError) -> Error {
    let may_lack_license =
        error.kind() == ErrorKind::Http && matches!(error.status(), Some(401 | 424));
    match Error::from(error) {
        Error::Operational(why) if may_lack_license => {
            Error::Operational(format!("{why}; the tenant may have no license for ADEM"))
        }
        other => other,
    }
}

/// What was typed for a flag, if the report has it. The SDK refuses such a text too, but does not say which one it is.
fn texts(matches: &ArgMatches, flag: &str) -> Result<Vec<String>, Error> {
    let texts = matches.try_get_many::<String>(flag).ok().flatten();
    let texts: Vec<String> = texts.into_iter().flatten().cloned().collect();
    let is_wrong =
        |text: &String| text.is_empty() || text.trim() != text || text.contains(char::is_control);
    if texts.iter().any(is_wrong) {
        return Err(Error::Usage(format!(
            "`--{flag}` must not be empty, start or end with a space, or have a control character"
        )));
    }
    Ok(texts)
}

fn text(matches: &ArgMatches, flag: &str) -> Result<Option<String>, Error> {
    Ok(texts(matches, flag)?.pop())
}

/// The service takes several values with a comma between them.
fn list(matches: &ArgMatches, flag: &str) -> Result<Option<String>, Error> {
    let texts = texts(matches, flag)?;
    Ok((!texts.is_empty()).then(|| texts.join(",")))
}

fn query(report: &Report, matches: &ArgMatches) -> Result<AdemQueryOptions, Error> {
    let [start, end] = window(matches)?;
    let response = text(matches, "response-type")?;
    let is_distribution = response
        .as_ref()
        .is_some_and(|response| response.ends_with("distribution"));
    for flag in [DISTRIBUTION_BY, DISTRIBUTION_SCORE] {
        if !is_distribution && text(matches, flag)?.is_some() {
            let other = if report.responses.contains(&"grouped-distribution") {
                " or `grouped-distribution`"
            } else {
                ""
            };
            return Err(Error::Usage(format!(
                "`--{flag}` needs `--response-type distribution`{other}"
            )));
        }
    }
    let mut query = AdemQueryOptions::new().with_start(start).with_end(end);
    query.truncate_timerange =
        text(matches, "truncate-timerange")?.map(|is_rounded| is_rounded == "true");
    query.filter = text(matches, "filter")?;
    query.include = list(matches, INCLUDE)?;
    query.group = list(matches, GROUP_BY)?;
    query.endpoint_type = text(matches, "endpoint-type")?.map(AdemEndpointType::Custom);
    query.response_type = response.map(AdemResponseType::Custom);
    query.result_filter = text(matches, RESULT_FILTER)?;
    query.distribution_by = text(matches, DISTRIBUTION_BY)?;
    query.distribution_score = text(matches, DISTRIBUTION_SCORE)?;
    if report.takes.contains(&PAGE) {
        query.pagination = pagination(matches)?;
    }
    Ok(query)
}

/// Whole seconds since 1970 inside the window that was typed. Both are always sent, because no document says what the
/// service does without one.
fn window(matches: &ArgMatches) -> Result<[String; 2], Error> {
    let time = |flag| matches.get_one::<OffsetDateTime>(flag).copied();
    let end = time("end").unwrap_or_else(OffsetDateTime::now_utc);
    let end = end.unix_timestamp();
    let start = match time("start") {
        Some(start) => start.unix_timestamp() + i64::from(start.nanosecond() > 0),
        None => {
            // Clap has a default.
            let days = matches.get_one::<u32>("days").copied().unwrap_or(1);
            end - i64::from(days) * 86_400
        }
    };
    if end > LATEST {
        return Err(Error::Usage(
            "the service takes no time after 2038-01-19".into(),
        ));
    }
    if start > end {
        return Err(Error::Usage(
            "the window must start before it ends; without `--end` it ends now".into(),
        ));
    }
    Ok([start, end].map(|time| time.max(0).to_string()))
}

/// The service takes all of it in one text.
fn pagination(matches: &ArgMatches) -> Result<Option<String>, Error> {
    let number = |flag| matches.get_one::<u32>(flag).copied();
    let mut parts = Vec::new();
    if let Some(limit) = number("page-limit") {
        parts.push(format!("page=={}", number(PAGE).unwrap_or(0)));
        parts.push(format!("limit=={limit}"));
    }
    if let Some(field) = text(matches, "sort-by")? {
        if field.contains([';', '=', ',']) {
            return Err(Error::Usage(
                "`--sort-by` must be the name of one field".into(),
            ));
        }
        let order = if matches.get_flag("descending") {
            "desc"
        } else {
            "asc"
        };
        parts.push(format!("sortBy=={field}"));
        parts.push(format!("sortOrder=={order}"));
    }
    Ok((!parts.is_empty()).then(|| parts.join(";")))
}

/// Whether the service may have more groups than it sent. The vendor explains neither number.
fn may_be_cut(answer: &Value) -> bool {
    let Some(groups) = answer["collection"].as_array().map(Vec::len) else {
        return false;
    };
    let number = |pointer| answer.pointer(pointer).and_then(Value::as_f64);
    let groups = groups as f64;
    number("/rowCount").is_some_and(|count| count > groups)
        || number("/pagination/limit").is_some_and(|limit| groups > 0.0 && limit <= groups)
}

/// The columns that say what a row is about come first.
fn rank(name: &str) -> usize {
    let first = [
        "id",
        "path",
        "endpoint",
        "target",
        "targetAddress",
        "tunnelIpv4",
        "sample",
        "hop",
    ];
    first
        .iter()
        .position(|other| *other == name)
        .unwrap_or(first.len())
}

/// What the service says about every report. An answer with nothing else has no data.
const COMMON: [&str; 9] = [
    "startTime",
    "endTime",
    "endpointType",
    "tenantServiceGroup",
    "pagination",
    "rowCount",
    "id",
    "samplePeriod",
    "classifier",
];

/// A row for each point in time, group or hop of a report, whatever form it has.
fn rows(report: &Value) -> Vec<Value> {
    let list = |name: &str| report[name].as_array();
    if let Some(reports) = report.as_array().or_else(|| list("collection")) {
        return reports.iter().flat_map(rows).collect();
    }
    let with = |fields: &Value, names: &[&str]| {
        let mut row = fields.as_object().cloned().unwrap_or_default();
        for name in names {
            if let Some(value) = report.get(*name) {
                row.insert((*name).to_owned(), value.clone());
            }
        }
        Value::Object(row)
    };
    if let Some(points) = list("series") {
        return points.iter().map(|point| with(point, &["id"])).collect();
    }
    for name in ["average", "distribution"] {
        if let Some(fields) = report[name].as_object() {
            let beside = ["id", "entityCounts", "agentProperties", "testProperties"];
            let has_data = !fields.is_empty() || beside[1..].iter().any(|name| has(report, name));
            return Vec::from_iter(has_data.then(|| with(&report[name], &beside)));
        }
    }
    let ways = [
        ("underlay", "vpnUnderlayPaths"),
        ("overlay", "vpnOverlayPaths"),
    ];
    if ways.iter().any(|(_, name)| list(name).is_some()) {
        let paths = ways.iter().flat_map(|(way, name)| {
            let paths = list(name).into_iter().flatten();
            paths.flat_map(|path| hops(way, path))
        });
        return paths.collect();
    }
    let mut fields = report.as_object().into_iter().flatten();
    let has_data = fields.any(|(name, value)| !COMMON.contains(&name.as_str()) && !value.is_null());
    Vec::from_iter(has_data.then(|| report.clone()))
}

/// Whether there is something in this field.
fn has(report: &Value, name: &str) -> bool {
    match &report[name] {
        Value::Null => false,
        Value::Array(list) => !list.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
        _ => true,
    }
}

/// Whether [`rows`] has no place for something that is beside the groups or the points in time, such as their counts.
/// Not every count says which point it belongs to.
fn leaves_out(report: &Value) -> bool {
    if let Some(reports) = report.as_array() {
        return reports.iter().any(leaves_out);
    }
    let lists = ["collection", "series"];
    let Some(shown) = lists.iter().find(|name| report[**name].is_array()) else {
        return false;
    };
    let mut names = report.as_object().into_iter().flat_map(|all| all.keys());
    names.any(|name| name != shown && !COMMON.contains(&name.as_str()) && has(report, name))
        || (*shown == "collection" && leaves_out(&report[*shown]))
}

/// A path without hops has a row too. Paths of several devices can have the same target.
fn hops(way: &str, path: &Value) -> Vec<Value> {
    let row = |hop: Option<&Value>| {
        let mut row = hop.and_then(Value::as_object).cloned().unwrap_or_default();
        row.insert("path".into(), way.into());
        row.insert("target".into(), path["target"].clone());
        for name in ["endpoint", "targetAddress", "tunnelIpv4"] {
            if let Some(value) = path.get(name) {
                row.insert(name.into(), value.clone());
            }
        }
        Value::Object(row)
    };
    match path["hops"].as_array() {
        Some(hops) if !hops.is_empty() => hops.iter().map(|hop| row(Some(hop))).collect(),
        _ => vec![row(None)],
    }
}
