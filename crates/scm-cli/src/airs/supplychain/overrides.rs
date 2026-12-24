//! `scm airs supplychain overrides`: each lets one version of a skill pass that a scan may have
//! found bad. So nothing here fills in or corrects what the user has to say, and every message says what passes.

use clap::Arg;
use scm_sdk::airs::model_security::models::management::ArtifactOverrideCreateRequest;
use scm_sdk::airs::model_security::{
    ArtifactOverrideListOptions, ModelSecurityArtifactOverridesClient,
};
use serde_json::Value;

use super::skills::{SKILL, fingerprint, is_fingerprint};
use super::{HOST, PAGE, WORKSPACE, connect, known, settings};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};

const ONE: &str = "skill override";

/// What the service takes only one value of. `scm` sends it, and the SDK refuses a file with another one.
const FIXED: [(&str, &str); 2] = [("artifact_type", SKILL), ("decision", "ALLOW")];

/// What the service takes.
const TAKEN: [&str; 7] = [
    "artifact_name",
    "fingerprint",
    "trusted_by",
    "reason",
    "original_scan_uuid",
    FIXED[0].0,
    FIXED[1].0,
];

pub(super) fn overrides() -> Resource<ModelSecurityArtifactOverridesClient> {
    Resource::new(
        Names {
            name: "overrides",
            one: ONE,
            about: "Skill overrides, each of which allows one version of a skill whatever its scans find",
        },
        // The name is that of the skill, so several can share it.
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok(connect(client)?.artifact_overrides()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .fields([
        Field::text("artifact-name", "The name of the skill")
            .required()
            .in_list(),
        Field::text(
            "fingerprint",
            "The SHA-256 fingerprint of the version to allow, which `skills get` shows",
        )
        .required()
        .in_list(),
        Field::only_in_file("decision").in_list(),
        Field::text("trusted-by", "Who decided to trust it, such as an email address")
            .required()
            .in_list(),
        Field::text("reason", "Why it is trusted").in_list(),
        Field::text(
            "original-scan-id",
            "The scan that led to the decision; do not count on it to limit the override",
        )
        .at("/original_scan_uuid"),
        Field::only_in_file("artifact-type"),
        Field::read_only("created-at"),
        Field::read_only("created-by"),
        Field::read_only("updated-at").only_in_json(),
        Field::read_only("version").only_in_json(),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .create_note(
        "An override allows the skill with this fingerprint, whatever its scans find. It is for only this \
         version, because each has a fingerprint of its own. It cannot be limited to a group or a time, so take \
         it to count in every supply chain group until you delete the override. scm does not check that the \
         fingerprint is that of the named skill: `skills list --fingerprint` shows whose it is.\n\nAn \
         override cannot be changed.",
    )
    .filters([
        Arg::new("fingerprint")
            .long("fingerprint")
            .value_name("SHA256")
            .value_parser(fingerprint)
            .help("Show only overrides for the version with this fingerprint"),
        Arg::new("artifact-name")
            .long("artifact-name")
            .value_name("TEXT")
            .help("Show only overrides for skills with this in their name, in any case"),
        Arg::new("trusted-by")
            .long("trusted-by")
            .value_name("TEXT")
            .help("Show only overrides with this in who trusted the skill, in any case"),
    ])
    .prepare(prepare)
    .plan("create", |body, _| {
        Ok(format!(
            "a {ONE}, until it is deleted, that {}, whatever its scans find, in every supply chain group",
            allows(body)
        ))
    })
    .list_by_offset(PAGE, async |client, query, offset| {
        let mut page = ArtifactOverrideListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.fingerprint = query.filter("fingerprint");
        page.artifact_name = query.filter("artifact-name");
        page.trusted_by = query.filter("trusted-by");
        let options = without_response_defaults()?;
        let answer = client.list(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.artifact_overrides.len())?;
        Ok((answer.artifact_overrides, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
    .create(async |client, body: ArtifactOverrideCreateRequest| {
        client.create(&body, Some(&without_response_defaults()?)).await
    })
    .delete(async |client, found| {
        client
            .delete(&found.id, Some(&without_response_defaults()?))
            .await
    })
    .delete_warning(async |_, found| Ok(Some(format!("which {}", allows(&found.item)))))
    // Nobody says whether the service refuses a second override for the same version.
    .delete_note(async |client, found| {
        let Some(fingerprint) = found.item["fingerprint"].as_str() else {
            return Ok(None);
        };
        let mut page = ArtifactOverrideListOptions::default();
        (page.skip, page.limit) = (Some(0), Some(PAGE));
        page.fingerprint = Some(fingerprint.to_owned());
        let options = without_response_defaults()?;
        let left = client.list(&page, Some(&options)).await?.artifact_overrides;
        let other = left
            .iter()
            .find(|other| other.fingerprint == fingerprint && !other.uuid.eq_ignore_ascii_case(&found.id));
        Ok(other.map(|other| format!("the {ONE} {} still allows the same version", other.uuid)))
    })
}

/// What an override does, after a word such as `which`.
fn allows(item: &Value) -> String {
    let text = |field: &str| item[field].as_str().unwrap_or("(not known)");
    format!(
        "allows the skill {} with the fingerprint {}",
        text("artifact_name"),
        text("fingerprint")
    )
}

/// Refuses what would not become the override that the file or the flags describe. The SDK would send any
/// text as the fingerprint. It refuses a field that the service does not know, such as an end, but its error does
/// not name the field.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    settings::refuse_others(body, &TAKEN, ONE)?;
    if let Some(fields) = body.as_object_mut() {
        for (field, only) in FIXED {
            fields.entry(field).or_insert_with(|| only.into());
        }
    }
    if !body["fingerprint"].as_str().is_some_and(is_fingerprint) {
        return Err(Error::Operational(
            "`fingerprint` must be a SHA-256 fingerprint: 64 digits and letters from a to f, in lower case"
                .into(),
        ));
    }
    refuse_wrong(ArtifactOverrideCreateRequest::SCHEMA, ONE, body)
}
