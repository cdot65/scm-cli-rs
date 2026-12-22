//! `scm airs runtime applications`: what the dashboard knows about the applications that were scanned. It
//! only reads.

use clap::{ArgMatches, Command};
use scm_sdk::airs::management::{
    DashboardAppQuery, DashboardApplicationsOverviewQuery, DashboardClient, DashboardTimeRangeQuery,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::Value;

use super::connect;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Format, Output, write_data};
use crate::resource::{Field, IdForm, Identity, More, Names, Resource, hide_suspects};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

/// The longest window of the list, in which an application is looked for.
const LONGEST: u32 = 60;

const NOTE: &str = "An application comes from what was scanned, so it need not be a registered customer app. It \
                    is looked for among those of the last 60 days, whatever `--days` says.";

const ANY: &str =
    "The applications come from what was scanned, so they need not be registered customer apps.";

const VIOLATIONS: [Column; 6] = [
    Column::new("Detection type", "/detection_type"),
    Column::new("Critical", "/violation_breakdown/critical"),
    Column::new("High", "/violation_breakdown/high"),
    Column::new("Medium", "/violation_breakdown/medium"),
    Column::new("Low", "/violation_breakdown/low"),
    Column::new("Total", "/violation_breakdown/total"),
];

pub(super) fn applications() -> Resource<DashboardClient> {
    Resource::new(
        Names {
            name: "applications",
            one: "application",
            about: "Applications that were scanned, which need not be registered customer apps",
        },
        // One name can have several IDs, and nobody says that an ID has only one name.
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .told_apart_by(&["/name"]),
        Service::Apps,
        |client| Ok(connect(client)?.dashboard()),
    )
    .fields([
        Field::read_only("cloud").in_list(),
        Field::read_only("source").in_list(),
        Field::read_only("created-at").in_list(),
        Field::read_only("sessions-total")
            .heading("Sessions")
            .in_list(),
        Field::read_only("sessions-violated")
            .heading("Violating sessions")
            .in_list(),
        Field::read_only("sessions").only_in_json(),
    ])
    .days(flags::days(&["1", "7", "30", "60"], "30"))
    .finds_only("those of the last 60 days")
    .list_by_offset(100, async |client, query, offset| {
        let mut page = DashboardApplicationsOverviewQuery::default();
        (page.time_interval, page.time_unit) = window(query.days().unwrap_or(LONGEST));
        (page.limit, page.offset) = (Some(query.size.into()), Some(offset));
        let answer = client.applications_overview(&page, None).await?;
        let pagination = answer.pagination.into_option();
        let total = pagination.and_then(|pagination| pagination.total_items.into_option());
        let Some(total) = total else {
            return Ok((answer.items, More::Unknown));
        };
        // A total that these items already pass says nothing about what is left.
        let seen = offset.saturating_add(answer.items.len() as u64);
        let total = total.as_u64();
        let total = total.filter(|total| *total >= seen || answer.items.is_empty());
        let total = total.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        Ok((answer.items, More::Total(total)))
    })
    // The service wants the ID, the name and a window.
    .without_get()
    .hand_written(
        about_one("get", "Show the tokens and sessions of one application"),
        get,
    )
    .hand_written(
        about_one(
            "violations",
            "Show the violations of one application by detection type",
        ),
        violations,
    )
    .hand_written(
        Command::new("ranking")
            .about("Show the applications with the most violations")
            .args([flags::any_days("1"), flags::limit()])
            .after_help(format!(
                "{ANY} The service chooses which ones it sends and may leave some out. It does not say how \
                 many there are."
            )),
        ranking,
    )
    .hand_written(
        Command::new("trend")
            .about("Show the violations of all applications over time")
            .arg(flags::any_days("1"))
            .after_help(ANY),
        trend,
    )
}

fn about_one(name: &'static str, about: &'static str) -> Command {
    Command::new(name)
        .about(about)
        .args([flags::item(), days_of_one()])
        .after_help(NOTE)
}

/// The windows that the calls about one application take.
pub(super) fn days_of_one() -> clap::Arg {
    flags::days(&["7", "30", "60"], "30")
}

/// The interval and the unit of a request.
fn window(days: u32) -> (Option<u64>, Option<String>) {
    let unit = if days == 1 { "day" } else { "days" };
    (Some(days.into()), Some(unit.into()))
}

/// The window that was typed, or else the default of the command.
fn typed_window(matches: &ArgMatches) -> (Option<u64>, Option<String>) {
    // Clap always has a value.
    window(matches.get_one("days").copied().unwrap_or_default())
}

/// The question about `application`, which is one of the list.
pub(super) fn ask_about(
    application: &Value,
    matches: &ArgMatches,
) -> Result<DashboardAppQuery, Error> {
    let text = |key: &str| {
        let text = application[key].as_str();
        text.filter(|text| !text.trim().is_empty())
    };
    let (Some(id), Some(name)) = (text("id"), text("name")) else {
        return Err(Error::Operational(
            "the service named an application without its ID or its name, and needs both to say more about \
             it"
            .into(),
        ));
    };
    let mut query = DashboardAppQuery::new(id, name);
    (query.time_interval, query.time_unit) = typed_window(matches);
    Ok(query)
}

/// What the service says about the application of `query`.
pub(super) async fn application(
    client: &DashboardClient,
    query: &DashboardAppQuery,
) -> Result<Value, Error> {
    let answer = json(client.application(query, None).await?)?;
    for (key, asked) in [("id", &query.app_id), ("name", &query.app_name)] {
        if answer[key].as_str().is_some_and(|own| own != asked) {
            return Err(Error::Operational(
                "the service answered with another application than the one asked for".into(),
            ));
        }
    }
    Ok(answer)
}

pub(super) async fn breakdown(
    client: &DashboardClient,
    query: &DashboardAppQuery,
) -> Result<Value, Error> {
    json(client.application_violation_breakdown(query, None).await?)
}

fn json(answer: impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode).into())
}

fn get(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let answer = applications().on_items(program, matches, async |client, found| {
        application(&client, &ask_about(&found[0], matches)?).await
    })?;
    let columns = [
        Column::new("Name", "/name"),
        Column::new("ID", "/id"),
        Column::new("Cloud", "/cloud"),
        Column::new("Source", "/source"),
        Column::new("Created at", "/created_at"),
        Column::new("Updated at", "/updated_at"),
        Column::new("Profiles", "/profiles"),
        // Without its scale, a number of tokens says nothing.
        Column::new("Average daily tokens", "/token_stats/average_daily_tokens"),
        Column::new("Daily scale", "/token_stats/average_daily_tokens_scale"),
        Column::new("Monthly tokens", "/token_stats/monthly_total_tokens"),
        Column::new("Monthly scale", "/token_stats/monthly_total_tokens_scale"),
        Column::new("Sessions", "/session_stats/total"),
        Column::new("Violating sessions", "/session_stats/violating"),
        Column::new("Last session", "/session_stats/most_recent_session_time"),
    ];
    Output::new(&Globals::from_matches(matches)).item(&columns, &hide_suspects(&answer))
}

fn violations(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let answer = applications().on_items(program, matches, async |client, found| {
        breakdown(&client, &ask_about(&found[0], matches)?).await
    })?;
    let answer = hide_suspects(&answer);
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    if globals.format == Format::Json {
        return output.item(&[], &answer);
    }
    // The rows need not add up to it.
    output.item(
        &[Column::new("Total violating", "/total_violating")],
        &answer,
    )?;
    match answer["detection_type_violation_breakdown"].as_array() {
        Some(rows) if !rows.is_empty() => {
            write_data("\n")?;
            output.list(&VIOLATIONS, rows)
        }
        _ => Ok(()),
    }
}

fn ranking(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut rows = statistics(program, matches, async |client, query| {
        let answer = client.top_applications_violations(&query, None).await?;
        Ok(answer.applications)
    })?;
    // Nobody says in which order the service sends them, and the limit keeps the first.
    let count = |row: &Value| row["total_violations"].as_f64().unwrap_or_default();
    rows.sort_by(|one, other| count(other).total_cmp(&count(one)));
    let all = rows.len();
    let limit = matches.get_one::<u64>("limit").copied();
    rows.truncate(limit.map_or(all, |limit| usize::try_from(limit).unwrap_or(all)));
    let columns = [
        Column::new("Name", "/name"),
        Column::new("ID", "/id"),
        Column::new("Violations", "/total_violations"),
    ];
    let output = Output::new(&Globals::from_matches(matches));
    output.list(&columns, &rows)?;
    if rows.len() < all {
        let shown = rows.len();
        output.status(&format!(
            "showing {shown} of the {all} applications that the service sent; a higher `--limit` shows more"
        ));
    }
    Ok(())
}

fn trend(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let rows = statistics(program, matches, async |client, query| {
        let answer = client.applications_violations_trend(&query, None).await?;
        Ok(answer.violations)
    })?;
    let mut columns = VIOLATIONS;
    columns[0] = Column::new("Date", "/date");
    Output::new(&Globals::from_matches(matches)).list(&columns, &rows)
}

/// Asks once about all applications together.
fn statistics<T: Serialize>(
    program: Program,
    matches: &ArgMatches,
    call: impl AsyncFnOnce(DashboardClient, DashboardTimeRangeQuery) -> SdkResult<Vec<T>>,
) -> Result<Vec<Value>, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut query = DashboardTimeRangeQuery::default();
    (query.time_interval, query.time_unit) = typed_window(matches);
    let mut rows = Vec::new();
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(Service::Apps)?;
        for row in call(connect(client)?.dashboard(), query).await? {
            rows.push(hide_suspects(&json(row)?));
        }
        Ok(())
    })?;
    Ok(rows)
}
