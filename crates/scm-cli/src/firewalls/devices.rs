//! `setup devices`: the firewalls themselves. The SDK and the vendor's specification name some fields in
//! different ways, so `scm` knows both. A real one has those of the specification, and changes wait until the SDK has
//! them too (scm-sdk-rs #40).

use scm_sdk::strata::setup::DeviceClient;
use serde_json::Value;

use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{PAGE, Shown, page, with_cause};
use crate::tenant::Service;

const NOTE: &str = "\
`list` and `get` were tried with one real firewall, whose ID was its serial number. Auth codes are never shown, and nor is a field that `scm` does not know: it has [redacted] in its place. No command changes a device \
yet.";

const CAUSE: &str = "this was tried with one real firewall only; one possible cause is a licence without `feature`, \
                     `issued` or `expires`, which scm cannot read yet";

pub(super) fn devices() -> Resource<DeviceClient> {
    let detail = |name| Field::read_only(name).only_in_json();
    let mut resource = Resource::new(
        Names {
            name: "devices",
            one: "device",
            about: "Firewalls that belong to the tenant",
        },
        // The specification says that the ID is a UUID, and the vendor's Python SDK that it is the serial number.
        Identity::id(IdForm::Any, "/id").named("/name"),
        Service::Strata,
        DeviceClient::new,
    )
    .help_note(NOTE)
    // The names of the specification, and with `or_at` those of the SDK.
    .fields([
        Field::read_only("display-name")
            .or_at("/displayName")
            .in_list(),
        Field::read_only("in_folder")
            .at("/folder")
            .heading("Folder")
            .in_list(),
        Field::read_only("model").in_list(),
        // The specification has none. In the list of folders it is spelled like this.
        Field::read_only("serial-number")
            .or_at("/serialNumber")
            .in_list(),
        Field::read_only("is_connected")
            .or_at("/isConnected")
            .heading("Connected")
            .in_list(),
        Field::read_only("connected-since").or_at("/connectedSince"),
        Field::read_only("description"),
        Field::read_only("hostname"),
        Field::read_only("ip_address").heading("IP address"),
        Field::read_only("ipV6_address").heading("IPv6 address"),
        Field::read_only("mac_address").heading("MAC address"),
        Field::read_only("family"),
        Field::read_only("software-version"),
        Field::read_only("uptime"),
        Field::read_only("ha_state").heading("HA state"),
        Field::read_only("labels"),
        Field::read_only("snippets"),
        // The specification spells it like this.
        detail("available_licensess").or_at("/availableLicenses"),
        detail("installed_licenses").or_at("/installedLicenses"),
        detail("anti_virus_version"),
        detail("app_release_date"),
        detail("app_version"),
        detail("av_release_date"),
        detail("deactivate_wait_hrs"),
        detail("deactivated_by"),
        detail("dev_cert_detail"),
        detail("dev_cert_expiry_date"),
        detail("device_only"),
        detail("gp_client_verion"),
        detail("gp_data_version"),
        detail("ha_peer_serial"),
        detail("ha_peer_state"),
        detail("iot_release_date"),
        detail("iot_version"),
        detail("last_das_update_time"),
        detail("last_device_update_time"),
        detail("last_disconnect_time"),
        detail("license_match"),
        detail("log_db_version"),
        detail("threat_release_date"),
        detail("threat_version"),
        detail("to_be_deactivated_at"),
        detail("type"),
        detail("url_db_type"),
        detail("url_db_ver"),
        detail("vm_state"),
        detail("wf_release_date"),
        detail("wf_ver"),
    ])
    .hides_unknown_fields();
    for pointer in [
        "/display_name",
        "/serial_number",
        "/is_connected",
        "/connected_since",
        "/available_licensess",
        "/installed_licenses",
    ] {
        resource = resource.untyped(pointer);
    }
    for pointer in [
        "/available_licensess/*/*",
        "/installed_licenses/*/*",
        "/availableLicenses/*/*",
        "/installedLicenses/*/*",
    ] {
        resource = resource
            .secret_unless(pointer, WhenUnchanged::Refuse, is_harmless)
            .untyped(pointer);
    }
    resource
        .list_by_offset_checked(PAGE, async |client, mut query, offset| {
            // Nobody has seen how this service answers if it is asked for a name, and that for labels sends no list
            // then. So `scm` reads all devices and compares the names itself.
            query.name = None;
            let list = async |options| client.list(&options, None).await;
            let (devices, more) = page(&query, offset, list)
                .await
                .map_err(|failure| with_cause(failure, CAUSE))?;
            let devices = devices.into_iter().map(Shown).collect::<Vec<_>>();
            Ok::<_, Failure>((devices, more))
        })
        .get_checked(async |client, id: String| {
            let device = client.get(&id, None).await;
            let device = device.map_err(|error| with_cause(error.into(), CAUSE))?;
            Ok(Shown(device))
        })
}

/// What a licence has beside its auth code. A licence that is a text is none of these.
fn is_harmless(licence: &Value, name: &str) -> bool {
    let is_plain = !matches!(licence[name], Value::Array(_) | Value::Object(_));
    is_plain && ["feature", "issued", "expires", "expired"].contains(&name)
}
