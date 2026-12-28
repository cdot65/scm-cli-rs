//! `scm airs supplychain models`: the models that were scanned. Only a scan makes one, and nothing changes or
//! deletes it.

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::{ModelSecurityModelListOptions, ModelSecurityModelsClient};

use super::model_scans::OUTCOMES;
use super::{HOST, PAGE, SOURCES, connect, known};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::flags;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn models() -> Resource<ModelSecurityModelsClient> {
    let several = |flag: &'static str, value: &'static str| {
        Arg::new(flag)
            .long(flag)
            .value_name(value)
            .action(ArgAction::Append)
    };
    Resource::new(
        Names {
            name: "models",
            one: "model",
            about: "Scanned models, each with the latest outcome of its latest version",
        },
        // Nobody says that a name is unique.
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.models()),
    )
    .fields([
        Field::read_only("latest-version-outcome")
            .heading("Latest outcome")
            .in_list(),
        Field::read_only("latest-version-scan-time")
            .heading("Latest scan")
            .in_list(),
        Field::read_only("latest-version-source-types")
            .heading("Source types")
            .in_list(),
        Field::read_only("latest-version-formats").heading("Formats"),
        Field::read_only("latest-version-revision").heading("Latest revision"),
        Field::read_only("latest-version-uuid").heading("Latest version ID"),
        Field::read_only("latest-version-fingerprint").heading("Fingerprint"),
        Field::read_only("latest-version-hf-commit-sha").heading("Hugging Face commit"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    // A scan need not have a name or a version for its model, and nobody says that the service then takes neither
    // from the URI.
    .address_or_name_at("/name")
    .address_or_name_at("/latest_version_revision")
    .start_and_end()
    .filters([
        several("outcome", "OUTCOME").value_parser(OUTCOMES).help(
            "Show only models whose latest version has this latest outcome; an earlier scan can have ended in \
             another way; can be repeated",
        ),
        several("format", "FORMAT")
            .value_parser(NonEmptyStringValueParser::new())
            .help("Show only models whose latest version has files of this format; can be repeated"),
        several("source-type", "SOURCE")
            .value_parser(SOURCES)
            .help("Show only models whose latest version is from this source; can be repeated"),
        flags::time("scanned-before")
            .help("Show only models whose latest version was scanned before this time"),
    ])
    .list_by_offset(PAGE, async |client, query, offset| {
        let some =
            |flag: &str| Some(query.filter_values::<String>(flag)).filter(|all| !all.is_empty());
        let mut page = ModelSecurityModelListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.latest_version_outcomes = some("outcome");
        page.latest_version_formats = some("format");
        page.latest_version_source_types = some("source-type");
        page.latest_version_scan_time_before =
            query.filter("scanned-before").and_then(flags::in_utc);
        [page.start_time, page.end_time] = query.start_and_end();
        let options = without_response_defaults()?;
        let answer = client.list_models(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.models.len())?;
        Ok((answer.models, more))
    })
    .get(async |client, id| {
        client
            .get_model(&id, Some(&without_response_defaults()?))
            .await
    })
}
