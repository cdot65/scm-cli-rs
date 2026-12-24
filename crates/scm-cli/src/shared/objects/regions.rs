use scm_sdk::strata::objects::RegionClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

/// `description` and `tag` have no flag: the SDK knows them, and the vendor's specification does not.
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
    .prepare(refuse_half_a_location);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL))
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
