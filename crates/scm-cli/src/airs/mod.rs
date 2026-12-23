//! `scm airs`: Prisma AIRS (DESIGN section 2).

mod csv;
pub(crate) mod gateway;
mod model_security;
mod redteam;
mod runtime;
mod supplychain;
mod workspaces;

use clap::ArgMatches;
use scm_sdk::data::{FiniteNumber, Patch};
use scm_sdk::error::DiagnosticPathSegment;
use scm_sdk::validation::{self, Mode};
use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome, Result as SdkResult};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::cli::Globals;
use crate::error::Error;
use crate::output::{Column, Format, Output, write_data};
use crate::resource::{Area, IdForm, More};

pub(crate) use workspaces::{LIMITS, workspaces};

pub(crate) fn area() -> Area {
    Area::new("airs", "Prisma AIRS")
        .areas([
            runtime::area(),
            gateway::area(),
            redteam::area(),
            model_security::area(),
            supplychain::area(),
        ])
        .resource(workspaces())
}

/// Whether a list with an optional total goes on after a page that starts at `offset` and has `received` items.
fn goes_on(total: Option<FiniteNumber>, offset: u64, received: usize) -> SdkResult<More> {
    let Some(total) = total else {
        return Ok(More::Unknown);
    };
    let total = whole(total)?;
    let seen = offset.saturating_add(received as u64);
    if received > 0 && total < seen {
        return Ok(More::Passed);
    }
    Ok(More::Total(total))
}

/// A number of items, which has no fraction.
fn whole(total: FiniteNumber) -> SdkResult<u64> {
    total
        .as_u64()
        .ok_or_else(|| SdkError::new(ErrorKind::Decode))
}

/// Reads the value of a filter that takes only an ID. The service may answer to anything else as if there
/// were nothing.
fn id_of_filter(text: &str) -> Result<String, &'static str> {
    let is_id = IdForm::Uuid.fits(text);
    is_id.then(|| text.to_owned()).ok_or("not an ID")
}

/// The service can leave the total out, or send null.
fn known(total: Patch<FiniteNumber>) -> Option<FiniteNumber> {
    match total {
        Patch::Value(total) => Some(total),
        _ => None,
    }
}

/// The vendor's documents promise a time in UTC, which can come without its zone.
fn is_time(text: &str) -> bool {
    let is_whole = |text: &str| OffsetDateTime::parse(text, &Rfc3339).is_ok();
    is_whole(text) || is_whole(&format!("{text}Z"))
}

/// Refuses a `body` that the SDK would not send, so that a dry run does too. `one` is what it describes.
fn refuse_wrong(schema: &str, one: &str, body: &Value) -> Result<(), Error> {
    let checked = validation::parse(schema, body.clone(), Mode::Request);
    checked.map(drop).map_err(|error| refused(one, &error))
}

/// Names the field that the SDK refuses. It is one that the SDK knows, so it is no secret.
fn refused(one: &str, error: &SdkError) -> Error {
    Error::Operational(match place_of(error) {
        None => format!("the {one} is not one that the service takes"),
        Some(place) => format!("`{place}` is missing or not what the service takes"),
    })
}

/// Where the JSON is that does not fit, as in `scans.3.status`. A name that the SDK does not know is a `*`.
fn place_of(error: &SdkError) -> Option<String> {
    let path = error.diagnostic().map(|diagnostic| diagnostic.path());
    let words = path
        .unwrap_or_default()
        .iter()
        .map(|segment| match segment {
            DiagnosticPathSegment::Field(name) => name.clone(),
            DiagnosticPathSegment::Index(index) => index.to_string(),
            _ => "*".into(),
        });
    let words: Vec<String> = words.collect();
    (!words.is_empty()).then(|| words.join("."))
}

/// Whether the service surely has not done what it was asked. HTTP 408 does not say how far the request came.
pub(crate) fn is_refused(error: &SdkError) -> bool {
    let outcome = error.remote_outcome();
    matches!(outcome, RemoteOutcome::NotSent | RemoteOutcome::Rejected)
        && error.status() != Some(408)
}

/// Whether asking again later may help. An answer that the SDK cannot read counts too: nobody knows what the
/// scanner sends for a scan that is not finished.
fn may_pass(error: &SdkError) -> bool {
    match error.status() {
        Some(408 | 429 | 500..=599) => true,
        Some(300..=499) => false,
        _ => matches!(
            error.kind(),
            ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Transport | ErrorKind::Deadline
        ),
    }
}

/// Shows an answer that has a list in it, at the pointer `rows`: first the answer itself, then a row for each. As
/// JSON it is the answer.
fn show_with_rows(
    matches: &ArgMatches,
    answer: &Value,
    columns: &[Column],
    rows: &str,
    row_columns: &[Column],
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    output.item(columns, answer)?;
    match answer.pointer(rows).and_then(Value::as_array) {
        Some(rows) if !rows.is_empty() && globals.format != Format::Json => {
            write_data("\n")?;
            output.list(row_columns, rows)
        }
        _ => Ok(()),
    }
}
