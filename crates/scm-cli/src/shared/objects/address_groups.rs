use scm_sdk::strata::objects::AddressGroupClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn address_groups() -> Resource<AddressGroupClient> {
    let resource = Resource::new(
        Names {
            name: "address-groups",
            one: "address group",
            about: "Address groups for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AddressGroupClient::new,
    )
    .fields([
        Field::texts("member", "The name of an address or address group in it")
            .at("/static")
            .heading("Members")
            .without_commas()
            .one_by_one()
            .one_of("kind")
            .required(),
        Field::text(
            "dynamic-filter",
            "Which tags an address needs to be in it, such as `web AND prod`",
        )
        .at("/dynamic/filter")
        .one_of("kind")
        .required()
        .in_list(),
        Field::text("description", "What it is for"),
        Field::texts("tag", "The name of a tag").without_commas(),
    ])
    .settle(drop_other_kind)
    .update_note(super::WHOLE_LIST);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// Members take the place of the whole object of a dynamic group, and not only of the filter in it. A null for the
/// kind that an item is not of says the same as no field, so it is no change.
fn drop_other_kind(before: &mut Value, result: &mut Value, given: &Value) -> Result<(), Error> {
    for (kind, other) in [("/static", "dynamic"), ("/dynamic/filter", "static")] {
        if given.pointer(kind).is_none_or(Value::is_null) || !given[other].is_null() {
            continue;
        }
        if let Some(fields) = result.as_object_mut() {
            fields.remove(other);
        }
        if let Some(fields) = before.as_object_mut()
            && fields.get(other).is_some_and(Value::is_null)
        {
            fields.remove(other);
        }
    }
    Ok(())
}
