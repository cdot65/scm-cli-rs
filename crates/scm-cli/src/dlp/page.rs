//! The lists of `/v2/api`, which are pages of at most 50 items, whatever is asked for.

use scm_sdk::data::{Extensions, FiniteNumber, JsonValue, Optional};

use crate::error::Error;
use crate::resource::{Failure, More};

pub(super) const SIZE: u32 = 50;

/// Without a sort by something unique, the pages of a real tenant overlapped. Names were unique there, but nothing
/// says that they have to be.
pub(super) fn sorts() -> Vec<String> {
    vec!["name,asc".into(), "id,asc".into()]
}

/// How many items the whole list has. The vendor documents `totalElements`, and a real tenant sent `total_elements`,
/// which the SDK does not know.
pub(super) fn total(
    documented: &Optional<FiniteNumber>,
    others: &Extensions<JsonValue>,
) -> Result<More, Failure> {
    total_of(documented.as_ref().into_option(), others)
}

fn total_of(
    documented: Option<&FiniteNumber>,
    others: &Extensions<JsonValue>,
) -> Result<More, Failure> {
    let total = documented.and_then(FiniteNumber::as_u64);
    let total = total.or_else(|| others.get("total_elements")?.as_value().as_u64());
    total.map(More::Total).ok_or_else(|| {
        let why = "the service did not say how many items there are, so nobody knows whether the list is complete";
        Failure::Own(Error::Operational(why.into()))
    })
}
