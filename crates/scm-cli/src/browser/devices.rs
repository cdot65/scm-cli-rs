//! `scm browser devices`.

use clap::{ArgMatches, Command};
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::change::send;
use super::raw::{self, MOST, Place};
use super::{filter, typed};
use crate::error::Error;
use crate::flags;
use crate::resource::{Field, Found, IdForm, Identity, Names, Resource, Shows};
use crate::tenant::Service;

const PATH: &str = "/seb-api/v1/devices";
const DEVICES: Place = Place::new(PATH);

const SUSPENDED: &str =
    "a suspended device cannot be deleted: let it go on with `devices resume` first";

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
         has the serial number, the MAC addresses and the IP address. No real device was seen yet.\n\nEvery \
         command that changes a device acts at once and not in the draft. None of them was tried with a real device yet.")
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
    .action(
        taking("suspend", "Take the browser away from one device").after_help("`resume` undoes it."),
        Shows::Item,
        async |browser, found, _: ArgMatches| {
            act(&browser, &found, "suspend", "suspendedDeviceIds").await
        },
    )
    .action(
        giving("resume", "Let one suspended device use the browser again"),
        Shows::Item,
        async |browser, found, _: ArgMatches| {
            act(&browser, &found, "resume", "resumedDeviceIds").await
        },
    )
    .action(
        taking("force-reauth", "Make the user of one device sign in to the browser again"),
        Shows::Item,
        async |browser, found, _: ArgMatches| {
            act(&browser, &found, "force-reauth", "forcedReauthDeviceIds").await
        },
    )
    .only_requested("force-reauth", "the user has to sign in the next time")
    .action(
        taking("archive", "Give one device the status `archived`").after_help("`unarchive` undoes it."),
        Shows::Item,
        async |browser, found, _: ArgMatches| {
            act(&browser, &found, "archive", "archivedDeviceIds").await
        },
    )
    .action(
        giving("unarchive", "Make one archived device active again"),
        Shows::Item,
        async |browser, found, _: ArgMatches| {
            act(&browser, &found, "restore", "restoredDeviceIds").await
        },
    )
    .delete_help("The device is gone at once and for good. One that is suspended is refused, also with `--force`.")
    .delete_warning_checked(async |_, found| {
        refuse_suspended(&found.item)?;
        Ok(Some("at once and for good".into()))
    })
    // With `--force` nobody asks for the warning.
    .delete_checked(async |browser, found| {
        refuse_suspended(&found.item)?;
        act(&browser, &found, "delete", "deletedDeviceIds").await
    })
}

/// An action that takes something from a person.
fn taking(name: &'static str, about: &'static str) -> Command {
    giving(name, about).arg(flags::force())
}

fn giving(name: &'static str, about: &'static str) -> Command {
    Command::new(name).about(about).arg(flags::dry_run())
}

fn refuse_suspended(device: &Value) -> Result<(), Error> {
    let status = device["status"].as_str().unwrap_or_default();
    if status.eq_ignore_ascii_case("suspended") {
        return Err(Error::Operational(SUSPENDED.into()));
    }
    Ok(())
}

/// The answer has the IDs of the devices that it was done for, at `answered`. The vendor takes many at once, and `scm`
/// sends one.
async fn act(
    browser: &PrismaBrowserClient,
    found: &Found,
    action: &str,
    answered: &str,
) -> Result<(), Error> {
    let look = "look at the device with `devices get` before you try again";
    let known: &[(u16, &str)] = match action {
        "delete" => &[(
            400,
            "one known cause is that the device is suspended now: `devices resume` ends that",
        )],
        _ => &[],
    };
    let body = json!({"deviceIds": [found.id]});
    let answer = send(browser, ("POST", PATH, &[action]), &body, known, look).await?;
    let mut done = answer[answered].as_array().into_iter().flatten();
    if done.any(|id| id.as_str() == Some(&found.id)) {
        return Ok(());
    }
    let problem = "the service did not say that it did this for the device";
    Err(Error::may_have_acted(problem).with_advice(look))
}
