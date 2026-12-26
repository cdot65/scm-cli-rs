use scm_sdk::strata::objects::HipObjectClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, spell_all};
use crate::shared::calls::{NOT_LIVE, only_listed, reading_calls, with_cause};
use crate::tenant::Service;

/// Decision C8 of the PRD: check L7 has to show first how the service takes a change.
const HELD_BACK: &str = concat!(
    "The vendor's documents and the SDK disagree about whether a change names the folder in the address of the request \
     or in its body, so `update`, `replace`, `export` and `import` are held back until somebody has seen what the \
     service takes: a change could fail or move the HIP object. `list --folder <folder> --all --output json` has the \
     data. ",
    only_listed!()
);

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the vendor's specification does not.
const CAUSE: &str = "known causes are a HIP object without an ID, such as one of the vendor's, one with `severity` or \
                     `has_malware` in the form of the vendor's documents, a category without `criteria`, a \
                     certificate attribute without a `value`, and an encrypted location without an \
                     `encryption_state`, which scm cannot read here yet";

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
    .prepare(refuse_what_cannot_be_sent)
    .help_note(HELD_BACK)
    .create_note(
        "The criteria are only in the file. There is no command yet that changes a HIP object: save it with `get \
         --output json`, edit the file and check it with `create --file <file> --dry-run`. Only if that works, delete \
         the HIP object and create it again: `create` refuses some criteria that `get` shows.",
    )
    .delete_help(
        "scm does not check which HIP profiles still name it. The question and `--dry-run` warn of a HIP object that \
         `create` would refuse, so that scm cannot make it again. `--force` leaves out the warning.",
    );
    reading_calls!(resource, ContainerKind::ALL, cause: CAUSE)
        .get_checked(async |client, id| {
            let read = client.get(&id, None).await;
            read.map_err(|error| with_cause(error.into(), CAUSE))
        })
        .create(async |client, body| client.create(&body, None).await)
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_warning(async |_, mut found| {
            let refused = refuse_what_cannot_be_sent(&mut found.item, None).is_err();
            Ok(refused.then(|| "which scm cannot make again from what `get` shows".into()))
        })
        .done_note(NOT_LIVE)
}

/// Refuses what the SDK refuses too without saying why, and what it takes only in a form that the vendor's
/// specification does not have: the service could ignore that, and the HIP object would then fit more devices.
fn refuse_what_cannot_be_sent(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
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
                "`{at}` cannot be sent yet, because the vendor's documents and the SDK have different forms of it"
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
