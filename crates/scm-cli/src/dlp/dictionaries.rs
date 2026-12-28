//! `scm dlp dictionaries`. The service takes the keywords only as an upload of the whole list, together with the rest
//! of the dictionary.

use std::path::Path;

use clap::Arg;
use scm_sdk::ErrorKind;
use scm_sdk::dlp::models::{BinaryFile, DictionaryPatchRequest, DictionaryRequest};
use scm_sdk::dlp::{DictionariesClient, DictionaryListParams, DictionaryUpload, DlpClient};
use serde_json::{Map, Value};

use super::{
    LARGEST_ANSWER, ONE_OF_OTHERS, OWN_FIRST, SEVERAL_OF_OTHERS, complete, is_of_others, page,
    read_lines, without_nulls,
};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource};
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

/// With more, the SDK could not read the dictionary again: it takes 400,000 JSON values in an answer of
/// [`LARGEST_ANSWER`].
const MOST_KEYWORDS: usize = 399_000;

/// The most bytes that the SDK sends, without some for what the form has around its two parts.
const LARGEST_UPLOAD: usize = (8 << 20) - 4096;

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
            "all keywords, one in each line, at most 399,000 and not as CSV,",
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
    .get_note(|item| Some(format!("{}, so this is not the whole list", missing(item)?)))
    .create_note("The service takes a second dictionary with the same name. Then only an ID tells the two apart.")
    .change_help("The service keeps the name of a dictionary, so `scm` refuses another one.")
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
    .difference_note(|before, after| {
        let count = |item: &Value| item.pointer(COUNT).and_then(Value::as_u64);
        let (had, has) = (count(before)?, count(after)?);
        (had != has).then(|| format!("the number of keywords goes from {had} to {has}"))
    })
    .check_export(|item| match missing(item) {
        Some(missing) => Err(Error::Operational(format!(
            "nothing was exported: {missing}, so an import of the file would delete the rest"
        ))),
        None => Ok(()),
    })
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
        "`scm` cannot tell whether something still uses the dictionary, so check that first.",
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
    let keywords = read_lines(path)?;
    if keywords.is_empty() {
        return Err(Error::Operational("the file has no keyword in it".into()));
    }
    Ok(keywords.into())
}

/// The same keywords in another order are no change, but only if all that there are were read. Otherwise the item
/// after the change gets their new number, for what a dry run says.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    // The service takes this for a dictionary that does not say it, also in place of true.
    if !before.is_null() && after["is_case_sensitive"].is_null() {
        after["is_case_sensitive"] = false.into();
    }
    let Some(new) = given["keywords"].as_array().filter(|_| !before.is_null()) else {
        return Ok(());
    };
    if before["keywords"].is_array() {
        if missing(before).is_some() {
            before["keywords"] = Value::Null;
        } else if sorted(&before["keywords"]) == sorted(&after["keywords"]) {
            for field in ["keywords", "dictionary_metadata"] {
                after[field] = before[field].clone();
            }
            return Ok(());
        }
    }
    let metadata = &mut after["dictionary_metadata"];
    if !metadata.is_object() {
        *metadata = Value::Object(Map::new());
    }
    metadata["number_of_keywords"] = new.len().into();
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
        let name = body.get("name").filter(|name| !name.is_null());
        if name.is_some_and(|name| *name != current["name"]) {
            return Err(Error::Operational(
                "nothing changed: the service does not take another name for a dictionary; `create` makes a new one"
                    .into(),
            ));
        }
        let file_name = current.pointer(FILE_NAME).and_then(Value::as_str);
        let file_name = file_name.filter(|name| !name.trim().is_empty());
        if let (None, Some(file_name)) = (body.get("keywords"), file_name) {
            complete(body, current, &["name", "category"]);
            body["original_file_name"] = file_name.into();
            return refuse_wrong(DictionaryPatchRequest::SCHEMA, ONE, body);
        }
        if body.get("keywords").is_none() {
            if let Some(missing) = missing(current) {
                return Err(Error::Operational(format!(
                    "nothing changed: {missing}, so some would be lost; `--keywords-file` gives all of them anew"
                )));
            }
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
    refuse_wrong(DictionaryRequest::SCHEMA, ONE, &metadata)?;
    let keywords = body["keywords"].as_array().into_iter().flatten();
    let bytes: usize = keywords
        .filter_map(|text| Some(text.as_str()?.len() + 1))
        .sum();
    if bytes + metadata.to_string().len() > LARGEST_UPLOAD {
        return Err(Error::Operational(
            "the keywords are too large: scm can upload up to 8 MiB with one dictionary".into(),
        ));
    }
    Ok(())
}

/// No message says which keyword it is, because they can be private.
fn check_keywords(keywords: &Value) -> Result<(), Error> {
    let refused = |why: &str| Err(Error::Operational(format!("`keywords` {why}")));
    let Some(keywords) = keywords.as_array().filter(|list| !list.is_empty()) else {
        return refused("must be a list with at least one text");
    };
    if keywords.len() > MOST_KEYWORDS {
        return refused(&format!(
            "has {} texts, and scm could not read a dictionary with more than {MOST_KEYWORDS} again",
            keywords.len()
        ));
    }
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

/// Says so if the service did not send all keywords that it counts. To send these back would delete the rest.
fn missing(item: &Value) -> Option<String> {
    let read = item["keywords"].as_array().map_or(0, Vec::len);
    let all = item.pointer(COUNT).and_then(Value::as_u64);
    if all.is_some_and(|all| u64::try_from(read).is_ok_and(|read| read >= all)) {
        return None;
    }
    let text = |field: &str| item[field].as_str().unwrap_or_default();
    let count = match all {
        Some(all) => format!("says that it has {all}"),
        None => "does not say how many it has".into(),
    };
    Some(format!(
        "the service sent {read} keywords of the {ONE} {} ({}) and {count}",
        text("name"),
        text("id")
    ))
}

/// The name of the file that the dictionary has, for the text that `scm` sends. The SDK does not send every name.
fn text_file_name(item: &Value) -> String {
    let name = item.pointer(FILE_NAME).and_then(Value::as_str);
    let stem = name.and_then(|name| Path::new(name).file_stem()?.to_str());
    let stem = stem.map(str::trim).filter(|stem| !stem.is_empty());
    let name = stem.map(|stem| format!("{stem}.txt"));
    let can_be_sent = |name: &String| {
        let file = BinaryFile::new(Vec::new());
        file.and_then(|file| file.with_filename(name)).is_ok()
    };
    name.filter(can_be_sent).unwrap_or(NEW_FILE_NAME.into())
}

fn upload(mut body: Map<String, Value>, file_name: String) -> scm_sdk::Result<DictionaryUpload> {
    let wrong = || scm_sdk::Error::new(ErrorKind::Validation);
    let keywords = body.remove("keywords").ok_or_else(wrong)?;
    let keywords: Vec<String> = serde_json::from_value(keywords).map_err(|_| wrong())?;
    body.insert("original_file_name".into(), file_name.into());
    let metadata = serde_json::from_value(body.into()).map_err(|_| wrong())?;
    DictionaryUpload::text(metadata, keywords.join("\n") + "\n")
}
