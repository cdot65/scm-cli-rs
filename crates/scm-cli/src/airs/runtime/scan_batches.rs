//! `scm airs runtime scan-batches`: many prompts that the scanner scans in the background (DESIGN section 6).
//!
//! A prompt that is sent twice costs twice, and nothing in an answer shows it. So the state is saved before and
//! after each request, in [`super::scan_batch_state`], and a request without an answer is never sent again. The
//! results are written when every scan is finished, all of them or none. Prompts are private: a message has the
//! number of one, never its text.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::{Arg, ArgMatches, Command, value_parser};
use scm_sdk::airs::scan::models::{AsyncScanObject, ScanRequest};
use scm_sdk::airs::scan::{Content, Scanner};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome, Session};
use serde_json::{Value, json};

use super::scan::{LONGEST, explain_scanner, profile_to_ask};
use super::scan_batch_state::{Batch, MOST_IN_REQUEST, State, VERSION, batch_ids, digest};
use super::scan_lookup::{conceal, results_from};
use super::sessions::text;
use super::topic_rows::prompts;
use crate::cli::Globals;
use crate::connection::{self, SCAN_BYTES};
use crate::error::Error;
use crate::output::{self, Column, Output};
use crate::resource::{Area, IdForm, NewFile, read_input};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::wait::{Look, until_done};
use crate::{flags, runtime};

/// The state is written anew for each request, so it must not become too large.
pub(super) const MOST_PROMPTS: usize = 10_000;

const RESUME: &str = "airs runtime scan-batches resume";

const START_NOTE: &str = "The file is CSV with one column. Its first line is `prompt`, and each row after it is \
                          one prompt. For example:\n\n\
                          prompt\n\
                          When does the museum open?\n\
                          \"Which train is faster, the red or the green one?\"\n\n\
                          A prompt with a comma, a quote or a line break is in double quotes, and a quote in it \
                          is doubled. A file has at most 10,000 prompts, and all of it is checked first.\n\n\
                          Each prompt is one scan. It uses the quota of the scanner, and the service may keep \
                          the prompt. `scm` sends none twice: if an answer is lost, nobody knows whether those \
                          prompts were scanned, and the results say `not known` for them. A scanner that cannot \
                          be reached counts as a lost answer too.\n\n\
                          The command waits until every scan is finished, and then writes the results as JSON to \
                          a new file: for each `row` of the input its `verdict`, `allow`, `block` or `unclear`. \
                          Do not take `unclear` as allowed. The prompts are not in it. If a prompt has no clear \
                          verdict, the exit code is 1. A blocked one does not change it.\n\n\
                          If the command stops before that, there are no results yet. If anything was sent, the \
                          error has the `resume` command to go on with. If it says that nothing was scanned, \
                          use `start` again. What `resume` needs is kept in a private folder on this \
                          machine, without the prompts, until the results are written.";

const RESUME_NOTE: &str = "The item is the ID of the batch, which `start` shows. `--file` has to be the same \
                           input as before. It is only needed if some prompts were not sent yet.\n\n\
                           Only those prompts are sent, and each uses the quota of the scanner. A prompt that was \
                           about to be sent when the last run stopped is not sent again, because it may have been \
                           scanned: its result is `not known`. Asking for results sends no prompt.\n\n\
                           The results are as for `start`. The batch belongs to the registered tenant that \
                           started it. Once its results are written, it is gone from this machine.";

const COLUMNS: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Profile", "/profile"),
    Column::new("Prompts", "/prompts"),
    Column::new("Allowed", "/allowed"),
    Column::new("Blocked", "/blocked"),
    Column::new("Unclear", "/unclear"),
    Column::new("Not known", "/not_known"),
    Column::new("Results", "/results"),
];

/// The status of a prompt whose request has no answer.
const NOT_KNOWN: &str = "not known";

pub(super) fn area() -> Area {
    let value =
        |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
    Area::new("scan-batches", "Scans of many prompts in the background")
        .hand_written(
            Command::new("start")
                .about("Scan the prompts of a file, wait, and write the results to a new file")
                .args([
                    value("profile", "PROFILE").required(true).help(
                        "Name or ID of the security profile to scan with; use the name, because the ID \
                         changes with every change of the profile",
                    ),
                    flags::file().required(true),
                    flags::to_file().required(true),
                    value("session-id", "ID")
                        .help("Add the scans to the session with this ID, which can be any text"),
                    value("batch-size", "N")
                        .value_parser(value_parser!(u8).range(1..=20))
                        .default_value("20")
                        .help("Send this many prompts in a request, from 1 to 20"),
                    flags::wait_timeout(),
                ])
                .after_help(START_NOTE),
            start,
        )
        .hand_written(
            Command::new("resume")
                .about("Go on with a batch that was interrupted, without sending a prompt twice")
                .args([
                    flags::item(),
                    flags::file(),
                    flags::to_file().required(true),
                    flags::wait_timeout(),
                ])
                .after_help(RESUME_NOTE),
            resume,
        )
}

fn start(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires it.
    let profile = text(matches, "profile")?.unwrap_or_default();
    let session_id = text(matches, "session-id")?.map(str::to_owned);
    let size = matches.get_one::<u8>("batch-size").copied();
    let batch_size = size.map_or(MOST_IN_REQUEST, usize::from);
    let input = Input::read(matches)?.ok_or_else(|| Error::Usage("`--file` is required".into()))?;
    let count = input.prompts.len();
    if count > MOST_PROMPTS {
        return Err(Error::Operational(format!(
            "the file has {count} prompts, and a batch at most 10,000; divide it"
        )));
    }
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let state = State {
        version: VERSION,
        tenant: tenant.name().into(),
        tsg_id: tenant.tsg_id().into(),
        scanner: scanner_of(&tenant)?,
        profile: profile.into(),
        session_id,
        prompts: count,
        batch_size,
        input: input.digest.clone(),
        scan_ids: Vec::new(),
    };
    // Now, so that no request fails later only because of its size.
    refuse_too_large(&state, &input)?;
    run(program, matches, &tenant, Some(&input), true, || {
        Batch::create(state)
    })
}

fn resume(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires it.
    let item = text(matches, "item")?.unwrap_or_default();
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let batch = Batch::open(item)?;
    refuse_other_tenant(&batch.state, &tenant)?;
    let input = Input::read(matches)?;
    match &input {
        Some(input) if input.digest != batch.state.input => {
            return Err(Error::Operational(
                "this is not the file that the batch was started with, or it was changed since, so nothing was \
                 sent"
                    .into(),
            ));
        }
        None if batch.state.scan_ids.len() < batch.state.requests() => {
            return Err(Error::Usage(
                "some prompts of the batch were not sent yet, so it needs the same input again with `--file`"
                    .into(),
            ));
        }
        _ => {}
    }
    run(program, matches, &tenant, input.as_ref(), false, || {
        Ok(batch)
    })
}

/// What `--file` names.
struct Input {
    path: PathBuf,
    digest: String,
    prompts: Vec<String>,
}

impl Input {
    fn read(matches: &ArgMatches) -> Result<Option<Self>, Error> {
        let Some(path) = matches.get_one::<PathBuf>("file") else {
            return Ok(None);
        };
        let text = read_input(path)?;
        Ok(Some(Self {
            path: path.clone(),
            digest: digest(&text),
            prompts: prompts(&text, LONGEST)?,
        }))
    }
}

fn scanner_of(tenant: &Tenant) -> Result<String, Error> {
    Ok(tenant.scanner_endpoint()?.url().as_str().into())
}

/// The IDs of the scans mean something only for the tenant and the host that gave them.
fn refuse_other_tenant(state: &State, tenant: &Tenant) -> Result<(), Error> {
    if state.tenant != tenant.name() {
        return Err(Error::Operational(format!(
            "the batch belongs to another registered tenant, so nothing was sent; add `--tenant {}`",
            state.tenant
        )));
    }
    let own = [tenant.tsg_id(), &scanner_of(tenant)?];
    let kept = [&state.tsg_id, &state.scanner];
    for (index, what) in ["TSG ID", "scanner endpoint"].iter().enumerate() {
        if own[index] != kept[index] {
            return Err(Error::Operational(format!(
                "the registered tenant {} had another {what} when the batch was started, {}, so nothing was \
                 sent; the batch can only go on with that one",
                state.tenant, kept[index]
            )));
        }
    }
    Ok(())
}

/// What to know about an empty file where the results should go, before anybody deletes it.
fn about_empty(program: Program, is_new: bool) -> String {
    let mut hint = "it is empty, so either another scm is still to write its results there, or a run that was cut \
                    off left it; delete it only if no other scm is running"
        .to_owned();
    if is_new {
        hint.push_str(&format!(
            "; `start` sends every prompt, also those of a batch that was cut off, so go on with such a batch \
             with `{} <ID>`",
            program.spell(RESUME)
        ));
        let ids = batch_ids().unwrap_or_default();
        if !ids.is_empty() {
            hint.push_str(&format!("; on this machine there are: {}", ids.join(", ")));
        }
    }
    hint
}

/// Sends what is left, waits, writes the results and forgets the batch, which `begin` gets once all else is
/// ready.
fn run(
    program: Program,
    matches: &ArgMatches,
    tenant: &Tenant,
    input: Option<&Input>,
    is_new: bool,
    begin: impl FnOnce() -> Result<Batch, Error>,
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let limit = matches.get_one::<u32>("wait-timeout").copied();
    let limit = Duration::from_secs(limit.unwrap_or_default().into());
    let path = matches.get_one::<PathBuf>("to-file");
    let path = path.ok_or_else(|| Error::Usage("`--to-file` is required".into()))?;
    let mut finished = None;
    let ended = runtime::block_on(|session| async {
        let scanner = connection::scanner(program, tenant, session.clone())?;
        // Before anything is sent, so that a path that does not work costs nothing.
        let file = NewFile::for_data(path, "the results are only written to a file");
        let file = file.map_err(|error| match std::fs::symlink_metadata(path) {
            Ok(found) if found.is_file() && found.len() == 0 => {
                Error::Operational(format!("{error}; {}", about_empty(program, is_new)))
            }
            _ => error,
        })?;
        let mut run = Run {
            program,
            scanner,
            session,
            limit,
            output: &output,
            batch: begin()?,
            input,
            file,
        };
        match run.work().await {
            Ok(results) => {
                finished = Some((run, results));
                Ok(())
            }
            Err(why) => Err(run.give_up(&why)),
        }
    });
    let Some((run, mut results)) = finished else {
        ended?;
        return Err(Error::Operational("the command did not finish".into()));
    };
    if let Err(error) = ended {
        // A signal came just at the end.
        return Err(match error {
            Error::Interrupted(signal, _) => {
                let why = "the results were not written yet";
                Error::Interrupted(signal, Some(Box::new(run.give_up(why))))
            }
            other => other,
        });
    }
    conceal(&output, &mut results);
    let go_on = run.go_on();
    let Run { batch, file, .. } = run;
    let file = file
        .save_whole(&output::json(&Value::from(results.as_slice())))
        .map_err(|error| Error::Operational(format!("{error}; {go_on}")))?;

    let summary = summary(&batch, &results, &file);
    let folder = batch.path().to_owned();
    if let Err(error) = batch.remove() {
        output.status(&format!(
            "the results are written, but what scm kept of the batch cannot be removed: {error}; delete the \
             folder {} yourself",
            folder.display()
        ));
    }
    output.item(COLUMNS, &summary)?;
    let count = |key: &str| summary[key].as_u64().unwrap_or_default();
    match count("unclear") + count("not_known") {
        0 => Ok(()),
        open => Err(Error::Operational(format!(
            "{open} of {} prompts have no clear verdict, so do not take them as allowed; the file says which",
            results.len()
        ))),
    }
}

fn summary(batch: &Batch, results: &[Value], file: &Path) -> Value {
    let count = |verdict: &str| {
        let all = results.iter().filter(|entry| entry["verdict"] == verdict);
        all.count()
    };
    let not_known = results.iter().filter(|entry| entry["status"] == NOT_KNOWN);
    let not_known = not_known.count();
    json!({
        "id": batch.id,
        "profile": batch.state.profile,
        "prompts": results.len(),
        "allowed": count("allow"),
        "blocked": count("block"),
        "unclear": count("unclear") - not_known,
        "not_known": not_known,
        "results": file.to_string_lossy(),
    })
}

struct Run<'a> {
    program: Program,
    scanner: Scanner,
    session: Session,
    limit: Duration,
    output: &'a Output,
    batch: Batch,
    input: Option<&'a Input>,
    file: NewFile,
}

impl Run<'_> {
    /// Returns an entry for each prompt of the file. An error says why it stopped, and [`give_up`](Self::give_up)
    /// what to do then.
    async fn work(&mut self) -> Result<Vec<Value>, String> {
        let state = &self.batch.state;
        let left = state.requests() - state.scan_ids.len();
        if left > 0 {
            let first = state.scan_ids.len() * state.batch_size;
            self.output.status(&format!(
                "scan batch {}: prompts to send: {}, in requests: {left}; if this run is cut off, {}",
                self.batch.id,
                state.prompts - first,
                self.go_on()
            ));
        }
        self.send().await?;
        self.output.status(&format!(
            "everything is sent; waiting at most {} seconds for the scans to finish",
            self.limit.as_secs()
        ));
        self.wait().await
    }

    async fn send(&mut self) -> Result<(), String> {
        for request in self.batch.state.scan_ids.len()..self.batch.state.requests() {
            if self.session.is_cancelled() {
                return Err("it was stopped".into());
            }
            let which = which(&self.batch.state, request);
            let prompts = self.input.map(|input| input.prompts.as_slice());
            let body = body(&self.batch.state, prompts.unwrap_or_default(), request);
            let body = body.map_err(|error| error.to_string())?;

            self.batch.state.scan_ids.push(None);
            if let Err(error) = self.batch.save() {
                self.batch.state.scan_ids.pop();
                return Err(format!(
                    "the state of the batch cannot be saved, so scm did not send {which}: {error}"
                ));
            }
            let lost = |why: &str| {
                format!(
                    "{why}; nobody knows whether the scanner took {which}, and scm does not send that again"
                )
            };
            match self.scanner.async_scan(&body, None).await {
                Ok(receipt) if IdForm::Uuid.fits(&receipt.scan_id) => {
                    let id = receipt.scan_id;
                    self.batch.state.scan_ids[request] = Some(id.clone());
                    self.batch.save().map_err(|error| {
                        format!(
                            "{which} went out as scan {id}, but that cannot be saved, so the batch will call \
                             it not known: {error}"
                        )
                    })?;
                }
                Ok(_) => return Err(lost("the scanner answered without the ID of a scan")),
                Err(error) => {
                    let why = explain_scanner(self.program, &error);
                    if !is_refused(&error) {
                        return Err(lost(&why));
                    }
                    self.batch.state.scan_ids.pop();
                    if self.batch.save().is_err() {
                        // As it is on the disk.
                        self.batch.state.scan_ids.push(None);
                        return Err(format!(
                            "{why}; it did not take {which}, but that cannot be saved, so the batch will call \
                             it not known"
                        ));
                    }
                    return Err(format!("{why}; it did not take {which}"));
                }
            }
        }
        Ok(())
    }

    /// Asks for one scan after the other. Behind one that is not finished, the others most likely are not either.
    /// The limit does not end the reading of finished ones: `resume` reads all of them again, so a large batch
    /// would stop at the same place each time.
    async fn wait(&self) -> Result<Vec<Value>, String> {
        let state = &self.batch.state;
        let mut results = Vec::new();
        let mut request = 0;
        let mut last = String::new();
        let look = async || {
            while let Some(id) = state.scan_ids.get(request) {
                match id {
                    None => results.extend(state.rows(request).map(not_known)),
                    Some(id) => match self.ask(request, id).await? {
                        Ok(entries) => results.extend(entries),
                        Err(missing) => {
                            let missing = format!("scan {id}: {missing}");
                            if missing != last {
                                self.output.status(&missing);
                                last.clone_from(&missing);
                            }
                            return Ok(Look::NotYet(missing));
                        }
                    },
                }
                request += 1;
            }
            Ok(Look::Done(()))
        };
        let waited = until_done(&self.session, self.limit, look).await;
        waited.map_err(|error| error.to_string())?;
        Ok(results)
    }

    /// The entries for the prompts of one scan, or what is still missing.
    async fn ask(&self, request: usize, id: &String) -> Result<Result<Vec<Value>, String>, Error> {
        let failure = RefCell::new(None);
        let ask = async |ids: &[String]| {
            let answer = self.scanner.query_by_scan_ids(ids, None).await;
            if let Err(error) = &answer {
                let why = explain_scanner(self.program, error);
                failure.replace(Some((may_pass(error), why)));
            }
            answer
        };
        let found = results_from(self.program, std::slice::from_ref(id), ask).await;
        match (found, failure.take()) {
            (Ok(rows), _) => {
                let rows = rows.into_iter().flatten().collect();
                Ok(entries(&self.batch.state, request, id, rows))
            }
            (Err(_), Some((true, why))) => Ok(Err(format!("no usable answer yet, because {why}"))),
            (Err(_), Some((false, why))) => Err(Error::Operational(format!(
                "the results cannot be asked for: {why}"
            ))),
            // A row about another scan.
            (Err(error), None) => Ok(Err(error.to_string())),
        }
    }

    /// The error for a run that stops here. A batch of which nothing was sent is not worth keeping.
    fn give_up(self, why: &str) -> Error {
        let go_on = self.go_on();
        if !self.batch.state.scan_ids.is_empty() {
            return Error::Operational(format!("{why}; {go_on}"));
        }
        let folder = self.batch.path().to_owned();
        let left = match self.batch.remove() {
            Ok(()) => String::new(),
            Err(_) => format!("; the folder {} can be deleted", folder.display()),
        };
        Error::Operational(format!(
            "{why}; nothing was scanned, so there is nothing to resume{left}"
        ))
    }

    /// Names the exact command.
    fn go_on(&self) -> String {
        let state = &self.batch.state;
        let mut command = format!(
            "{} {} --tenant {}",
            self.program.spell(RESUME),
            self.batch.id,
            state.tenant
        );
        if let Some(input) = self.input
            && state.scan_ids.len() < state.requests()
        {
            command.push_str(&format!(" --file {}", quoted(&input.path)));
        }
        command.push_str(&format!(" --to-file {}", quoted(self.file.path())));
        format!("go on with `{command}`")
    }
}

/// The path as one word of a shell, for whatever folder that is in.
fn quoted(path: &Path) -> String {
    if path == Path::new("-") {
        return "-".into();
    }
    let path = std::path::absolute(path).ok();
    let path = path.as_deref().and_then(Path::to_str);
    let Some(path) = path.filter(|path| !path.contains(char::is_control)) else {
        return "<path>".into();
    };
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:@%,".contains(c);
    if path.chars().all(is_plain) {
        return path.into();
    }
    format!("'{}'", path.replace('\'', r"'\''"))
}

fn which(state: &State, request: usize) -> String {
    let rows = state.rows(request);
    if rows.start() == rows.end() {
        format!("prompt {}", rows.start())
    } else {
        format!("prompts {} to {}", rows.start(), rows.end())
    }
}

/// Each prompt goes with its number, which its result has too.
fn body(state: &State, prompts: &[String], request: usize) -> Result<Vec<AsyncScanObject>, Error> {
    let profile = profile_to_ask(&state.profile)?;
    let missing = || Error::Operational("a prompt of the batch is missing".into());
    let entry = |row: usize| {
        let prompt = prompts.get(row - 1).ok_or_else(missing)?;
        let content = Content::builder().prompt(prompt.as_str()).build()?;
        let mut scan = ScanRequest::builder()
            .ai_profile(profile.clone())
            .contents(vec![content.into_json()]);
        if let Some(session_id) = &state.session_id {
            scan = scan.session_id(Optional::Value(session_id.clone()));
        }
        let number = u32::try_from(row).map_err(|_| missing())?;
        let entry = AsyncScanObject::builder().req_id(number.into());
        Ok(entry.scan_req(scan.build()?).build()?)
    };
    state.rows(request).map(entry).collect()
}

fn refuse_too_large(state: &State, input: &Input) -> Result<(), Error> {
    for request in 0..state.requests() {
        let body = body(state, &input.prompts, request)?;
        let body = serde_json::to_vec(&body)
            .map_err(|_| Error::Operational("the prompts cannot be written as JSON".into()))?;
        if body.len() > SCAN_BYTES {
            return Err(Error::Operational(format!(
                "a request with {} would be too large, so nothing was sent; use a smaller `--batch-size`",
                which(state, request)
            )));
        }
    }
    Ok(())
}

/// Whether the scanner surely has not taken the request, so that it can be sent later. HTTP 408 does not say how
/// far it came.
fn is_refused(error: &SdkError) -> bool {
    let outcome = error.remote_outcome();
    matches!(outcome, RemoteOutcome::NotSent | RemoteOutcome::Rejected)
        && error.status() != Some(408)
}

/// Whether asking again later may help. The SDK cannot read an answer with an empty result, which a scan that is
/// not finished may have.
fn may_pass(error: &SdkError) -> bool {
    match error.status() {
        Some(408 | 429 | 500..=599) => true,
        Some(300..=499) => false,
        _ => matches!(
            error.kind(),
            ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Transport | ErrorKind::Deadline
        ),
    }
}

fn not_known(row: usize) -> Value {
    json!({
        "row": row, "scan_id": null, "status": NOT_KNOWN, "verdict": "unclear",
        "unclear_because": "the answer to its request was lost, so nobody knows whether it was scanned",
    })
}

/// An entry for each prompt of a scan, from the results of [`results_from`], or why it is not finished.
fn entries(
    state: &State,
    request: usize,
    id: &str,
    results: Vec<Value>,
) -> Result<Vec<Value>, String> {
    let mut of_prompts: Vec<(usize, Vec<Value>)> =
        state.rows(request).map(|row| (row, Vec::new())).collect();
    for mut result in results {
        let number = result["req_id"].as_f64();
        let is_its = |row: usize| u32::try_from(row).ok().map(f64::from) == number;
        let place = of_prompts.iter_mut().find(|(row, _)| is_its(*row));
        let (row, found) = place.ok_or("a result does not say which of the prompts it is about")?;
        if !is_final(&result) {
            return Err(format!("prompt {row} is not finished"));
        }
        if let Some(fields) = result.as_object_mut() {
            fields.remove("req_id");
        }
        result["row"] = (*row).into();
        if !found.contains(&result) {
            found.push(result);
        }
    }
    let unclear = |row: usize, status: &Value, why: &str| {
        json!({
            "row": row, "scan_id": id, "status": status, "verdict": "unclear", "unclear_because": why,
        })
    };
    let entry = |(row, mut found): (usize, Vec<Value>)| match (found.pop(), found.is_empty()) {
        (None, _) => Err(format!("prompt {row} has no result yet")),
        (Some(_), false) => Ok(unclear(
            row,
            &Value::Null,
            "the scanner sent more than one result for it",
        )),
        (Some(result), true) => Ok(match about_another(state, &result["result"]) {
            Some(why) => unclear(row, &result["status"], why),
            None => result,
        }),
    };
    of_prompts.into_iter().map(entry).collect()
}

/// Only these words are known for the end of a scan.
fn is_final(result: &Value) -> bool {
    let status = result["status"].as_str().unwrap_or_default();
    let is = |word: &str| status.eq_ignore_ascii_case(word);
    is("failed") || (is("complete") || is("completed")) && result["result"].is_object()
}

/// The scanner need not say what it was asked about, but it must not say something else.
fn about_another(state: &State, result: &Value) -> Option<&'static str> {
    let is_other = |field: &str, asked: &str, form: IdForm| {
        let own = result[field].as_str();
        own.is_some_and(|own| !form.is_same(own, asked))
    };
    let is_other_profile = if IdForm::Uuid.fits(&state.profile) {
        is_other("profile_id", &state.profile, IdForm::Uuid)
    } else {
        is_other("profile_name", &state.profile, IdForm::Any)
    };
    if is_other_profile {
        return Some("the result is about another profile");
    }
    let session_id = state.session_id.as_deref();
    session_id
        .is_some_and(|asked| is_other("session_id", asked, IdForm::Any))
        .then_some("the result is about another session")
}
