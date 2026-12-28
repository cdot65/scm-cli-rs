//! `scm airs supplychain model-scan-files`: the files and directories of a scanned model.

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::{ModelSecurityFileListOptions, ModelSecurityScansClient};

use super::model_scans::model_scans;
use super::{HOST, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

/// How many files to ask for at once. The service takes more here than for any other list.
const PAGE: u32 = 1000;

pub(super) fn model_scan_files() -> Resource<(ModelSecurityScansClient, String)> {
    Resource::new(
        Names {
            name: "model-scan-files",
            one: "model scan file",
            about: "Files and directories of a scanned model",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.scans(), String::new())),
    )
    .parent("model-scan-id", model_scans(), |(client, _), scan| Ok((client, scan)))
    .fields([
        Field::read_only("path").in_list(),
        Field::read_only("type").in_list(),
        Field::read_only("result").in_list(),
        Field::read_only("formats").in_list(),
    ])
    .filters([
        Arg::new("path")
            .long("path")
            .value_name("PATH")
            .value_parser(NonEmptyStringValueParser::new())
            .help("List what is in this directory of the model instead of its top"),
        Arg::new("recursive")
            .long("recursive")
            .action(ArgAction::SetTrue)
            .help(
                "Also list what is in the directories below; without it, only what is directly in the path",
            ),
        Arg::new("type")
            .long("type")
            .value_name("TYPE")
            .value_parser(["DIRECTORY", "FILE"])
            .help("Show only directories or only files"),
    ])
    .list_by_offset(PAGE, async |(client, scan), query, offset| {
        let mut page = ModelSecurityFileListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.query_path = query.filter("path");
        page.recursive = Some(query.filter("recursive").unwrap_or(false));
        page.type_ = query.filter("type");
        let options = without_response_defaults()?;
        let answer = client.get_files(&scan, &page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.files.len())?;
        Ok((answer.files, more))
    })
    .without_get()
}
