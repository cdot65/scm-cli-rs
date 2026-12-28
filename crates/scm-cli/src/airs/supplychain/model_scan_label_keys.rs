//! `scm airs supplychain model-scan-label-keys`: the keys of the labels that scans have.

use scm_sdk::airs::model_security::{ModelSecurityLabelListOptions, ModelSecurityScansClient};
use serde_json::json;

use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Identity, Names, Resource};

pub(super) fn model_scan_label_keys() -> Resource<ModelSecurityScansClient> {
    Resource::new(
        Names {
            name: "model-scan-label-keys",
            one: "model scan label key",
            about: "Keys of the labels that scans of models have",
        },
        Identity::name("/key"),
        HOST,
        |client| Ok(connect(client)?.scans()),
    )
    .list_by_offset(PAGE, async |client, query, offset| {
        let mut page = ModelSecurityLabelListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client.get_label_keys(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.keys.len())?;
        let keys = answer.keys.iter().map(|key| json!({"key": key}));
        Ok((keys.collect(), more))
    })
    .without_get()
}
