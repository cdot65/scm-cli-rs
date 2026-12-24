//! `scm airs supplychain skill-scans upload-url`: where to upload the archive of a skill.
//!
//! Whoever has the signed URL and its headers can upload in the place of the user, so they go to one private
//! file. Of the rest of the answer, only what is an ID and a time is shown: the service could repeat a secret in
//! any other field.

use clap::{ArgMatches, Command};
use reqwest::Url;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Value, json};

use super::skill_scans::skill_scans;
use super::{HOST, connect};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact;
use crate::resource::{IdForm, SecretFile, WITHOUT_THE_FLAG, has_mask};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

const COLUMNS: [Column; 2] = [
    Column::new("Upload ID", "/scan_uuid"),
    Column::new("Expires at", "/upload_expires_at"),
];

const IF_LOST: &str =
    "no scan was started, so ask for another URL with `skill-scans upload-url` and another file";

pub(super) fn command() -> Command {
    Command::new("upload-url")
        .about("Ask for a signed URL to upload the archive of a skill to")
        .args([
            flags::secret_output().required(true),
            flags::workspace(),
        ])
        .after_help(format!(
            "The URL takes one upload with HTTP PUT, of a zip archive of up to 100 MiB, for 15 minutes. This \
             starts no scan: after the upload, give the upload ID to `skill-scans create`.\n\n\
             The file is JSON with `upload_url` and `upload_headers`, which the upload has to send exactly as \
             they are, and with `scan_uuid`, the upload ID, and `upload_expires_at`. Whoever has the file can \
             upload in your place, so keep the URL and the headers off a command line, and delete the file \
             afterwards. `scm airs supplychain scan` does all of it without such a file.\n\n{WITHOUT_THE_FLAG}"
        ))
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let file = SecretFile::new(matches, Some(IF_LOST))?;
    let mut shown = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let workspace = skill_scans();
        let workspace = workspace.find_workspace(program, matches, &connection);
        let workspace = workspace
            .await
            .map_err(|error| error.before_the_change("no upload URL was made"))?;
        let client = connection.client_in_workspace(HOST, &workspace.value)?;
        let scans = connect(client)?.artifact_scans();
        let options = without_response_defaults()?;
        let answer = scans.create_upload_url(Some(&options)).await;
        let answer = answer.map_err(|error| file.lost(error.into()))?;
        let answer = serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        learn(&answer);
        let path = file.save(to_save(&answer), "the service made an upload URL")?;
        output.status(&format!(
            "the upload URL and its headers, which the service shows only once, are in {}",
            path.display()
        ));
        shown = json!({
            "scan_uuid": answer["scan_uuid"], "upload_expires_at": answer["upload_expires_at"],
        });
        Ok(())
    })?;
    output.item(&COLUMNS, &shown)
}

/// Hides the URL and the values of its headers from here on. The ID and the time are for the user, and either
/// can be a header too. A part of the query is hidden by itself if it looks random, as a signature does.
pub(super) fn learn(answer: &Value) {
    let public = [&answer["scan_uuid"], &answer["upload_expires_at"]];
    let headers = answer["upload_headers"].as_object();
    let headers = headers.into_iter().flat_map(|headers| headers.values());
    for secret in headers.chain([&answer["upload_url"]]) {
        if let Some(secret) = secret.as_str().filter(|_| !public.contains(&secret)) {
            let _ = redact::learn(secret);
        }
    }
    let url = answer["upload_url"].as_str().map(Url::parse);
    for (_, value) in url.iter().flatten().flat_map(Url::query_pairs) {
        if redact::looks_random(&value) && !public.iter().any(|public| **public == *value) {
            redact::learn_encoded(&value);
        }
    }
}

/// The content of the file, or what is wrong with the answer. An error never quotes it.
fn to_save(answer: &Value) -> Result<String, Error> {
    let is_text = |value: &Value, fits: fn(&str) -> bool| value.as_str().is_some_and(fits);
    let is_line = |text: &str| !has_mask(text) && !text.contains(char::is_control);
    let checks = [
        (
            "scan_uuid",
            is_text(&answer["scan_uuid"], |id| IdForm::Uuid.fits(id)),
        ),
        (
            "upload_expires_at",
            // Not only RFC 3339: a time without a zone is no reason to lose the URL.
            is_text(&answer["upload_expires_at"], |time| {
                !time.is_empty() && time.chars().all(|c| "0123456789-:.+TZ ".contains(c))
            }),
        ),
        (
            "upload_url",
            answer["upload_url"]
                .as_str()
                .is_some_and(|url| url.starts_with("https://") && is_line(url)),
        ),
        (
            "upload_headers",
            answer["upload_headers"].as_object().is_some_and(|headers| {
                headers
                    .iter()
                    .all(|(name, value)| is_line(name) && value.as_str().is_some_and(is_line))
            }),
        ),
    ];
    if let Some((field, _)) = checks.iter().find(|(_, is_good)| !is_good) {
        return Err(Error::Operational(format!(
            "the service did not send a usable `{field}`"
        )));
    }
    let saved = json!({
        "scan_uuid": answer["scan_uuid"], "upload_url": answer["upload_url"],
        "upload_headers": answer["upload_headers"], "upload_expires_at": answer["upload_expires_at"],
    });
    Ok(format!("{saved:#}\n"))
}
