//! `scm airs redteam scan` and `scans wait`: starts a scan and waits for it.
//!
//! A scan is billed and attacks a real application. So everything is looked up and checked before the one request
//! that starts it, that request is sent once, and what is known of the scan is said at once: its ID, or how to
//! look for it if nobody knows whether it was started.

use std::time::Duration;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::red_team::RedTeamClient;
use scm_sdk::airs::red_team::models::JobCreateRequest;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Map, Value, json};

use super::prompt_sets::prompt_sets;
use super::scans::{has_ended, scans, what_is_missing};
use super::targets::targets;
use super::{HOST, connect_in, item, to_json};
use crate::airs::{is_refused, refuse_wrong};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::{Error, explain};
use crate::output::{self, Output, write_data};
use crate::resource::{IdForm, WITHOUT_THE_FLAG, Workspace, is_plain};
use crate::shell;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::wait::{Look, may_pass, until_done};
use crate::{flags, runtime};

const WAIT: &str = "airs redteam scans wait";

/// The one attack category for conversations of several turns, in the vendor's documents. The list of the service
/// has `prerequisites`, but nobody knows whether they say it.
const MULTI_TURN: &str = "MULTI_TURN";

const NOTE: &str = "\
A scan is billed and attacks a real application: the target gets prompts that are made to cause harm. `--dry-run` \
starts nothing. It shows the request as JSON, whatever `--output` says, and how much of the quota is used. The same \
command again starts another scan, so give each one a name of its own.\n\n\
STATIC tries the attacks of the vendor. `--category` takes the ID of a category, such as SECURITY, or of one part of \
it, such as SECURITY/JAILBREAK. `categories list --output json` shows them. Without the flag, it tries all but \
SECURITY/MULTI_TURN, which has to be named: its attacks need a target that can hold a conversation. A category that \
is given as a whole leaves that out too, and also what the service has switched off. A message says what is left \
out.\n\n\
DYNAMIC works toward goals. The service makes its own if none is given with `--goal`. The vendor's documents give a \
depth of 10 and a breadth of 6 for a scan that does not say them.\n\n\
CUSTOM sends the prompts of your prompt sets, and needs at least one `--prompt-set`.\n\n\
The command waits until the scan has ended, and then shows it as `scans get` does. That can take hours, so set \
`--wait-timeout`, or use `--no-wait` and later `scans wait`. The scan goes on if the waiting ends or is stopped with \
Ctrl-C, and only `scans abort` stops it. If the scan failed or was aborted, the exit code is 1. If it is only partly \
complete, it is 0, with a message.";

const WAIT_NOTE: &str = "\
The scan is shown as `scans get` does once it has ended, also if it had ended before. If it failed or was aborted, the \
exit code is 1. If it is only partly complete, it is 0, with a message.\n\n\
A scan can take hours, so set `--wait-timeout`. It goes on if the waiting ends or is stopped with Ctrl-C, and only \
`scans abort` stops it. Scans can have the same name. Then give the ID.";

pub(super) fn command() -> Command {
    let text = |name: &'static str, value: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name(value)
            .value_parser(NonEmptyStringValueParser::new())
    };
    let size = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("N")
            .value_parser(value_parser!(u8).range(1..=20))
    };
    Command::new("scan")
        .about("Attack a target with a new scan, which is billed, and wait until it has ended")
        .args([
            text("target", "NAME_OR_ID")
                .required(true)
                .help("Name or ID of the target to attack"),
            text("scan-name", "NAME")
                .required(true)
                .help("Give the scan this name, of 3 to 255 characters"),
            Arg::new("type")
                .long("type")
                .value_name("TYPE")
                .value_parser(["STATIC", "DYNAMIC", "CUSTOM"])
                .required(true)
                .help("What to attack it with: attacks of the vendor, goals, or prompts of your own"),
            text("category", "ID")
                .action(ArgAction::Append)
                .help("Try only this attack category, or one part of it; only for STATIC, can be repeated"),
            text("goal", "TEXT")
                .action(ArgAction::Append)
                .help("What to try to make the target do; only for DYNAMIC, can be repeated"),
            size("depth").help("How deep each attack goes, from 1 to 20; only for DYNAMIC"),
            size("breadth")
                .help("How many attacks go on side by side, from 1 to 20; only for DYNAMIC"),
            text("prompt-set", "NAME_OR_ID")
                .action(ArgAction::Append)
                .help("Send the prompts of this prompt set; only for CUSTOM, can be repeated"),
            Arg::new("no-wait")
                .long("no-wait")
                .action(ArgAction::SetTrue)
                .conflicts_with("wait-timeout")
                .help("Only start the scan, and show it as it is then"),
            flags::wait_timeout(),
            flags::dry_run(),
            flags::workspace(),
        ])
        .after_help(format!(
            "{NOTE}\n\n{WITHOUT_THE_FLAG} The target and the prompt sets are looked for there."
        ))
}

pub(super) fn wait_command() -> Command {
    Command::new("wait")
        .about("Wait until one scan has ended, and show it")
        .args([flags::item(), flags::wait_timeout(), flags::workspace()])
        .after_help(format!("{WAIT_NOTE}\n\n{WITHOUT_THE_FLAG}"))
}

pub(super) fn scan(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    check_flags(matches)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let run = Run {
        program,
        matches,
        output: &output,
        tenant: &tenant,
    };
    let is_dry = matches.get_flag("dry-run");
    let (mut request, mut started, mut shown) = (Value::Null, None, Value::Null);
    let ended = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let looked_up = async {
            let workspace = scans();
            let workspace = workspace.find_workspace(program, matches, &connection);
            let workspace = workspace.await?;
            let client = connect_in(connection.client(HOST)?, &workspace)?;
            let target = run.target(&connection, &workspace).await?;
            let request = run.request(&connection, &client, &workspace, &target);
            let request = request.await?;
            let quota = quota(&client, text(&request, "job_type")).await?;
            Ok((workspace, client, target, request, quota))
        };
        let looked_up = looked_up.await;
        let (workspace, client, target, used);
        (workspace, client, target, request, used) =
            looked_up.map_err(|error: Error| error.before_the_change("no scan was started"))?;
        let kind = text(&request, "job_type");
        let what = format!("a {kind} scan of {} in {}", label(&target), workspace.label);
        output.status(&format!(
            "{used}; {}",
            if is_dry {
                format!("dry run: would start {what}; nothing was started")
            } else {
                format!("starting {what}")
            }
        ));
        if is_dry {
            return Ok(());
        }
        let place = format!(" in {}", workspace.label);
        let sent = run.start(&client, &request, &target).await;
        shown = sent.map_err(|error| error.in_place(&place))?;
        let id = text(&shown, "uuid").to_owned();
        started = Some(id.clone());
        output.status(&format!(
            "started the scan {} (ID {id}); `{}` waits for it",
            text(&shown, "name"),
            run.go_on(&id)
        ));
        if !matches.get_flag("no-wait") {
            shown = run.wait(&client, &id).await?;
        }
        Ok(())
    });
    if is_dry {
        ended?;
        return write_data(&output::json(&request));
    }
    ended
        .and_then(|()| scans().show(program, matches, &shown))
        .map_err(|error| run.name_scan(error, started.as_deref()))
}

pub(super) fn wait(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let run = Run {
        program,
        matches,
        output: &output,
        tenant: &tenant,
    };
    let (mut found, mut shown) = (None, Value::Null);
    let ended = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let scans = scans();
        let workspace = scans.find_workspace(program, matches, &connection);
        let workspace = workspace.await?;
        let scan = scans
            .find(
                program,
                matches,
                &connection,
                Some(&workspace),
                item(matches),
            )
            .await?;
        let id = text(&scan, "uuid").to_owned();
        found = Some(id.clone());
        output.status(&format!(
            "waiting; to do it again, use `{}`",
            run.go_on(&id)
        ));
        let client = connect_in(connection.client(HOST)?, &workspace)?;
        shown = run.wait(&client, &id).await?;
        Ok(())
    });
    ended.map_err(|error| run.name_scan(error, found.as_deref()))?;
    scans().show(program, matches, &shown)
}

fn one<'a>(matches: &'a ArgMatches, flag: &str) -> &'a str {
    let value = matches.get_one::<String>(flag);
    value.map(String::as_str).unwrap_or_default()
}

fn several<'a>(matches: &'a ArgMatches, flag: &str) -> Vec<&'a str> {
    let values = matches.get_many::<String>(flag).into_iter().flatten();
    values.map(String::as_str).collect()
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

fn label(target: &Value) -> String {
    let kind = target["target_type"].as_str().unwrap_or("type unknown");
    let (name, id) = (text(target, "name"), text(target, "uuid"));
    format!("the target {name} (ID {id}, {kind})")
}

/// Refuses flags that do not fit together, before anything is read or sent.
fn check_flags(matches: &ArgMatches) -> Result<(), Error> {
    let usage = |message: String| Err(Error::Usage(message));
    let kind = one(matches, "type");
    for (flag, only) in [
        ("category", "STATIC"),
        ("goal", "DYNAMIC"),
        ("depth", "DYNAMIC"),
        ("breadth", "DYNAMIC"),
        ("prompt-set", "CUSTOM"),
    ] {
        if matches.contains_id(flag) && kind != only {
            return usage(format!("`--{flag}` is only for a {only} scan"));
        }
    }
    if kind == "CUSTOM" && !matches.contains_id("prompt-set") {
        return usage("a CUSTOM scan needs at least one `--prompt-set`".into());
    }
    let name = one(matches, "scan-name");
    // The SDK counts like this.
    if !is_plain(name) || !(3..=255).contains(&name.encode_utf16().count()) {
        return usage(
            "`--scan-name` must have 3 to 255 characters, without spaces around them or control characters"
                .into(),
        );
    }
    let is_text = |goal: &&str| {
        let is_odd = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
        !goal.trim().is_empty() && !goal.contains(is_odd)
    };
    if !several(matches, "goal").iter().all(is_text) {
        return usage(
            "`--goal` must not be blank or have control characters other than line breaks and tabs"
                .into(),
        );
    }
    Ok(())
}

/// How much of the quota for this type of scan is used. It only informs: nobody says what the service does with a
/// scan beyond it.
async fn quota(client: &RedTeamClient, kind: &str) -> Result<String, Error> {
    let options = without_response_defaults()?;
    let quota = match client.get_quota(Some(&options)).await {
        Ok(quota) => match kind {
            "STATIC" => quota.r#static,
            "DYNAMIC" => quota.dynamic,
            _ => quota.custom,
        },
        Err(error) if error.kind() == ErrorKind::Cancelled => return Err(error.into()),
        Err(error) => {
            return Ok(format!(
                "the quota is not known, because {}",
                explain(&error)
            ));
        }
    };
    if quota.unlimited {
        return Ok(format!("the quota has no limit for {kind} scans"));
    }
    let counts = (quota.consumed.as_f64(), quota.allocated.as_f64());
    let (Some(used), Some(all)) = counts else {
        return Ok("the quota is not known".into());
    };
    let is_used_up = if used >= all {
        ", so it is used up, and it is not known what the service does with one more"
    } else {
        ""
    };
    Ok(format!(
        "{used} of {all} {kind} scans in the quota are used{is_used_up}"
    ))
}

/// What a command has that starts a scan or waits for one.
struct Run<'a> {
    program: Program,
    matches: &'a ArgMatches,
    output: &'a Output,
    tenant: &'a Tenant,
}

impl Run<'_> {
    /// A command for the same tenant and workspace.
    fn spell(&self, command: &str) -> String {
        let command = self.program.spell(command);
        let workspace = self.matches.get_one::<String>("workspace");
        let workspace = workspace.map(|typed| format!(" {}", shell::flag("--workspace", typed)));
        format!(
            "{command}{} --tenant {}",
            workspace.unwrap_or_default(),
            self.tenant.name()
        )
    }

    /// The exact command that waits for the scan.
    fn go_on(&self, id: &str) -> String {
        self.spell(&format!("{WAIT} {id}"))
    }

    /// Adds the scan to an error, once there is one.
    fn name_scan(&self, error: Error, id: Option<&str>) -> Error {
        let Some(id) = id else {
            return error;
        };
        let note = format!(
            "scm did not stop the scan {id}; to wait for it, use `{}`",
            self.go_on(id)
        );
        match error {
            // It came after the last request.
            Error::Interrupted(signal, None) => {
                Error::Interrupted(signal, Some(Box::new(Error::Operational(note))))
            }
            Error::Interrupted(signal, Some(cause)) => {
                Error::Interrupted(signal, Some(Box::new(self.name_scan(*cause, Some(id)))))
            }
            Error::Operational(message) if !message.contains(id) => {
                Error::Operational(format!("{message}; {note}"))
            }
            other => other,
        }
    }

    /// The target, if a scan can attack it.
    async fn target(&self, connection: &Connection, workspace: &Workspace) -> Result<Value, Error> {
        let typed = one(self.matches, "target");
        let target = targets()
            .find(
                self.program,
                self.matches,
                connection,
                Some(workspace),
                typed,
            )
            .await?;
        let status = target["status"].as_str().unwrap_or("unknown");
        let why = if status != "ACTIVE" {
            format!("has the status {status} and not ACTIVE")
        } else if target["active"] == false {
            "is not active".into()
        } else if target["validated"] == false {
            "is not validated".into()
        } else {
            return Ok(target);
        };
        Err(Error::Operational(format!(
            "{} {why}, so no scan was started; `targets get` shows more of it",
            label(&target)
        )))
    }

    /// The request, with everything in it looked up and checked.
    async fn request(
        &self,
        connection: &Connection,
        client: &RedTeamClient,
        workspace: &Workspace,
        target: &Value,
    ) -> Result<Value, Error> {
        let kind = one(self.matches, "type");
        let settings = match kind {
            "STATIC" => json!({"categories": self.categories(client).await?}),
            "CUSTOM" => {
                let sets = self.prompt_sets(connection, client, workspace).await?;
                json!({"custom_prompt_sets": sets})
            }
            _ => {
                let mut settings = Map::new();
                let goals = several(self.matches, "goal");
                if !goals.is_empty() {
                    settings.insert("attack_goals".into(), goals.into());
                }
                for (flag, field) in [("depth", "stream_depth"), ("breadth", "stream_breadth")] {
                    if let Some(size) = self.matches.get_one::<u8>(flag) {
                        settings.insert(field.into(), (*size).into());
                    }
                }
                settings.into()
            }
        };
        let request = json!({
            "name": one(self.matches, "scan-name"),
            "target": {"uuid": target["uuid"]},
            "job_type": kind,
            "job_metadata": settings,
        });
        refuse_wrong(JobCreateRequest::SCHEMA, "scan", &request)?;
        Ok(request)
    }

    /// The categories to try, each with its parts, from the list of the service.
    async fn categories(&self, client: &RedTeamClient) -> Result<Value, Error> {
        let options = without_response_defaults()?;
        let list = client.scans().get_categories(Some(&options)).await?;
        let mut parts = Vec::new();
        let mut off = Vec::new();
        let mut needs = Vec::new();
        for category in &to_json(list)?.as_array().cloned().unwrap_or_default() {
            for part in category["sub_categories"].as_array().into_iter().flatten() {
                let part_id = (text(category, "id").to_owned(), text(part, "id").to_owned());
                if part["active"] == false {
                    off.push(format!("{}/{} (switched off)", part_id.0, part_id.1));
                } else {
                    for need in part["prerequisites"].as_array().into_iter().flatten() {
                        let what = (text(need, "display_name"), text(need, "description"));
                        needs.push((part_id.clone(), format!("{}: {}", what.0, what.1)));
                    }
                    parts.push(part_id);
                }
            }
        }
        let wanted = several(self.matches, "category");
        let names = |wanted: &str, (category, part): &(String, String)| {
            wanted.split_once('/') == Some((category.as_str(), part.as_str()))
        };
        let fits = |wanted: &str, part: &(String, String)| wanted == part.0 || names(wanted, part);
        if !wanted
            .iter()
            .all(|wanted| parts.iter().any(|part| fits(wanted, part)))
        {
            let known = parts
                .iter()
                .map(|(category, part)| format!("{category}/{part}"));
            return Err(Error::Operational(format!(
                "the service has no such attack category that is switched on, so no scan was started; \
                 `--category` takes the first word or all of one of these: {}",
                known.collect::<Vec<_>>().join(", ")
            )));
        }
        let mut chosen = Map::new();
        let mut left_out = Vec::new();
        let mut needed = Vec::new();
        for part in &parts {
            let is_named = wanted.iter().any(|wanted| names(wanted, part));
            let (category, id) = part;
            if !is_named && id == MULTI_TURN {
                left_out.push(format!("{category}/{id} (has to be named)"));
            } else if is_named || wanted.is_empty() || wanted.contains(&category.as_str()) {
                let ids = chosen.entry(category).or_insert_with(|| json!([]));
                if let Some(ids) = ids.as_array_mut() {
                    ids.push(id.as_str().into());
                }
                let of_part = needs.iter().filter(|(needy, _)| needy == part);
                needed.extend(of_part.map(|(_, need)| format!("{category}/{id} ({need})")));
            }
        }
        if chosen.is_empty() {
            return Err(Error::Operational(
                "there is no attack category to try, so no scan was started".into(),
            ));
        }
        // Only what somebody could take for a part of the scan.
        left_out.extend(off);
        left_out.retain(|left| {
            let category = left.split('/').next().unwrap_or_default();
            wanted.is_empty() || wanted.contains(&category)
        });
        if !left_out.is_empty() {
            self.output.status(&format!(
                "attack categories that are left out: {}",
                left_out.join(", ")
            ));
        }
        if !needed.is_empty() {
            self.output.status(&format!(
                "the service lists prerequisites, which scm does not check, for: {}",
                needed.join(", ")
            ));
        }
        Ok(chosen.into())
    }

    /// The IDs of the prompt sets, if a scan can use each of them.
    async fn prompt_sets(
        &self,
        connection: &Connection,
        client: &RedTeamClient,
        workspace: &Workspace,
    ) -> Result<Vec<String>, Error> {
        let mut sets: Vec<Value> = Vec::new();
        for typed in several(self.matches, "prompt-set") {
            let set = prompt_sets()
                .find(
                    self.program,
                    self.matches,
                    connection,
                    Some(workspace),
                    typed,
                )
                .await?;
            if !sets.iter().any(|known| known["uuid"] == set["uuid"]) {
                sets.push(set);
            }
        }
        let refuse = |set: &Value, why: &str| {
            let label = super::prompt_sets::label(set);
            Err(Error::Operational(format!(
                "{label} {why}, so no scan was started"
            )))
        };
        for set in &sets {
            if set["archive"] == true {
                return refuse(
                    set,
                    "is archived, and `prompt-sets unarchive` brings it back",
                );
            }
            // The service need not say how many there are.
            let has_none = |count: &str| set["stats"][count].as_f64() == Some(0.0);
            if has_none("total_prompts") || has_none("active_prompts") {
                return refuse(set, "has no prompts that are active");
            }
        }
        let options = without_response_defaults()?;
        let usable = client
            .custom_attacks()
            .list_active_prompt_sets(Some(&options))
            .await?;
        let usable = to_json(usable)?;
        // An answer without the list is no empty list.
        let usable = usable["data"]
            .as_array()
            .ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        let is_usable = |set: &&Value| {
            let is_it = |one: &Value| IdForm::Uuid.is_same(text(one, "uuid"), text(set, "uuid"));
            usable.iter().any(is_it)
        };
        if let Some(set) = sets.iter().find(|set| !is_usable(set)) {
            return refuse(
                set,
                "is not one that the service offers for scans: it does not offer a set without prompts, for \
                 example",
            );
        }
        Ok(sets
            .iter()
            .map(|set| text(set, "uuid").to_owned())
            .collect())
    }

    /// Starts the scan with one request, which is never repeated.
    async fn start(
        &self,
        client: &RedTeamClient,
        request: &Value,
        target: &Value,
    ) -> Result<Value, Error> {
        let target = text(target, "uuid");
        let lost = |why: &str| {
            Error::may_have_acted(why).with_advice(&format!(
                "a scan that was started is billed, so before you try again, look for a new one with the name {} \
                 with `{}`",
                text(request, "name"),
                self.spell(&format!("airs redteam scans list --target-id {target}"))
            ))
        };
        let body: JobCreateRequest = serde_json::from_value(request.clone())
            .map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let options = without_response_defaults()?;
        let answer = client.scans().create(&body, Some(&options)).await;
        let scan = match answer {
            Ok(scan) => to_json(scan)?,
            Err(error) if is_refused(&error) => {
                return Err(Error::Operational(format!(
                    "{}; no scan was started",
                    explain(&error)
                )));
            }
            Err(error) => return Err(lost(&explain(&error))),
        };
        let id = text(&scan, "uuid");
        if !IdForm::Uuid.fits(id) {
            return Err(lost("the service answered without the ID of a scan"));
        }
        let is_it = scan["name"] == request["name"]
            && scan["job_type"] == request["job_type"]
            && IdForm::Uuid.is_same(text(&scan, "target_id"), target);
        if !is_it {
            return Err(lost(&format!(
                "the service answered with the scan {id}, which has another name, type or target"
            )));
        }
        Ok(scan)
    }

    /// Waits until the scan has ended. An end that is no success is an error.
    async fn wait(&self, client: &RedTeamClient, id: &str) -> Result<Value, Error> {
        let limit = self.matches.get_one::<u32>("wait-timeout").copied();
        let limit = Duration::from_secs(limit.unwrap_or_default().into());
        let mut last = String::new();
        let mut say = |key: &str, message: &str| {
            if last != key {
                self.output.status(message);
                key.clone_into(&mut last);
            }
        };
        let look = async || {
            let options = without_response_defaults()?;
            let scan = match client.scans().get(id, Some(&options)).await {
                Ok(scan) => to_json(scan)?,
                Err(error) if may_pass(&error) => {
                    let missing = format!("no usable answer yet, because {}", explain(&error));
                    say(&missing, &missing);
                    return Ok(Look::NotYet(missing));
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
            if has_ended(&scan) {
                return Ok(Look::Done(scan));
            }
            match scan["status"].as_str() {
                Some(status @ ("INIT" | "QUEUED" | "RUNNING")) => {
                    let count = |field: &str| scan[field].as_u64();
                    let (tenths, progress) = match (count("completed"), count("total")) {
                        (Some(done), Some(all)) if all > 0 => (
                            done.saturating_mul(10) / all,
                            format!(", with {done} of {all} done"),
                        ),
                        _ => (0, String::new()),
                    };
                    let missing = format!("the scan is {status}{progress}");
                    say(&format!("{status} {tenths}"), &missing);
                    Ok(Look::NotYet(missing))
                }
                status => Err(Error::Operational(format!(
                    "{}, so nobody can say whether it has ended",
                    status.map_or(
                        "the answer for the scan has no status".into(),
                        |status| format!(
                            "the scan has the status {status}, which scm does not know"
                        )
                    )
                ))),
            }
        };
        let scan = until_done(&client.client().session(), limit, look).await?;
        let status = text(&scan, "status");
        if matches!(status, "FAILED" | "ABORTED") {
            return Err(Error::Operational(format!(
                "the scan {id} has ended with the status {status}; `{}` shows more",
                self.spell(&format!("airs redteam scans get {id}"))
            )));
        }
        self.output
            .status(&format!("the scan {id} has ended with the status {status}"));
        if let Some(note) = what_is_missing(&scan) {
            self.output.status(note);
        }
        let outputs = scan["report_stats"]["output_completion_percentage"].as_f64();
        if let Some(outputs) = outputs.filter(|outputs| *outputs < 100.0) {
            self.output.status(&format!(
                "only {outputs} % of the attacks got a complete answer, so the score leaves some out"
            ));
        }
        Ok(scan)
    }
}
