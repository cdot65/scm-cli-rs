//! `scm dlp document-types`. A new one is an upload of its description and of the documents to learn from. There is no
//! change: both calls for one need the name of the first file, which the service shows only for
//! a fingerprint.

use std::fs;
use std::path::Path;

use clap::Arg;
use scm_sdk::dlp::DlpClient;
use scm_sdk::dlp::models::BinaryFile;
use scm_sdk::dlp::models::api_v2::DocumentTypeRequest;
use serde_json::{Map, Value};

use super::dictionaries::CATEGORIES;
use super::{
    LARGEST_UPLOAD, ONE_OF_OTHERS, OWN_FIRST, SEVERAL_OF_OTHERS, is_of_others, page, raw,
    without_nulls,
};
use crate::airs::refuse_wrong;
use crate::error::Error;
use crate::resource::{Failure, Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::sase::request;
use crate::tenant::Service;

const PATH: &str = "/v2/api/document-types";
const ONE: &str = "document type";
const TECHNIQUES: &[&str] = &["document_fingerprint", "trainable_classifier"];

/// The fields that have the path of a file. The first two can name the upload.
const SAMPLE: &str = "sample_file";
const POSITIVE: &str = "positive_file";
const NEGATIVE: &str = "negative_file";
const FILES: [&str; 3] = [SAMPLE, POSITIVE, NEGATIVE];

pub(super) fn document_types() -> Resource<DlpClient> {
    Resource::new(
        Names {
            name: "document-types",
            one: ONE,
            about: "Document types",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::text("description", "What the documents are"),
        Field::read_only("type").in_list(),
        Field::choice(
            "category",
            CATEGORIES,
            "What the documents are about",
        )
        .required()
        .in_list(),
        Field::choice(
            "technique",
            TECHNIQUES,
            "How it finds documents: by the fingerprint of a sample, or by a classifier that learns from documents",
        )
        .at("/detection_technique")
        .required()
        .in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("version"),
        Field::from_file("sample-file", path_of, "the sample document")
            .at("/sample_file")
            .only_if_there(),
        Field::from_file(
            "positive-file",
            path_of,
            "documents that a classifier should find",
        )
        .at("/positive_file")
        .only_if_there(),
        Field::from_file(
            "negative-file",
            path_of,
            "documents that a classifier should not find",
        )
        .at("/negative_file")
        .only_if_there(),
        // The service takes them and shows neither.
        Field::only_in_file("l1-category-id").only_if_there(),
        Field::only_in_file("l2-category-id").only_if_there(),
        Field::read_only("supported-confidence-levels").heading("Confidence levels"),
        // `scm` takes it from the file.
        Field::read_only("original-file-name").only_in_json(),
        Field::read_only("metadata").only_in_json(),
        Field::read_only("license-type").only_in_json(),
        Field::read_only("detection-sub-technique").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note(OWN_FIRST)
    .create_note(
        "The files go to Palo Alto Networks, up to 8 MiB together, and the service never shows them again. A \
         fingerprint needs `--sample-file`, and a classifier `--positive-file` or `--sample-file`. In a definition for \
         `--file`, `sample_file`, `positive_file` and `negative_file` have the paths. No command can change a document \
         type later. The service takes a second one with the same name.",
    )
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
    .answers_with_receipt()
    .prepare(prepare)
    // This is said of what was sent, which has no status.
    .saved_note(|_| {
        Some("the service can take a while to learn from the files; `get` shows the status".into())
    })
    .get_note(|item| {
        let has_failed = item["status"] == "failed";
        has_failed.then(|| {
            "the service failed to learn from the files, so the document type may find nothing; `delete` it and make a \
             new one"
                .into()
        })
    })
    .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
        raw::list(&dlp, PATH, &query, number, Vec::new()).await
    })
    .get_checked(async |dlp, id| raw::get(&dlp, PATH, &id).await)
    .create_checked(async |dlp, body: Map<String, Value>| {
        let (form, kind) = upload(body)?;
        // The form takes the place of the empty body.
        let request = request(dlp.client(), "POST", PATH, &())?;
        let request = request.body(form.into(), &kind)?;
        raw::send(&dlp, request).await
    })
    .delete(async |dlp, found| dlp.document_types().delete(&found.id, None).await)
    .delete_help(
        "`scm` cannot tell whether a data profile still uses the document type, so check that first. To make it again \
         you need its files.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which a data profile may still use; scm cannot tell, so check that first".into(),
        ))
    })
}

/// The path and not what is in the file: a sample can be private, and a dry run shows the item.
fn path_of(path: &Path) -> Result<Value, Error> {
    match path.to_str() {
        Some(path) => Ok(path.into()),
        None => Err(Error::Operational("the path has to be UTF-8".into())),
    }
}

fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    without_nulls(body);
    let needed = if body["detection_technique"] == TECHNIQUES[0] {
        (body.get(SAMPLE).is_none(), "--sample-file")
    } else {
        let has_one = body.get(SAMPLE).or(body.get(POSITIVE)).is_some();
        (!has_one, "--positive-file")
    };
    if let (true, flag) = needed {
        return Err(Error::Operational(format!("this technique needs `{flag}`")));
    }
    let mut size = 0;
    for field in FILES {
        if let Some(path) = body.get(field) {
            size += size_of(path).map_err(|why| wrong_file(field, &why))?;
        }
    }
    let metadata = metadata(body.clone())?;
    refuse_wrong(DocumentTypeRequest::SCHEMA, ONE, &metadata)?;
    if size + metadata.to_string().len() as u64 > LARGEST_UPLOAD as u64 {
        return Err(Error::Operational(
            "the files are too large: scm can upload up to 8 MiB with one document type".into(),
        ));
    }
    Ok(())
}

fn wrong_file(field: &str, why: &str) -> Error {
    Error::Operational(format!("`{field}` {why}"))
}

/// The size of the file, which has to be one that can be read twice.
fn size_of(path: &Value) -> Result<u64, String> {
    let path = path.as_str().ok_or("must be the path of a file")?;
    let about = fs::metadata(path).map_err(|error| format!("cannot be read: {error}"))?;
    if !about.is_file() {
        return Err("must be a file, and not a folder or standard input".into());
    }
    file_name(path)?;
    Ok(about.len())
}

/// The name that the upload gets, if the SDK sends it.
fn file_name(path: &str) -> Result<String, String> {
    let name = Path::new(path).file_name().and_then(|name| name.to_str());
    let name = name.unwrap_or_default().to_owned();
    let file = BinaryFile::new(Vec::new());
    match file.and_then(|file| file.with_filename(&name)) {
        Ok(_) => Ok(name),
        Err(_) => Err("has a name that cannot be sent; rename the file".into()),
    }
}

/// What an upload has beside the files.
fn metadata(mut body: Value) -> Result<Value, Error> {
    let first = [SAMPLE, POSITIVE]
        .iter()
        .find_map(|field| body[*field].as_str());
    let name = file_name(first.unwrap_or_default());
    let name = name.map_err(|why| wrong_file(SAMPLE, &why))?;
    if let Some(body) = body.as_object_mut() {
        body.retain(|field, _| !FILES.contains(&field.as_str()));
        body.insert("original_file_name".into(), name.into());
    }
    Ok(body)
}

/// The form that the SDK would send, and its content type. The SDK's own request cannot read the answer.
fn upload(body: Map<String, Value>) -> Result<(Vec<u8>, String), Failure> {
    let mut parts = Vec::new();
    for (part, field) in [
        ("file", SAMPLE),
        ("positive", POSITIVE),
        ("negative", NEGATIVE),
    ] {
        let Some(path) = body.get(field).and_then(Value::as_str) else {
            continue;
        };
        let bytes = fs::read(path);
        let bytes =
            bytes.map_err(|error| wrong_file(field, &format!("cannot be read: {error}")))?;
        let name = file_name(path).map_err(|why| wrong_file(field, &why))?;
        parts.push((part, name, "application/octet-stream", bytes));
    }
    let metadata = metadata(body.into())?.to_string().into_bytes();
    parts.insert(
        0,
        ("json", "metadata.json".into(), "application/json", metadata),
    );
    let mut edge = "scm-cli-form".to_owned();
    while parts.iter().any(|(.., bytes)| has(bytes, edge.as_bytes())) {
        edge.push('0');
    }
    let mut form = Vec::new();
    for (part, name, kind, bytes) in parts {
        let head = format!(
            "--{edge}\r\nContent-Disposition: form-data; name=\"{part}\"; filename=\"{name}\"\r\n\
             Content-Type: {kind}\r\n\r\n"
        );
        form.extend(head.into_bytes());
        form.extend(bytes);
        form.extend(b"\r\n");
    }
    form.extend(format!("--{edge}--\r\n").into_bytes());
    Ok((form, format!("multipart/form-data; boundary={edge}")))
}

fn has(bytes: &[u8], text: &[u8]) -> bool {
    bytes.windows(text.len()).any(|window| window == text)
}
