//! `scm airs supplychain model-scans`: scans of models. Only the labels of one can change, and nothing deletes one.

use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::models::ScanCreateRequest;
use scm_sdk::airs::model_security::{ModelSecurityScanListOptions, ModelSecurityScansClient};
use scm_sdk::data::Optional;
use serde_json::Value;

use super::model_scan_labels::with_labels;
use super::{HOST, PAGE, SOURCES, connect, id_of_filter, known};
use crate::airs::{goes_on, refuse_wrong, whole};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, More, Names, Resource};

pub(super) const OUTCOMES: [&str; 4] = ["PENDING", "ALLOWED", "BLOCKED", "ERROR"];

/// What the service takes of a new scan. The SDK would send anything else too.
const TAKEN: [&str; 10] = [
    "model_uri",
    "security_group_uuid",
    "model_name",
    "model_author",
    "model_version",
    "allow_patterns",
    "ignore_patterns",
    "labels",
    "scan_origin",
    "scan_details",
];

pub(super) fn model_scans() -> Resource<ModelSecurityScansClient> {
    let scans = Resource::new(
        Names {
            name: "model-scans",
            one: "model scan",
            about: "Scans of models, which can be billed",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok(connect(client)?.scans()),
    )
    .fields([
        Field::text(
            "model-uri",
            "Where the model is, without a user name, a password or a query, for which `--file` is",
        )
        .required()
        .heading("Model URI")
        .in_list(),
        Field::text("model-group-id", "ID of the security group whose rules apply")
            .at("/security_group_uuid")
            .heading("Group ID")
            .required(),
        Field::read_only("security-group-name")
            .heading("Security group")
            .in_list(),
        Field::read_only("eval-outcome").heading("Outcome").in_list(),
        Field::read_only("rules-failed")
            .at("/eval_summary/rules_failed")
            .in_list(),
        Field::read_only("rules-passed").at("/eval_summary/rules_passed"),
        Field::read_only("total-rules").at("/eval_summary/total_rules"),
        Field::read_only("error-code"),
        Field::read_only("error-message"),
        Field::read_only("source-type"),
        // The service takes these, but does not show them with the scan.
        Field::text("model-name", "Name of the model").only_in_json(),
        Field::text("model-author", "Who made the model").only_in_json(),
        Field::text("model-version", "Version of the model").only_in_json(),
        Field::texts("allow-pattern", "Scan only files that match this pattern")
            .at("/allow_patterns")
            .only_in_json(),
        Field::texts("ignore-pattern", "Do not scan files that match this pattern")
            .at("/ignore_patterns")
            .only_in_json(),
        Field::only_in_file("labels"),
        Field::only_in_file("scan-origin"),
        Field::only_in_file("scan-details").only_in_json(),
        Field::read_only("total-files-scanned"),
        Field::read_only("total-files-skipped"),
        Field::read_only("model-id").at("/model_uuid"),
        Field::read_only("model-version-id").at("/model_version_uuid"),
        Field::read_only("supply-chain-security-group-name").heading("Supply chain group"),
        Field::read_only("created-at").in_list(),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .address_at("/model_uri")
    .create_note(
        "Each scan can be billed, and the same command again starts another one. `--dry-run` starts none.\n\n\
         The service scans in the background: the outcome is `PENDING` until `get` shows another. A model URI \
         with a user name, a password or a signed query belongs in a file with `model_uri` and \
         `security_group_uuid`, which `--file` reads. Those parts are never shown again.",
    )
    .if_lost(
        "create",
        "if it did, there is a scan that may be billed, so look for it with `model-scans list` before you start \
         another one",
    )
    .parent_note(|scan| match scan["eval_outcome"].as_str() {
        Some("ALLOWED" | "BLOCKED") => None,
        Some("PENDING") => {
            Some("the scan has not finished, so this may not be everything that it finds")
        }
        Some("ERROR") => Some("the scan failed, so this may not be everything that is wrong"),
        _ => Some("the scan has no outcome that scm knows, so this may not be everything"),
    })
    .start_and_end()
    .filters([
        Arg::new("outcome")
            .long("outcome")
            .value_name("OUTCOME")
            .value_parser(OUTCOMES)
            .action(ArgAction::Append)
            .help("Show only scans with this outcome; can be repeated"),
        Arg::new("source-type")
            .long("source-type")
            .value_name("SOURCE")
            .value_parser(SOURCES)
            .action(ArgAction::Append)
            .help("Show only scans of models from this source; can be repeated"),
        id("model-group-id").help("Show only scans with the security group that has this ID"),
        id("supply-chain-group-id")
            .help("Show only scans with the supply chain group that has this ID"),
        id("model-id").help(
            "Show only scans of the model with this ID; those that failed before their model was known are \
             left out",
        ),
        id("model-version-id").help("Show only scans of the model version with this ID"),
        Arg::new("labels-query")
            .long("labels-query")
            .value_name("QUERY")
            .help("Show only scans whose labels fit this query, in the language of the service"),
    ])
    .prepare(prepare)
    .list_by_offset(PAGE, async |client, query, offset| {
        let some = |flag: &str| Some(query.filter_values::<String>(flag)).filter(|all| !all.is_empty());
        let mut page = ModelSecurityScanListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.eval_outcomes = some("outcome");
        page.source_types = some("source-type");
        page.security_group_uuid = query.filter("model-group-id");
        page.supply_chain_security_group_uuid = query.filter("supply-chain-group-id");
        page.model_uuid = query.filter("model-id");
        page.model_version_uuid = query.filter("model-version-id");
        page.labels_query = query.filter("labels-query");
        [page.start_time, page.end_time] = query.start_and_end();
        let answer = client.list(&page, Some(&without_response_defaults()?)).await?;
        let total = known(answer.pagination.total_items);
        let more = if matches!(answer.count_capped, Optional::Value(true)) {
            // The service stopped counting there.
            More::AtLeast(total.map(whole).transpose()?)
        } else {
            goes_on(total, offset, answer.scans.len())?
        };
        Ok((answer.scans, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
    .create(async |client, body: ScanCreateRequest| {
        client.create(&body, Some(&without_response_defaults()?)).await
    });
    with_labels(scans)
}

fn id(flag: &'static str) -> Arg {
    Arg::new(flag)
        .long(flag)
        .value_name("ID")
        .value_parser(id_of_filter)
}

/// Refuses what the service or the SDK would, so that a dry run does too.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let mut fields = body.as_object().into_iter().flat_map(|body| body.keys());
    if let Some(field) = fields.find(|field| !TAKEN.contains(&field.as_str())) {
        return Err(Error::Operational(format!(
            "the service does not take the field `{field}` of a new scan"
        )));
    }
    refuse_wrong("ScanCreateRequestSchema", "model scan", body)
}
