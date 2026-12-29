use scm_sdk::strata::objects::HipObjectClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, spell_all};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

const TRIED: &str = "On 2026-12-28 and 2026-12-29, every command here worked with one real tenant in a snippet, though not \
                     with every criterion. Of `severity`, `greater_equal` and `is` were tried, and of `has_malware` only \
                     `no`.";

/// What the SDK insists on (scm-sdk-rs 0.14.0), and the service does not.
const CAUSE: &str = "known causes are a HIP object without an ID, such as one of the vendor's, a category without \
                     `criteria`, and a certificate attribute without a `value`, which scm cannot read here yet";

/// For each command that takes a file.
const FROM_FILE: &str = "The criteria are only in the file, and a category that scm does not know is an error. `severity` \
                         of missing patches is an object with one comparison, such as `{\"greater_equal\": 3}`, and \
                         `has_malware` of a mobile device is `{\"no\": {}}` or `{\"yes\": {}}`: the service refuses a \
                         number and a boolean there.";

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

/// Refuses what the SDK or the service refuses too, without saying why.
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
        (
            "certificate",
            "certificate_attributes",
            &["name", "value"][..],
        ),
        ("disk_encryption", "encrypted_locations", &["name"]),
    ] {
        let list_at = &body[category]["criteria"][list];
        let mut entries = list_at.as_array().into_iter().flatten();
        if entries.any(|entry| needed.iter().any(|field| entry[field].is_null())) {
            return refuse(format!(
                "each entry in `{category}.criteria.{list}` needs {}",
                spell_all(needed.iter().copied(), "and")
            ));
        }
    }
    for (at, kinds, such_as) in [
        (
            "patch_management.criteria.missing_patches.severity",
            &[
                "greater_equal",
                "greater_than",
                "is",
                "is_not",
                "less_equal",
                "less_than",
            ][..],
            "{\"greater_equal\": 3}",
        ),
        (
            "mobile_device.criteria.applications.has_malware",
            &["no", "yes"],
            "{\"no\": {}}",
        ),
    ] {
        let value = body.pointer(&format!("/{}", at.replace('.', "/")));
        let Some(value) = value.filter(|value| !value.is_null()) else {
            continue;
        };
        let mut given = value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(kind, _)| kind);
        let is_known = given
            .next()
            .is_some_and(|kind| kinds.contains(&kind.as_str()));
        if !is_known || given.next().is_some() {
            return refuse(format!(
                "`{at}` needs an object with exactly one of {}, such as `{such_as}`",
                spell_all(kinds.iter().copied(), "or")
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
