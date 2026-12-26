//! `objects quarantined-devices`: the devices in quarantine, a list of host IDs for the whole tenant.

use clap::Arg;
use scm_sdk::strata::objects::QuarantinedDevicesClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{Failure, Field, Identity, More, Names, Resource};
use crate::shared::calls::{with_cause, with_refusal};
use crate::tenant::Service;

const NOTE: &str = "\
The name of an entry is the host ID of the device. The one real tenant that was asked refused the list with HTTP 400, \
although `scm` sent what the vendor documents, and `delete` needs the list too. Nobody has tried a change with one yet. \
The service does not say how many entries there are, so `scm` cannot notice if some are missing in its answer.";

const CREATE: &str = "\
`--name` is the host ID of the device. What the quarantine does to its access is up to the rules of the tenant. \
Nothing can change an entry afterwards.";

const DELETE: &str = "\
The name is the host ID of the device. Deleting its entry lets the device back in, as far as the rules of the tenant \
allow. The service takes only the host ID. If several entries with different serial numbers have it, the vendor's \
specification does not say whether that deletes one of them or all. So `scm` then deletes nothing. \
`list --name <host ID>` shows the entries with their serial numbers.";

const CAUSE: &str = "nobody has seen this list with a real tenant; one possible cause is another form than the \
                     vendor's specification has";

const REFUSED: &str = "the request is the one that the vendor documents, and a real tenant refused it in the same way, \
                       so most likely the service itself fails here, and nothing that you typed is wrong";

/// The specification has no word about a push for these, and they are a state and no configuration.
const NOT_KNOWN: &str = "whether this is live at once or has to be pushed first, with `scm firewalls commit` or \
                         `scm sase commit`, is not known";

pub(super) fn quarantined_devices() -> Resource<QuarantinedDevicesClient> {
    Resource::new(
        Names {
            name: "quarantined-devices",
            one: "quarantined device",
            about: "Quarantined devices",
        },
        Identity::name("/host_id"),
        Service::Strata,
        QuarantinedDevicesClient::new,
    )
    .help_note(NOTE)
    .fields([Field::text("serial-number", "The serial number of the device").in_list()])
    .own_filter(
        "serial-number",
        Arg::new("serial-number")
            .value_name("SERIAL")
            .help("List only the entries with exactly this serial number"),
        "/serial_number",
    )
    // Asked for one name, the service answers for other objects with the item alone or with HTTP 404 (`calls::page`).
    // The whole list comes at once, so no filter is sent, and `scm` compares by itself.
    .list_with_total_checked(async |client, _| {
        let devices = client.list(None, None, None).await;
        let devices =
            devices.map_err(|error| with_refusal(with_cause(error.into(), CAUSE), REFUSED))?;
        Ok::<_, Failure>((devices, More::Unknown))
    })
    .without_get()
    .prepare(|body, _| check_host_id(body))
    .create(async |client, body| client.create(&body, None).await)
    .create_note(CREATE)
    .plan("create", |entry, _| {
        let host = entry["host_id"].as_str().unwrap_or_default();
        Ok(format!(
            "the entry that puts the device {host} in quarantine"
        ))
    })
    .delete(async |client, found| client.delete(&found.id, None).await)
    .delete_help(DELETE)
    .delete_warning(async |_, _| {
        Ok(Some(
            "which lets it back in, as far as the rules of the tenant allow".into(),
        ))
    })
    .done_note(NOT_KNOWN)
}

/// The SDK would send a longer host ID, but refuse to delete its entry.
fn check_host_id(body: &Value) -> Result<(), Error> {
    let host = body["host_id"].as_str().unwrap_or_default();
    if host.len() > 256 {
        return Err(Error::Operational(
            "the host ID must have at most 256 bytes, or `delete` could not take the entry out again".into(),
        ));
    }
    Ok(())
}
