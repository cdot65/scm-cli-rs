//! `scm dlp data-patterns`.

use std::path::Path;

use clap::Arg;
use scm_sdk::ErrorKind;
use scm_sdk::dlp::models::{DataPatternPatchRequest, DataPatternRequest};
use scm_sdk::dlp::{DataPatternListParams, DataPatternsClient, DlpClient};
use serde_json::{Map, Value, json};

use super::{
    LARGEST_ANSWER, NOT_TRIED, ONE_OF_OTHERS, OWN_FIRST, SEVERAL_OF_OTHERS, complete, is_of_others,
    page, read_lines, without_nulls,
};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const ONE: &str = "data pattern";
const OWN: &[&str] = &["custom", "file_property"];
const TECHNIQUES: &[&str] = &[
    "regex",
    "weighted_regex",
    "file_property",
    "edm",
    "document_fingerprint",
    "document_classifier",
    "trainable_classifier",
    "ml_document",
    "ml",
    "titus_tag",
    "wildfire",
    "dictionary",
    "pab",
];
const LEVELS: &str = "/detection_config/supported_confidence_levels";

pub(super) fn data_patterns() -> Resource<DataPatternsClient> {
    Resource::new(
        Names {
            name: "data-patterns",
            one: ONE,
            about: "Data patterns",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        |client| Ok(DlpClient::new(client)?.data_patterns()),
    )
    .fields([
        Field::text("description", "What the pattern finds"),
        Field::choice(
            "type",
            OWN,
            "The kind of the pattern; `create` takes `custom` if this is left out",
        )
        .in_list(),
        Field::choice(
            "technique",
            TECHNIQUES,
            "How the pattern finds data; `create` takes `regex` if this is left out",
        )
        .at("/detection_config/technique")
        .in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("version").in_list(),
        Field::texts(
            "confidence-level",
            "A level at which the pattern can match: `low`, `medium` or `high`; the service may add more",
        )
        .at(LEVELS)
        .heading("Confidence levels"),
        Field::from_file(
            "regexes-file",
            read_regexes,
            "the regular expressions, one in each line and with the weight 1,",
        )
        .at("/matching_rules/regexes")
        .heading("Regexes"),
        Field::texts(
            "proximity-keyword",
            "A word that makes a match more certain if it is near",
        )
        .at("/matching_rules/proximity_keywords")
        .heading("Proximity keywords"),
        Field::integer(
            "proximity-distance",
            "How near a proximity keyword has to be, from 2 to 1000",
        )
        .at("/matching_rules/proximity_distance"),
        Field::text(
            "delimiter",
            "The delimiter of the pattern; the vendor does not say what it separates",
        )
        .at("/matching_rules/delimiter"),
        Field::only_in_file("metadata-criteria").at("/matching_rules/metadata_criteria"),
        Field::only_in_file("tags"),
        Field::read_only("license-type"),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("tenant-id").heading("Tenant ID").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note(OWN_FIRST)
    .create_note(NOT_TRIED)
    .change_help(NOT_TRIED)
    .own_filter(
        "type",
        Arg::new("type")
            .value_name("TYPE")
            .help("Only those of this type, such as `custom` or `predefined`"),
        "/type",
    )
    .only_shows(ONE_OF_OTHERS, SEVERAL_OF_OTHERS, |item| {
        is_of_others(item, OWN)
    })
    .id_needs_no_list()
    .answers_up_to(LARGEST_ANSWER)
    .answers_with_receipt()
    .settle(settle)
    .settle_after(settle_after)
    .prepare(prepare)
    .export_note(
        "A pattern that finds data with a data set, a fingerprint or a classifier of one tenant is of no use in \
         another one.",
    )
    .list_by_page_checked(FirstPage::Zero, page::SIZE, async |patterns, query, number| {
        let mut params = DataPatternListParams::default();
        params.page = Some(number);
        params.size = Some(query.size);
        params.sort = page::sorts();
        let defaults = without_response_defaults()?;
        let answer = patterns.list(&params, Some(&defaults)).await?;
        let more = page::total(&answer.total_elements, &answer.extensions)?;
        Ok::<_, Failure>((answer.content, more))
    })
    .get(async |patterns, id| patterns.get(&id, Some(&without_response_defaults()?)).await)
    .create(async |patterns, body: DataPatternRequest| {
        patterns.create(&body, Some(&without_response_defaults()?)).await
    })
    // Not the SDK's type, which needs fields that do not change: `prepare` puts them in.
    .update(async |patterns, found, body: Map<String, Value>| {
        let body: DataPatternPatchRequest = serde_json::from_value(body.into())
            .map_err(|_| scm_sdk::Error::new(ErrorKind::Validation))?;
        patterns.patch(&found.id, &body, Some(&without_response_defaults()?)).await
    })
    .replace(async |patterns, found, body: DataPatternRequest| {
        patterns.replace(&found.id, &body, Some(&without_response_defaults()?)).await
    })
    .delete(async |patterns, found| patterns.delete(&found.id, None).await)
    .deleted_when("/status", "deleted")
    .delete_help(
        "`scm` cannot tell whether a data profile still uses the pattern, so check that first. With a real tenant, \
         this was not tried.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which a data profile may still use; scm cannot tell, so check that first".into(),
        ))
    })
}

fn read_regexes(path: &Path) -> Result<Value, Error> {
    let lines = read_lines(path)?;
    let regexes: Vec<Value> = lines
        .iter()
        .map(|line| json!({"regex": line, "weight": 1}))
        .collect();
    if regexes.is_empty() {
        return Err(Error::Operational(
            "the file has no regular expression in it".into(),
        ));
    }
    Ok(regexes.into())
}

/// A new pattern is an ordinary one unless something else is said.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if !before.is_null() {
        return Ok(());
    }
    if after["type"].is_null() {
        after["type"] = "custom".into();
    }
    let config = &mut after["detection_config"];
    if config.is_null() {
        *config = json!({});
    }
    if let Some(config) = config.as_object_mut() {
        config.entry("technique").or_insert_with(|| "regex".into());
    }
    Ok(())
}

/// The service adds confidence levels by itself, which takes nothing away. If the user named some, one that was there
/// before and was not named should have gone.
fn settle_after(before: &mut Value, wanted: &mut Value, now: &mut Value) {
    let Some(has) = now.pointer_mut(LEVELS) else {
        return;
    };
    let list = |item: &Value| item.pointer(LEVELS).and_then(Value::as_array).cloned();
    let had = list(before).unwrap_or_default();
    let asked = list(wanted);
    let is_right = match (&asked, has.as_array()) {
        (None, _) => true,
        (Some(asked), Some(all)) => {
            asked.iter().all(|level| all.contains(level))
                && !all
                    .iter()
                    .any(|level| had.contains(level) && !asked.contains(level))
        }
        (Some(_), None) => false,
    };
    if is_right {
        *has = asked.into();
    }
}

fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let distance = body.pointer("/matching_rules/proximity_distance");
    if let Some(distance) = distance.filter(|distance| !distance.is_null())
        && !distance
            .as_u64()
            .is_some_and(|distance| (2..=1000).contains(&distance))
    {
        return Err(Error::Operational(
            "`matching_rules.proximity_distance` must be a whole number from 2 to 1000".into(),
        ));
    }
    let name = body.get("name").and_then(Value::as_str);
    if name.is_some_and(|name| !(1..=64).contains(&name.chars().count())) {
        return Err(Error::Operational(
            "`name` must have 1 to 64 characters".into(),
        ));
    }
    let schema = match current {
        // There, null takes a field away.
        Some(current) => {
            complete(body, current, &["name", "type", "detection_config"]);
            without_nulls(&mut body["detection_config"]);
            DataPatternPatchRequest::SCHEMA
        }
        None => {
            without_nulls(body);
            DataPatternRequest::SCHEMA
        }
    };
    refuse_wrong(schema, ONE, body)
}
