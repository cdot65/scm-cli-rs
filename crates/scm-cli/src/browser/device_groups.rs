//! `scm browser device-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::Value;

use super::raw::{self, MOST, Place};
use super::written::{IN_DRAFT, at_most, in_draft};
use super::{choice, typed};
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const GROUPS: Place = Place::new("/seb-api/v1/device-groups");
/// The most bytes in one answer: each group has the IDs of its devices, and the vendor names no greatest number.
const LARGEST_ANSWER: usize = 32 << 20;
const PLATFORMS: &[&str] = &[
    "Desktop Browser",
    "Mobile Browser",
    "Browser Extension",
    "Chromebook",
];

pub(super) fn device_groups() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "device-groups",
            one: "device group",
            about: "Device groups",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        Field::choice(
            "platform",
            PLATFORMS,
            "The kind of browser that the group is for",
        )
        .file_takes_any()
        .only_on_create()
        .required()
        .in_list(),
        shown("updated").at("/updatedAt").in_list(),
        shown("updated-by").at("/updatedBy"),
        shown("created").at("/createdAt"),
        shown("created-by").at("/createdBy"),
        shown("devices"),
        Field::only_in_file("attributes"),
    ])
    .help_note(in_draft!(
        "A device group has what a device must be like, in `attributes`, which only JSON shows. That can be serial numbers."
    ))
    .filters([choice(
        "platform",
        PLATFORMS,
        "Show only groups for this platform",
    )])
    .answers_up_to(LARGEST_ANSWER)
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = typed(&query, &[("platform", "deviceGroup.platform")]);
        raw::list(&browser, GROUPS, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, GROUPS, &id).await)
    .answers_with_receipt()
    .settle_after(settle_after)
    .prepare(prepare)
    .create_checked(async |browser, body: Value| {
        raw::change(&browser, "POST", GROUPS, &[], &body).await
    })
    .update_checked(async |browser, found, body: Value| {
        raw::change(&browser, "PATCH", GROUPS, &[&found.id], &body).await
    })
    .replace_checked(async |browser, found, body: Value| {
        let body = whole(body, &found.item);
        raw::change(&browser, "PUT", GROUPS, &[&found.id], &body).await
    })
    .delete_checked(async |browser, found| Ok(raw::delete(&browser, GROUPS, &found.id).await?))
    .change_help(
        "`replace` turns off every attribute that its file leaves out. `import` leaves those of a group that is there as \
         they are.",
    )
    .delete_help("`scm` does not know whether a rule still uses the group, so check that first.")
    .done_note(IN_DRAFT)
}

/// Nobody says whether the service merges inside an attribute, so each that differs goes along as a whole, and no other.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let attributes = body.get_mut("attributes").and_then(Value::as_object_mut);
    if let (Some(attributes), Some(current)) = (attributes, current) {
        attributes.retain(|name, attribute| current["attributes"][name.as_str()] != *attribute);
    }
    at_most(body, "name", 255)
}

/// The PUT wants the platform too, which nobody can change.
fn whole(mut body: Value, group: &Value) -> Value {
    body["platform"] = group["platform"].clone();
    body
}

/// An attribute that is turned off says the same as one that is not there, and so does a setting of one, such as `negate`.
fn settle_after(_: &mut Value, asked: &mut Value, now: &mut Value) {
    for group in [asked, now] {
        let attributes = group.get_mut("attributes").and_then(Value::as_object_mut);
        if let Some(attributes) = attributes {
            attributes.retain(|_, attribute| !attribute.is_null() && attribute["enabled"] != false);
            let settings = attributes.values_mut().filter_map(Value::as_object_mut);
            for settings in settings {
                settings.retain(|_, setting| !setting.is_null() && *setting != false);
            }
            if attributes.is_empty() {
                group["attributes"] = Value::Null;
            }
        }
    }
}
