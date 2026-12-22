//! `scm airs model-security model-version-files`: the files of a model version, each with its latest result.

use scm_sdk::airs::model_security::{
    ModelSecurityModelVersionFileListOptions, ModelSecurityModelsClient,
};

use super::model_versions::model_versions;
use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn model_version_files() -> Resource<(ModelSecurityModelsClient, String)> {
    Resource::new(
        Names {
            name: "model-version-files",
            one: "model version file",
            about: "Files of a model version, each with the result of its latest scan",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.models(), String::new())),
    )
    .parent(
        "model-version-id",
        model_versions(),
        |(client, _), version| Ok((client, version)),
    )
    .fields([
        Field::read_only("path").in_list(),
        Field::read_only("type").in_list(),
        Field::read_only("result")
            .heading("Latest result")
            .in_list(),
        Field::read_only("formats").in_list(),
        Field::read_only("scan-id").at("/scan_uuid").in_list(),
    ])
    .list_by_offset(PAGE, async |(client, version), query, offset| {
        let mut page = ModelSecurityModelVersionFileListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client
            .list_model_version_files(&version, &page, Some(&options))
            .await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.files.len())?;
        Ok((answer.files, more))
    })
    .without_get()
}
