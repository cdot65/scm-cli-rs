//! `scm browser device-groups`.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, MOST, Place};
use super::{choice, typed};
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
        shown("platform").in_list(),
        shown("updated").at("/updatedAt").in_list(),
        shown("updated-by").at("/updatedBy"),
        shown("created").at("/createdAt"),
        shown("created-by").at("/createdBy"),
        shown("attributes").only_in_json(),
    ])
    .help_note("A device group has what a device must be like, in `attributes`, which only JSON shows. That can be serial numbers. No real device group was seen yet.")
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
}
