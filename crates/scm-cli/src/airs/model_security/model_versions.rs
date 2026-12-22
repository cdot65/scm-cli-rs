//! `scm airs model-security model-versions`: the versions of a model that were scanned.

use scm_sdk::airs::model_security::{
    ModelSecurityModelVersionListOptions, ModelSecurityModelsClient,
};

use super::models::models;
use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn model_versions() -> Resource<(ModelSecurityModelsClient, String)> {
    Resource::new(
        Names {
            name: "model-versions",
            one: "model version",
            about: "Versions of a scanned model, each with its latest outcome",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.models(), String::new())),
    )
    .parent_only_to_list("model", models(), |(client, _), model| Ok((client, model)))
    .fields([
        Field::read_only("revision").in_list(),
        Field::read_only("last-eval-outcome")
            .heading("Latest outcome")
            .in_list(),
        Field::read_only("rules-failed")
            .at("/last_eval_summary/rules_failed")
            .in_list(),
        Field::read_only("latest-scan-time")
            .heading("Latest scan")
            .in_list(),
        Field::read_only("rules-passed").at("/last_eval_summary/rules_passed"),
        Field::read_only("total-rules").at("/last_eval_summary/total_rules"),
        Field::read_only("source-types"),
        Field::read_only("model-formats").heading("Formats"),
        Field::read_only("file-count"),
        Field::read_only("license"),
        Field::read_only("fingerprint"),
        Field::read_only("hf-organization").heading("Hugging Face organization"),
        Field::read_only("hf-model-name").heading("Hugging Face model"),
        Field::read_only("hf-commit-sha").heading("Hugging Face commit"),
        Field::read_only("hf-commit-title").only_in_json(),
        Field::read_only("hf-commit-authors").only_in_json(),
        Field::read_only("model-id").at("/model_uuid"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    // As in `models`.
    .address_or_name_at("/revision")
    .parent_note(|version| match version["last_eval_outcome"].as_str() {
        Some("ALLOWED" | "BLOCKED") => None,
        Some("PENDING") => Some(
            "the latest scan of this version has not finished, so this may not be everything in it",
        ),
        Some("ERROR") => {
            Some("the latest scan of this version failed, so this may not be everything in it")
        }
        _ => Some("the version has no outcome that scm knows, so this may not be everything in it"),
    })
    .list_by_offset(PAGE, async |(client, model), query, offset| {
        let mut page = ModelSecurityModelVersionListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client
            .list_model_versions(&model, &page, Some(&options))
            .await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.model_versions.len())?;
        Ok((answer.model_versions, more))
    })
    .get(async |(client, _), id| {
        client
            .get_model_version(&id, Some(&without_response_defaults()?))
            .await
    })
}
