//! `setup devices`: the firewalls themselves.

use scm_sdk::data::Patch;
use scm_sdk::strata::setup::DeviceClient;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NOT_LIVE, PAGE, Shown, page, with_cause};
use crate::tenant::Service;

const NOTE: &str = "\
`list` and `get` were tried with one real firewall, whose ID was its serial number. Auth codes are never shown, and nor is a field that `scm` does not know: it has [redacted] in its place. On \
2026-12-29, `update` changed and cleared its description; the display name was not changed.";

const UPDATE: &str = "\
On 2026-12-29, the description of one real firewall was changed and cleared, and nothing else of it changed. It had no \
labels, and the display name was not tried. The service takes only the display name, the description, the folder, the \
labels and the snippets of a device, and it ignores an empty description. So scm sends all five, and what you do not name \
goes back as the service shows it. To clear the description, scm sends a space, which the service cuts off. No flag changes the folder, the labels or the snippets, because another \
folder moves the firewall. Use the web interface for these.";

const CAUSE: &str = "this was tried with one real firewall only; one possible cause is a setting of another type than scm \
                     knows";

/// What a change takes, beside the ID in the address.
const SENT: [&str; 5] = [
    "display_name",
    "description",
    "folder",
    "labels",
    "snippets",
];

pub(super) fn devices() -> Resource<DeviceClient> {
    let detail = |name| Field::read_only(name).only_in_json();
    let mut resource = Resource::new(
        Names {
            name: "devices",
            one: "device",
            about: "Firewalls that belong to the tenant",
        },
        // The specification says that the ID is a UUID, and the vendor's Python SDK that it is the serial number.
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .name_is_fixed(),
        Service::Strata,
        DeviceClient::new,
    )
    .help_note(NOTE)
    .fields([
        Field::text("display-name", "The name that people see").in_list(),
        Field::read_only("in_folder")
            .at("/folder")
            .heading("Folder")
            .in_list(),
        Field::read_only("model").in_list(),
        // The specification has none. In the list of folders it is spelled like this.
        Field::read_only("serial-number").in_list(),
        Field::read_only("is_connected")
            .heading("Connected")
            .in_list(),
        Field::read_only("connected-since"),
        Field::text("description", "What it is for"),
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
        detail("available_licensess"),
        detail("installed_licenses"),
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
    .hides_unknown_fields()
    .prepare(send_all)
    .update_note(UPDATE)
    .done_note(NOT_LIVE);
    for pointer in ["/available_licensess/*/*", "/installed_licenses/*/*"] {
        resource = resource.secret_unless(pointer, WhenUnchanged::Refuse, is_harmless);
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
        // Not the SDK's type, which wants the ID too.
        .update(async |client, found, mut body: Map<String, Value>| {
            body.insert("id".into(), found.id.as_str().into());
            let body = serde_json::from_value(body.into());
            let body = body.map_err(|_| SdkError::new(ErrorKind::Validation))?;
            let mut device = client.update(&found.id, &body, None).await?;
            // It answers with the space that clears it, and shows an empty text from then on.
            if let Patch::Value(text) = &mut device.description
                && text == " "
            {
                text.clear();
            }
            Ok(Shown(device))
        })
}

/// Completes a change with the rest of what the service takes. Without its folder, a firewall could move.
fn send_all(body: &mut Value, device: Option<&Value>) -> Result<(), Error> {
    let (Some(body), Some(device)) = (body.as_object_mut(), device) else {
        return Ok(());
    };
    if device["folder"].as_str().is_none_or(str::is_empty) {
        return Err(Error::Operational(
            "the service does not show the folder of this device, so a change could move it; use the web interface"
                .into(),
        ));
    }
    let is_empty = |description: &Value| description.as_str().is_none_or(str::is_empty);
    if body.get("description").is_some_and(is_empty) && !is_empty(&device["description"]) {
        // The service answers 200 to an empty text and to null, and keeps the old one. It cuts off a space.
        body.insert("description".into(), " ".into());
    }
    for name in SENT {
        if let Some(value) = device.get(name).filter(|value| !value.is_null()) {
            body.entry(name).or_insert_with(|| value.clone());
        }
    }
    Ok(())
}

/// What a licence has beside its auth code. A licence that is a text is none of these.
fn is_harmless(licence: &Value, name: &str) -> bool {
    let is_plain = !matches!(licence[name], Value::Array(_) | Value::Object(_));
    is_plain && ["feature", "issued", "expires", "expired"].contains(&name)
}
