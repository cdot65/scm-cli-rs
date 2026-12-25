//! `jobs`: what the service does with the configuration in the background, such as a push, and the waiting for it.
//!
//! Only the words below are known, from real jobs and the vendor's Python SDK. [`ENDED`] with [`OK`] is the one good
//! end. Every other word is shown as it came, and nothing is read into it: such a job is not known to have ended.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use clap::{Arg, ArgMatches, Command};
use scm_sdk::strata::operations::OperationsClient;
use scm_sdk::strata::operations::models::jobs::{JobListItem, JobStatusData};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::Value;

use super::calls::{self, PAGE, Shown};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, explain};
use crate::output::Output;
use crate::resource::{
    Failure, Field, IdForm, Identity, More, Names, Resource, WhenUnchanged, is_plain, read_while,
};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::wait::{Look, may_pass, until_done};
use crate::{flags, runtime};

/// The `status_str` of a job that has ended.
const ENDED: &str = "FIN";
/// The `result_str` of a job that has ended well.
const OK: &str = "OK";
/// The `status_str` of a job that has ended because its delivery failed. It never becomes [`ENDED`].
const NOT_DELIVERED: &str = "PUSHFAIL";
/// The `result_str` of a job that has failed, whatever its status is.
const FAILED: &str = "FAIL";

/// How many jobs, or folders, one message names.
pub(super) const MOST_NAMED: usize = 20;

const NOTE: &str = "\
A job does not say for which product it is, so both domains show the same jobs. It has no name, only an ID.\n\n\
The status FIN means that a job has ended, and only with the result OK that it ended well. The status PUSHFAIL and the \
result FAIL mean that it has failed. A push has a job of its own, which commits, and jobs below it, which deliver: if \
one of those has failed, `details` of `jobs get` should have the reason. What any other word means is not known, so \
`scm` shows it as it came.";

const WAIT_NOTE: &str = "\
The job is shown as `get` does once it has ended with OK, and all the jobs below it too, such as those for single \
firewalls. If one of them failed, or ended with anything else, the exit code is 1, and the message names it. A job \
that the service adds below it only after all others have ended is missed.\n\n\
A job goes on if the waiting ends or is stopped with Ctrl-C. Then the exit code is not 0 either, but the job has not \
failed: do not push again. Once `scm` has found the job, the message names the command that waits for it again.";

/// Both domains have the same jobs. `domain` is only for the commands that a message names.
pub(crate) fn jobs(domain: &'static str) -> Resource<OperationsClient> {
    Resource::new(
        Names {
            name: "jobs",
            one: "configuration job",
            about: "Configuration jobs, such as a push",
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Strata,
        OperationsClient::new,
    )
    .help_note(NOTE)
    .fields([
        Field::read_only("type").at("/type_str").in_list(),
        Field::read_only("status").at("/status_str").in_list(),
        Field::read_only("result").at("/result_str").in_list(),
        Field::read_only("device").at("/device_name").in_list(),
        Field::read_only("parent-id").heading("Parent ID").in_list(),
        Field::read_only("started").at("/start_ts").in_list(),
        Field::read_only("ended").at("/end_ts").in_list(),
        Field::read_only("user").at("/uname").in_list(),
        Field::read_only("percent"),
        Field::read_only("description"),
        Field::read_only("summary"),
        Field::read_only("details"),
    ])
    .secret_at("/session_id", WhenUnchanged::Refuse)
    .own_filter(
        "parent-id",
        Arg::new("parent-id")
            .value_name("ID")
            .help("List only the jobs directly below the job with this ID"),
        "/parent_id",
    )
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let (jobs, more) = page(&client, query.size, offset).await?;
        let jobs = jobs.into_iter().map(Shown).collect::<Vec<_>>();
        Ok::<_, Failure>((jobs, more))
    })
    .get_checked(async |client, id: String| {
        let answer = client.get_job_status(&id, None).await?;
        Ok(Shown(the_one(answer.data, &id)?))
    })
    .hand_written(wait_command(), move |program, matches| {
        wait(program, domain, matches)
    })
}

fn wait_command() -> Command {
    Command::new("wait")
        .about("Wait until one configuration job and those below it have ended, and show it")
        .args([flags::item(), flags::wait_timeout()])
        .after_help(WAIT_NOTE)
}

/// The SDK can filter by the parent, but it filters one page and changes the total. So nothing is given to it.
async fn page(
    client: &OperationsClient,
    size: u32,
    offset: u64,
) -> SdkResult<(Vec<JobListItem>, More)> {
    let from = u32::try_from(offset).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let page = client.list_jobs(Some(size), Some(from), None, None).await?;
    let total = u64::try_from(page.total).map_err(|_| SdkError::new(ErrorKind::Decode))?;
    let more = calls::more(offset, page.data.len(), total);
    Ok((page.data, more))
}

/// The answer is a list, and nobody says what else can be in it.
fn the_one(jobs: Vec<JobStatusData>, id: &str) -> Result<JobStatusData, Error> {
    jobs.into_iter().find(|job| job.id == id).ok_or_else(|| {
        Error::Operational("the service answered without the job that was asked for".into())
    })
}

fn wait(program: Program, domain: &'static str, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let limit = matches.get_one::<u32>("wait-timeout").copied();
    let limit = Duration::from_secs(limit.unwrap_or_default().into());
    let mut shown = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        // Clap requires it.
        let typed = matches.get_one::<String>("item");
        let typed = typed.map(String::as_str).unwrap_or_default();
        let job = jobs(domain)
            .find(program, matches, &connection, None, typed)
            .await?;
        // From the service: an error never has what was typed.
        let id = job["id"].as_str().unwrap_or_default();
        let follower = Follower {
            program,
            domain,
            tenant: &tenant,
            output: &output,
            is_new: false,
        };
        output.status(&format!(
            "waiting; to do it again, use `{}`",
            follower.go_on(id)
        ));
        let client = OperationsClient::new(connection.client(Service::Strata)?)?;
        shown = follower.follow(&client, id, limit).await?;
        Ok(())
    })?;
    jobs(domain).show(program, matches, &shown)
}

/// Follows a job until it and all below it have ended. For every command that starts one.
pub(crate) struct Follower<'a> {
    pub(crate) program: Program,
    /// The one that was typed, for the commands that a message names.
    pub(crate) domain: &'static str,
    pub(crate) tenant: &'a Tenant,
    pub(crate) output: &'a Output,
    /// Whether the job was started just now. The service may not know it yet, so HTTP 404 only counts once the job was
    /// there.
    pub(crate) is_new: bool,
}

/// What the looks have shown so far.
#[derive(Default)]
struct Known {
    /// Whether the service has shown the job.
    is_seen: bool,
    /// The job itself, once it has ended with [`OK`].
    job: Option<Value>,
    /// Every job below it that was ever in the list, as it was the last time. One that is gone from a later list
    /// still counts: nobody has said that this means a good end.
    below: Vec<Below>,
    /// The jobs below it that have ended with something else, as a message names them.
    failed: String,
}

impl Known {
    /// Adds the known failures to the reason why the waiting goes on or ends.
    fn with_failed(&self, why: &str) -> String {
        if self.failed.is_empty() {
            why.into()
        } else {
            format!("{why}; these have failed already: {}", self.failed)
        }
    }

    fn update(&mut self, jobs: Vec<Below>) {
        for job in jobs {
            match self.below.iter_mut().find(|known| known.id == job.id) {
                Some(known) => *known = job,
                None => self.below.push(job),
            }
        }
    }
}

/// A job below the one that is followed.
struct Below {
    id: String,
    parent: String,
    label: String,
    status: String,
    result: String,
}

impl Below {
    fn new(job: &Value) -> Self {
        let text = |field: &str| job[field].as_str().unwrap_or_default();
        let id = if is_word(text("id")) { text("id") } else { "?" };
        let device = text("device_name");
        let has_name = is_plain(device) && device.chars().count() <= 64;
        Self {
            id: text("id").into(),
            parent: text("parent_id").into(),
            label: if has_name {
                format!("{id} ({device})")
            } else {
                id.into()
            },
            status: text("status_str").into(),
            result: text("result_str").into(),
        }
    }

    fn has_ended(&self) -> bool {
        has_ended(&self.status, &self.result)
    }

    fn has_failed(&self) -> bool {
        has_failed(&self.status, &self.result)
    }
}

fn has_ended(status: &str, result: &str) -> bool {
    status == ENDED || has_failed(status, result)
}

/// Whether a job has ended, and not well.
fn has_failed(status: &str, result: &str) -> bool {
    status == NOT_DELIVERED || result == FAILED || (status == ENDED && result != OK)
}

/// How a failed job ended, for a message.
fn failure(status: &str, result: &str) -> String {
    let result = said("result", result);
    if status == ENDED {
        result
    } else {
        format!("{} and {result}", said("status", status))
    }
}

impl Follower<'_> {
    pub(crate) fn spell(&self, command: &str) -> String {
        let command = self.program.spell(&format!("{} {command}", self.domain));
        format!("{command} --tenant {}", self.tenant.name())
    }

    /// The command that waits for the job.
    pub(crate) fn go_on(&self, id: &str) -> String {
        self.spell(&format!("jobs wait {id}"))
    }

    /// Returns the job once it and all below it have ended with [`OK`], all within `limit`. Every other end is an
    /// error that says all there is to say: what failed, or that the job goes on and how to wait for it again.
    ///
    /// `id` is what the service gave as the ID of the job.
    pub(crate) async fn follow(
        &self,
        client: &OperationsClient,
        id: &str,
        limit: Duration,
    ) -> Result<Value, Error> {
        let mut known = Known::default();
        let mut last = String::new();
        let session = client.client().session();
        let look = async || {
            let look = self.look(client, id, &mut known).await?;
            if let Look::NotYet(missing) = &look {
                let missing = known.with_failed(missing);
                if last != missing {
                    self.output.status(&missing);
                    last = missing;
                }
            }
            Ok(look)
        };
        match until_done(&session, limit, look).await {
            Ok(ended) => ended,
            Err(Error::Operational(why)) => {
                let why = known.with_failed(&why);
                let not_failed = if !known.failed.is_empty() || session.is_cancelled() {
                    ""
                } else {
                    "this does not mean that it failed, and "
                };
                Err(Error::Operational(format!(
                    "{why}; {not_failed}what still runs goes on in the service, so do not push again: `{}` waits for it",
                    self.go_on(id)
                )))
            }
            Err(other) => Err(other),
        }
    }

    /// The inner result is final. An error of the outer one only ends the waiting.
    async fn look(
        &self,
        client: &OperationsClient,
        id: &str,
        known: &mut Known,
    ) -> Result<Look<Result<Value, Error>>, Error> {
        let job = match &known.job {
            Some(job) => job.clone(),
            None => {
                let job = match client.get_job_status(id, None).await {
                    Ok(answer) => the_one(answer.data, id)?,
                    Err(error) if self.is_new && !known.is_seen && error.status() == Some(404) => {
                        return Ok(Look::NotYet(format!(
                            "the service does not know the job {id} yet"
                        )));
                    }
                    Err(error) if may_pass(&error) => {
                        let why = explain(&error);
                        return Ok(Look::NotYet(format!(
                            "no usable answer for the job {id}, because {why}"
                        )));
                    }
                    Err(error) => {
                        let why = explain(&error);
                        return Err(Error::Operational(format!(
                            "the job {id} cannot be looked at: {why}"
                        )));
                    }
                };
                known.is_seen = true;
                let (status, result) = (&job.status_str, &job.result_str);
                if has_failed(status, result) {
                    return Ok(Look::Done(Err(Error::Operational(format!(
                        "the job {id} has ended with {}; `{}` shows more",
                        failure(status, result),
                        self.spell(&format!("jobs get {id}"))
                    )))));
                }
                if !has_ended(status, result) {
                    let status = said("status", status);
                    return Ok(Look::NotYet(format!("the job {id} has {status}")));
                }
                let job = serde_json::to_value(Shown(job))
                    .map_err(|_| SdkError::new(ErrorKind::Decode))?;
                known.job.insert(job).clone()
            }
        };
        match self.below(client, id, &known.below).await? {
            Ok(jobs) => known.update(jobs),
            Err(missing) => return Ok(Look::NotYet(missing)),
        }
        let below = &known.below;
        let failed: Vec<&Below> = below.iter().filter(|job| job.has_failed()).collect();
        let running: Vec<&Below> = below.iter().filter(|job| !job.has_ended()).collect();
        known.failed = named(&failed, |job| failure(&job.status, &job.result));
        if !running.is_empty() {
            let statuses = named(&running, |job| said("status", &job.status));
            return Ok(Look::NotYet(format!(
                "the job {id} has ended with OK, and of the {} below it these still run: {statuses}",
                count(below.len())
            )));
        }
        if !failed.is_empty() {
            let one = match failed[..] {
                // Anything else would be typed into a shell.
                [job] if is_word(&job.id) && !job.id.starts_with('-') => &job.id,
                _ => "<ID>",
            };
            return Ok(Look::Done(Err(Error::Operational(format!(
                "the job {id} was committed, but not delivered by every job below it: {}; `{}` shows why",
                known.failed,
                self.spell(&format!("jobs get {one}"))
            )))));
        }
        self.output.status(&if below.is_empty() {
            format!("the job {id} has ended with OK; no job is below it")
        } else {
            let count = count(below.len());
            format!("the job {id} and the {count} below it have ended with OK")
        });
        Ok(Look::Done(Ok(job)))
    }

    /// Every job in the list below this one or one of `seen`, at any depth. The inner error says why they are not
    /// known yet.
    ///
    /// This reads the whole list: nobody has said in which order it comes, or that a job is newer than its parent.
    /// A list without the job itself is not the whole one, so jobs below it could be missing too.
    async fn below(
        &self,
        client: &OperationsClient,
        id: &str,
        seen: &[Below],
    ) -> Result<Result<Vec<Below>, String>, Error> {
        let stays = Rc::new(Cell::new(false));
        let call = {
            let stays = stays.clone();
            async move |client: OperationsClient, size, offset| {
                let page = page(&client, size, offset).await;
                stays.set(page.as_ref().is_err_and(|error| !may_pass(error)));
                page
            }
        };
        let mut jobs = Vec::new();
        let read = read_while(client.clone(), PAGE, "/id", &[], call, async |new| {
            jobs.extend(new.iter().map(Below::new));
            Ok(false)
        });
        let problem = match read.await {
            Err(error) => Some(error.to_string()),
            Ok(_) if !jobs.iter().any(|job: &Below| job.id == id) => Some(format!(
                "the list of jobs does not have the job {id} itself"
            )),
            Ok(_) => None,
        };
        if let Some(problem) = problem {
            let missing = format!(
                "the job {id} has ended with OK, but the jobs below it could not be checked: {problem}; `{}` lists \
                 them",
                self.spell(&format!("jobs list --parent-id {id}"))
            );
            return if stays.get() {
                Err(Error::Operational(missing))
            } else {
                Ok(Err(missing))
            };
        }
        let mut known = BTreeSet::from([id.to_owned()]);
        known.extend(seen.iter().map(|job| job.id.clone()));
        let mut below = Vec::new();
        loop {
            let (found, others): (Vec<_>, Vec<_>) = jobs
                .into_iter()
                .filter(|job: &Below| job.id != id)
                .partition(|job| known.contains(&job.parent));
            if found.is_empty() {
                return Ok(Ok(below));
            }
            known.extend(found.iter().map(|job| job.id.clone()));
            below.extend(found);
            jobs = others;
        }
    }
}

/// The jobs of a list that have not ended, as a message names them. Nothing if there are none.
pub(crate) fn unfinished(jobs: &[Value]) -> Option<String> {
    let jobs: Vec<Below> = jobs.iter().map(Below::new).collect();
    let running: Vec<&Below> = jobs.iter().filter(|job| !job.has_ended()).collect();
    (!running.is_empty()).then(|| named(&running, |job| said("status", &job.status)))
}

fn count(jobs: usize) -> String {
    format!("{jobs} job{}", if jobs == 1 { "" } else { "s" })
}

/// The jobs with what `about` says of each, or the first of them.
fn named(jobs: &[&Below], about: impl Fn(&Below) -> String) -> String {
    let named = jobs.iter().take(MOST_NAMED);
    let named: Vec<String> = named
        .map(|job| format!("{} with {}", job.label, about(job)))
        .collect();
    let more = match jobs.len().saturating_sub(MOST_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!("{}{more}", named.join(", "))
}

/// The status or result of a job for a message. Only a single word is shown: the text of a job can be private.
pub(crate) fn said(what: &str, word: &str) -> String {
    if word.is_empty() {
        format!("no {what}")
    } else if is_word(word) {
        format!("the {what} {word}")
    } else {
        format!("a {what} that is no single word")
    }
}

pub(crate) fn is_word(text: &str) -> bool {
    let is_part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    (1..=40).contains(&text.len()) && text.chars().all(is_part)
}
