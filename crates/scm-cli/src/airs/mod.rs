//! `scm airs`: Prisma AIRS (DESIGN section 2).

mod csv;
pub(crate) mod gateway;
mod redteam;
mod runtime;
mod supplychain;
mod workspaces;

use scm_sdk::data::{FiniteNumber, Patch};
use scm_sdk::validation::{self, Mode};
use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome, Result as SdkResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::error::{Error, place_of};
use crate::output::show_with_rows;
use crate::resource::{Area, IdForm, More};

pub(crate) use workspaces::{LIMITS, workspaces};

pub(crate) fn area() -> Area {
    Area::new("airs", "Prisma AIRS")
        .areas([
            runtime::area(),
            gateway::area(),
            redteam::area(),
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
pub(crate) fn refuse_wrong(schema: &str, one: &str, body: &Value) -> Result<(), Error> {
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

/// Whether the service surely has not done what it was asked. HTTP 408 does not say how far the request came.
pub(crate) fn is_refused(error: &SdkError) -> bool {
    let outcome = error.remote_outcome();
    matches!(outcome, RemoteOutcome::NotSent | RemoteOutcome::Rejected)
        && error.status() != Some(408)
}

/// The answer to a read, for which `again` asks once more if the SDK could not read it. The SDK takes some fields only
/// as missing, and services send null for them. The nulls stay in the answer, and anything else that is wrong is still
/// an error.
async fn or_with_nulls<T: Serialize + DeserializeOwned>(
    answer: SdkResult<T>,
    again: impl Future<Output = SdkResult<impl Serialize>>,
) -> SdkResult<Value> {
    let unreadable = |_| SdkError::new(ErrorKind::Decode);
    let error = match answer {
        Err(error) if error.kind() == ErrorKind::Decode => error,
        Err(error) => return Err(error),
        Ok(answer) => return serde_json::to_value(answer).map_err(unreadable),
    };
    let answer = serde_json::to_value(again.await?).map_err(unreadable)?;
    match serde_json::from_value::<T>(without_nulls(answer.clone())) {
        Ok(_) => Ok(answer),
        Err(_) => Err(error),
    }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields.into_iter().filter(|(_, value)| !value.is_null());
            fields
                .map(|(name, value)| (name, without_nulls(value)))
                .collect()
        }
        Value::Array(values) => values.into_iter().map(without_nulls).collect(),
        value => value,
    }
}
