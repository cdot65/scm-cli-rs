//! `scm airs supplychain skills`: what was scanned for a supply chain group. The service knows only
//! skills, and insists on being told so.

use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::{ArtifactListOptions, ModelSecurityArtifactsClient};
use scm_sdk::data::Optional;

use super::{CHANNELS, HOST, PAGE, SOURCES, WORKSPACE, connect, known};
use crate::airs::{goes_on, whole};
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, More, Names, Need, Resource};

/// The one type of artifact.
pub(super) const SKILL: &str = "SKILL";

pub(super) fn skills() -> Resource<ModelSecurityArtifactsClient> {
    let several = |flag: &'static str, value: &'static str| {
        Arg::new(flag)
            .long(flag)
            .value_name(value)
            .action(ArgAction::Append)
    };
    Resource::new(
        Names {
            name: "skills",
            one: "skill",
            about: "Skills that were scanned, each with the outcome for its latest version",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.artifacts()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .fields([
        Field::read_only("latest-version-outcome").in_list(),
        Field::read_only("latest-version-source-types").in_list(),
        Field::read_only("latest-version-scan-time").in_list(),
        Field::read_only("latest-version-fingerprint"),
        Field::read_only("latest-version-revision"),
        Field::read_only("latest-version-channels"),
        Field::read_only("latest-version-uuid").heading("Latest version ID"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .start_and_end()
    .filters([
        Arg::new("fingerprint")
            .long("fingerprint")
            .value_name("SHA256")
            .value_parser(fingerprint)
            .help("Show only the skill that has a version with this fingerprint, also an old one"),
        several("outcome", "OUTCOME")
            .value_parser(["ALLOWED", "BLOCKED", "ERROR"])
            .help("Show only skills whose latest version has this outcome; can be repeated"),
        several("source-type", "SOURCE")
            .value_parser(SOURCES)
            .help("Show only skills whose latest version is from this source; can be repeated"),
        several("channel", "CHANNEL")
            .value_parser(CHANNELS)
            .help("Show only skills whose latest version was scanned this way; can be repeated"),
    ])
    .list_by_offset(PAGE, async |client, query, offset| {
        let some =
            |flag: &str| Some(query.filter_values::<String>(flag)).filter(|all| !all.is_empty());
        let mut page = ArtifactListOptions::new(SKILL);
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.fingerprint = query.filter("fingerprint");
        [page.start_time, page.end_time] = query.start_and_end();
        page.latest_version_outcomes = some("outcome");
        page.latest_version_source_types = some("source-type");
        page.latest_version_channels = some("channel");
        let options = without_response_defaults()?;
        let answer = client.list(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = if matches!(answer.count_capped, Optional::Value(true)) {
            // The service stopped counting there.
            More::AtLeast(total.map(whole).transpose()?)
        } else {
            goes_on(total, offset, answer.artifacts.len())?
        };
        Ok((answer.artifacts, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
}

/// Whether `text` is a SHA-256 fingerprint in the form that the vendor's documents give. Another spelling
/// could find or allow nothing, or something else.
pub(super) fn is_fingerprint(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The value of a filter that takes a fingerprint.
pub(super) fn fingerprint(text: &str) -> Result<String, &'static str> {
    let fits = is_fingerprint(text);
    fits.then(|| text.to_owned()).ok_or("not a fingerprint")
}
