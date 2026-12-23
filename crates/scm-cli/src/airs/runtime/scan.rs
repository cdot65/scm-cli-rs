//! `scm airs runtime scan`: one prompt, response or both for the runtime scanner.
//!
//! People put this in front of a model. So a verdict is shown only if it is clear, and anything else is an
//! error with nothing on standard output. What is scanned is private: no message may have it.

use std::fs::File;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::scan::models::{AiProfile, ScanResponse};
use scm_sdk::airs::scan::{Content, SyncScanOptions};
use scm_sdk::data::Optional;
use scm_sdk::{ErrorKind, RemoteOutcome};

use super::applications::json;
use super::sessions::{hide, text};
use crate::cli::Globals;
use crate::connection;
use crate::error::{Error, explain};
use crate::output::{Column, Output};
use crate::resource::{IdForm, hide_suspects};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// The most that the scanner takes of a prompt or a response, in bytes.
pub(super) const LONGEST: usize = 2 * 1024 * 1024;

const NOTE: &str = "The verdict is `action`: `allow` or `block`. For both, the exit code is 0, because the scan \
                    worked. With `--fail-on-block` it is 1 for `block`. A scan that failed, or that has no \
                    clear verdict because a check failed or timed out, or because the answer does not say \
                    whether one did, always has exit code 1. Then standard output is empty, which tells it \
                    from a prompt that was blocked.\n\n\
                    In a script, give the prompt with `--prompt-file -` and not as an argument: a prompt that \
                    starts with `-` would be read as a flag, such as `--help`, whose exit code is 0. A file \
                    is sent as it is, with its last line ending.\n\n\
                    The scanner needs an API key or token of its own, which `tenant update` saves. `scm` does \
                    not repeat a scan. If the answer is lost, nobody knows whether it was done.";

/// Fields that have what was scanned or who wrote it. The answer has the masked texts in `data`.
pub(super) const PRIVATE: &[&str] = &[
    "code_prompt",
    "code_response",
    "contents",
    "context",
    "data",
    "prompt",
    "response",
    "user_id",
    "user_ip",
];

pub(super) fn command() -> Command {
    let value =
        |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
    let file = |name| value(name, "PATH").value_parser(value_parser!(PathBuf));
    Command::new("scan")
        .about("Scan one prompt, response or both with a security profile")
        .args([
            Arg::new("prompt").value_name("PROMPT").help(
                "Prompt to scan. Arguments are visible to other users of this machine: \
                 `--prompt-file` keeps it private",
            ),
            value("profile", "PROFILE").required(true).help(
                "Name or ID of the security profile to scan with; use the name, because the ID changes \
                 with every change of the profile",
            ),
            file("prompt-file")
                .conflicts_with("prompt")
                .help("Read the prompt from this file, or from standard input with `-`"),
            file("response-file")
                .help("Read the response of the model from this file, or from standard input with `-`"),
            value("session-id", "ID").help("Add the scan to the session with this ID, which can be any text"),
            Arg::new("fail-on-block")
                .long("fail-on-block")
                .action(ArgAction::SetTrue)
                .help("Exit with 1 if the scanner blocks what was scanned"),
        ])
        .after_help(NOTE)
}

pub(super) fn scan(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires it.
    let profile = text(matches, "profile")?.unwrap_or_default();
    let session_id = text(matches, "session-id")?;
    let mut content = Content::builder();
    let (prompt, response) = texts(matches)?;
    if let Some(prompt) = prompt {
        content = content.prompt(prompt);
    }
    if let Some(response) = response {
        content = content.response(response);
    }
    let content = content.build()?;
    let asked = profile_to_ask(profile)?;
    let mut options = SyncScanOptions::default();
    options.session_id = session_id.map(str::to_owned);

    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut answer = None;
    runtime::block_on(|session| async {
        let scanner = connection::scanner(program, &tenant, session)?;
        let result = scanner.sync_scan(&asked, &content, Some(&options)).await;
        answer = Some(result.map_err(|error| failed(program, &error))?);
        Ok(())
    })?;
    let answer = answer.ok_or_else(|| Error::Operational("the scan did not finish".into()))?;
    let is_blocked = is_blocked(&answer, profile, session_id)?;

    let output = Output::new(&globals);
    let mut answer = json(answer)?;
    if hide(&mut answer, &[PRIVATE]) {
        output.status(
            "the answer has text that was scanned, which is hidden because it may be private",
        );
    }
    output.item(
        &[
            Column::new("Action", "/action"),
            Column::new("Category", "/category"),
            Column::new("Found in prompt", "/prompt_detected"),
            Column::new("Found in response", "/response_detected"),
            Column::new("Profile", "/profile_name"),
            Column::new("Session ID", "/session_id"),
            Column::new("Scan ID", "/scan_id"),
            Column::new("Report ID", "/report_id"),
        ],
        &hide_suspects(&answer),
    )?;
    if is_blocked && matches.get_flag("fail-on-block") {
        return Err(Error::Operational(
            "the scanner blocked what was scanned".into(),
        ));
    }
    Ok(())
}

/// The profile as a request names it: by its ID if it looks like one.
pub(super) fn profile_to_ask(profile: &str) -> Result<AiProfile, Error> {
    let asked = if IdForm::Uuid.fits(profile) {
        AiProfile::builder().profile_id(Optional::Value(profile.into()))
    } else {
        AiProfile::builder().profile_name(Optional::Value(profile.into()))
    };
    Ok(asked.build()?)
}

/// Whether the scanner blocked it. Fails unless the answer clearly says one or the other.
pub(super) fn is_blocked(
    answer: &ScanResponse,
    profile: &str,
    session_id: Option<&str>,
) -> Result<bool, Error> {
    // The service need not say what it was asked about, but it must not say something else.
    let is_other = |own: &Optional<String>, asked: &str, form: IdForm| match own {
        Optional::Value(own) => !form.is_same(own, asked),
        Optional::Unset => false,
    };
    let is_other_profile = if IdForm::Uuid.fits(profile) {
        is_other(&answer.profile_id, profile, IdForm::Uuid)
    } else {
        is_other(&answer.profile_name, profile, IdForm::Any)
    };
    let mut problems = problems(answer);
    if is_other_profile {
        problems.push("the answer is about another profile");
    }
    if session_id.is_some_and(|asked| is_other(&answer.session_id, asked, IdForm::Any)) {
        problems.push("the answer is about another session");
    }
    if problems.is_empty() {
        return Ok(answer.action == BLOCK);
    }
    let mut message = format!(
        "the scan has no clear verdict, so do not take it as allowed: {}",
        problems.join(", ")
    );
    // Another text could be anything.
    if IdForm::Uuid.fits(&answer.scan_id) {
        message.push_str(&format!("; the ID of the scan is {}", answer.scan_id));
    }
    Err(Error::Operational(message))
}

/// The two actions that `scm` knows.
pub(super) const ALLOW: &str = "allow";
pub(super) const BLOCK: &str = "block";

/// Why the verdict is not clear. If there is no reason, the action is [`ALLOW`] or [`BLOCK`]. A flag that the
/// scanner did not send says nothing: it is not `false`.
pub(super) fn problems(answer: &ScanResponse) -> Vec<&'static str> {
    let is_category = |name: &str| answer.category.trim().eq_ignore_ascii_case(name);
    let is_true = |flag: &Optional<bool>| *flag == Optional::Value(true);
    let problems = [
        (
            is_true(&answer.error) || is_category("error"),
            "a check had an error",
        ),
        (
            is_true(&answer.timeout) || is_category("timeout"),
            "a check timed out",
        ),
        (
            matches!(&answer.errors, Optional::Value(errors) if !errors.is_empty()),
            "a part of the checks did not finish",
        ),
        (
            ![ALLOW, BLOCK].contains(&answer.action.as_str()),
            "it has an action that scm does not know",
        ),
        (
            answer.timeout.is_unset(),
            "the scanner did not send `timeout`",
        ),
        (answer.error.is_unset(), "the scanner did not send `error`"),
        (
            answer.errors.is_unset(),
            "the scanner did not send `errors`",
        ),
    ];
    let problems = problems.iter().filter(|(is_so, _)| *is_so);
    problems.map(|(_, what)| *what).collect()
}

pub(super) fn failed(program: Program, error: &scm_sdk::Error) -> Error {
    let mut message = format!("the scan failed: {}", explain_scanner(program, error));
    if error.remote_outcome() == RemoteOutcome::Unknown {
        message.push_str("; nobody knows whether it was scanned, and scm does not repeat it");
    }
    Error::Operational(message)
}

/// As [`explain`], for a request to the scanner.
pub(super) fn explain_scanner(program: Program, error: &scm_sdk::Error) -> String {
    match (error.kind(), error.status()) {
        // The scanner answers with 403 to a key that it does not know.
        (ErrorKind::Http, Some(status @ (401 | 403))) => format!(
            "the scanner did not accept the scanner API key or token of the tenant (HTTP {status}); \
             `{}` changes them",
            program.spell("tenant update")
        ),
        _ => explain(error),
    }
}

/// The prompt and the response, of which there is at least one. What was typed is never repeated.
fn texts(matches: &ArgMatches) -> Result<(Option<String>, Option<String>), Error> {
    let usage = |message: &str| Err(Error::Usage(message.into()));
    let typed = matches.get_one::<String>("prompt");
    let file = |name| matches.get_one::<PathBuf>(name).map(PathBuf::as_path);
    let files = [file("prompt-file"), file("response-file")];
    if typed.is_none() && files == [None, None] {
        return usage(
            "there is nothing to scan; give a prompt, `--prompt-file` or `--response-file`, with `-` as \
             the path for standard input",
        );
    }
    if files == [Some(Path::new("-")); 2] {
        return usage("only one of `--prompt-file` and `--response-file` can read standard input");
    }
    if let Some(typed) = typed {
        if typed == "-" {
            return usage("`-` is no prompt; `--prompt-file -` reads it from standard input");
        }
        if typed.trim().is_empty() {
            return usage("the prompt is blank");
        }
    }
    let read = |flag, path: Option<&Path>| path.map(|path| read(flag, path)).transpose();
    let prompt = read("--prompt-file", files[0])?;
    Ok((
        prompt.or_else(|| typed.cloned()),
        read("--response-file", files[1])?,
    ))
}

/// The whole text, as it is. An error does not name the path, which may be the prompt itself.
pub(in crate::airs) fn read(flag: &str, path: &Path) -> Result<String, Error> {
    let refuse = |why: &str| Error::Operational(format!("the text for `{flag}` {why}"));
    let mut bytes = Vec::new();
    let limit = LONGEST as u64 + 1;
    let result = if path == Path::new("-") {
        let stdin = io::stdin();
        if stdin.is_terminal() {
            return Err(refuse(
                "cannot be typed on a terminal; send it through a pipe, or name a file",
            ));
        }
        stdin.lock().take(limit).read_to_end(&mut bytes)
    } else {
        File::open(path).and_then(|file| file.take(limit).read_to_end(&mut bytes))
    };
    result.map_err(|error| refuse(&format!("cannot be read: {error}")))?;
    if bytes.len() > LONGEST {
        return Err(refuse("is longer than 2 MiB, the most that scm sends"));
    }
    let text = String::from_utf8(bytes).map_err(|_| refuse("is not valid UTF-8"))?;
    if text.trim().is_empty() {
        return Err(refuse("is blank"));
    }
    Ok(text)
}
