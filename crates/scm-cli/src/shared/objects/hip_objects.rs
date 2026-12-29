use scm_sdk::strata::objects::HipObjectClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, spell_all};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

const TRIED: &str = "On 2026-12-26, `list`, `get`, `create` and `delete` worked with one real tenant in a snippet. The \
                     request of a change worked there on 2026-12-28, but not yet from `update`, `replace` or `import`.";

/// What the SDK insists on (scm-sdk-rs 0.13.1), and the service does not. It takes the two forms only as objects.
const CAUSE: &str = "known causes are a HIP object without an ID, such as one of the vendor's, one with `severity` or \
                     `has_malware`, a category without `criteria`, a certificate attribute without a `value`, and an \
                     encrypted location without an `encryption_state`, which scm cannot read here yet";

/// For each command that takes a file.
const FROM_FILE: &str = "The criteria are only in the file, and a category that scm does not know is an error. `severity` \
                         of missing patches and `has_malware` of a mobile device cannot be sent yet, so a HIP object with \
                         one of them cannot be changed either.";

/// The fields beside those of every item.
const FIELDS: [&str; 12] = [
    "description",
    "host_info",
    "network_info",
    "patch_management",
    "data_loss_prevention",
    "firewall",
    "anti_malware",
    "disk_backup",
    "disk_encryption",
    "mobile_device",
    "certificate",
    "custom_checks",
];

pub(super) fn hip_objects() -> Resource<HipObjectClient> {
    let category = |name| Field::only_in_file(name).only_if_there();
    let resource = Resource::new(
        Names {
            name: "hip-objects",
            one: "HIP object",
            about: "HIP objects for HIP profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        HipObjectClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        category("host-info"),
        category("network-info"),
        category("patch-management"),
        category("data-loss-prevention"),
        category("firewall"),
        category("anti-malware").heading("Anti-malware"),
        category("disk-backup"),
        category("disk-encryption"),
        category("mobile-device"),
        category("certificate"),
        category("custom-checks"),
    ])
    // Only the vendor has them.
    .untyped("/data_loss_prevention")
    .untyped("/firewall")
    .untyped("/anti_malware")
    .untyped("/disk_backup")
    .create_needs_file()
    .settle(|before, after, _| {
        refuse_loss(before, after)?;
        refuse_unknown(before, after)
    })
    .prepare(|body, _| refuse_what_cannot_be_sent(body))
    .help_note(TRIED)
    .create_note(FROM_FILE)
    .update_note("The criteria come from a file: use `replace` or `import`.")
    .change_help(FROM_FILE)
    .delete_help(
        "scm does not check which HIP profiles still name it. The question and `--dry-run` warn of a HIP object that \
         `create` would refuse, so that scm cannot make it again. `--force` leaves out the warning.",
    );
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
    .delete_warning(async |_, found| {
        let item = &found.item;
        let refused = refuse_unknown(&Value::Null, item).and(refuse_what_cannot_be_sent(item));
        Ok(refused
            .is_err()
            .then(|| "which scm cannot make again from what `get` shows".into()))
    })
}

/// Refuses a change of an item with something that `scm` cannot send back, also one that would only take it out.
fn refuse_loss(before: &Value, after: &Value) -> Result<(), Error> {
    match refuse_what_cannot_be_sent(before) {
        Err(why) if before != after => Err(Error::Operational(format!(
            "scm cannot send this HIP object back as it is, so a change could lose something: {why}"
        ))),
        _ => Ok(()),
    }
}

/// Refuses a field that neither `scm` nor the item of the service has, most likely a misspelled category. The service
/// could ignore it without an error, and the HIP object would then fit more devices.
fn refuse_unknown(before: &Value, after: &Value) -> Result<(), Error> {
    let is_known = |name: &str| {
        ["id", "name", "folder", "snippet", "device"].contains(&name)
            || FIELDS.contains(&name)
            || !before[name].is_null()
    };
    let fields = after.as_object().into_iter().flatten();
    let mut unknown = fields.filter(|(name, value)| !value.is_null() && !is_known(name));
    match unknown.next() {
        Some((name, _)) => Err(Error::Operational(format!(
            "scm does not know the field `{name}` of a HIP object, and the service could ignore it without an error"
        ))),
        None => Ok(()),
    }
}

/// Refuses what the SDK refuses too without saying why, and what it takes only in a form that the service refuses.
fn refuse_what_cannot_be_sent(body: &Value) -> Result<(), Error> {
    let refuse = |why| Err(Error::Operational(why));
    for category in [
        "host_info",
        "network_info",
        "patch_management",
        "disk_encryption",
        "mobile_device",
        "certificate",
        "custom_checks",
    ] {
        if !body[category].is_null() && body[category]["criteria"].is_null() {
            return refuse(format!("`{category}` needs `criteria`"));
        }
    }
    for (category, list, needed) in [
        ("certificate", "certificate_attributes", ["name", "value"]),
        (
            "disk_encryption",
            "encrypted_locations",
            ["name", "encryption_state"],
        ),
    ] {
        let mut entries = body[category]["criteria"][list]
            .as_array()
            .into_iter()
            .flatten();
        if entries.any(|entry| needed.iter().any(|field| entry[field].is_null())) {
            return refuse(format!(
                "each entry in `{category}.criteria.{list}` needs {}",
                spell_all(needed, "and")
            ));
        }
    }
    for at in [
        "patch_management.criteria.missing_patches.severity",
        "mobile_device.criteria.applications.has_malware",
    ] {
        let value = body.pointer(&format!("/{}", at.replace('.', "/")));
        if value.is_some_and(|value| !value.is_null()) {
            return refuse(format!(
                "`{at}` cannot be sent yet, because the SDK has another form of it than the service takes"
            ));
        }
    }
    let checkin = &body["mobile_device"]["criteria"]["last_checkin_time"];
    let kinds = ["within", "not_within"];
    if !checkin.is_null()
        && kinds
            .iter()
            .filter(|kind| !checkin[**kind].is_null())
            .count()
            != 1
    {
        return refuse(format!(
            "`mobile_device.criteria.last_checkin_time` needs exactly one of {}, such as `within: {{days: 30}}`",
            spell_all(kinds, "or")
        ));
    }
    Ok(())
}
