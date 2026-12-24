//! `scm airs supplychain scan`: uploads the archive of a skill, starts a scan of it and waits for its outcome.
//!
//! A scan may be billed. So the file, the workspace and the group are checked before anything is uploaded, and the
//! request that starts the scan is sent once. The vendor's documents call the ID of the upload that of the scan, so
//! the command that looks at the scan can be named even if the answer to that request is lost.

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use memchr::memmem::rfind;
use rustix::fs::{Mode, OFlags, open};
use scm_sdk::airs::model_security::ModelSecurityArtifactScansClient;
use scm_sdk::airs::model_security::models::data_plane::ArtifactScanCreateRequest;
use scm_sdk::{Error as SdkError, ErrorKind, Session};
use serde_json::{Value, json};

use super::groups::groups;
use super::skill_scans::{NOT_ALL_REPORTED, skill_scans};
use super::skills::SKILL;
use super::upload_url::learn;
use super::{HOST, connect};
use crate::airs::{is_refused, may_pass};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::{Error, explain};
use crate::output::{self, Output, write_data};
use crate::resource::{IdForm, WITHOUT_THE_FLAG, Workspace, is_plain};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::upload::{Slot, UPLOAD_TIME};
use crate::wait::{Look, until_done};
use crate::{flags, redact, runtime, shell};

/// The most bytes that the storage takes, as the headers for an upload say.
const LARGEST: u64 = 100 * 1024 * 1024;

const NOTHING_STARTED: &str = "no scan was started";

const NOTE: &str = "\
The archive leaves this machine: it goes to a storage that AI model security names, and that need not be one of Palo \
Alto Networks. It has to be a ZIP file of up to 100 MiB, with what the skill is made of and nothing that is private. \
Each scan counts toward the daily limit of the tenant for scans of skills and may be billed. `--dry-run` sends \
nothing of the archive. It shows the request as JSON, whatever `--output` says.\n\n\
Without `--group`, the scan uses the only active supply chain group that has rules for skills. If there is none, or \
more than one, nothing is uploaded.\n\n\
The command waits for the outcome, and then shows the scan as `skill-scans get` does. A blocked skill is a result \
and no failure: the exit code is 0, unless `--fail-on-block` is there. It is 1 if the scan failed, ended without a \
clear outcome or took too long. The scan goes on if the waiting ends or is stopped with Ctrl-C. The same command again \
starts another scan.";

pub(super) fn command() -> Command {
    let text = |name: &'static str, value: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(value)
            .value_parser(NonEmptyStringValueParser::new())
    };
    Command::new("scan")
        .about("Upload the ZIP archive of a skill, scan it, and wait for the outcome")
        .args([
            Arg::new("archive")
                .value_name("ZIP")
                .value_parser(value_parser!(PathBuf))
                .required(true)
                .help("The ZIP archive of the skill"),
            text("group", "NAME_OR_ID")
                .help("Name or ID of the supply chain group whose rules the skill has to pass"),
            text("scan-name", "NAME").help(
                "Give the scan this name, of up to 256 characters, and not that of the file without `.zip`",
            ),
            Arg::new("no-wait")
                .long("no-wait")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["wait-timeout", "fail-on-block"])
                .help("Only start the scan, and show it as it is then"),
            flags::wait_timeout(),
            Arg::new("fail-on-block")
                .long("fail-on-block")
                .action(ArgAction::SetTrue)
                .help("Exit with code 1 if the skill is blocked"),
            flags::dry_run(),
            flags::workspace(),
        ])
        .after_help(format!("{NOTE}\n\n{WITHOUT_THE_FLAG}"))
}

pub(super) fn scan(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // First, because its secrets must not be in the name.
    let tenant = Tenant::for_command(program, &globals)?;
    let name = scan_name(matches)?;
    let archive = read(path(matches)).map_err(nothing_started)?;
    let run = Run {
        program,
        matches,
        output: &output,
        tenant: &tenant,
    };
    let is_dry = matches.get_flag("dry-run");
    let (mut request, mut started, mut shown) = (Value::Null, None, Value::Null);
    let (mut has_ended, mut is_blocked) = (false, false);
    let ended = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session).map_err(nothing_started)?;
        let bytes = archive.len();
        let looked_up = async {
            let scans = skill_scans();
            let workspace = scans.find_workspace(program, matches, &connection).await?;
            let group = run.group(&connection, &workspace).await?;
            Ok((workspace, group))
        };
        let (workspace, group) = looked_up.await.map_err(nothing_started)?;
        let rules = format!(
            "the skill {name} ({bytes} bytes) with the rules of {} in {}",
            label(&group),
            workspace.label
        );
        request = json!({"name": name, "artifact_type": SKILL, "scsg_uuid": group["uuid"]});
        if is_dry {
            output.status(&format!(
                "dry run: would upload and scan {rules}; nothing was sent"
            ));
            return Ok(());
        }
        let client = connection.client_in_workspace(HOST, &workspace.value);
        let client = client.map_err(nothing_started)?;
        let (asked, session) = (client.endpoint().clone(), client.session());
        let scans = connect(client).map_err(|error| nothing_started(error.into()))?;
        let scans = scans.artifact_scans();
        let slot = async {
            let options = without_response_defaults()?;
            let answer = scans.create_upload_url(Some(&options)).await?;
            let answer = to_json(answer)?;
            usable(&answer, &asked)
        };
        let (upload, slot) = slot.await.map_err(nothing_started)?;
        output.status(&format!("uploading {rules}"));
        request["upload"] = json!({
            "scan_uuid": upload, "checksum_crc32c": STANDARD.encode(crc32c(&archive).to_be_bytes()),
        });
        let sent = slot.put(archive, UPLOAD_TIME, &session).await;
        sent.map_err(nothing_started)?;
        shown = run
            .start(&scans, &request, &upload)
            .await
            .map_err(|error| error.in_place(&format!(" in {}", workspace.label)))?;
        let id = text(&shown, "uuid").to_owned();
        started = Some(id.clone());
        output.status(&format!(
            "started the skill scan {name} (ID {id}); `{}` shows it",
            run.look(&id)
        ));
        if !matches.get_flag("no-wait") {
            let outcome;
            (shown, outcome) = run.wait(&scans, &id, &session).await?;
            has_ended = true;
            is_blocked = run.tell(&shown, &id, outcome)?;
        }
        Ok(())
    });
    if is_dry {
        ended?;
        return write_data(&output::json(&request));
    }
    ended
        .and_then(|()| skill_scans().show(program, matches, &shown))
        .map_err(|error| run.name_scan(error, started.as_deref(), has_ended))?;
    if is_blocked && matches.get_flag("fail-on-block") {
        return Err(Error::Operational("the skill is blocked".into()));
    }
    Ok(())
}

fn nothing_started(error: Error) -> Error {
    error.before_the_change(NOTHING_STARTED)
}

fn to_json(answer: impl serde::Serialize) -> Result<Value, Error> {
    let answer = serde_json::to_value(answer);
    answer.map_err(|_| SdkError::new(ErrorKind::Decode).into())
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

fn one<'a>(matches: &'a ArgMatches, flag: &str) -> Option<&'a str> {
    matches.get_one::<String>(flag).map(String::as_str)
}

fn label(group: &Value) -> String {
    let (name, id) = (text(group, "name"), text(group, "uuid"));
    format!("the supply chain group {name} (ID {id})")
}

/// Clap requires it.
fn path(matches: &ArgMatches) -> &Path {
    let path = matches.get_one::<PathBuf>("archive");
    path.map(PathBuf::as_path).unwrap_or(Path::new(""))
}

// The file.

/// The name for the scan. Everybody in the tenant can see it, so one from the file must have no secret.
fn scan_name(matches: &ArgMatches) -> Result<String, Error> {
    // The SDK counts like this.
    let fits = |name: &str| is_plain(name) && name.encode_utf16().count() <= 256;
    if let Some(name) = one(matches, "scan-name") {
        if fits(name) {
            return Ok(name.to_owned());
        }
        return Err(Error::Usage(
            "`--scan-name` must have 1 to 256 characters, without spaces around them or control characters"
                .into(),
        ));
    }
    let name = path(matches).file_name().and_then(|name| name.to_str());
    let stem = name.map(|name| match name.len().checked_sub(4) {
        Some(end) if name.as_bytes()[end..].eq_ignore_ascii_case(b".zip") => &name[..end],
        _ => name,
    });
    match stem.filter(|stem| fits(stem) && redact::text(stem) == **stem) {
        Some(stem) => Ok(stem.to_owned()),
        None => Err(Error::Usage(
            "the name of the file cannot be the name of the scan; give it one with `--scan-name`"
                .into(),
        )),
    }
}

/// The whole archive, once it is sure that the service could take it. What is checked is what is sent, whatever
/// happens to the file later.
fn read(path: &Path) -> Result<Vec<u8>, Error> {
    let shown = path.display();
    let failed = |why: &str| Error::Operational(format!("cannot scan {shown}: {why}"));
    let unreadable = |error: io::Error| failed(&error.to_string());
    let is_file = |found: &Metadata| {
        let fine = found.is_file();
        fine.then_some(())
            .ok_or_else(|| failed("it is not a regular file"))
    };
    // Opening a device can already do something.
    is_file(&fs::metadata(path).map_err(unreadable)?)?;
    // It may be a pipe by now, and opening one would wait for a writer.
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let mut file = File::from(open(path, flags, Mode::empty()).map_err(|e| unreadable(e.into()))?);
    let before = file.metadata().map_err(unreadable)?;
    is_file(&before)?;
    let too_large = || {
        failed(&format!(
            "it has more than the {LARGEST} bytes that the service takes"
        ))
    };
    if before.len() > LARGEST {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(usize::try_from(before.len()).unwrap_or_default() + 1);
    let mut content = Read::by_ref(&mut file).take(LARGEST + 1);
    content.read_to_end(&mut bytes).map_err(unreadable)?;
    if bytes.len() as u64 > LARGEST {
        return Err(too_large());
    }
    if !is_settled(&before, &file.metadata().map_err(unreadable)?, bytes.len()) {
        return Err(failed("it changed while scm read it"));
    }
    if bytes.is_empty() {
        return Err(failed("it is empty"));
    }
    if !is_zip(&bytes) {
        return Err(failed("it is not a ZIP archive with files in it"));
    }
    Ok(bytes)
}

fn is_settled(before: &Metadata, after: &Metadata, read: usize) -> bool {
    before.len() == read as u64
        && after.len() == read as u64
        && before.modified().ok() == after.modified().ok()
}

/// Whether it begins with a file, and has the record that ends an archive. A comment of up to 64 KiB can follow that.
fn is_zip(bytes: &[u8]) -> bool {
    let end = bytes.len().saturating_sub(22 + 0xffff);
    bytes.starts_with(b"PK\x03\x04") && rfind(&bytes[end..], b"PK\x05\x06").is_some()
}

/// The checksum CRC-32C (Castagnoli), which the service compares with what it got.
fn crc32c(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut index = 0;
        while index < 256 {
            let mut value = index as u32;
            let mut bit = 0;
            while bit < 8 {
                // 0x82F63B78 is the polynomial with its bits reversed.
                value = (value >> 1) ^ (0x82F6_3B78 * (value & 1));
                bit += 1;
            }
            table[index] = value;
            index += 1;
        }
        table
    };
    !bytes.iter().fold(!0, |sum: u32, byte| {
        (sum >> 8) ^ TABLE[usize::from(sum as u8 ^ byte)]
    })
}

/// The ID of the upload and where it goes. An error never quotes the answer.
fn usable(answer: &Value, asked: &scm_sdk::Endpoint) -> Result<(String, Slot), Error> {
    let id = text(answer, "scan_uuid");
    let headers = answer["upload_headers"].as_object();
    let (true, Some(url), Some(headers)) = (
        IdForm::Uuid.fits(id),
        answer["upload_url"].as_str(),
        headers,
    ) else {
        learn(answer);
        return Err(Error::Operational(
            "the service did not send an address for the upload that scm can use".into(),
        ));
    };
    // Before they are known as secrets, because it looks for the known ones in them.
    let slot = Slot::new(url, headers, asked);
    learn(answer);
    Ok((id.to_owned(), slot?))
}

/// What the scan is known by, and how it goes on.
struct Run<'a> {
    program: Program,
    matches: &'a ArgMatches,
    output: &'a Output,
    tenant: &'a Tenant,
}

impl Run<'_> {
    /// A command for the same tenant and workspace.
    fn spell(&self, command: &str) -> String {
        let command = self.program.spell(&format!("airs supplychain {command}"));
        let workspace = one(self.matches, "workspace");
        let workspace = workspace.map(|typed| format!(" {}", shell::flag("--workspace", typed)));
        format!(
            "{command}{} --tenant {}",
            workspace.unwrap_or_default(),
            self.tenant.name()
        )
    }

    /// The exact command that shows the scan.
    fn look(&self, id: &str) -> String {
        self.spell(&format!("skill-scans get {id}"))
    }

    /// Adds the scan to an error, once there is one. Only one that has not ended can go on.
    fn name_scan(&self, error: Error, id: Option<&str>, has_ended: bool) -> Error {
        let Some(id) = id else {
            return error;
        };
        let look = self.look(id);
        let note = if has_ended {
            format!("to look at the scan {id}, use `{look}`")
        } else {
            format!("scm did not stop the scan {id}; to look at it, use `{look}`")
        };
        match error {
            // It came after the last request.
            Error::Interrupted(signal, None) => {
                Error::Interrupted(signal, Some(Box::new(Error::Operational(note))))
            }
            Error::Interrupted(signal, Some(cause)) => {
                let named = self.name_scan(*cause, Some(id), has_ended);
                Error::Interrupted(signal, Some(Box::new(named)))
            }
            Error::Operational(message) => Error::Operational(format!("{message}; {note}")),
            other => other,
        }
    }

    /// The group whose rules the skill has to pass: the named one, or the only one that it can be.
    async fn group(&self, connection: &Connection, workspace: &Workspace) -> Result<Value, Error> {
        let (program, matches, groups) = (self.program, self.matches, groups());
        let failed = |why: String| Err(Error::Operational(why));
        if let Some(typed) = one(matches, "group") {
            let group = groups
                .find(program, matches, connection, Some(workspace), typed)
                .await?;
            return match why_not(&group, true) {
                Some(why) => failed(format!("{} {why}", label(&group))),
                None => Ok(group),
            };
        }
        let mut all = groups
            .all(program, matches, connection, Some(workspace))
            .await?;
        if all.is_empty() {
            return failed(format!(
                "there is no supply chain group in {}; `groups create` makes one",
                workspace.label
            ));
        }
        let fitting: Vec<usize> = (0..all.len())
            .filter(|&at| why_not(&all[at], false).is_none())
            .collect();
        match fitting[..] {
            [at] => Ok(all.swap_remove(at)),
            [] => failed(format!(
                "no supply chain group in {} can judge a skill: {}; `--group` names one",
                workspace.label,
                listed(all.iter().map(|group| {
                    let why = why_not(group, false).unwrap_or_default();
                    format!("{} {why}", label(group))
                }))
            )),
            _ => failed(format!(
                "more than one supply chain group in {} can judge a skill, so name one with `--group`: {}",
                workspace.label,
                listed(fitting.iter().map(|&at| label(&all[at])))
            )),
        }
    }

    /// Starts the scan with one request, which is never repeated.
    async fn start(
        &self,
        scans: &ModelSecurityArtifactScansClient,
        request: &Value,
        upload: &str,
    ) -> Result<Value, Error> {
        let lost = |why: &str| {
            Error::may_have_acted(why).with_advice(&format!(
                "a scan that was started may be billed, so before you try again, look for it with `{}`; if there \
                 is none yet, look once more a minute later",
                self.look(upload)
            ))
        };
        let body: ArtifactScanCreateRequest = serde_json::from_value(request.clone())
            .map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let options = without_response_defaults()?;
        let scan = match scans.create(&body, Some(&options)).await {
            Ok(scan) => to_json(scan)?,
            Err(error) if is_refused(&error) => {
                return Err(nothing_started(Error::Operational(explain(&error))));
            }
            Err(error) => return Err(lost(&explain(&error))),
        };
        // The service may not know the group yet, but not another one.
        let is_group = |group: &str| IdForm::Uuid.is_same(group, text(request, "scsg_uuid"));
        let is_it = IdForm::Uuid.fits(text(&scan, "uuid"))
            && scan["name"] == request["name"]
            && scan["scsg_uuid"].as_str().is_none_or(is_group);
        if !is_it {
            return Err(lost(
                "the service answered with a scan that has no ID, or another name or group than the one asked for",
            ));
        }
        Ok(scan)
    }

    /// Waits until the scan has ended.
    async fn wait(
        &self,
        scans: &ModelSecurityArtifactScansClient,
        id: &str,
        session: &Session,
    ) -> Result<(Value, Outcome), Error> {
        let limit = self.matches.get_one::<u32>("wait-timeout").copied();
        let limit = Duration::from_secs(limit.unwrap_or_default().into());
        let mut last = String::new();
        let mut not_yet = |missing: String| {
            if last != missing {
                self.output.status(&missing);
                last.clone_from(&missing);
            }
            Ok(Look::NotYet(missing))
        };
        let look = async || {
            let options = without_response_defaults()?;
            let scan = match scans.get(id, Some(&options)).await {
                Ok(scan) => to_json(scan)?,
                // A scan that has just been started need not be there at once.
                Err(error) if may_pass(&error) || error.status() == Some(404) => {
                    return not_yet(format!("no usable answer yet, because {}", explain(&error)));
                }
                Err(error) => {
                    let why = explain(&error);
                    return Err(Error::Operational(format!(
                        "the scan cannot be looked at: {why}"
                    )));
                }
            };
            if !IdForm::Uuid.is_same(text(&scan, "uuid"), id) {
                let why = "the service answered with another scan than the one asked for";
                return Err(Error::Operational(why.into()));
            }
            match outcome_of(&scan).map_err(Error::Operational)? {
                Outcome::NotYet(missing) => not_yet(missing),
                outcome => Ok(Look::Done((scan, outcome))),
            }
        };
        until_done(session, limit, look).await
    }

    /// Says what came of a scan that has ended, and whether the skill is blocked. No clear outcome is an error.
    fn tell(&self, scan: &Value, id: &str, outcome: Outcome) -> Result<bool, Error> {
        let is_blocked = match outcome {
            Outcome::Allowed => false,
            Outcome::Blocked => true,
            Outcome::Unclear(why) | Outcome::NotYet(why) => return Err(Error::Operational(why)),
        };
        let mut told = format!("the scan {id} has ended: ");
        if !is_blocked {
            told.push_str("the skill is ALLOWED");
        } else if scan["batch_summary"].is_null() {
            told.push_str(&format!(
                "the skill is BLOCKED; `{}` shows why",
                self.spell(&format!("skill-scan-violations list --skill-scan-id {id}"))
            ));
        } else {
            told.push_str(&format!(
                "a skill in the archive is BLOCKED; `{}` shows which",
                self.spell(&format!("skill-scans list --parent-id {id}"))
            ));
        }
        self.output.status(&told);
        if scan["status"] == "PARTIALLY_COMPLETED" {
            self.output.status(NOT_ALL_REPORTED);
        }
        Ok(is_blocked)
    }
}

/// How many groups an error names.
const MOST: usize = 20;

fn listed(labels: impl ExactSizeIterator<Item = String>) -> String {
    let more = labels.len().saturating_sub(MOST);
    let mut text = labels.take(MOST).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text.push_str(&format!(" and {more} more"));
    }
    text
}

/// Why a skill cannot be judged by this group, as a list or `get` shows it. Nobody is told of what is only not known
/// if somebody named the group.
fn why_not(group: &Value, is_named: bool) -> Option<String> {
    if group["is_tombstone"] == true {
        return Some("is marked as deleted".into());
    }
    let state = group["state"].as_str().unwrap_or("unknown");
    if state != "ACTIVE" {
        return Some(format!("has the state {state} and not ACTIVE"));
    }
    // A list has the count, and `get` the members.
    let members = group["skill_security_groups"].as_array();
    let of_members = members.map(|members| {
        let counts = members.iter().map(|one| one["enabled_rule_count"].as_u64());
        counts.map(Option::unwrap_or_default).sum()
    });
    match group["enabled_skill_rule_count"].as_u64().or(of_members) {
        Some(0) => Some("has no rules for skills that are switched on".into()),
        None if !is_named => Some("does not say whether it has rules for skills".into()),
        _ => None,
    }
}

enum Outcome {
    Allowed,
    Blocked,
    /// Why the scan has ended and will never say.
    Unclear(String),
    /// What is still missing.
    NotYet(String),
}

/// What the scan came to, or why nobody can say whether it has ended.
fn outcome_of(scan: &Value) -> Result<Outcome, String> {
    let outcome = scan["eval_outcome"].as_str();
    let status = scan["status"].as_str();
    match status {
        Some("COMPLETED" | "PARTIALLY_COMPLETED") => {}
        Some(status @ ("CLASSIFYING" | "ANALYZING")) => {
            return Ok(Outcome::NotYet(format!("the scan is {status}")));
        }
        Some("FAILED") => {
            return Ok(Outcome::Unclear(
                "the scan has ended with the status FAILED".into(),
            ));
        }
        other => {
            return Err(format!(
                "the scan has the status {}, which scm does not know, so nobody can say whether it has ended",
                other.unwrap_or("missing")
            ));
        }
    }
    let batch = &scan["batch_summary"];
    if !batch.is_null() {
        let count = |field: &str| batch[field].as_u64();
        let (Some(all), Some(failed), Some(blocked), Some(allowed)) = (
            count("total"),
            count("failed"),
            count("blocked"),
            count("allowed"),
        ) else {
            return Ok(Outcome::Unclear(
                "the scan has ended, and its batch does not say what came of it".into(),
            ));
        };
        if blocked > 0 || outcome == Some("BLOCKED") {
            return Ok(Outcome::Blocked);
        }
        if all > 0 && allowed == all && failed == 0 {
            return Ok(Outcome::Allowed);
        }
        return Ok(Outcome::Unclear(format!(
            "the scan has ended without an outcome for the whole batch: {allowed} of {all} skills are allowed, \
             and {failed} failed"
        )));
    }
    match (outcome, status) {
        (Some("ALLOWED"), _) => Ok(Outcome::Allowed),
        (Some("BLOCKED"), _) => Ok(Outcome::Blocked),
        (None | Some("PENDING"), Some("PARTIALLY_COMPLETED")) => Ok(Outcome::NotYet(
            "the scan is PARTIALLY_COMPLETED, and has no outcome yet".into(),
        )),
        (outcome, _) => Ok(Outcome::Unclear(format!(
            "the scan has ended without a clear outcome: it is {}, and neither ALLOWED nor BLOCKED",
            outcome.unwrap_or("missing")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check value of the published definition of CRC-32C.
    #[test]
    fn the_checksum_is_the_one_that_the_service_means() {
        assert_eq!(crc32c(b"123456789"), 0xe306_9283);
        assert_eq!(crc32c(b""), 0);
    }

    #[test]
    fn the_end_of_an_archive_may_have_a_comment_after_it() {
        let archive = |comment: usize| {
            let mut bytes = b"PK\x03\x04rope".to_vec();
            bytes.extend(b"PK\x05\x06");
            bytes.extend(vec![b'-'; 18 + comment]);
            bytes
        };
        assert!(is_zip(&archive(0)));
        assert!(is_zip(&archive(0xffff)));
        assert!(!is_zip(&archive(0x1_0000)));
    }
}
