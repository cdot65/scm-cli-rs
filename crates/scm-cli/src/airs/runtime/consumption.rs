//! `scm airs runtime customer-apps consumption`: what the applications used. It joins three calls of the
//! dashboard, and fails as a whole if one of them does.

use clap::{ArgMatches, Command};
use serde_json::json;

use super::applications::{application, applications, ask_about, breakdown, days_of_one};
use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::resource::hide_suspects;
use crate::shortcut::Program;

const COLUMNS: [Column; 9] = [
    Column::new("Name", "/name"),
    Column::new("ID", "/id"),
    // Without its scale, a number of tokens says nothing.
    Column::new(
        "Average daily tokens",
        "/application/token_stats/average_daily_tokens",
    ),
    Column::new(
        "Daily scale",
        "/application/token_stats/average_daily_tokens_scale",
    ),
    Column::new(
        "Monthly tokens",
        "/application/token_stats/monthly_total_tokens",
    ),
    Column::new(
        "Monthly scale",
        "/application/token_stats/monthly_total_tokens_scale",
    ),
    Column::new("Sessions", "/application/session_stats/total"),
    Column::new("Violating sessions", "/application/session_stats/violating"),
    Column::new("Total violating", "/violations/total_violating"),
];

pub(super) fn command() -> Command {
    Command::new("consumption")
        .about("Show the tokens, sessions and violations of one application or all")
        .args([flags::item().required(false), days_of_one()])
        .after_help(
            "The item is one of `applications list`. It comes from what was scanned, so it need not be a \
             registered customer app, and it is looked for among those of the last 60 days. Without an \
             item, this shows each application in the window of `--days`, with two requests for each.",
        )
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let rows = applications().on_items(program, matches, async |client, found| {
        let mut rows = Vec::new();
        // First, so that nothing is asked if it cannot be asked about each.
        let queries = found.iter().map(|found| ask_about(found, matches));
        for query in queries.collect::<Result<Vec<_>, _>>()? {
            let row = json!({
                "id": query.app_id,
                "name": query.app_name,
                "application": application(&client, &query).await?,
                "violations": breakdown(&client, &query).await?,
            });
            rows.push(hide_suspects(&row));
        }
        Ok(rows)
    })?;
    let output = Output::new(&Globals::from_matches(matches));
    match rows.as_slice() {
        [row] if matches.contains_id("item") => output.item(&COLUMNS, row),
        rows => output.list(&COLUMNS, rows),
    }
}
