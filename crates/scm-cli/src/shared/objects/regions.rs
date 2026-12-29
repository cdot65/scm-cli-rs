use std::collections::HashSet;

use scm_sdk::Result as SdkResult;
use scm_sdk::strata::objects::RegionClient;
use scm_sdk::strata::{ListOptions, ListPage};
use serde::Serialize;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{
    ContainerKind, Failure, Field, IdForm, Identity, More, Names, Query, Resource,
};
use crate::shared::calls::{changing_calls, reading_calls, rest, whole};
use crate::shared::settle::{DROPPED, refuse_not_kept};
use crate::tenant::Service;

/// How many regions `scm` asks for, all at once. A real tenant took this number.
const MOST: u32 = 1000;

/// Beside every command that takes a file.
const NOT_KEPT: &str = "The service keeps no `description` and takes no `tag` for a region, so scm refuses both in a file.";

/// `description` and `tag` are here only to be refused: the service drops the one and refuses the other, and older
/// files can have them.
pub(super) fn regions() -> Resource<RegionClient> {
    let resource = Resource::new(
        Names {
            name: "regions",
            one: "region",
            about: "Regions for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        RegionClient::new,
    )
    .fields([
        Field::texts("address", "An IP address, a network or a range")
            .without_commas()
            .in_list(),
        Field::number("latitude", "Where it is, from -90 to 90").at("/geo_location/latitude"),
        Field::number("longitude", "Where it is, from -180 to 180").at("/geo_location/longitude"),
        Field::only_in_file("description").only_if_there(),
        Field::only_in_file("tag").only_if_there(),
    ])
    .untyped("/description")
    .untyped("/tag")
    .settle(|before, result, given| {
        refuse_not_kept("description", DROPPED, before, result, given)?;
        refuse_not_kept(
            "tag",
            "the service refuses it (HTTP 400) for a region",
            before,
            result,
            given,
        )
    })
    .create_note(NOT_KEPT)
    .change_help(NOT_KEPT)
    .prepare(refuse_half_a_location);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, page: page))
}

/// A real tenant sent 250 of its 568 regions twice, exactly alike, and its total counts both. Over several pages,
/// such a repeat looks like an item that moved there because the list changed, and another one may then be missing. In
/// one answer that has as many items as it announces, none is. So `scm` asks for all at once, and has each region once.
async fn page<T: Serialize>(
    query: &Query,
    offset: u64,
    list: impl AsyncFnOnce(ListOptions) -> SdkResult<ListPage<T>>,
) -> Result<(Vec<T>, More), Failure> {
    let mut regions = whole(query, Some(MOST), list).await?;
    let mut seen = HashSet::new();
    regions.retain(|region| {
        // One that is no JSON is an error later on.
        serde_json::to_value(region).map_or(true, |region| seen.insert(region.to_string()))
    });
    Ok(rest(regions, offset))
}

/// The SDK would refuse it too, without naming the field.
fn refuse_half_a_location(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let location = &body["geo_location"];
    if location.is_null() || (location["latitude"].is_number() && location["longitude"].is_number())
    {
        return Ok(());
    }
    Err(Error::Operational(
        "a location needs both `--latitude` and `--longitude`, in a file `geo_location.latitude` and \
         `geo_location.longitude`"
            .into(),
    ))
}
