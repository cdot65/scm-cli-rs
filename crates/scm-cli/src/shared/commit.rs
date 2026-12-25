//! `commit`: pushes the changes in folders to the firewalls and to Prisma Access.
//!
//! Nothing takes a push back, and nobody can say beforehand what it will change. So everything that can be checked is
//! checked first, the request is sent once, and what is known of the push is said at once: the ID of its job, or how
//! to look for one if nobody knows whether anything was pushed. No push with `scm` has gone through yet: one was
//! tried twice and refused with HTTP 400.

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
A push changes live firewalls and Prisma Access, and nothing can take it back. It cannot be for one item, one snippet \
or one firewall: it takes the changes in whole folders, and may reach everything below them.\n\n\
Run it with `--dry-run` first. That sends nothing, and shows what is known: the tenant, the folders and what is \
below them, whose changes, and the configuration jobs that have not ended. `scm` cannot show the changes themselves. \
They are in the web interface of Strata Cloud Manager. The command shows the same before it asks.\n\n\
`--folder` takes the exact name of a folder, as `setup folders list` shows it, each only once. Without `--admin`, only \
the changes of the service account that `scm` signs in with are pushed. `--admin all` pushes those of everybody, also \
what others have not finished yet.\n\n\
By the guide of prisma-airs-cli, which nobody has tried, the first push of Prisma Access, and each that brings in \
mobile users or remote networks, needs the folders `Mobile Users`, `Remote Networks` and `Service Connections` \
together and `--admin all`. Beware: `--admin all` also pushes what others have not finished yet.\n\n\
The request is sent once. The command then waits until the push and all jobs below it have ended with OK, and shows \
the job as `jobs get` does. The push goes on if the waiting ends or is stopped with Ctrl-C. After an error do not push \
again before you have looked at `jobs list --all`: without `--all`, a new job may be missing. A \
description of its own, such as the number of a ticket, may help to find the job there.\n\n\
No push with `scm` has gone through yet. One was tried twice, of a new folder without a firewall below it, and \
refused with HTTP 400 both times. The reason is not known.";

pub(crate) fn command() -> Command {
    let text =
        |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
    Command::new("commit")
        .about("Push the changes in folders to the firewalls and to Prisma Access, and wait until that has ended")
        .args([
            flags::folders().required(true),
            text("description", "TEXT")
                .required(true)
                .help("What the push is for, in at most 255 characters"),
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
            flags::dry_run(),
            flags::force(),
        ])
        .after_help(NOTE)
}

/// `domain` is the one that was typed, for the commands that a message names.
pub(crate) fn run(
    program: Program,
    domain: &'static str,
    matches: &ArgMatches,
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let folders = several(matches, "folder");
    let description = matches.get_one::<String>("description");
    let description = description.map(String::as_str).unwrap_or_default();
    let named = several(matches, "admin");
    check_flags(&folders, description, &named)?;
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let push = Push {
        matches,
        folders,
        description,
        is_own: named.is_empty(),
        admins: if named.is_empty() {
            vec![tenant.client_id()]
        } else {
            named
        },
        follower: Follower {
            program,
            domain,
            tenant: &tenant,
            output: &output,
            is_new: true,
        },
    };
    if push.is_own && reads_like_all(tenant.client_id()) {
        return Err(Error::Operational(format!(
            "the client ID of the tenant reads like `all`, which stands for the changes of everybody; {NOTHING}"
        )));
    }

    let is_dry = matches.get_flag("dry-run");
    let asks = !is_dry && !matches.get_flag("force");
    let mut reach = Vec::new();
    let mut plan = Vec::new();
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        reach = push.reach(&connection).await?;
        if is_dry || asks {
            plan = push.plan(&connection, &reach).await;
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

    let is_waiting = !matches.get_flag("no-wait");
    let mut id = None;
    let mut shown = Value::Null;
    let ended = runtime::block_on(|session| async {
        let connection =
            Connection::new(&tenant, session).map_err(|error| error.before_the_change(NOTHING))?;
        if asks {
            let now = push.reach(&connection).await;
            if now.map_err(|error| error.before_the_change(NOTHING))? != reach {
                return Err(Error::Operational(format!(
                    "the folders, or what is below them, have changed since the question, so {NOTHING}; run the \
                     command again"
                )));
            }
        }
        let client = OperationsClient::new(connection.client(Service::Strata)?)?;
        let job = id.insert(push.send(&client).await?);
        output.status(&format!(
            "{}{}",
            push.accepted(job),
            if is_waiting {
                ""
            } else {
                "; the push is not finished"
            }
        ));
        if is_waiting {
            let limit = matches.get_one::<u32>("wait-timeout").copied();
            let limit = Duration::from_secs(limit.unwrap_or_default().into());
            shown = push.follower.follow(&client, job, limit).await?;
        }
        Ok(())
    });
    let Some(id) = id else {
        return ended;
    };
    let again = format!("do not push again; {}", push.accepted(&id));
    ended.map_err(|error| match error {
        // It came after the last request, so no other error names the job.
        Error::Interrupted(signal, None) => {
            Error::Interrupted(signal, Some(Box::new(Error::Operational(again.clone()))))
        }
        other => other,
    })?;
    let written = if is_waiting {
        jobs(domain).show(program, matches, &shown)
    } else {
        // Also a closed pipe is a failure: nobody has the ID then.
        write_part(&output.item_text(&[Column::new("ID", "/id")], &json!({ "id": id })))
            .map_err(|error| Error::Operational(cannot_write(&error)))
    };
    written.map_err(|error| match error {
        Error::Operational(why) => Error::Operational(format!("{why}; {again}")),
        other => other,
    })
}

fn several<'a>(matches: &'a ArgMatches, flag: &str) -> Vec<&'a str> {
    let values = matches.get_many::<String>(flag).into_iter().flatten();
    values.map(String::as_str).collect()
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

/// What is wrong whatever the tenant has. The SDK would refuse some of it, but without a name for it.
fn check_flags(folders: &[&str], description: &str, admins: &[&str]) -> Result<(), Error> {
    let wrong = |why: &str| Err(Error::Usage(why.into()));
    if folders.iter().any(|name| name.contains(char::is_control)) {
        return wrong("`--folder` must not have control characters");
    }
    if has_twice(folders) {
        return wrong("the same folder is given twice with `--folder`");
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

struct Push<'a> {
    matches: &'a ArgMatches,
    folders: Vec<&'a str>,
    description: &'a str,
    admins: Vec<&'a str>,
    /// Whether the only admin is the service account, because none was named.
    is_own: bool,
    follower: Follower<'a>,
}

impl Push<'_> {
    /// Each folder with what is below it. Fails unless each is exactly one folder in the list: nobody knows what
    /// the service does with another name.
    async fn reach(&self, connection: &Connection) -> Result<Vec<Reached>, Error> {
        let all = folders()
            .all(self.follower.program, self.matches, connection, None)
            .await?;
        let mut reached = Vec::new();
        for (index, name) in self.folders.iter().enumerate() {
            // An error never has what was typed.
            let flag = format!("`--folder` number {}", index + 1);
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
    async fn plan(&self, connection: &Connection, reach: &[Reached]) -> Vec<String> {
        let tenant = self.follower.tenant;
        let whose = if self.is_own {
            format!(
                "only those of the service account that scm signs in with, {}",
                tenant.client_id()
            )
        } else if self.admins == [ALL] {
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
        plan.extend(reach.iter().map(Reached::line));
        plan.extend([
            format!("changes: {whose}"),
            format!("description: {}", self.description),
            format!("configuration jobs that have not ended: {running}"),
            "the push may reach every folder and firewall below, and for a folder of Prisma Access its users; nothing can take it back"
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
