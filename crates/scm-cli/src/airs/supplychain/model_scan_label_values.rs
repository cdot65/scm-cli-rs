//! `scm airs supplychain model-scan-label-values`: the values that scans have for one label key.

use scm_sdk::airs::model_security::{ModelSecurityLabelListOptions, ModelSecurityScansClient};
use serde_json::json;

use super::model_scan_label_keys::model_scan_label_keys;
use super::{HOST, PAGE, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Identity, Names, Resource};

pub(super) fn model_scan_label_values() -> Resource<(ModelSecurityScansClient, String)> {
    Resource::new(
        Names {
            name: "model-scan-label-values",
            one: "model scan label value",
            about: "Values that scans of models have for one label key",
        },
        Identity::name("/value"),
        HOST,
        |client| Ok((connect(client)?.scans(), String::new())),
    )
    .parent("label-key", model_scan_label_keys(), |(client, _), key| {
        Ok((client, key))
    })
    .list_by_offset(PAGE, async |(client, key), query, offset| {
        let mut page = ModelSecurityLabelListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        let options = without_response_defaults()?;
        let answer = client.get_label_values(&key, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.values.len())?;
        let values = answer.values.iter().map(|value| json!({"value": value}));
        Ok((values.collect(), more))
    })
    .without_get()
}
