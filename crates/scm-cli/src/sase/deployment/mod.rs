//! The area `deployment`: how Prisma Access is set up. Firewalls have none of it.

mod bandwidth_allocations;
mod bgp_routing;
mod connections;
mod internal_dns_servers;
mod locations;
mod remote_networks;
mod service_connections;
mod shared_infrastructure_settings;

use serde_json::Value;

use crate::error::Error;
use crate::resource::Area;

pub(super) const NOT_TRIED: &str =
    "Nobody has tried this with a real tenant yet, neither to read nor to change something.";

/// What every change ends with. Only `sase` has this, so it does not name the other domain.
const NOT_LIVE: &str = "a change is not live before it is pushed, with `scm sase commit`";

pub(crate) fn area() -> Area {
    Area::new(
        "deployment",
        "Prisma Access itself: remote networks, service connections, locations, bandwidth, DNS and routing",
    )
    .help_note(NOT_TRIED)
    .resource(bandwidth_allocations::bandwidth_allocations())
    .resource(bgp_routing::bgp_routing())
    .resource(internal_dns_servers::internal_dns_servers())
    .resource(locations::locations())
    .resource(remote_networks::remote_networks())
    .resource(service_connections::service_connections())
    .resource(shared_infrastructure_settings::shared_infrastructure_settings())
}

/// The SDK refuses a change of settings that exist once without any field, and does not say why.
pub(super) fn refuse_empty(body: &Value) -> Result<(), Error> {
    if body.as_object().is_some_and(|fields| !fields.is_empty()) {
        return Ok(());
    }
    Err(Error::Operational(
        "the definition has no field that a change can set".into(),
    ))
}

/// The texts of a list, each between backticks. Nothing if there is none.
fn quoted(list: &Value) -> Option<String> {
    let texts = list.as_array().into_iter().flatten();
    let texts: Vec<String> = texts
        .filter_map(|text| Some(format!("`{}`", text.as_str()?)))
        .collect();
    (!texts.is_empty()).then(|| texts.join(", "))
}
