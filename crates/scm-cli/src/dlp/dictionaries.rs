//! `scm dlp dictionaries`. The service takes the keywords only as an upload of the whole list, together with the rest
//! of the dictionary.

use std::path::Path;

use clap::Arg;
use scm_sdk::ErrorKind;
use scm_sdk::dlp::models::{DictionaryPatchRequest, DictionaryRequest};
use scm_sdk::dlp::{DictionariesClient, DictionaryListParams, DictionaryUpload, DlpClient};
use serde_json::{Map, Value};

use super::{
    LARGEST_ANSWER, NOT_TRIED, ONE_OF_OTHERS, OWN_FIRST, SEVERAL_OF_OTHERS, complete, is_of_others,
    page, without_nulls,
};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource, read_input};
use crate::tenant::Service;

const ONE: &str = "dictionary";
const CATEGORIES: &[&str] = &[
    "Academic",
    "Confidential",
    "Employment",
    "Financial",
    "Government",
    "Healthcare",
    "Legal",
    "Marketing",
    "Source Code",
];
const COUNT: &str = "/dictionary_metadata/number_of_keywords";
const FILE_NAME: &str = "/dictionary_metadata/original_file_name";
const NEW_FILE_NAME: &str = "keywords.txt";

/// What an upload has beside the keywords.
const METADATA: &[&str] = &[
    "name",
    "category",
    "region_name",
    "description",
    "is_case_sensitive",
];

pub(super) fn dictionaries() -> Resource<DictionariesClient> {
    Resource::new(
        Names {
            name: "dictionaries",
            one: ONE,
            about: "Dictionaries of keywords",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        |client| Ok(DlpClient::new(client)?.dictionaries()),
    )
    .fields([
        Field::text("description", "What the dictionary is for"),
        Field::read_only("type").in_list(),
        Field::choice("category", CATEGORIES, "What the keywords are about")
            .required()
            .in_list(),
        Field::text(
            "region-name",
            "The region as the web interface shows it, such as `United States`; `us` and `GLOBAL` failed",
        )
        .heading("Region")
        .required()
        .in_list(),
        Field::from_file(
            "keywords-file",
            read_keywords,
            "all keywords, one in each line and not as CSV,",
        )
        .at("/keywords")
        .required()
        .only_in_json(),
        Field::read_only("number-of-keywords")
            .at(COUNT)
            .heading("Keywords")
            .in_list(),
        Field::boolean("case-sensitive", "Whether capital letters matter").at("/is_case_sensitive"),
        Field::read_only("is-parent-managed").heading("Of a parent tenant"),
        Field::read_only("original-file-name").at(FILE_NAME).only_in_json(),
        Field::read_only("dictionary-metadata").only_in_json(),
        Field::read_only("detection-technique").only_in_json(),
        Field::read_only("detection-sub-technique").only_in_json(),
        // Nobody says whether an upload clears them, and it cannot send them.
        Field::read_only("tags").only_in_json().must_stay(),
        Field::read_only("attributes").only_in_json().must_stay(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note(OWN_FIRST)
    .get_help("Only `--output json` has the keywords. The other formats have their number.")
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
        is_of_others(item, &["custom"])
    })
    .id_needs_no_list()
    .list_is_not_enough_to_change()
    .answers_up_to(LARGEST_ANSWER)
    .answers_with_receipt()
    .settle(settle)
    .settle_after(settle_after)
    .prepare(prepare)
    .saved_note(|item| {
        let count = item["keywords"].as_array()?.len();
        let words = if count == 1 { "keyword" } else { "keywords" };
        Some(format!("the dictionary has {count} {words} in this definition"))
    })
    .check_export(|item| refuse_fewer(item, "nothing was exported"))
    .export_note("The file has the keywords of the dictionaries, so take care who gets it.")
    .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dictionaries, query, number| {
        let mut params = DictionaryListParams::default();
        params.page = Some(number);
        params.size = Some(query.size);
        params.sort = page::sorts();
        let defaults = without_response_defaults()?;
        let answer = dictionaries.list(&params, Some(&defaults)).await?;
        let more = page::total(&answer.total_elements, &answer.extensions)?;
        Ok::<_, Failure>((answer.content, more))
    })
    .get(async |dictionaries, id| {
        let defaults = without_response_defaults()?;
        dictionaries.get(&id, Some(true), Some(&defaults)).await
    })
    .create(async |dictionaries, body: Map<String, Value>| {
        let upload = upload(body, NEW_FILE_NAME.into())?;
        dictionaries.create(&upload, Some(&without_response_defaults()?)).await
    })
    .update(async |dictionaries, found, body: Map<String, Value>| {
        let defaults = without_response_defaults()?;
        if body.contains_key("keywords") {
            let upload = upload(body, text_file_name(&found.item))?;
            return dictionaries.replace(&found.id, &upload, Some(&defaults)).await;
        }
        let body: DictionaryPatchRequest = serde_json::from_value(body.into())
            .map_err(|_| scm_sdk::Error::new(ErrorKind::Validation))?;
        dictionaries.patch(&found.id, &body, Some(&defaults)).await.map(Some)
    })
    .replace(async |dictionaries, found, body: Map<String, Value>| {
        let upload = upload(body, text_file_name(&found.item))?;
        dictionaries.replace(&found.id, &upload, Some(&without_response_defaults()?)).await
    })
    .delete(async |dictionaries, found| dictionaries.delete(&found.id, None).await)
    .delete_help(
        "`scm` cannot tell whether something still uses the dictionary, so check that first. With a real tenant, this \
         was not tried.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which something may still use; scm cannot tell, so check that first".into(),
        ))
    })
}

fn read_keywords(path: &Path) -> Result<Value, Error> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    if extension.is_some_and(|extension| extension.eq_ignore_ascii_case("csv")) {
        return Err(Error::Operational(
            "a CSV file is not taken, because the service would take its first line for a heading; give a text file \
             with one keyword per line"
                .into(),
        ));
    }
    let text = read_input(path)?;
    let lines = text.trim_start_matches('\u{feff}').lines();
    let lines = lines.filter(|line| !line.trim().is_empty());
    let keywords: Vec<Value> = lines.map(Value::from).collect();
    if keywords.is_empty() {
        return Err(Error::Operational("the file has no keyword in it".into()));
    }
    Ok(keywords.into())
}

/// The same keywords in another order are no change.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    if before["keywords"].is_array() && sorted(&before["keywords"]) == sorted(&after["keywords"]) {
        after["keywords"] = before["keywords"].clone();
    }
    Ok(())
}

/// Nobody says that the service keeps the order, or a keyword that came twice.
fn settle_after(_: &mut Value, wanted: &mut Value, now: &mut Value) {
    for item in [wanted, now] {
        if let Some(keywords) = sorted(&item["keywords"]) {
            item["keywords"] = keywords.into();
        }
    }
}

fn sorted(keywords: &Value) -> Option<Vec<String>> {
    let keywords = keywords.as_array()?.iter();
    let mut keywords: Vec<String> = keywords
        .map(|keyword| keyword.as_str().map(str::to_owned))
        .collect::<Option<_>>()?;
    keywords.sort();
    keywords.dedup();
    Some(keywords)
}

/// A change without keywords is a PATCH, which cannot touch them. One with keywords, or of a dictionary without the
/// name of a file, which the PATCH needs, is an upload of everything.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if let Some(current) = current {
        let file_name = current.pointer(FILE_NAME).and_then(Value::as_str);
        let file_name = file_name.filter(|name| !name.trim().is_empty());
        if let (None, Some(file_name)) = (body.get("keywords"), file_name) {
            complete(body, current, &["name", "category"]);
            body["original_file_name"] = file_name.into();
            return refuse_wrong(DictionaryPatchRequest::SCHEMA, ONE, body);
        }
        if body.get("keywords").is_none() {
            refuse_fewer(current, "nothing changed")?;
            complete(body, current, &["keywords"]);
        }
        complete(body, current, METADATA);
    }
    without_nulls(body);
    check_keywords(&body["keywords"])?;
    let mut metadata = body.clone();
    if let Some(metadata) = metadata.as_object_mut() {
        metadata.remove("keywords");
        metadata.insert("original_file_name".into(), NEW_FILE_NAME.into());
    }
    refuse_wrong(DictionaryRequest::SCHEMA, ONE, &metadata)
}

/// No message says which keyword it is, because they can be private.
fn check_keywords(keywords: &Value) -> Result<(), Error> {
    let refused = |why: &str| Err(Error::Operational(format!("`keywords` {why}")));
    let Some(keywords) = keywords.as_array().filter(|list| !list.is_empty()) else {
        return refused("must be a list with at least one text");
    };
    for keyword in keywords {
        match keyword.as_str() {
            None => return refused("must have only texts in it"),
            Some(text) if text.trim().is_empty() => return refused("must not have an empty text"),
            Some(text) if text.contains(['\n', '\r']) => {
                return refused("must not have a line break in a text");
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Fails if the service sent fewer keywords than it says that there are: to send these back would delete the rest.
fn refuse_fewer(item: &Value, nothing: &str) -> Result<(), Error> {
    let read = item["keywords"].as_array().map_or(0, Vec::len);
    let all = item.pointer(COUNT).and_then(Value::as_u64);
    match all {
        Some(all) if u64::try_from(read).is_ok_and(|read| read >= all) => Ok(()),
        _ => Err(Error::Operational(format!(
            "{nothing}: the service sent {read} keywords of a dictionary and says that it has {}, so some would be \
             lost; `--keywords-file` gives all of them anew",
            all.map_or("no known number".into(), |all| all.to_string())
        ))),
    }
}

/// The name of the file that the dictionary has, for the text that `scm` sends.
fn text_file_name(item: &Value) -> String {
    let name = item.pointer(FILE_NAME).and_then(Value::as_str);
    let stem = name.and_then(|name| Path::new(name).file_stem()?.to_str());
    match stem.map(str::trim).filter(|stem| !stem.is_empty()) {
        Some(stem) => format!("{stem}.txt"),
        None => NEW_FILE_NAME.into(),
    }
}

fn upload(mut body: Map<String, Value>, file_name: String) -> scm_sdk::Result<DictionaryUpload> {
    let wrong = || scm_sdk::Error::new(ErrorKind::Validation);
    let keywords = body.remove("keywords").ok_or_else(wrong)?;
    let keywords: Vec<String> = serde_json::from_value(keywords).map_err(|_| wrong())?;
    body.insert("original_file_name".into(), file_name.into());
    let metadata = serde_json::from_value(body.into()).map_err(|_| wrong())?;
    DictionaryUpload::text(metadata, keywords.join("\n") + "\n")
}
