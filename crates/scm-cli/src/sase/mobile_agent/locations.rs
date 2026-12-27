use std::collections::BTreeSet;

use scm_sdk::prisma_access::mobile_agent::MobileUsersLocationsClient;
use serde_json::{Value, json};

use super::{LAST_FOR_ALL, sort_regions};
use crate::error::Error;
use crate::resource::{Failure, Field, Names, Resource};
use crate::tenant::Service;

/// The locations to which mobile users can connect. A change has the whole list, and all of it comes from a file.
pub(super) fn locations() -> Resource<MobileUsersLocationsClient, ()> {
    Resource::singleton(
        Names {
            name: "locations",
            one: "locations of the mobile users",
            about: "Locations to which the mobile users of the tenant can connect",
        },
        Service::Sase,
        MobileUsersLocationsClient::new,
    )
    .fields([Field::only_in_file("region").required().heading("Regions")])
    .help_note("The one real tenant that was asked for its locations answered HTTP 500.")
    .change_help(
        "The file has the whole list for all mobile users of the tenant: what is not in it goes away, and an empty \
         list leaves no location. Users there can lose their connection, and nobody knows what exactly happens. So \
         scm asks before a location goes away, and names it. `--force` leaves out the question.",
    )
    .prepare(|body, _| refuse_odd_names(body))
    .difference_note(|before, after| {
        let gone = gone(before, after);
        (!gone.is_empty()).then(|| format!("without {}", gone.join(", ")))
    })
    .asks_if(
        |before, after| !gone(before, after).is_empty(),
        "can disconnect the mobile users there",
        "look at them with `locations get` before you try again",
    )
    .get_checked(async |client, ()| {
        let page = client.get(None).await?;
        let count = page.data.len();
        let has_all = page.total.is_none_or(|total| total == count as u64);
        let mut entries = page.data.into_iter();
        match (entries.next(), entries.next()) {
            (Some(entry), None) if has_all => {
                let item = to_json(&entry)?;
                // The SDK takes any object for an entry. Without regions it does not say that there are none.
                if item["region"].is_array() {
                    return Ok(item);
                }
            }
            // An empty page says that nothing is missing only by its total. For a bare list, the SDK sets it.
            (None, _) if page.total == Some(0) => return Ok(json!({"region": []})),
            // A change has only one.
            _ => {}
        }
        Err(Failure::Own(Error::Operational(
            "the service did not send the locations as one entry with its regions, so scm cannot tell which ones \
             there are"
                .into(),
        )))
    })
    .replace(async |client, (), body| client.update(&body, None).await)
    // The vendor documents no body for the answer to a change.
    .answers_with_receipt()
    .settle_after(|before, result, now| {
        for item in [before, result, now] {
            sort_regions(item.get_mut("region"));
        }
    })
    .done_note(LAST_FOR_ALL)
}

fn to_json(entry: &impl serde::Serialize) -> Result<Value, Error> {
    serde_json::to_value(entry)
        .map_err(|_| Error::Operational("the locations cannot be shown".into()))
}

fn regions(item: &Value) -> impl Iterator<Item = &Value> {
    item["region"].as_array().into_iter().flatten()
}

/// Each location that `before` has and `after` does not, with its region, and each region that goes without having
/// named a location.
fn gone(before: &Value, after: &Value) -> Vec<String> {
    let all = |item: &Value| {
        let mut all = BTreeSet::new();
        for region in regions(item) {
            let name = region["name"].as_str().unwrap_or_default();
            let locations = region["locations"].as_array().into_iter().flatten();
            let mut locations = locations.filter_map(Value::as_str).peekable();
            if locations.peek().is_none() {
                all.insert((name.to_owned(), None));
            }
            all.extend(locations.map(|location| (name.to_owned(), Some(location.to_owned()))));
        }
        all
    };
    let (before, after) = (all(before), all(after));
    let has_region = |name: &str| after.iter().any(|(region, _)| region == name);
    let gone = before.iter().filter(|(region, location)| match location {
        Some(_) => !after.contains(&(region.clone(), location.clone())),
        None => !has_region(region),
    });
    gone.map(|(region, location)| match location {
        Some(location) => format!("`{location}` in `{region}`"),
        None => format!("the region `{region}`"),
    })
    .collect()
}

/// The SDK refuses them too, and does not say why.
fn refuse_odd_names(body: &Value) -> Result<(), Error> {
    let is_odd = |name: &Value| {
        let is_odd = |name: &str| name.trim().is_empty() || name.contains(char::is_control);
        name.as_str().is_some_and(is_odd)
    };
    let mut regions = regions(body);
    let has_odd = regions.any(|region| {
        let mut locations = region["locations"].as_array().into_iter().flatten();
        is_odd(&region["name"]) || locations.any(is_odd)
    });
    if has_odd {
        return Err(Error::Operational(
            "the name of a region or a location is blank or has a control character".into(),
        ));
    }
    Ok(())
}
