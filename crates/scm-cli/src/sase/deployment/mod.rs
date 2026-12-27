//! The area `deployment`: how Prisma Access is set up. Firewalls have none of it.

mod bandwidth_allocations;
mod bgp_routing;
mod connections;
mod internal_dns_servers;
mod locations;
mod remote_networks;
mod service_connections;
mod shared_infrastructure_settings;

use scm_sdk::strata::{ListOptions, ListPage};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{Area, Failure, More, Query};
use crate::shared::calls;

/// What every change ends with. Only `sase` has this, so it does not name the other domain.
const NOT_LIVE: &str = "a change is not live before it is pushed, with `scm sase commit`";

pub(crate) fn area() -> Area {
    Area::new(
        "deployment",
        "Prisma Access itself: remote networks, service connections, locations, bandwidth, DNS and routing",
    )
    .help_note(
        "On 2026-12-26, internal DNS servers, remote networks and service connections were created, changed and deleted \
         with one real tenant. Of locations and bandwidth allocations, only the lists were read. `bgp-routing reset` \
         and changes of settings of the whole tenant were not tried.",
    )
    .resource(bandwidth_allocations::bandwidth_allocations())
    .resource(bgp_routing::bgp_routing())
    .resource(internal_dns_servers::internal_dns_servers())
    .resource(locations::locations())
    .resource(remote_networks::remote_networks())
    .resource(service_connections::service_connections())
    .resource(shared_infrastructure_settings::shared_infrastructure_settings())
}

/// [`calls::page`] for the clients of the SDK that do not know what this service does when it is asked for a name: it
/// answers with the item alone. The SDK then gives a page without items, and keeps the fields of the item beside
/// them (scm-sdk-rs issue 51).
async fn page<T: DeserializeOwned>(
    query: &Query,
    offset: u64,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<(Vec<T>, More), Failure> {
    let list = async |options| {
        let mut page = list(options).await?;
        let has_name = page.extensions.get("name").is_some();
        if query.name.is_some() && page.data.is_empty() && page.total.is_none() && has_name {
            let item = serde_json::to_value(&page.extensions).and_then(serde_json::from_value);
            // The error of the parser may quote a value.
            page.data = vec![item.map_err(|_| SdkError::new(ErrorKind::Decode))?];
            page.total = Some(1);
        }
        Ok(page)
    };
    calls::page(query, offset, list).await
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
