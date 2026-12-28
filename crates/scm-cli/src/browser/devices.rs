//! `scm browser devices`.

use scm_sdk::prisma_browser::PrismaBrowserClient;

use super::raw::{self, MOST, Place};
use super::{filter, typed};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const DEVICES: Place = Place::new("/seb-api/v1/devices");

pub(super) fn devices() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "devices",
            one: "device",
            about: "Devices",
        },
        Identity::id(IdForm::Pulid, "/id").named("/hostname"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("status").in_list(),
        shown("os-type").at("/osType").heading("OS type").in_list(),
        shown("os-version").at("/osVersion").heading("OS version").in_list(),
        shown("last-seen").at("/lastSeen").in_list(),
        shown("first-seen").at("/firstSeen"),
        shown("user").at("/user/email"),
        shown("device-type").at("/deviceType"),
        shown("model"),
        shown("platform"),
        shown("browser").at("/browserBrand"),
        shown("browser-version").at("/browserVersion"),
        shown("screen-lock").at("/screenLockStatus"),
        shown("disk-encryption").at("/diskEncryptionStatus"),
        shown("firewall").at("/firewallStatus"),
    ])
    .help_note("The name of a device is its hostname. This is data about a person, so take care who gets the output. Only JSON \
         has the serial number, the MAC addresses and the IP address. No real device was seen yet.")
    .filters([
        filter(
            "os-type",
            "TEXT",
            "Show only devices with this type of operating system, such as windows, macOS, linux, ios or android",
        ),
        filter(
            "user-name",
            "TEXT",
            "Show only devices of the user with this name, as the service compares it",
        ),
    ])
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, async |browser, query, cursor| {
        let filters = typed(&query, &[("os-type", "device.os_type"), ("user-name", "user.name")]);
        raw::list(&browser, DEVICES, &query, cursor, filters).await
    })
    .get_checked(async |browser, id: String| raw::get(&browser, DEVICES, &id).await)
}
