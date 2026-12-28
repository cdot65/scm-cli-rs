//! `scm sase insights`: the alerts of Prisma Access, and queries of the user's own.
//!
//! Every request is a POST that only reads, and needs a region: that of the registered tenant or `--region`. The one
//! real tenant that was asked had no alerts, so what nobody knows is said in the help and not worked
//! around.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::prisma_access::insights::{
    AlertsClient, InsightsQueryRequest, models::common::InsightsResponse,
};
use scm_sdk::{Client, Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Format, Output};
use crate::resource::{
    Area, Failure, Field, IdForm, Identity, More, Names, Query, Resource, hide_suspects,
    read_definition,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

/// The most rows that the SDK asks for at once.
const MOST: usize = 5000;

/// The most that the vendor's own SDK asks for. The service may stop there without a word.
const OTHER_MOST: usize = 1000;

/// What `--limit` is without the flag, as [`flags::limit`] has it.
const LIMIT: usize = 100;

/// A macro, because `concat!` takes no constant.
macro_rules! note {
    () => {
        "\
On 2026-12-26, `alerts list`, `alerts show-stats`, `alerts trend` and `query` worked with one real tenant, which had no \
alerts. `alerts get` was not tried.

It asks in one region: that of the registered tenant, which `scm tenant update <name> --region <region>` sets, or the \
one of `--region`. Without either it stops. A wrong region can look like one without any data."
    };
}

const NOTE: &str = note!();

const ABOUT_ALERTS: &str = concat!(
    note!(),
    "

An alert names what it is about, which can be sites, addresses and people, so take care who gets the output.

The window of `list` goes by the last change of an alert, not by when it was raised. `--start` and `--end` take the \
place of `--days`. Whether the service counts in seconds, as scm sends them, is not known.

The service sends at most 5000 alerts, maybe only 1000, and does not say if there are more. If some may \
be missing, `--all` and `--search` stop with an error. If fewer alerts came than `--limit` wants, scm asks again, for \
5000, and stops with the same error if some may still be missing. Use a shorter window or a filter. The alerts are in \
the order of the service.

The filters are sent as they are typed. The service may tell capital letters from small ones, and with a word that it \
does not know, the list may be empty."
);

const ABOUT_TREND: &str = "\
Alerts in the state `Raised` are counted by when they were raised, and those in any other state, or in `all`, by their \
last change. The columns have the names that the service sends.";

const ABOUT_QUERY: &str = "\
The file is JSON or YAML with any of `properties`, `filter`, `count` and `histogram`, such as:

  {\"filter\": {\"rules\": [{\"property\": \"node_type\", \"operator\": \"in\", \"values\": [48]}]}}

The vendor's documents of Prisma Access Insights 3.0 have the resources, and the filters that each needs. A query only \
reads. `--output json` also has the header of the answer. A text whose name looks like that of a secret is hidden, \
also inside a text that is whole JSON. The rows can name people.";

/// The SDK's client needs a region from the start, which a description gives only later.
struct Insights {
    client: Client,
    region: String,
}

impl Insights {
    fn alerts(self) -> SdkResult<AlertsClient> {
        let tenant = self.client.oauth_context();
        let tenant = tenant.map(|context| context.tsg_id().to_owned());
        AlertsClient::new(self.client, self.region, tenant)
    }
}

pub(super) fn area() -> Area {
    Area::new("insights", "Alerts and reports of Prisma Access")
        .resource(alerts())
        .hand_written(query_command(), query)
}

fn alerts() -> Resource<Insights> {
    let filter = |name: &'static str, value: &'static str, help: &'static str| {
        Arg::new(name).long(name).value_name(value).help(help)
    };
    let detail = Field::read_only;
    Resource::new(
        Names {
            name: "alerts",
            one: "alert",
            about: "Alerts of Prisma Access",
        },
        Identity::id(IdForm::Any, "/alert_id"),
        Service::Strata,
        |client| {
            Ok(Insights {
                client,
                region: String::new(),
            })
        },
    )
    .region_of_tenant(|insights, region| Ok(Insights { region, ..insights }))
    .help_note(ABOUT_ALERTS)
    .fields([
        detail("message").in_list(),
        detail("severity").in_list(),
        detail("state").in_list(),
        detail("category").in_list(),
        detail("raised-time").in_list(),
        detail("updated-time").in_list(),
        detail("code"),
        detail("clear-reason"),
        detail("severity-id"),
        detail("age"),
        detail("primary-impacted-objects"),
        detail("resource-context"),
    ])
    .days(flags::any_days("30").conflicts_with_all(["start", "end"]))
    .start_and_end()
    .filters([
        filter(
            "severity",
            "SEVERITY",
            "Show only alerts of this severity, such as Critical; can be repeated",
        )
        .action(ArgAction::Append),
        filter(
            "status",
            "STATE",
            "Show only alerts in this state, such as Raised; can be repeated",
        )
        .action(ArgAction::Append),
        filter("category", "CATEGORY", "Show only alerts of this category"),
        filter("in-folder", "FOLDER", "Show only alerts of this folder"),
    ])
    .list_with_total_checked(list)
    .get_checked(get)
    .hand_written(stats_command(), show_stats)
    .hand_written(trend_command(), trend)
}

/// Asks for alerts with the call for any query. The one for alerts cannot read what it asks for: two fields come as
/// texts of JSON, and its type takes a list and an object. It also takes a time before 1971 for a number of days.
async fn ask(client: &AlertsClient, rules: &[Value], count: usize) -> SdkResult<InsightsResponse> {
    let plain = |name: &str| json!({"property": name});
    let as_text = |name: &str| json!({"property": name, "function": "to_json_string"});
    let body = json!({
        "properties": [
            plain("alert_id"), plain("message"), plain("severity"), plain("severity_id"), plain("state"),
            plain("category"), plain("code"), plain("raised_time"), plain("updated_time"), plain("clear_reason"),
            plain("age"), as_text("primary_impacted_objects"), as_text("resource_context"),
        ],
        "filter": {"rules": rules},
        "count": count,
    });
    client.query(&request(body)?, None).await
}

fn request(body: Value) -> SdkResult<InsightsQueryRequest> {
    serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))
}

fn rule(property: &str, operator: &str, values: Value) -> Value {
    json!({"property": property, "operator": operator, "values": values})
}

fn last_days(time: &str, days: u32) -> Value {
    rule(time, "last_n_days", json!([days]))
}

/// The filters of `list`. Times are whole seconds, inside the window that was typed.
fn rules(query: &Query) -> Vec<Value> {
    let seconds = |flag| {
        let time: Option<OffsetDateTime> = query.filter(flag);
        time.map(|time| (time.unix_timestamp(), time.nanosecond() > 0))
    };
    let (start, end) = (seconds("start"), seconds("end"));
    let mut rules = Vec::new();
    if let (None, None, Some(days)) = (start, end, query.days()) {
        rules.push(last_days("updated_time", days));
    }
    if let Some((start, has_more)) = start {
        let start = (start + i64::from(has_more)).max(0);
        rules.push(rule("updated_time", "greater_or_equal", json!([start])));
    }
    if let Some((end, _)) = end {
        rules.push(rule("updated_time", "less_or_equal", json!([end.max(0)])));
    }
    for (flag, property, operator) in [
        ("in-folder", "folder", "equals"),
        ("severity", "severity", "in"),
        ("status", "state", "in"),
        ("category", "category", "equals"),
    ] {
        let values: Vec<String> = query.filter_values(flag);
        if !values.is_empty() {
            rules.push(rule(property, operator, json!(values)));
        }
    }
    rules
}

/// Asks for one alert more than are wanted, because nothing else says that there are more. If fewer than wanted came
/// and some may be missing, it asks again for as many as it can.
async fn list(insights: Insights, query: Query) -> Result<(Vec<Value>, More), Failure> {
    let client = insights.alerts()?;
    let limit: u64 = query.filter("limit").unwrap_or(LIMIT as u64);
    // What is searched for can be anywhere.
    let is_whole =
        query.filter("all").unwrap_or(false) || query.filter::<String>("search").is_some();
    let limit = usize::try_from(limit).ok().filter(|_| !is_whole);
    let rules = rules(&query);
    let mut count = limit.map_or(MOST, |limit| limit.saturating_add(1).min(MOST));
    loop {
        let answer = ask(&client, &rules, count).await?;
        let may_be_cut = may_be_cut(&answer, Some(count));
        let alerts = read(answer)?;
        // An alert can come twice, and then counts once.
        let different: HashSet<String> = alerts.iter().map(identity).collect();
        if !may_be_cut {
            return Ok((alerts, More::No));
        }
        if limit.is_some_and(|limit| different.len() >= limit) {
            // One more than came, so that a list with just as many as were wanted says that there may be more.
            return Ok((alerts, More::Total(different.len() as u64 + 1)));
        }
        if count == MOST {
            return Err(Failure::Own(cut(
                alerts.len(),
                "alerts",
                "use a shorter window with `--days`, or `--start` and `--end`, or a filter such as `--severity`",
            )));
        }
        count = MOST;
    }
}

async fn get(insights: Insights, id: String) -> Result<Value, Failure> {
    let client = insights.alerts()?;
    let answer = ask(&client, &[rule("alert_id", "equals", json!([id]))], 1).await?;
    read(answer)?.pop().ok_or_else(|| {
        Failure::Own(Error::Operational(
            "there is no alert with that ID in this region".into(),
        ))
    })
}

fn identity(alert: &Value) -> String {
    let id = alert["alert_id"].as_str();
    id.map_or_else(|| alert.to_string(), str::to_owned)
}

/// Whether the service may have more rows than it sent, if it was asked for at most `count`.
fn may_be_cut(answer: &InsightsResponse, count: Option<usize>) -> bool {
    let rows = answer.data.len();
    count.is_some_and(|count| rows >= count)
        || rows == OTHER_MOST
        || usize::try_from(answer.header.data_count).is_ok_and(|counted| counted > rows)
}

fn cut(rows: usize, what: &str, advice: &str) -> Error {
    Error::Operational(format!(
        "the service sent {rows} {what}, which may be all that it sends at once, so some may be missing; {advice}"
    ))
}

/// The alerts of an answer, with JSON in the place of the texts that have some.
fn read(answer: InsightsResponse) -> SdkResult<Vec<Value>> {
    let mut alerts = values(&answer.data)?;
    for alert in &mut alerts {
        for name in ["primary_impacted_objects", "resource_context"] {
            let inner = alert[name]
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok());
            if let Some(inner @ (Value::Array(_) | Value::Object(_) | Value::Null)) = inner {
                alert[name] = inner;
            }
        }
        hide_in_texts(alert);
    }
    Ok(alerts)
}

/// `value` without what looks like a secret by its name, also inside texts of JSON.
pub(super) fn hide(value: &Value) -> Value {
    let mut hidden = hide_suspects(value);
    hide_in_texts(&mut hidden);
    hidden
}

/// A text without such a secret stays as it came. One that is not whole JSON is not looked at.
pub(crate) fn hide_in_texts(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(hide_in_texts),
        Value::Object(fields) => fields.values_mut().for_each(hide_in_texts),
        Value::String(text) => {
            let Ok(inner) = serde_json::from_str::<Value>(text) else {
                return;
            };
            // A text in a text can be JSON that was written twice.
            let hidden = hide(&inner);
            if hidden != inner {
                *text = hidden.to_string();
            }
        }
        _ => {}
    }
}

fn values<T: Serialize>(rows: &[T]) -> SdkResult<Vec<Value>> {
    let rows = rows.iter().map(serde_json::to_value);
    rows.collect::<Result<_, _>>()
        .map_err(|_| SdkError::new(ErrorKind::Decode))
}

fn report(name: &'static str, about: &'static str, days: &'static str) -> Command {
    let with_notifications = Arg::new("with-notifications")
        .long("with-notifications")
        .action(ArgAction::SetTrue)
        .help("Count alerts of the severity Notification too");
    Command::new(name).about(about).args([
        flags::any_days(days),
        with_notifications,
        flags::region(),
    ])
}

fn stats_command() -> Command {
    let group_by = Arg::new("group-by")
        .long("group-by")
        .value_name("FIELD")
        .value_parser(["severity", "state", "category"])
        .default_value("severity")
        .help("Count the alerts for each value of this field");
    report(
        "show-stats",
        "Count the alerts by severity, state or category",
        "30",
    )
    .arg(group_by)
    .after_help(format!(
        "The window goes by the last change of an alert, not by when it was raised.\n\n{NOTE}"
    ))
}

fn show_stats(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let by = text(matches, "group-by");
    let query = json!({"properties": [{"property": by}, number_of_alerts()]});
    let rules = vec![last_days("updated_time", days(matches))];
    let (region, rows) = counted(program, matches, query, rules, "use fewer `--days`")?;
    let heading = match by {
        "state" => "State",
        "category" => "Category",
        _ => "Severity",
    };
    let columns = [
        Column::owned(heading.into(), format!("/{by}"), None),
        Column::new("Count", "/count"),
    ];
    show(matches, &region, Some(&columns), &rows)
}

fn trend_command() -> Command {
    let interval = Arg::new("interval")
        .long("interval")
        .value_name("INTERVAL")
        .value_parser(["hour", "day"])
        .default_value("hour")
        .help("Count the alerts for each hour or each day");
    let state = Arg::new("state")
        .long("state")
        .value_name("STATE")
        .default_value("Raised")
        .value_parser(clap::builder::NonEmptyStringValueParser::new())
        .help("Count only alerts in this state, or `all`");
    report("trend", "Count the alerts over time", "7")
        .args([interval, state])
        .after_help(format!("{ABOUT_TREND}\n\n{NOTE}"))
}

fn trend(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let state = text(matches, "state");
    let time = if state == "Raised" {
        "raised_time"
    } else {
        "updated_time"
    };
    let query = json!({
        "properties": [number_of_alerts()],
        "histogram": {
            "property": time, "enableEmptyInterval": true, "range": text(matches, "interval"), "value": "1",
        },
    });
    let mut rules = vec![last_days(time, days(matches))];
    if state != "all" {
        rules.push(rule("state", "equals", json!([state])));
    }
    let advice = "use `--interval day`, or fewer `--days`";
    let (region, rows) = counted(program, matches, query, rules, advice)?;
    show(matches, &region, None, &rows)
}

fn number_of_alerts() -> Value {
    json!({"property": "alert_id", "function": "distinct_count", "alias": "count"})
}

/// Sends a query that counts alerts. The SDK's own calls for this drop the header, which can say that rows are missing.
fn counted(
    program: Program,
    matches: &ArgMatches,
    mut query: Value,
    mut rules: Vec<Value>,
    advice: &str,
) -> Result<(String, Vec<Value>), Error> {
    if !matches.get_flag("with-notifications") {
        rules.push(rule("severity", "not_in", json!(["Notification"])));
    }
    query["filter"] = json!({"rules": rules});
    query["count"] = json!(MOST);
    let request = request(query)?;
    let (region, answer) = connected(program, matches, async |client| {
        client.query(&request, None).await
    })?;
    if may_be_cut(&answer, Some(MOST)) {
        return Err(cut(answer.data.len(), "rows", advice));
    }
    Ok((region, values(&answer.data)?))
}

fn query_command() -> Command {
    let resource = Arg::new("resource")
        .long("resource")
        .value_name("PATH")
        .required(true)
        .help("What to ask for, such as `sites/site_count`");
    Command::new("query")
        .about("Send a query of your own to any resource of Insights")
        .args([resource, flags::file().required(true), flags::region()])
        .after_help(format!("{ABOUT_QUERY}\n\n{NOTE}"))
}

fn query(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let resource = text(matches, "resource");
    let is_part = |part: &str| {
        !["", ".", ".."].contains(&part.trim())
            && !part.contains(|c: char| c == '\\' || c.is_control())
    };
    if !resource.split('/').all(is_part) || resource.split('/').count() > 8 {
        return Err(Error::Usage(
            "`--resource` must be a path of at most 8 words with a `/` between them, such as `sites/site_count`"
                .into(),
        ));
    }
    // Clap requires it.
    let path = matches
        .get_one::<PathBuf>("file")
        .cloned()
        .unwrap_or_default();
    let body = read_definition(&path)?;
    check_query(&body)?;
    let count = body["count"].as_u64();
    let request = request(body)?;
    let (region, answer) = connected(program, matches, async |client| {
        client.query_resource(resource, &request, None).await
    })?;
    let count = count.and_then(|count| usize::try_from(count).ok());
    let may_be_cut = may_be_cut(&answer, count) || answer.data.len() >= MOST;

    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let rows = values(&answer.data)?;
    if globals.format == Format::Json {
        let answer = serde_json::to_value(&answer).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        output.item(&[], &hide(&answer))?;
        note_no_rows(&output, &region, &rows);
    } else {
        show(matches, &region, None, &rows)?;
    }
    if may_be_cut {
        output.status(&format!(
            "showing {} rows; there may be more, because the service does not say if it left some out",
            rows.len()
        ));
    }
    Ok(())
}

/// A field that `scm` does not know could be a misspelled filter, and the service might then answer with everything.
fn check_query(body: &Value) -> Result<(), Error> {
    let bad = |what: &str| Err(Error::Operational(format!("the query in the file {what}")));
    let fields = body.as_object().into_iter().flatten();
    for (name, value) in fields {
        match (name.as_str(), value) {
            ("properties", Value::Array(_)) | ("filter" | "histogram", Value::Object(_)) => {}
            ("count", count)
                if count
                    .as_u64()
                    .is_some_and(|count| (1..=MOST as u64).contains(&count)) => {}
            ("count", _) => {
                return bad("is not valid: `count` must be a whole number from 1 to 5000");
            }
            ("properties", _) => return bad("is not valid: `properties` must be a list"),
            ("filter", _) => return bad("is not valid: `filter` must be an object"),
            ("histogram", _) => return bad("is not valid: `histogram` must be an object"),
            _ => {
                return bad(
                    "has a field that scm does not know; it knows `properties`, `filter`, `count` and `histogram`",
                );
            }
        }
    }
    Ok(())
}

/// Runs `work` with a client for the region of the tenant or the one typed, and says which it was.
fn connected<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(AlertsClient) -> SdkResult<T>,
) -> Result<(String, T), Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let typed = matches.get_one::<String>("region");
    let region = tenant.region(program, typed.map(String::as_str))?;
    let mut answer = None;
    runtime::block_on(|session| async {
        let insights = Insights {
            client: Connection::new(&tenant, session)?.client(Service::Strata)?,
            region: region.clone(),
        };
        answer = Some(work(insights.alerts()?).await?);
        Ok(())
    })?;
    let answer = answer.ok_or_else(|| Error::Operational("the command did not finish".into()))?;
    Ok((region, answer))
}

/// Without `columns`, there is one for each field of the rows, with the name that the service gave it.
fn show(
    matches: &ArgMatches,
    region: &str,
    columns: Option<&[Column]>,
    rows: &[Value],
) -> Result<(), Error> {
    let output = Output::new(&Globals::from_matches(matches));
    let rows: Vec<Value> = rows.iter().map(hide).collect();
    // The number is what the rest is about, so it comes last.
    let own = own_columns(&rows, |name| usize::from(name == "count"));
    let columns = columns.unwrap_or(&own);
    // A table without a column would be an empty line.
    if !columns.is_empty() || Globals::from_matches(matches).format == Format::Json {
        output.list(columns, &rows)?;
    }
    note_no_rows(&output, region, &rows);
    Ok(())
}

/// A column for each field of the rows, with the name that the service gave it, by `rank` and then by name.
pub(super) fn own_columns(rows: &[Value], rank: impl Fn(&str) -> usize) -> Vec<Column> {
    let names = rows.iter().filter_map(Value::as_object).flat_map(Map::keys);
    let names: BTreeSet<_> = names.map(|name| (rank(name), name.as_str())).collect();
    names
        .into_iter()
        .map(|(_, name)| {
            let pointer = name.replace('~', "~0").replace('/', "~1");
            Column::owned(name.to_owned(), format!("/{pointer}"), None)
        })
        .collect()
}

fn note_no_rows(output: &Output, region: &str, rows: &[Value]) {
    if rows.is_empty() {
        output.status(&format!(
            "the service sent no rows for the region {region}; a wrong region can look like this"
        ));
    }
}

fn days(matches: &ArgMatches) -> u32 {
    // Clap has a default.
    matches.get_one("days").copied().unwrap_or(1)
}

fn text<'a>(matches: &'a ArgMatches, flag: &str) -> &'a str {
    matches.get_one::<String>(flag).map_or("", String::as_str)
}
