//! `scm airs`: Prisma AIRS (DESIGN section 2).

pub(crate) mod gateway;
mod redteam;
mod runtime;
mod workspaces;

use scm_sdk::data::FiniteNumber;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};

use crate::resource::{Area, More};

pub(crate) use workspaces::workspaces;

/// An area that lands replaces its placeholder.
pub(crate) fn area() -> Area {
    Area::new("airs", "Prisma AIRS")
        .areas([runtime::area(), gateway::area(), redteam::area()])
        .placeholder("model-security", "AI model security")
        .placeholder("supplychain", "Agent and skill supply chain")
        .resource(workspaces())
}

/// Whether a list with an optional total goes on after a page that starts at `offset` and has `received` items.
fn goes_on(total: Option<FiniteNumber>, offset: u64, received: usize) -> SdkResult<More> {
    let Some(total) = total else {
        return Ok(More::Unknown);
    };
    // A total that these items already pass says nothing about what is left.
    let seen = offset.saturating_add(received as u64);
    let total = total.as_u64();
    let total = total.filter(|total| *total >= seen || received == 0);
    let total = total.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
    Ok(More::Total(total))
}
