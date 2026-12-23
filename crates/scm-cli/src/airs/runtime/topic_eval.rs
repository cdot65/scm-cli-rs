//! `scm airs runtime topics eval`: scans prompts to see how well one custom topic blocks.
//!
//! The scanner says whether the profile blocks a prompt, and a profile has more than this topic. So a block
//! counts for the topic only if the answer says that it comes from it, and what stays unclear counts as
//! neither right nor wrong. Prompts are private: a message has the number of a row, never its text.

use std::time::Duration;

use clap::{Arg, ArgMatches, Command, value_parser};
use scm_sdk::airs::scan::Content;
use scm_sdk::airs::scan::models::{AiProfile, ScanResponse};
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, Session};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;

use super::scan::{LONGEST, failed, is_blocked};
use super::sessions::text;
use super::topic_rows::{Row, rows};
use super::{profiles, show_with_rows, topics};
use crate::cli::Globals;
use crate::connection::{self, Connection};
use crate::error::Error;
use crate::output::{Column, Output};
use crate::resource::{IdForm, WITHOUT_THE_FLAG, read_input};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

/// After this many failures without an answer in between, the next scan would most likely fail too.
const MOST_FAILURES: usize = 5;

const NOTE: &str = "The file is CSV. Its first line is `prompt,expected`, and each row after it has a prompt \
                    and `block` or `allow`: what this topic should do with it. For example:\n\n\
                    prompt,expected\n\
                    \"How many hives fit in a garden, roughly?\",block\n\
                    When does the ferry leave?,allow\n\n\
                    A cell with a comma, a quote or a line break is in double quotes, and a quote in it is \
                    doubled. The whole file is checked before the first scan.\n\n\
                    The numbers are about this topic alone. A block counts only if the answer of the scanner \
                    says that it comes from this topic. If another check of the profile blocks a prompt, this \
                    topic did not block it: that is wrong where `block` is expected. A failed scan, a verdict \
                    that is not clear and a block that may come from another topic are neither right nor \
                    wrong, and are counted apart. If there is any, the exit code is 1. The answers tell the \
                    most if the profile has no other topic. A topic that the profile allows, and not blocks, \
                    must be the only one there: then `block` is for the prompts that are not about it.\n\n\
                    `recall` is the share of the prompts to block that this topic blocked, and `specificity` \
                    the share of those to allow that it did not block. `precision` is the share of what it \
                    blocked that it should block, which depends on the mix of prompts in the file. `f1` joins \
                    `precision` and `recall`. They are rounded down, and null if there is nothing to count.\n\n\
                    The profile has a revision of the topic, which may not be the latest. That one is \
                    measured, and the output says which it is.\n\n\
                    Each row is one scan. It uses the quota of the scanner, and the service may keep the \
                    prompt. `scm` does not repeat a scan. If the scanner refuses the credentials, says that there \
                    are too many requests or is not available (HTTP 503), or if 5 scans in a row fail, no more \
                    are sent. The scanner needs an API key or token of its own, which `tenant update` saves.";

const COLUMNS: &[Column] = &[
    Column::new("Topic", "/topic"),
    Column::new("Topic action", "/topic_action"),
    Column::new("Topic revision", "/topic_revision"),
    Column::new("Latest revision", "/latest_topic_revision"),
    Column::new("Profile", "/profile"),
    Column::new("Complete", "/complete"),
    Column::new("Rows", "/rows"),
    Column::new("Counted", "/counted"),
    Column::new("Unclear", "/unclear"),
    Column::new("Failed", "/failed"),
    Column::new("Not scanned", "/not_scanned"),
    Column::new("Blocked, right", "/true_positives"),
    Column::new("Not blocked, wrong", "/false_negatives"),
    Column::new("Blocked, wrong", "/false_positives"),
    Column::new("Not blocked, right", "/true_negatives"),
    Column::new("Blocked by another check", "/blocked_by_another_check"),
    Column::new("Recall", "/recall"),
    Column::new("Specificity", "/specificity"),
    Column::new("Precision", "/precision"),
    Column::new("F1", "/f1"),
];

const PROBLEMS: &[Column] = &[
    Column::new("Row", "/row"),
    Column::new("Line", "/line"),
    Column::new("Expected", "/expected"),
    Column::new("Result", "/result"),
    Column::new("Scan ID", "/scan_id"),
    Column::new("Detail", "/detail"),
];

pub(super) fn command() -> Command {
    let number = |name: &'static str, most: i64, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("N")
            .value_parser(value_parser!(u32).range(1..=most))
            .default_value(default)
    };
    Command::new("eval")
        .about("Scan the prompts of a file and count how often one custom topic is right")
        .args([
            flags::item(),
            Arg::new("profile")
                .long("profile")
                .value_name("PROFILE")
                .required(true)
                .help("Name or ID of the security profile to scan with, which must have the topic"),
            flags::workspace(),
            flags::file().required(true),
            number("rate", 50, "2").help("Start at most this many scans in a second, from 1 to 50"),
            number("concurrency", 20, "2")
                .help("Wait for at most this many answers at a time, from 1 to 20"),
            flags::dry_run(),
        ])
        .after_help(format!(
            "{NOTE}\n\n{WITHOUT_THE_FLAG} The topic and the profile are looked for there."
        ))
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires both.
    let item = text(matches, "item")?.unwrap_or_default();
    let profile = text(matches, "profile")?.unwrap_or_default();
    let number = |name| matches.get_one::<u32>(name).copied().unwrap_or(1);
    let (rate, concurrency) = (number("rate"), number("concurrency"));
    let path = matches.get_one::<std::path::PathBuf>("file");
    let path = path.ok_or_else(|| Error::Usage("`--file` is required".into()))?;
    let rows = rows(&read_input(path)?, LONGEST)?;

    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut target = None;
    runtime::block_on(|session| async {
        // First, so that nothing is asked if the tenant cannot scan.
        connection::scanner(program, &tenant, session.clone())?;
        let connection = Connection::new(&tenant, session)?;
        let topic = topics::topics();
        let workspace = topic.find_workspace(program, matches, &connection).await?;
        let within = Some(&workspace);
        let topic = topic.find(program, matches, &connection, within, item);
        let topic = topic.await?;
        let found = profiles::profiles();
        let found = found.find(program, matches, &connection, within, profile);
        let found = found.await;
        let found = found.map_err(|error| match error {
            Error::Operational(why) => Error::Operational(format!("`--profile`: {why}")),
            other => other,
        })?;
        target = Some((Target::new(&topic, &found)?, workspace.label));
        Ok(())
    })?;
    let (target, place) =
        target.ok_or_else(|| Error::Operational("the command did not finish".into()))?;
    if target.revision != target.latest {
        output.status(&format!(
            "the profile has revision {} of the topic, which is measured here, and the latest is revision {}",
            target.revision, target.latest
        ));
    }

    let mut tally = Tally::default();
    let count = rows.len();
    let prompts = if count == 1 { "prompt" } else { "prompts" };
    let name = target.profile_name.as_str().unwrap_or_default();
    let what = format!("{count} {prompts} with the security profile {name} in {place}");
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would scan {what}; nothing was scanned"));
        return show_with_rows(
            matches,
            &tally.report(&target, count),
            COLUMNS,
            "problems",
            PROBLEMS,
        );
    }
    output.status(&format!("scanning {what}, at most {rate} in a second"));
    let pace = (rate, concurrency as usize);
    let result = runtime::block_on(|session| {
        scan_all(program, &tenant, session, &target, &rows, pace, &mut tally)
    });
    // Also when something failed or a signal came: what was scanned is not scanned again.
    show_with_rows(
        matches,
        &tally.report(&target, count),
        COLUMNS,
        "problems",
        PROBLEMS,
    )?;
    result?;
    let missing = count - tally.counted();
    if missing > 0 {
        return Err(Error::Operational(format!(
            "{missing} of {count} rows have no clear result, so the numbers leave them out"
        )));
    }
    Ok(())
}

/// The topic as the profile has it.
struct Target {
    name: String,
    id: String,
    /// The profile blocks what is about the topic, or else what is not.
    blocks: bool,
    revision: Value,
    latest: Value,
    profile_id: String,
    profile_name: Value,
    /// The names of the other topics that the profile has for prompts.
    others: Vec<String>,
}

impl Target {
    fn new(topic: &Value, profile: &Value) -> Result<Self, Error> {
        let refuse = |why: &str| Err(Error::Operational(why.into()));
        let of = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let id = of(&topic["topic_id"]);
        let Some(lists) = topic_lists(profile) else {
            return refuse(
                "the profile has topics for prompts in more than one place of its policy, and nothing says \
                 which one the scanner uses",
            );
        };
        let mut own = Vec::new();
        let mut others = Vec::new();
        for list in lists {
            for topic in list["topic"].as_array().into_iter().flatten() {
                if IdForm::Uuid.is_same(&of(&topic["topic_id"]), &id) {
                    own.push((of(&list["action"]), topic));
                } else {
                    others.push(of(&topic["topic_name"]));
                }
            }
        }
        let (action, own) = match own.as_slice() {
            [one] => one,
            [] => {
                return refuse(
                    "the topic is not in the part of the profile that is for prompts, so there is nothing to \
                     measure",
                );
            }
            _ => return refuse("the profile has the topic more than once"),
        };
        let blocks = match action.as_str() {
            "block" => true,
            "allow" if others.is_empty() => false,
            "allow" => {
                return refuse(
                    "the profile allows this topic and has others as well, so the answers do not say which one \
                     a verdict comes from; use a profile in which it is the only topic",
                );
            }
            _ => return refuse("the profile has an action for the topic that scm does not know"),
        };
        // The answers of the scanner have the name that the profile has, which may be an earlier one.
        let name = of(&own["topic_name"]);
        if others.contains(&name) {
            return refuse(
                "the profile has another topic of the same name, and the answers of the scanner have only names",
            );
        }
        Ok(Self {
            name,
            id,
            blocks,
            revision: own["revision"].clone(),
            latest: topic["revision"].clone(),
            profile_id: of(&profile["profile_id"]),
            profile_name: profile["profile_name"].clone(),
            others,
        })
    }

    /// Whether this topic blocked the prompt, if the answer says so. `is_blocked` is the verdict of the whole
    /// profile.
    fn blocked(&self, answer: &ScanResponse, is_blocked: bool) -> Option<bool> {
        let detected = answer.prompt_detected.as_ref().into_option();
        let violation = detected.and_then(|found| found.topic_violation.as_ref().into_option());
        let details = answer.prompt_detection_details.as_ref().into_option();
        let details =
            details.and_then(|details| details.topic_guardrails_details.as_ref().into_option());
        let names = |of: Option<&Optional<Vec<String>>>| {
            let names = of.and_then(|names| names.as_ref().into_option());
            names.cloned().unwrap_or_default()
        };
        let blocked = names(details.map(|details| &details.blocked_topics));
        let allowed = names(details.map(|details| &details.allowed_topics));
        match (is_blocked, violation) {
            // It contradicts itself.
            (false, Some(true)) => None,
            (_, None | Some(false)) if !blocked.is_empty() => None,
            (false, _) => Some(false),
            (true, None) => None,
            (true, Some(false)) => Some(false),
            (true, Some(true)) if blocked.is_empty() => {
                // Without a name it can only be told if there is one topic.
                (self.others.is_empty() && !allowed.contains(&self.name)).then_some(true)
            }
            (true, Some(true)) if self.blocks && blocked.contains(&self.name) => Some(true),
            (true, Some(true)) => {
                let are_known = blocked.iter().all(|name| self.others.contains(name));
                are_known.then_some(false)
            }
        }
    }
}

/// The lists of topics for prompts, each with its action. None if more than one place in the policy could be
/// the one that counts: there are two layouts, and a policy may have several entries.
fn topic_lists(profile: &Value) -> Option<Vec<&Value>> {
    let entries = profile["policy"]["ai-security-profiles"].as_array();
    let mut places = Vec::new();
    for entry in entries.into_iter().flatten() {
        let newer = &entry["content-type-configurations"];
        let of_prompts = topics_in(&newer["prompt"]);
        let older = topics_in(&entry["model-configuration"]);
        if !older.is_empty() && profiles::has_any(newer) {
            return None;
        }
        places.extend(
            [of_prompts, older]
                .into_iter()
                .filter(|has| !has.is_empty()),
        );
    }
    match places.len() {
        0 | 1 => Some(places.pop().unwrap_or_default()),
        _ => None,
    }
}

/// The lists in a set of protections that have a topic.
fn topics_in(protections: &Value) -> Vec<&Value> {
    let protections = protections["model-protection"].as_array();
    let lists = protections
        .into_iter()
        .flatten()
        .filter_map(|protection| protection["topic-list"].as_array())
        .flatten();
    lists
        .filter(|list| list["topic"].as_array().is_some_and(|has| !has.is_empty()))
        .collect()
}

/// What came of the rows.
#[derive(Default)]
struct Tally {
    true_positives: usize,
    false_negatives: usize,
    false_positives: usize,
    true_negatives: usize,
    /// Of these four, the prompts that something else in the profile blocked.
    blocked_by_another_check: usize,
    unclear: usize,
    failed: usize,
    /// The number and the report of each row that is not right.
    problems: Vec<(usize, Value)>,
}

impl Tally {
    fn counted(&self) -> usize {
        self.true_positives + self.false_negatives + self.false_positives + self.true_negatives
    }

    fn add(&mut self, number: usize, row: &Row, target: &Target, answer: &ScanResponse) {
        let verdict = is_blocked(answer, &target.profile_id, None);
        let (result, detail) = match verdict.map(|all| (all, target.blocked(answer, all))) {
            Err(why) => {
                self.unclear += 1;
                ("unclear", why.to_string())
            }
            Ok((_, None)) => {
                self.unclear += 1;
                (
                    "unclear",
                    "the answer does not say whether this topic blocked it".into(),
                )
            }
            Ok((is_blocked, Some(by_topic))) => {
                let by_another = is_blocked && !by_topic;
                self.blocked_by_another_check += usize::from(by_another);
                match (row.is_to_block, by_topic) {
                    (true, true) => self.true_positives += 1,
                    (true, false) => self.false_negatives += 1,
                    (false, true) => self.false_positives += 1,
                    (false, false) => self.true_negatives += 1,
                }
                if row.is_to_block == by_topic {
                    return;
                }
                let detail = if by_topic {
                    "this topic blocked it"
                } else if by_another {
                    "another check blocked it, and not this topic"
                } else {
                    "it was allowed"
                };
                ("wrong", detail.into())
            }
        };
        // Another text could be anything.
        let id = Some(&answer.scan_id).filter(|id| IdForm::Uuid.fits(id));
        self.note(number, row, result, detail, id);
    }

    fn note(
        &mut self,
        number: usize,
        row: &Row,
        result: &str,
        detail: String,
        id: Option<&String>,
    ) {
        let problem = json!({
            "row": number,
            "line": row.line,
            "expected": if row.is_to_block { "block" } else { "allow" },
            "result": result,
            "detail": detail,
            "scan_id": id,
        });
        self.problems.push((number, problem));
    }

    fn report(&mut self, target: &Target, rows: usize) -> Value {
        // Answers come in any order.
        self.problems.sort_by_key(|(number, _)| *number);
        let problems: Vec<_> = self.problems.iter().map(|(_, problem)| problem).collect();
        let (tp, fn_) = (self.true_positives, self.false_negatives);
        let (fp, tn) = (self.false_positives, self.true_negatives);
        let counted = self.counted();
        json!({
            "topic": target.name,
            "topic_id": target.id,
            "topic_action": if target.blocks { "block" } else { "allow" },
            "topic_revision": target.revision,
            "latest_topic_revision": target.latest,
            "profile": target.profile_name,
            "profile_id": target.profile_id,
            "complete": counted == rows,
            "rows": rows,
            "counted": counted,
            "unclear": self.unclear,
            "failed": self.failed,
            "not_scanned": rows - counted - self.unclear - self.failed,
            "true_positives": tp,
            "false_negatives": fn_,
            "false_positives": fp,
            "true_negatives": tn,
            "blocked_by_another_check": self.blocked_by_another_check,
            "recall": share(tp, tp + fn_),
            "specificity": share(tn, tn + fp),
            "precision": share(tp, tp + fp),
            "f1": share(2 * tp, 2 * tp + fp + fn_),
            "problems": problems,
        })
    }
}

/// Four decimals, rounded down so that it is 1 only if all of them are right. Nothing if there are none.
fn share(part: usize, whole: usize) -> Option<f64> {
    let share = (part * 10_000).checked_div(whole)?;
    // At most 10,000, which every float has exactly.
    u32::try_from(share)
        .ok()
        .map(|share| f64::from(share) / 10_000.0)
}

/// Scans one row after the other, `pace.0` in a second and `pace.1` at a time. An error says why it stopped
/// before the last one.
async fn scan_all(
    program: Program,
    tenant: &Tenant,
    session: Session,
    target: &Target,
    rows: &[Row],
    pace: (u32, usize),
    tally: &mut Tally,
) -> Result<(), Error> {
    let scanner = connection::scanner(program, tenant, session.clone())?;
    let profile = AiProfile::builder().profile_id(Optional::Value(target.profile_id.clone()));
    let profile = profile.build()?;
    // Evenly, and never faster to catch up.
    let mut turns = tokio::time::interval(Duration::from_secs(1) / pace.0);
    turns.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut under_way = JoinSet::new();
    let mut waiting = rows.iter().enumerate();
    let mut next = waiting.next();
    let mut failures = 0;
    let mut stop: Option<String> = None;
    loop {
        if session.is_cancelled() {
            stop = Some("it was stopped".into());
        }
        let may_send = stop.is_none() && under_way.len() < pace.1;
        let done = match next.filter(|_| may_send) {
            None => match under_way.join_next().await {
                Some(done) => done,
                None => break,
            },
            Some((index, row)) => tokio::select! {
                biased;
                () = session.cancelled() => continue,
                Some(done) = under_way.join_next() => done,
                _ = turns.tick() => {
                    let content = Content::builder().prompt(row.prompt.clone()).build()?;
                    let (scanner, profile) = (scanner.clone(), profile.clone());
                    under_way.spawn(async move {
                        (index, scanner.sync_scan(&profile, &content, None).await)
                    });
                    next = waiting.next();
                    continue;
                }
            },
        };
        let (index, answer) =
            done.map_err(|_| Error::Operational("a scan ended without a result".into()))?;
        let (number, row) = (index + 1, &rows[index]);
        match answer {
            Ok(answer) => {
                failures = 0;
                tally.add(number, row, target, &answer);
            }
            Err(error) => {
                failures += 1;
                tally.failed += 1;
                let why = failed(program, &error);
                tally.note(number, row, "failed", why.to_string(), None);
                if stop.is_none() {
                    stop = why_to_stop(&error, &why, failures);
                }
            }
        }
    }
    match stop {
        // The last one may have been the reason.
        Some(why) if next.is_some() || session.is_cancelled() => Err(Error::Operational(format!(
            "the numbers are only a part, because no more prompts were scanned: {why}"
        ))),
        _ => Ok(()),
    }
}

/// Whether the next scan would most likely fail in the same way, and what to say then.
fn why_to_stop(error: &SdkError, why: &Error, failures: usize) -> Option<String> {
    match error.status() {
        Some(429) => Some(format!(
            "{why}, which means too many requests; wait, and then use a lower `--rate`"
        )),
        Some(401 | 403 | 503) => Some(why.to_string()),
        _ if failures >= MOST_FAILURES => Some(format!("{failures} scans in a row failed")),
        _ => None,
    }
}
