//! `commit`: pushes the changes in folders to the firewalls and to Prisma Access.
//!
//! `scm` cannot take a push back, and nobody can say beforehand what it will change. So everything that can be checked is
//! checked first, the request is sent once, and what is known of the push is said at once: the ID of its job, or how
//! to look for one if nobody knows whether anything was pushed. Pushes to one firewall and to Prisma
//! Access have been delivered.

use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::strata::operations::OperationsClient;
use scm_sdk::strata::operations::models::candidate_push::CandidatePushRequestModel;
use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome};
use serde_json::{Value, json};

use super::below::Reached;
use super::jobs::{Follower, is_word, jobs, unfinished};
use super::setup::{folders, is_firewall};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, explain};
use crate::output::{Column, Output, cannot_write, write_part};
use crate::prompt::confirm_after;
use crate::resource::is_plain;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

/// The admin that stands for everybody.
const ALL: &str = "all";

const NOTHING: &str = "nothing was pushed";

const NOTE: &str = "\
A push changes live firewalls and Prisma Access, and `scm` cannot take it back. It cannot be for one item, one snippet \
or one firewall: it takes the changes in whole folders, and may reach everything below them.\n\n\
Run it with `--dry-run` first. That sends nothing, and shows what is known: the tenant, the folders and what is \
below them, whose changes, and the configuration jobs that have not ended. `scm` cannot show the changes themselves. \
They are in the web interface of Strata Cloud Manager. The command shows the same before it asks.\n\n\
`--folder` takes the exact name of a folder, as `setup folders list` shows it, each only once. Without `--admin`, only \
the changes of the service account that `scm` signs in with are pushed. `--admin all` pushes those of everybody, also \
what others have not finished yet.\n\n\
By the guide of prisma-airs-cli, the first push of Prisma Access, and each that brings in mobile users or remote \
networks, needs the folders `Mobile Users`, `Remote Networks` and `Service Connections` together and `--admin all`. \
On one tenant, which had none of these in use, the three together were delivered without `--admin`, but not as its first \
push. So try it without first: `--admin all` also pushes what others have not finished yet.\n\n\
The request is sent once. The command then waits until the push and all jobs below it have ended with OK, and shows \
the job as `jobs get` does. If the delivery fails, the changes are committed all the same, and the error names the \
command that shows why. The push goes on if the waiting ends or is stopped with Ctrl-C. After an error do not push \
again before you have looked at `jobs list --all`: without `--all`, a new job may be missing. A \
description of its own, such as the number of a ticket, may help to find the job there.\n\n\
On one tenant, these pushes were delivered in December 2026: of a folder with one firewall, of `Mobile Users`, of \
`Remote Networks`, of these two with `Service Connections`, of a folder with a firewall together with `Mobile Users`, \
one without changes, and one with the client ID of the service account itself as `--admin`. Of two at the same time, \
the service delivered one after the other. One of `Service Connections` alone was committed, but its delivery failed, \
because the tenant had no service connection. That of a new folder without a firewall below it was refused with HTTP \
400, most likely because it is no valid target. Not tried: `--admin all`, another administrator, and several firewalls \
in one push.";

pub(crate) fn command() -> Command {
    Command::new("commit")
        .about("Push the changes in folders to the firewalls and to Prisma Access, and wait until that has ended")
        .arg(flags::folders().required(true))
        .args(push_flags())
        .mut_arg("description", |flag| flag.required(true))
        .args([flags::dry_run(), flags::force()])
        .after_help(NOTE)
}

/// The flags of a push, without the one for its folders.
pub(crate) fn push_flags() -> [Arg; 4] {
    let text =
        |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
    [
        text("description", "TEXT").help("What the push is for, in at most 255 characters"),
        text("admin", "WHO").action(ArgAction::Append).help(
            "Push the changes of this administrator and not those of the service account, or with `all` those of \
             everybody; can be repeated, once for each",
        ),
        Arg::new("no-wait")
            .long("no-wait")
            .action(ArgAction::SetTrue)
            .conflicts_with("wait-timeout")
            .help("Only start the push, and show the ID of its job"),
        flags::wait_timeout(),
    ]
}

/// `domain` is the one that was typed, for the commands that a message names.
pub(crate) fn run(
    program: Program,
    domain: &'static str,
    matches: &ArgMatches,
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let typed = Typed::new(matches, "folder")?;
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let follower = Follower {
        program,
        domain,
        tenant: &tenant,
        output: &output,
        is_new: true,
    };
    let mut push = Push::new(typed, follower)?;

    let is_dry = matches.get_flag("dry-run");
    let asks = !is_dry && !matches.get_flag("force");
    let mut plan = Vec::new();
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        push.look(&connection).await?;
        if is_dry || asks {
            plan = push.plan(&connection).await;
        }
        Ok(())
    })
    .map_err(|error| error.before_the_change(NOTHING))?;
    if is_dry {
        for line in &plan {
            output.status(line);
        }
        output.status("dry run: nothing was sent");
        return Ok(());
    }
    confirm_after(&plan, "Push this now?", matches.get_flag("force"))?;
    push.start(asks, |id, job| match job {
        Some(job) => jobs(domain).show(program, matches, job),
        // Also a closed pipe is a failure: nobody has the ID then.
        None => write_part(&output.item_text(&[Column::new("ID", "/id")], &json!({ "id": id })))
            .map_err(|error| Error::Operational(cannot_write(&error))),
    })
}

fn several<'a>(matches: &'a ArgMatches, flag: &str) -> Vec<&'a str> {
    let values = matches.get_many::<String>(flag).into_iter().flatten();
    values.map(String::as_str).collect()
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

/// What the user typed for a push.
pub(crate) struct Typed<'a> {
    matches: &'a ArgMatches,
    /// The flag that names the folders.
    flag: &'static str,
    folders: Vec<&'a str>,
    description: &'a str,
    /// Empty if none was named.
    admins: Vec<&'a str>,
}

impl<'a> Typed<'a> {
    /// Fails if something is wrong whatever the tenant has. `flag` is the one that names the folders.
    pub(crate) fn new(matches: &'a ArgMatches, flag: &'static str) -> Result<Self, Error> {
        let folders = several(matches, flag);
        let description = matches.get_one::<String>("description");
        let description = description.map(String::as_str).unwrap_or_default();
        let admins = several(matches, "admin");
        check_flags(flag, &folders, description, &admins)?;
        Ok(Self {
            matches,
            flag,
            folders,
            description,
            admins,
        })
    }
}

/// The SDK would refuse some of it, but without a name for it.
fn check_flags(
    flag: &str,
    folders: &[&str],
    description: &str,
    admins: &[&str],
) -> Result<(), Error> {
    let wrong = |why: &str| Err(Error::Usage(why.into()));
    if folders.iter().any(|name| name.contains(char::is_control)) {
        return wrong(&format!("`--{flag}` must not have control characters"));
    }
    if has_twice(folders) {
        return wrong(&format!("the same folder is given twice with `--{flag}`"));
    }
    if description.trim().is_empty()
        || description.chars().count() > 255
        || description.contains(char::is_control)
    {
        return wrong(
            "`--description` needs 1 to 255 characters that are not all spaces, and no control characters",
        );
    }
    for admin in admins {
        // The service could take it for everybody, or for a name that nobody has.
        if *admin != ALL && reads_like_all(admin) {
            return wrong(
                "one `--admin` is almost the word `all`; for the changes of everybody write exactly `--admin all`",
            );
        }
        if !is_plain(admin) {
            return wrong(
                "`--admin` must not be empty, start or end with a space, or have control characters",
            );
        }
        if admin.contains(',') {
            return wrong("`--admin` takes one administrator and no comma; repeat it for each");
        }
    }
    if admins.len() > 1 && admins.contains(&ALL) {
        return wrong(
            "`--admin all` stands for everybody, so it cannot be together with another `--admin`",
        );
    }
    if has_twice(admins) {
        return wrong("the same admin is given twice with `--admin`");
    }
    Ok(())
}

fn has_twice(values: &[&str]) -> bool {
    let mut rest = values;
    while let [first, others @ ..] = rest {
        if others.contains(first) {
            return true;
        }
        rest = others;
    }
    false
}

fn reads_like_all(admin: &str) -> bool {
    let word: String = admin.split_whitespace().collect();
    word.to_lowercase() == ALL
}

/// One push, for every command that makes one. First [`look`](Self::look), then the question with
/// [`plan`](Self::plan), then [`start`](Self::start).
pub(crate) struct Push<'a> {
    matches: &'a ArgMatches,
    flag: &'static str,
    folders: Vec<&'a str>,
    description: &'a str,
    admins: Vec<&'a str>,
    /// Whether the only admin is the service account, because none was named.
    is_own: bool,
    follower: Follower<'a>,
    /// What [`look`](Self::look) found.
    reach: Vec<Reached>,
}

impl<'a> Push<'a> {
    pub(crate) fn new(typed: Typed<'a>, follower: Follower<'a>) -> Result<Self, Error> {
        let own = follower.tenant.client_id();
        let is_own = typed.admins.is_empty();
        if is_own && reads_like_all(own) {
            return Err(Error::Operational(format!(
                "the client ID of the tenant reads like `all`, which stands for the changes of everybody; {NOTHING}"
            )));
        }
        Ok(Self {
            matches: typed.matches,
            flag: typed.flag,
            folders: typed.folders,
            description: typed.description,
            admins: if is_own { vec![own] } else { typed.admins },
            is_own,
            follower,
            reach: Vec::new(),
        })
    }

    pub(crate) fn takes_all(&self) -> bool {
        self.admins == [ALL]
    }

    /// Finds the folders and what is below them, or fails.
    pub(crate) async fn look(&mut self, connection: &Connection) -> Result<(), Error> {
        self.reach = self.reach(connection).await?;
        Ok(())
    }

    /// Sends the push, waits for its end unless the user does not want that, and gives `show` the ID of the job and,
    /// after the waiting, the job. With `looks_again`, nothing is pushed if what is below the folders has changed
    /// since [`look`](Self::look), so that the user agreed to what happens.
    pub(crate) fn start(
        &self,
        looks_again: bool,
        show: impl FnOnce(&str, Option<&Value>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let Follower { tenant, output, .. } = self.follower;
        let is_waiting = !self.matches.get_flag("no-wait");
        let mut id = None;
        let mut shown = Value::Null;
        let ended = runtime::block_on(|session| async {
            let connection = Connection::new(tenant, session)
                .map_err(|error| error.before_the_change(NOTHING))?;
            if looks_again {
                let now = self.reach(&connection).await;
                if now.map_err(|error| error.before_the_change(NOTHING))? != self.reach {
                    return Err(Error::Operational(format!(
                        "the folders, or what is below them, have changed since scm looked at them, so {NOTHING}; run the \
                         command again"
                    )));
                }
            }
            let client = OperationsClient::new(connection.client(Service::Strata)?)?;
            let job = id.insert(self.send(&client).await?);
            output.status(&format!(
                "{}{}",
                self.accepted(job),
                if is_waiting {
                    ""
                } else {
                    "; the push is not finished"
                }
            ));
            if is_waiting {
                let limit = self.matches.get_one::<u32>("wait-timeout").copied();
                let limit = Duration::from_secs(limit.unwrap_or_default().into());
                shown = self.follower.follow(&client, job, limit).await?;
            }
            Ok(())
        });
        let Some(id) = id else {
            return ended;
        };
        let again = format!("do not push again; {}", self.accepted(&id));
        ended.map_err(|error| match error {
            // It came after the last request, so no other error names the job.
            Error::Interrupted(signal, None) => {
                Error::Interrupted(signal, Some(Box::new(Error::Operational(again.clone()))))
            }
            other => other,
        })?;
        show(&id, is_waiting.then_some(&shown)).map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("{why}; {again}")),
            other => other,
        })
    }

    /// Each folder with what is below it. Fails unless each is exactly one folder in the list: nobody knows what
    /// the service does with another name.
    async fn reach(&self, connection: &Connection) -> Result<Vec<Reached>, Error> {
        let all = folders()
            .all(self.follower.program, self.matches, connection, None)
            .await?;
        let mut reached = Vec::new();
        for (index, name) in self.folders.iter().enumerate() {
            // An error never has what was typed.
            let flag = format!("`--{}` number {}", self.flag, index + 1);
            let called: Vec<&Value> = all.iter().filter(|it| text(it, "name") == *name).collect();
            let why = match called[..] {
                [entry] if is_firewall(entry) => {
                    format!("{flag} is a firewall, and only a folder can be pushed")
                }
                [folder] => {
                    reached.push(Reached::new(&all, folder));
                    continue;
                }
                [] if *name == "Shared" => format!(
                    "{flag}: `Shared` is not in the list of folders, and it is not known whether it can be pushed"
                ),
                [] => format!(
                    "{flag} is not the exact name of a folder; `{}` shows the names",
                    self.follower.spell("setup folders list")
                ),
                _ => format!(
                    "{flag} is the name of several entries in the list of folders, so it is not known which one the \
                     service would push"
                ),
            };
            return Err(Error::Operational(why));
        }
        Ok(reached)
    }

    /// All that is known of the push before it is sent, for the dry run and for the question.
    pub(crate) async fn plan(&self, connection: &Connection) -> Vec<String> {
        let tenant = self.follower.tenant;
        let whose = if self.is_own {
            format!(
                "only those of the service account that scm signs in with, {}",
                tenant.client_id()
            )
        } else if self.takes_all() {
            "those of EVERYBODY, also what others have not finished yet, which then goes live too"
                .into()
        } else {
            format!("those of {}", self.admins.join(", "))
        };
        let jobs = jobs(self.follower.domain)
            .all(self.follower.program, self.matches, connection, None)
            .await;
        let running = match jobs {
            Ok(jobs) => unfinished(&jobs).unwrap_or_else(|| "none".into()),
            Err(error) => format!("not known, because {error}"),
        };
        let mut plan = vec![format!(
            "a push to the tenant {} (TSG ID {})",
            tenant.name(),
            tenant.tsg_id()
        )];
        plan.extend(self.reach.iter().map(Reached::line));
        plan.extend([
            format!("changes: {whose}"),
            format!("description: {}", self.description),
            format!("configuration jobs that have not ended: {running}"),
            "the push may reach every folder and firewall below, and for a folder of Prisma Access its users; scm cannot take it back"
                .into(),
            "scm cannot show the changes themselves, which are in the web interface of Strata Cloud Manager"
                .into(),
        ]);
        plan
    }

    /// Sends the one request, which neither `scm` nor the SDK repeats, and returns the ID of the job.
    async fn send(&self, client: &OperationsClient) -> Result<String, Error> {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let body = CandidatePushRequestModel::builder()
            .admin(owned(&self.admins))
            .description(self.description.to_owned())
            .folders(owned(&self.folders))
            .build()
            .map_err(|error| Error::from(error).before_the_change(NOTHING))?;
        let answer = match client.commit(&body, None).await {
            Ok(answer) => answer,
            Err(error) if pushed_nothing(&error) => {
                let is_forbidden =
                    error.status() == Some(403) && error.kind() != ErrorKind::Authentication;
                return Err(Error::Operational(format!(
                    "{}; {NOTHING}{}",
                    explain(&error),
                    if is_forbidden {
                        "; the service account may need another role to push"
                    } else {
                        ""
                    }
                )));
            }
            Err(error) => return Err(self.lost(&explain(&error))),
        };
        let id = answer.job_id;
        // Anything else would be typed into a shell.
        let is_usable = is_word(&id) && !id.starts_with('-');
        if !answer.success {
            let job = if is_usable {
                format!(", but named the job {id}")
            } else {
                String::new()
            };
            return Err(self.lost(&format!("the service did not confirm the push{job}")));
        }
        if !is_usable {
            let what = if id.trim().is_empty() {
                "without the ID of a job"
            } else {
                "with an ID of a job that is no single word"
            };
            return Err(self.lost(&format!("the service accepted the push {what}")));
        }
        Ok(id)
    }

    /// The error if nobody knows whether something was pushed.
    fn lost(&self, why: &str) -> Error {
        Error::Operational(format!(
            "{why}; the service may have pushed, so do not push again before you have looked for a new job with `{}`",
            self.follower.spell("jobs list --all")
        ))
    }

    fn accepted(&self, id: &str) -> String {
        format!(
            "the service accepted the push as the job {id}; `{}` waits for it",
            self.follower.go_on(id)
        )
    }
}

/// Whether the push surely did nothing: it was never sent, or the answer is a clear refusal. The SDK takes every 3xx
/// and 4xx for one, but some, such as 303 or 499, can also come after the service has acted.
fn pushed_nothing(error: &SdkError) -> bool {
    match error.remote_outcome() {
        RemoteOutcome::NotSent => true,
        RemoteOutcome::Rejected => matches!(
            error.status(),
            Some(307 | 308 | 400 | 401 | 403..=406 | 409..=411 | 413..=415 | 422 | 429 | 431)
        ),
        _ => false,
    }
}
