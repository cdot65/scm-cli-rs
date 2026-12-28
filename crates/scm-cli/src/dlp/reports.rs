//! `scm dlp reports`: what a scan of Enterprise DLP found.

use clap::ArgMatches;
use scm_sdk::{Client, RawRequest};
use serde_json::Value;

use super::content::{self, Known, Parted, part};
use super::failed;
use crate::error::Error;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};
use crate::shortcut::Program;
use crate::tenant::Service;

const PATH: &str = "/v1/public/report";

/// What the vendor documents, and what only its examples have, but for the raw report.
const KNOWN: &[Known] = &[
    ("report_id", &[]),
    ("tenant_id", &[]),
    ("file_name", &[]),
    ("data_profile_name", &[]),
    ("data_pattern_rule_1_verdict", &[]),
    ("data_pattern_rule_2_verdict", &[]),
    ("txn_id", &[]),
    ("data_profile_id", &[]),
    ("type", &[]),
    ("fileSha", &[]),
    ("file_type", &[]),
    ("file_size_in_bytes", &[]),
    ("extracted_file_size_in_bytes", &[]),
    ("data_profile_version", &[]),
    ("detection_time", &[]),
    ("action", &[]),
];

const RAW: &str = "scanContentRawReport";

/// What the examples have in the raw report. The matched content is in the `detections` of a pattern, so those are not
/// here, and neither is a field that the examples have only empty.
const IN_RAW: &[Known] = &[(
    "data_pattern_rule_1_results",
    &[
        "data_pattern_id",
        "version",
        "name",
        "technique",
        "type",
        "state",
        "matched_confidence_level",
        "strict_detection_frequency",
        "proximity_detection_frequency",
        "detection_frequency",
        "unique_strict_detection_frequency",
        "unique_checksum_detection_frequency",
        "unique_proximity_detection_frequency",
        "unique_detection_frequency",
        "weighted_frequency",
        "high_confidence_frequency",
        "medium_confidence_frequency",
        "low_confidence_frequency",
        "unique_high_confidence_frequency",
        "unique_medium_confidence_frequency",
        "unique_low_confidence_frequency",
    ],
)];

const NOTE: &str = "\
The ID of a report is the `report_id` of an incident. No API lists the reports.

`get` never shows what was matched, and says `[hidden]` in its place; `content` can show it. With `--output json`, `get` \
also has the patterns with their counts, if the service sends them as in the examples of the vendor.

No real report was seen yet, so all of this comes from the documents of the vendor.";

pub(super) fn reports() -> Resource<Client> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "reports",
            one: "report",
            about: "Reports of what a scan found",
        },
        Identity::id(IdForm::Any, "/report_id"),
        Service::Dlp,
        Ok::<Client, _>,
    )
    .help_note(NOTE)
    .fields([
        shown("file-name"),
        shown("action"),
        shown("data-profile-name"),
        shown("data-profile-id"),
        shown("data-profile-version").only_if_there(),
        shown("data-pattern-rule-1-verdict").heading("Verdict of rule 1"),
        shown("data-pattern-rule-2-verdict").heading("Verdict of rule 2"),
        shown("detection-time"),
        shown("type"),
        shown("file-type"),
        shown("file-size-in-bytes"),
        shown("extracted-file-size-in-bytes").only_if_there(),
        shown("file-sha").at("/fileSha"),
        shown("txn-id").heading("Transaction ID"),
        shown("tenant-id").heading("Tenant ID"),
    ])
    .get_checked(async |client, id| Ok::<_, Failure>(read(client, id, false).await?.item))
    .hand_written(content::command("report"), show_content)
}

/// The SDK insists on a text for the raw report, and the examples of the vendor have an object there.
async fn read(client: Client, id: String, with_content: bool) -> Result<Parted, Failure> {
    let request = RawRequest::read(PATH)
        .segment(&id)?
        .query([("fetchSnippets".to_owned(), with_content.to_string())]);
    let mut answer: Value = client
        .send_json(request, None)
        .await
        .map_err(|error| failed(error, "dlp.reports.get"))?;
    let raw = answer
        .get_mut(RAW)
        .filter(|raw| raw.is_object())
        .map(Value::take);
    let mut parted = part(answer, KNOWN);
    if let Some(raw) = raw {
        let raw = part(raw, IN_RAW);
        parted.item[RAW] = raw.item;
        for (at, value) in raw.content {
            parted.content.insert(format!("/{RAW}{at}"), value);
        }
    }
    Ok(parted)
}

fn show_content(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let read = async |client, id| read(client, id, true).await;
    content::show(
        program,
        matches,
        &reports(),
        ("Report ID", "report_id"),
        read,
    )
}
