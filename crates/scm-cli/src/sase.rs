//! `scm sase`: shared configuration, and what only Prisma Access has (DESIGN section 2).

mod adem;
mod deployment;
mod insights;
mod mobile_agent;
mod ztna;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{Area, Failure};
use crate::shared;

pub(crate) use mobile_agent::has_mobile_users;

pub(crate) fn area() -> Area {
    // `firewalls` has them too, and checks them.
    Area::new("sase", "Prisma Access")
        .areas(
            [
                shared::identity(),
                shared::network(),
                shared::objects(),
                shared::security(),
                shared::setup(),
            ]
            .map(Area::checked_elsewhere),
        )
        .areas([
            adem::area(),
            deployment::area(),
            insights::area(),
            mobile_agent::area(),
            ztna::area(),
        ])
        .resource(shared::jobs("sase").checked_elsewhere())
        .hand_written(shared::commit_command(), |program, matches| {
            shared::commit(program, "sase", matches)
        })
}

/// The body of a change of an item that has only a name: the SDK's type needs it, and a body from `scm` does not have
/// it, because nobody can change it.
fn named<T: DeserializeOwned>(mut body: Value, name: &str) -> Result<T, Failure> {
    body["name"] = name.into();
    // The error of the parser may quote a value.
    serde_json::from_value(body).map_err(|_| Failure::Body)
}

/// The same check before a request, for [`prepare`](crate::resource::Resource::prepare), so that a dry run makes it
/// too.
fn check_named<T: DeserializeOwned>(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    named::<T>(body.clone(), "a")?;
    Ok(())
}
