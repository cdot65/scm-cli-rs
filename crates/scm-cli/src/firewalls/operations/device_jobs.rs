//! `operations device jobs`: the jobs that questions to firewalls start, and the waiting for one. They are no
//! configuration jobs: they have another path, other words and an ID of their own, and no API lists them.

use std::mem;
use std::time::{Duration, Instant};

use clap::{ArgMatches, Command};
use scm_sdk::strata::operations::DeviceOperationsClient;
use scm_sdk::strata::operations::models::device_operations::DeviceJobStatusModel;
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult, Session};
use serde_json::Value;

use super::{is_serial, text};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, explain};
use crate::output::{Column, Format, Output, show_with_rows};
use crate::resource::{Area, hide_suspects};
use crate::shared::{Follower, calls::Shown, is_word, said};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::wait::{Look, may_pass, until_done};
use crate::{flags, runtime};

/// The `state` of a job, and of the answer of one firewall in it, that has ended well.
const COMPLETE: &str = "complete";
/// Each `state` of one that has ended and failed. The vendor's specification has `failed`. A real job had `fail`, and so
/// had the answer of its firewall.
const FAILED: [&str; 2] = ["failed", "fail"];

/// The most bytes in the answers of the firewalls. Nobody knows how large they can be.
const LARGEST: usize = 64 * 1024 * 1024;

const NOTE: &str = "\
A question to firewalls starts a job, which changes nothing on a firewall. Its ID comes with the message of the \
question. No API lists these jobs, and `firewalls jobs` has other ones, the configuration jobs.\n\n\
The jobs of some questions were tried with a real firewall, each waited for by the question itself.";

pub(super) fn area() -> Area {
    let item = "The item is the ID of the job, which has no name.";
    Area::new("jobs", "Device jobs, which questions to firewalls start")
        .help_note(NOTE)
        .hand_written(
            Command::new("get")
                .about("Show one device job and what the firewalls answered so far")
                .arg(flags::item())
                .after_help(format!(
                    "{item} What a firewall answered is whole only in `--output json`. The exit code says nothing \
                     about the job: read `state`, also that of each firewall.\n\n{NOTE}"
                )),
            get,
        )
        .hand_written(
            Command::new("wait")
                .about("Wait until one device job has ended, and show it")
                .args([flags::item(), flags::wait_timeout()])
                .after_help(format!(
                    "{item} The exit code is 0 only if the job and the answer of every firewall that was asked are \
                     complete. What a firewall answered is whole only in `--output json`.\n\n{NOTE}"
                )),
            wait,
        )
}

/// A client for answers that can be larger than others, and its session, which it does not show itself.
pub(super) fn connect(connection: &Connection) -> Result<(DeviceOperationsClient, Session), Error> {
    let client = connection.client_for_answers_of(Service::Strata, LARGEST)?;
    let session = client.session();
    Ok((DeviceOperationsClient::new(client)?, session))
}

/// Whether a text can be the ID of a job in a path and in a command that somebody types.
pub(super) fn is_id(text: &str) -> bool {
    is_word(text) && !text.starts_with('-')
}

/// The command that waits for the job.
pub(super) fn go_on(follower: &Follower<'_>, id: &str) -> String {
    follower.spell(&format!("operations device jobs wait {id}"))
}

fn get(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let id = typed_id(matches)?;
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let follower = Follower {
        program,
        domain: "firewalls",
        tenant: &tenant,
        output: &Output::new(&globals),
        is_new: false,
    };
    let mut shown = Value::Null;
    runtime::block_on(|session| async {
        let (client, _) = connect(&Connection::new(&tenant, session)?)?;
        shown = to_value(find(&client, id).await?)?;
        Ok(())
    })?;
    show(&follower, matches, &shown)
}

fn wait(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let id = typed_id(matches)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let follower = Follower {
        program,
        domain: "firewalls",
        tenant: &tenant,
        output: &output,
        is_new: false,
    };
    let limit = matches.get_one::<u32>("wait-timeout").copied();
    let limit = Duration::from_secs(limit.unwrap_or_default().into());
    let mut shown = Value::Null;
    runtime::block_on(|session| async {
        let (client, session) = connect(&Connection::new(&tenant, session)?)?;
        let start = Instant::now();
        // From the service: an error never has what was typed.
        let id = find_new(&output, &client, &session, id, limit)
            .await?
            .job_id;
        // Whole seconds, because a message says how many there were.
        let limit = limit.saturating_sub(Duration::from_secs(start.elapsed().as_secs()));
        output.status(&format!(
            "waiting; to do it again, use `{}`",
            go_on(&follower, &id)
        ));
        shown = follow(&follower, &client, &session, &id, limit, None).await?;
        Ok(())
    })?;
    show(&follower, matches, &shown)
}

fn typed_id(matches: &ArgMatches) -> Result<&str, Error> {
    let id = text(matches, "item");
    if is_id(id) {
        return Ok(id);
    }
    Err(Error::Usage(
        "the item must be the ID of a device job, which is a single word".into(),
    ))
}

async fn find(client: &DeviceOperationsClient, id: &str) -> Result<DeviceJobStatusModel, Error> {
    found(client.get_job_status(id, None).await, id)
}

/// Finds a job that may have started just now, within `limit`. An answer that cannot be read may only mean that.
/// No message has the ID, which nobody but the user has said so far.
async fn find_new(
    output: &Output,
    client: &DeviceOperationsClient,
    session: &Session,
    id: &str,
    limit: Duration,
) -> Result<DeviceJobStatusModel, Error> {
    let mut is_first = true;
    let mut last = String::new();
    let look = async || match client.get_job_status(id, None).await {
        Err(error) if error.kind() == ErrorKind::Decode && may_pass(&error) => {
            let missing = format!(
                "no usable answer for the device job, because {}",
                explain(&error)
            );
            if mem::take(&mut is_first) {
                output.status("the device job may not be ready yet");
            } else if last != missing {
                output.status(&missing);
                last.clone_from(&missing);
            }
            Ok(Look::NotYet(missing))
        }
        answer => Ok(Look::Done(found(answer, id))),
    };
    match until_done(session, limit, look).await {
        Ok(found) => found,
        Err(Error::Operational(why)) => Err(Error::Operational(format!(
            "{why}; the job may still go on: run the same command again to wait for it"
        ))),
        Err(other) => Err(other),
    }
}

fn found(answer: SdkResult<DeviceJobStatusModel>, id: &str) -> Result<DeviceJobStatusModel, Error> {
    match answer {
        Ok(job) => the_same(job, id),
        Err(error) if error.status() == Some(404) => Err(Error::Operational(
            "there is no device job with that ID".into(),
        )),
        Err(error) => Err(error.into()),
    }
}

fn the_same(job: DeviceJobStatusModel, id: &str) -> Result<DeviceJobStatusModel, Error> {
    if job.job_id.eq_ignore_ascii_case(id) {
        return Ok(job);
    }
    Err(Error::Operational(
        "the service answered with another job than the one asked for".into(),
    ))
}

fn to_value(job: DeviceJobStatusModel) -> Result<Value, Error> {
    let job = serde_json::to_value(Shown(job)).map_err(|_| SdkError::new(ErrorKind::Decode))?;
    Ok(job)
}

/// Returns the job once it and the answer of every firewall are complete, within `limit`. Every other end is an error
/// that says what failed, or that the job goes on and how to wait for it again.
///
/// `id` is what the service gave as the ID of the job, and `asked` the serial numbers that the question had. Without
/// them, those count that the job has.
pub(super) async fn follow(
    follower: &Follower<'_>,
    client: &DeviceOperationsClient,
    session: &Session,
    id: &str,
    limit: Duration,
    asked: Option<&[String]>,
) -> Result<Value, Error> {
    let mut is_known = !follower.is_new;
    // Each real job was unreadable at the first look and good at the next. Which fields were missing was not seen.
    // The SDK needs `jobId`, `progress`, `request` and `state`, all of each result, and `results` never as null.
    let mut may_be_unready = follower.is_new;
    let mut last = String::new();
    let look = async || {
        let missing = match client.get_job_status(id, None).await {
            Ok(job) => {
                let job = the_same(job, id)?;
                is_known = true;
                may_be_unready = false;
                if job.state == COMPLETE || FAILED.contains(&job.state.as_str()) {
                    return Ok(Look::Done(ended(job, asked)));
                }
                format!("the device job {id} has {}", said("state", &job.state))
            }
            Err(error) if !is_known && error.status() == Some(404) => {
                format!("the service does not know the device job {id} yet")
            }
            Err(error) if may_pass(&error) => {
                let missing = format!(
                    "no usable answer for the device job {id}, because {}",
                    explain(&error)
                );
                if error.kind() == ErrorKind::Decode && mem::take(&mut may_be_unready) {
                    let calm = format!("the device job {id} is not ready yet");
                    follower.output.status(&calm);
                    // The error at the limit still says why.
                    return Ok(Look::NotYet(missing));
                }
                missing
            }
            Err(error) => {
                return Err(Error::Operational(format!(
                    "the device job {id} cannot be looked at: {}",
                    explain(&error)
                )));
            }
        };
        if last != missing {
            follower.output.status(&missing);
            last.clone_from(&missing);
        }
        Ok(Look::NotYet(missing))
    };
    match until_done(session, limit, look).await {
        Ok(ended) => ended.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!(
                "the device job {id} has ended, but not well: {why}; `{}` shows what there is",
                follower.spell(&format!("operations device jobs get {id}"))
            )),
            other => other,
        }),
        Err(Error::Operational(why)) => Err(Error::Operational(format!(
            "{why}; the job goes on by itself: `{}` waits for it",
            go_on(follower, id)
        ))),
        Err(other) => Err(other),
    }
}

/// The job, if it and the answer of every firewall are complete. The error has no text of a firewall.
fn ended(job: DeviceJobStatusModel, asked: Option<&[String]>) -> Result<Value, Error> {
    let job = to_value(job)?;
    let none = Vec::new();
    let results = job["results"].as_array().unwrap_or(&none);
    let named: Vec<&str> = match asked {
        Some(asked) => asked.iter().map(String::as_str).collect(),
        None => {
            let named = job["request"]["devices"].as_array().unwrap_or(&none);
            named.iter().filter_map(Value::as_str).collect()
        }
    };
    let mut wrong = Vec::new();
    if let Some(state) = job["state"].as_str().filter(|state| *state != COMPLETE) {
        wrong.push(format!("the job itself has the state {state}"));
    }
    if named.is_empty() {
        wrong.push("the service does not say which firewalls were asked".into());
    }
    for device in named {
        if !results.iter().any(|result| result["device"] == device) {
            wrong.push(format!("{} has no result", shown(device)));
        }
    }
    for result in results.iter().filter(|result| result["state"] != COMPLETE) {
        let device = result["device"].as_str().unwrap_or_default();
        let state = result["state"].as_str().unwrap_or_default();
        wrong.push(format!("{} has {}", shown(device), said("state", state)));
    }
    if wrong.is_empty() {
        Ok(job)
    } else {
        Err(Error::Operational(wrong.join(", ")))
    }
}

/// The serial number of a firewall, for a message. Any other text of the service is not repeated.
fn shown(device: &str) -> &str {
    if is_serial(device) {
        device
    } else {
        "a firewall"
    }
}

/// Whether there is anything beside the message and the status in what a firewall answered.
fn has_data(details: &Value) -> bool {
    let mut details = details.as_object().into_iter().flatten();
    details.any(|(name, value)| match (name.as_str(), value) {
        ("msg", _) => false,
        ("result", Value::Object(result)) => result
            .iter()
            .any(|(name, value)| name != "status" && is_filled(value)),
        _ => is_filled(value),
    })
}

/// Whether there is a value at any depth. A table without entries can come in objects of its own.
fn is_filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(entries) => entries.iter().any(is_filled),
        Value::Object(fields) => fields.values().any(is_filled),
        Value::Bool(_) | Value::Number(_) => true,
    }
}

/// Shows a job without what looks like a secret. What a firewall answered has no known form, so only JSON has it.
/// `job` is the one that was asked for, so its ID is safe in a command.
pub(super) fn show(
    follower: &Follower<'_>,
    matches: &ArgMatches,
    job: &Value,
) -> Result<(), Error> {
    let columns = [
        Column::new("ID", "/jobId"),
        Column::new("State", "/state"),
        Column::new("Progress", "/progress"),
        Column::new("Command", "/request/command"),
        Column::new("Devices", "/request/devices"),
    ];
    let rows = [
        Column::new("Device", "/device"),
        Column::new("State", "/state"),
        Column::new("Message", "/details/msg"),
        Column::new("Updated", "/updated_ts"),
    ];
    show_with_rows(matches, &hide_suspects(job), &columns, "/results", &rows)?;
    for result in job["results"].as_array().into_iter().flatten() {
        if result["state"] == COMPLETE && !has_data(&result["details"]) {
            let device = result["device"].as_str().unwrap_or_default();
            follower.output.status(&format!(
                "{} gave no data, which may or may not mean that there is none",
                shown(device)
            ));
        }
    }
    if Globals::from_matches(matches).format != Format::Json {
        let id = job["jobId"].as_str().unwrap_or_default();
        // Never the question again, which would start another job.
        follower.output.status(&format!(
            "`{}` shows all that the firewalls answered",
            follower.spell(&format!("operations device jobs get {id} --output json"))
        ));
    }
    Ok(())
}
