//! `scm browser device-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, MOST, Place};
use super::{choice, note, typed};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const GROUPS: Place = Place::new("/seb-api/v1/device-groups");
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
        shown("platform").in_list(),
        shown("updated").at("/updatedAt").in_list(),
        shown("updated-by").at("/updatedBy"),
        shown("created").at("/createdAt"),
        shown("created-by").at("/createdBy"),
        shown("attributes").only_in_json(),
    ])
    .help_note(note!(
        "A device group has what a device must be like, in `attributes`, which only JSON shows. That can be serial numbers."
    ))
    .filters([choice(
        "platform",
        PLATFORMS,
        "Show only groups for this platform",
    )])
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = typed(&query, &[("platform", "deviceGroup.platform")]);
        raw::list(&browser, GROUPS, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, GROUPS, &id).await)
}
