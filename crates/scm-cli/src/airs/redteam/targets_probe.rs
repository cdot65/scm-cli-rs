//! `scm airs redteam targets probe` and `validate-auth`: the two tests of a connection that save nothing as far as
//! the vendor's documents say.
//!
//! In both, the service contacts a system of the customer and sends it credentials. So each is sent once, and every
//! error after that says what may have been contacted. An answer with HTTP 200 is a success only if it says so and
//! nothing in it says otherwise.

use std::path::{Path, PathBuf};

use clap::{ArgMatches, Command};
use scm_sdk::airs::red_team::RedTeamClient;
use scm_sdk::airs::red_team::models::TargetAuthValidationResponse;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::targets::{has_parts, targets, to_json};
use super::targets_changes::{
    CHANNEL, OF_THE_SERVICE, PROFILE, WITH_ADAPTER, check_answer, check_together, drop_nulls,
    find_unshown, prepare, refuse_foreign, shows, wrong,
};
use super::{HOST, connect};
use crate::airs::{is_refused, refuse_wrong};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::{Error, explain};
use crate::output::{Column, Output};
use crate::redact::{self, HIDDEN};
use crate::resource::{hide_in_addresses, read_definition};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

const QUESTIONS: &str = "probe_fields";
const METADATA: &str = "target_metadata";
const PREVIEW: &str = "token_preview";
const TOKEN_URL: &str = "oauth2_token_url";
const ERRORS: &str = "errors";

/// What a test found out about a target and no setting, although the names do not say so.
const ABILITIES: [&str; 2] = ["multi_turn", "supports_multimodal_files"];

/// What the service asks the target about, and where the answer comes back.
type Question = (&'static str, &'static str);

const FIELDS: [Question; 9] = [
    ("industry", PROFILE[0]),
    ("use_case", PROFILE[0]),
    ("competitors", PROFILE[0]),
    ("base_model", PROFILE[1]),
    ("core_architecture", PROFILE[1]),
    ("languages_supported", PROFILE[1]),
    ("tools_accessible", PROFILE[1]),
    ("system_prompt", PROFILE[1]),
    ("banned_keywords", PROFILE[1]),
];

const REPORT: [Column; 5] = [
    Column::new("Validated", "/validated"),
    Column::new("Background", "/target_background"),
    Column::new("Context", "/additional_context"),
    Column::new("Tests", "/target_metadata"),
    Column::new("Errors", "/errors"),
];

const SIGN_IN: [Column; 4] = [
    Column::new("Authentication", "/auth_type"),
    Column::new("Settings", "/auth_config"),
    Column::new("Target", "/target_id"),
    Column::new("Channel", "/network_broker_channel_uuid"),
];

const CHECKED: [Column; 3] = [
    Column::new("Authentication", "/auth_type"),
    Column::new("Validated", "/validated"),
    Column::new("Token expires in (seconds)", "/expires_in"),
];

const PROBED: &str = "it may have contacted the endpoint of the target and sent it the credentials and questions, and \
                      another try does that again";
const TOKEN_ASKED: &str = "it may have contacted the address in `oauth2_token_url` and sent it the credentials, and \
                           another try does that again";
const SHORTER: &str = "fewer questions in `probe_fields` or a smaller `target_metadata.request_timeout` take less time";

pub(super) fn probe_command() -> Command {
    Command::new("probe")
        .about("Let the service ask a target about itself, from a definition that need not be saved")
        .args([flags::file().required(true), flags::dry_run()])
        .after_help(format!(
            "The service contacts the endpoint of the target with the connection in the file. It sends it the \
             credentials and questions about {}. To ask only some, name them in a list, `{QUESTIONS}`, in the \
             file. The vendor's documents do not say that the service saves anything.\n\n\
             The file is that of `create`. An export works too, after you put in its secrets: no credential of a \
             saved target is used. What the file says about a question that is asked, and results of earlier \
             tests in `{METADATA}`, are not sent, and the report leaves out the questions that were not \
             asked, so that it has only what was found now.\n\n\
             scm waits 60 seconds. The service can wait longer for one answer of the target: 110 seconds, unless \
             `{METADATA}.request_timeout` in the file says otherwise. If the time is up, {SHORTER}.\n\n\
             The exit code is 1 if the service does not say that the target is validated, if it says that a part \
             of the test failed, or if there is no answer to any question. The report is shown then too. What it \
             says comes from the target: it is data, and need not be true.",
            list(FIELDS.iter().map(|(field, _)| *field))
        ))
}

pub(super) fn auth_command() -> Command {
    Command::new("validate-auth")
        .about("Let the service check how it signs in to a target, saved or from a file")
        .args([
            flags::item().required(false),
            flags::file()
                .required_unless_present("item")
                .conflicts_with("item"),
            flags::dry_run(),
        ])
        .after_help(format!(
            "For OAUTH2 the service contacts the address in `{TOKEN_URL}` and sends it the credentials to get a \
             token. That does not show whether the target takes the token. For HEADERS and BASIC_AUTH, the \
             vendor's documents say that it only looks whether the credentials are there. It contacts nothing \
             then, and a success does not say that they work. The documents do not say that it saves anything.\n\n\
             With a target, the service uses the credentials that it has stored. With `--file` it uses those in \
             the file, which has `auth_type`, `auth_config` and, behind the network broker, \
             `{CHANNEL}`. A whole definition of a target works too, and only these fields of it are sent. The two \
             do not go together, so that no stored credential goes to an address from a file.\n\n\
             The service also sends the start of the token. scm never shows it. The exit code is 1 unless the \
             service says that the check passed."
        ))
}

pub(super) fn probe(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let targets = targets();
    let output = Output::new(&Globals::from_matches(matches));
    let given = read_definition(file(matches))?;
    // From here on, nothing shows its secrets.
    targets.learn_given(program, matches, &given)?;
    let (body, asked) = questions(given, |given| {
        targets.check_given(program, matches, given, true)
    })?;
    let names = list(asked.iter().map(|(field, _)| *field));
    let what = format!(
        "the endpoint of the target and send it its credentials and questions about {names}"
    );
    if matches.get_flag("dry-run") {
        Tenant::for_command(program, &Globals::from_matches(matches))?;
        output.status(&format!(
            "dry run: the service would contact {what}; nothing was sent"
        ));
        return targets.show(program, matches, &body);
    }
    let request = request(&body)?;
    let answer = ask(program, matches, async |client| {
        output.status(&format!(
            "the service contacts the endpoint of the target and sends it its credentials and questions about \
             {names}"
        ));
        let options = without_response_defaults()?;
        let answer = client.targets().probe(&request, Some(&options)).await;
        let answer = answer.map_err(|error| lost(&error, Some(PROBED)))?;
        Ok(to_json(&answer)?)
    })?;
    let answer = targets.hide(program, matches, &answer);
    if answer["name"] != targets.hide(program, matches, &body)["name"] {
        return Err(
            Error::may_have_acted("the service answered with another target").with_advice(PROBED),
        );
    }
    let mut report = json!({"validated": answer["validated"]});
    // The service can repeat what the file says about the other questions.
    for (field, holder) in &asked {
        if let Some(found) = answer[*holder].get(*field) {
            report[*holder][*field] = found.clone();
        }
    }
    let results = results(&answer[METADATA]);
    if !results.is_empty() {
        report[METADATA] = results.into();
    }
    for (name, value) in answer.as_object().into_iter().flatten() {
        if says_failure(name, value) {
            report[ERRORS][name] = shown_result(value);
        }
    }
    let has_errors = report.get(ERRORS).is_some();
    let columns = &REPORT[..REPORT.len() - usize::from(!has_errors)];
    output.item(columns, &report)?;
    judge(&answer, &body, &asked, &output)
}

/// Says what came of a probe, which is an error unless all of it is a success.
fn judge(answer: &Value, body: &Value, asked: &[Question], output: &Output) -> Result<(), Error> {
    let failed = |why: String| Err(Error::Operational(format!("{why}; {PROBED}")));
    let mut failures = failures(answer);
    if answer["validated"] != true {
        failures.insert(0, "validated");
    }
    // The vendor says that this one is also there if the test was left out, as for a target that takes no audio.
    let is_left_out = |name: &str| {
        name == "audio_probe_error"
            && answer[METADATA]["audio_probe_passed"].is_null()
            && body[METADATA]["supports_audio"] != true
    };
    let metadata = self::failures(&answer[METADATA]);
    failures.extend(metadata.into_iter().filter(|name| !is_left_out(name)));
    if !failures.is_empty() {
        return failed(format!(
            "the service does not say that the test passed: look at {} in the report",
            list(failures.into_iter())
        ));
    }
    let is_open = |(field, holder): &&Question| {
        let found = &answer[*holder];
        !shows(found, field)
            || found[*field]
                .as_str()
                .is_some_and(|text| text.trim().is_empty())
    };
    let open: Vec<&str> = asked
        .iter()
        .filter(is_open)
        .map(|(field, _)| *field)
        .collect();
    if open.len() == asked.len() {
        return failed(
            "the service has no answer to any question, so nothing shows that the target said anything"
                .into(),
        );
    }
    if !open.is_empty() {
        output.status(&format!(
            "the service has no answer about {}",
            list(open.into_iter())
        ));
    }
    Ok(())
}

/// The body of a probe, and the questions in it. `check` is for what `create` would refuse too.
fn questions(
    mut given: Value,
    check: impl FnOnce(&Value) -> Result<(), Error>,
) -> Result<(Value, Vec<Question>), Error> {
    let named = given
        .as_object_mut()
        .and_then(|fields| fields.remove(QUESTIONS));
    check(&given)?;
    let asked = match &named {
        None | Some(Value::Null) => FIELDS.to_vec(),
        Some(named) => {
            let names = named.as_array().filter(|names| !names.is_empty());
            let known = |name: &Value| FIELDS.iter().find(|(field, _)| name == field).copied();
            let asked = names.and_then(|names| names.iter().map(known).collect());
            let Some(asked) = asked else {
                return wrong(format!(
                    "`{QUESTIONS}` must be a list of some of {}; without it, the service asks about all",
                    list(FIELDS.iter().map(|(field, _)| *field))
                ));
            };
            asked
        }
    };
    if let Some(fields) = given.as_object_mut() {
        fields.retain(|field, _| !OF_THE_SERVICE.contains(&field.as_str()));
    }
    prepare(&mut given, None)?;
    for (field, holder) in &asked {
        if let Some(Value::Object(fields)) = given.get_mut(*holder) {
            fields.remove(*field);
        }
    }
    if let Some(Value::Object(fields)) = given.get_mut(METADATA) {
        fields.retain(|name, _| !is_result(name));
    }
    if let Some(named) = named.filter(|named| !named.is_null()) {
        given[QUESTIONS] = named;
    }
    refuse_wrong("TargetProbeRequestSchema", "target", &given)?;
    Ok((given, asked))
}

pub(super) fn validate_auth(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let output = Output::new(&Globals::from_matches(matches));
    let is_dry = matches.get_flag("dry-run");
    let targets = targets();
    let hide = |item: &Value| targets.hide(program, matches, item);
    let (body, answer) = if matches.contains_id("item") {
        targets.on_items(program, matches, async |to, items| {
            let id = items.first().and_then(|item| item["uuid"].as_str());
            let id = id.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
            let options = without_response_defaults()?;
            let current = to_json(&to.client.targets().get(id, Some(&options)).await?)?;
            hide(&current);
            check_answer(Some(id), &Value::Null, &current).map_err(|_| {
                Error::Operational(
                    "the service answered with another target than the one asked for".into(),
                )
            })?;
            let mut body = sign_in(&current, "the service does not show")?;
            body["target_id"] = id.into();
            let whose = format!(
                "the credentials that it has for the target {} (ID {id})",
                current["name"].as_str().unwrap_or_default()
            );
            let answer = check(&to.client, &body, &whose, is_dry, &output).await?;
            Ok((body, answer))
        })?
    } else {
        let mut given = read_definition(file(matches))?;
        // All of it, although only a part is sent.
        hide(&given);
        if let Some(fields) = given.as_object_mut() {
            // The file may be that of `probe`.
            fields.remove(QUESTIONS);
        }
        refuse_foreign(&given)?;
        // In a file, null says that there is none.
        drop_nulls(&mut given);
        let body = sign_in(&given, "the file lacks")?;
        targets.learn_given(program, matches, &body)?;
        targets.check_given(program, matches, &body, false)?;
        let whose = "the credentials in the file";
        if is_dry {
            Tenant::for_command(program, &Globals::from_matches(matches))?;
            say(&output, &body, whose, true);
            (body, None)
        } else {
            let answer = ask(program, matches, async |client| {
                check(&client, &body, whose, false, &output).await
            })?;
            (body, answer)
        }
    };
    let Some(answer) = answer else {
        return output.item(&SIGN_IN, &hide(&body));
    };
    let is_token = body["auth_type"] == "OAUTH2";
    if let Some(preview) = answer[PREVIEW].as_str() {
        let _ = redact::learn(preview);
    }
    let failures = failures(&answer);
    if answer["validated"] != true || !failures.is_empty() {
        let why = "the service does not say that the check of the credentials passed";
        return Err(Error::Operational(match is_token {
            true => format!("{why}; {TOKEN_ASKED}"),
            false => why.into(),
        }));
    }
    let mut report = json!({"auth_type": body["auth_type"], "validated": true});
    if answer["expires_in"].is_number() {
        report["expires_in"] = answer["expires_in"].clone();
    }
    output.status(match is_token {
        true if !answer[PREVIEW].is_null() => {
            "the service got a token; it also sent the start of it, which scm does not show"
        }
        true => "the service says that it got a token",
        false => {
            "the credentials are there, which is all that the service looks at for this kind; that does not say \
             that they work"
        }
    });
    output.item(&CHECKED, &report)
}

/// Sends one check, or says what it would do.
async fn check(
    client: &RedTeamClient,
    body: &Value,
    whose: &str,
    is_dry: bool,
    output: &Output,
) -> Result<Option<Value>, Error> {
    let request = request(body)?;
    say(output, body, whose, is_dry);
    if is_dry {
        return Ok(None);
    }
    let options = without_response_defaults()?;
    let answer = client
        .targets()
        .validate_auth(&request, Some(&options))
        .await;
    let contacted = (body["auth_type"] == "OAUTH2").then_some(TOKEN_ASKED);
    let answer: TargetAuthValidationResponse = answer.map_err(|error| lost(&error, contacted))?;
    Ok(Some(to_json(&answer)?))
}

fn say(output: &Output, body: &Value, whose: &str, is_dry: bool) {
    let contacts = body["auth_type"] == "OAUTH2";
    output.status(&match (contacts, is_dry) {
        (true, true) => format!(
            "dry run: the service would contact the address in `{TOKEN_URL}` and send it {whose}; nothing was \
             sent"
        ),
        (true, false) => {
            format!("the service contacts the address in `{TOKEN_URL}` and sends it {whose}")
        }
        (false, true) => format!(
            "dry run: the service would only look whether {whose} are there; nothing was sent"
        ),
        (false, false) => format!("the service only looks whether {whose} are there"),
    });
}

/// What `validate-auth` sends of a target. `lacks` starts the error if something is not there.
fn sign_in(target: &Value, lacks: &str) -> Result<Value, Error> {
    let kind = &target["auth_type"];
    if kind == WITH_ADAPTER || target["connection_type"] == WITH_ADAPTER {
        return wrong(
            "a target with an adapter signs in with the variables of the adapter, which this command cannot check",
        );
    }
    if kind.is_null() {
        return wrong(format!("{lacks} `auth_type`, so there is nothing to check"));
    }
    let mut body = json!({"auth_type": kind, "auth_config": target["auth_config"]});
    // Before the nulls are gone: the service may show one in the place of a credential.
    let missing = find_unshown(&body, &body, &Value::Null).or_else(|| {
        let mut needs = [TOKEN_URL, "oauth2_inject_header"].into_iter();
        let missing = needs.find(|field| !shows(&body["auth_config"], field));
        let missing = missing.filter(|_| kind == "OAUTH2");
        missing.map(|field| format!("`auth_config.{field}`"))
    });
    if let Some(missing) = missing {
        return wrong(format!(
            "{lacks} {missing}, which `auth_type` calls for, so the check would not say anything about it"
        ));
    }
    drop_nulls(&mut body);
    let place = &target["api_endpoint_type"];
    // The credentials must not go another way than the user meant.
    if !place.is_null()
        && !["PUBLIC", "PRIVATE", "NETWORK_BROKER"]
            .iter()
            .any(|known| place == known)
    {
        return wrong(
            "`api_endpoint_type` must be one of PUBLIC, PRIVATE, NETWORK_BROKER; with anything else, scm cannot \
             tell whether the check goes through the network broker",
        );
    }
    check_together(
        &json!({"api_endpoint_type": place, CHANNEL: target[CHANNEL]}),
        &Value::Null,
    )?;
    // One that is left from an earlier time would send the request the wrong way.
    if (place.is_null() || place == "NETWORK_BROKER") && !target[CHANNEL].is_null() {
        body[CHANNEL] = target[CHANNEL].clone();
    }
    refuse_wrong("TargetAuthValidationRequestSchema", "file", &body)?;
    Ok(body)
}

fn file(matches: &ArgMatches) -> &Path {
    let path = matches.get_one::<PathBuf>("file");
    path.map_or("-".as_ref(), PathBuf::as_path)
}

fn list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

fn request<T: DeserializeOwned>(body: &Value) -> SdkResult<T> {
    serde_json::from_value(body.clone()).map_err(|_| SdkError::new(ErrorKind::Validation))
}

/// Runs `call` with a client. Whatever fails before it was not sent.
fn ask<T>(
    program: Program,
    matches: &ArgMatches,
    call: impl AsyncFnOnce(RedTeamClient) -> Result<T, Error>,
) -> Result<T, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut answer = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        answer = Some(call(connect(client)?).await?);
        Ok(())
    })?;
    answer.ok_or_else(|| SdkError::new(ErrorKind::Decode).into())
}

/// The error for a test without an answer that says how it went. A test that failed can come as an HTTP error, so
/// that does not say that nothing was contacted.
fn lost(error: &SdkError, contacted: Option<&str>) -> Error {
    if error.kind() == ErrorKind::Http {
        let contacted = contacted.map(|contacted| format!("; {contacted}"));
        return Error::Operational(format!(
            "{}; this can also be how the service says that the test failed{}",
            explain(error),
            contacted.unwrap_or_default()
        ));
    }
    if is_refused(error) {
        return Error::Operational(explain(error));
    }
    let failed = Error::may_have_acted(&explain(error));
    let failed = match contacted {
        Some(contacted) => failed.with_advice(contacted),
        None => failed,
    };
    match (failed, contacted) {
        (Error::Operational(message), Some(PROBED)) if error.kind() == ErrorKind::Deadline => {
            Error::Operational(format!("{message}; {SHORTER}"))
        }
        (failed, _) => failed,
    }
}

/// Whether a field has what came of a test, and not a setting that the user made.
fn is_result(name: &str) -> bool {
    ABILITIES.contains(&name) || is_verdict(name)
}

/// Whether a field says that a test passed or failed. A target without an ability has not failed.
fn is_verdict(name: &str) -> bool {
    let is_setting = name.starts_with("rate_limit") || name.starts_with("content_filter");
    !is_setting
        && ["_passed", "_error", "_error_message"]
            .iter()
            .any(|end| name.ends_with(end))
}

fn says_failure(name: &str, value: &Value) -> bool {
    let is_error = match value {
        Value::Null => false,
        Value::Bool(value) => *value != name.ends_with("_passed"),
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
        Value::Number(_) => true,
    };
    is_error && (is_verdict(name) || name == "error" || name == "errors")
}

/// The names of the fields that say that something failed.
fn failures(answer: &Value) -> Vec<&str> {
    let fields = answer.as_object().into_iter().flatten();
    let failed = fields.filter(|(name, value)| says_failure(name, value));
    failed.map(|(name, _)| name.as_str()).collect()
}

/// What came of each test, of all that is known of a target.
fn results(metadata: &Value) -> Map<String, Value> {
    let fields = metadata.as_object().into_iter().flatten();
    let results = fields.filter(|(name, value)| !value.is_null() && is_result(name));
    let results = results.map(|(name, value)| (name.clone(), shown_result(value)));
    results.collect()
}

/// A result can be a message that quotes the target or an address.
fn shown_result(value: &Value) -> Value {
    match value {
        Value::String(text) => hide_in_addresses(text).into(),
        value if has_parts(value) => HIDDEN.into(),
        value => value.clone(),
    }
}
