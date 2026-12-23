//! `scm airs runtime topics apply` and `revert`. Both change a security profile: one puts a topic in, the other
//! takes it out and then deletes it.
//!
//! The service has no change that depends on the revision, so the profile is read right before it is sent, and
//! the number of the new revision tells whether somebody else came in between.

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::management::models::{CreateSecurityProfileRequest, SecurityProfile};
use scm_sdk::airs::management::{ProfilesClient, TopicsClient};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use super::profile_prune::{client, some};
use super::profile_revisions::number;
use super::profiles::{every, named_by_flag, profiles};
use super::sessions::text;
use super::topic_lists::{DIRECTIONS, Place, fitting, has, id_of, is_put_in, put_in, take_out};
use super::{connect, is_refused, topics::topics};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::resource::{IdForm, WITHOUT_THE_FLAG, Workspace};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

const APPLIED: &[Column] = &[
    Column::new("Topic", "/topic"),
    Column::new("Topic ID", "/topic_id"),
    Column::new("Topic revision", "/topic_revision"),
    Column::new("Intent", "/intent"),
    Column::new("Direction", "/direction"),
    Column::new("Profile", "/profile"),
    Column::new("Profile ID", "/profile_id"),
    Column::new("Profile revision", "/profile_revision"),
    Column::new("Previous profile revision", "/previous_profile_revision"),
    Column::new("Profile result", "/profile_result"),
];

const REVERTED: &[Column] = &[
    Column::new("Topic", "/topic"),
    Column::new("Topic ID", "/topic_id"),
    Column::new("Topic result", "/topic_result"),
    Column::new("Directions", "/directions"),
    Column::new("Profile", "/profile"),
    Column::new("Profile ID", "/profile_id"),
    Column::new("Profile revision", "/profile_revision"),
    Column::new("Previous profile revision", "/previous_profile_revision"),
    Column::new("Profile result", "/profile_result"),
];

const LAST_WINS: &str = "`scm` reads the profile and sends all of it back with this one difference. If somebody \
                         else changes it in the same moment, the last change wins, and a message says that this \
                         may have happened.";

pub(super) fn apply_command() -> Command {
    let one_of = |name: &'static str, value: &'static str, values: &[&'static str]| {
        let arg = Arg::new(name).long(name).value_name(value);
        arg.value_parser(PossibleValuesParser::new(values.to_vec()))
    };
    Command::new("apply")
        .about("Put the latest revision of one custom topic in a security profile")
        .args([
            flags::item(),
            profile_flag("Name or ID of the security profile to change"),
            one_of("intent", "INTENT", &["block", "allow"])
                .required(true)
                .help("Which list of the profile the topic goes in"),
            one_of("direction", "DIRECTION", &DIRECTIONS).help(
                "What the topic is for, if the profile has protections for each direction",
            ),
            flags::workspace(),
            flags::dry_run(),
        ])
        .after_help(format!(
            "This changes the profile, which gets a new revision with a new ID. The topic is then in the list \
             once: an earlier revision of it makes room for the latest, and it leaves the other list. If it is \
             there already, nothing is sent.\n\n\
             A policy has protections for each direction, and then `--direction` is required, or one set for all \
             of them, and then the flag is an error. `scm` never turns one into the other.\n\n\
             The lists have an action for all other texts too, as far as is known: those that are about none of \
             the topics. If the profile has no other topic there, that action becomes the opposite of the \
             intent. So a topic to allow, alone, means that everything else is blocked, and a topic to block, \
             alone, that everything else is allowed. A message says so if the action changes. If the profile \
             has others, the action stays, and a message says if it does not fit.\n\n\
             {LAST_WINS}\n\n{WITHOUT_THE_FLAG} The topic and the profile are looked for there."
        ))
}

pub(super) fn revert_command() -> Command {
    Command::new("revert")
        .about("Take one custom topic out of a security profile and then delete the topic")
        .args([
            flags::item(),
            profile_flag("Name or ID of the security profile to take the topic out of"),
            flags::workspace(),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(format!(
            "These are two steps, and the second one usually fails. The first changes the profile, which gets a \
             new revision with a new ID, and the topic leaves every direction and every list in it. The revision \
             before that stays, and still has the topic. While any revision of a profile has it, the service may \
             refuse to delete it, with HTTP 409. The profile is changed all the same: the error says so, and \
             the exit code is 1. If nobody needs the old revisions, delete them with `profiles prune`, and then \
             the topic with `topics delete`.\n\n\
             If the topic was the last one in its place, the action for all other texts there becomes `allow`, \
             because without a topic `block` could stop everything. If only topics to block are left, it \
             stays, and a message says if every text may then be blocked.\n\n\
             {LAST_WINS}\n\n{WITHOUT_THE_FLAG} The topic and the profile are looked for there."
        ))
}

fn profile_flag(help: &'static str) -> Arg {
    let flag = Arg::new("profile").long("profile").value_name("PROFILE");
    flag.required(true).help(help)
}

/// A topic and a profile, as they were found in one workspace.
struct Pair {
    workspace: Workspace,
    topic: Value,
    profile: Value,
}

impl Pair {
    async fn find(
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        workspace: Workspace,
    ) -> Result<Self, Error> {
        let item = text(matches, "item")?.unwrap_or_default();
        let topic = topics();
        let topic = topic.find(program, matches, connection, Some(&workspace), item);
        let topic = topic.await?;
        // Last, so that as little time as possible passes before it is sent.
        let profile = named_by_flag(program, matches, connection, &workspace).await?;
        Ok(Self {
            workspace,
            topic,
            profile,
        })
    }

    fn topic_id(&self) -> &str {
        self.topic["topic_id"].as_str().unwrap_or_default()
    }

    fn topic(&self) -> String {
        let name = self.topic["topic_name"].as_str().unwrap_or_default();
        format!("the custom topic {name} (ID {})", self.topic_id())
    }

    fn profile(&self) -> String {
        let name = self.profile["profile_name"].as_str().unwrap_or_default();
        format!("the security profile {name}")
    }

    /// The profile with its revision and its workspace.
    fn target(&self) -> String {
        let (profile, revision) = (self.profile(), &self.profile["revision"]);
        format!(
            "{profile} (revision {revision}) in {}",
            self.workspace.label
        )
    }

    /// The fields that both reports have, before anything is changed.
    fn report(&self, result: &str) -> Value {
        json!({
            "topic": self.topic["topic_name"],
            "topic_id": self.topic["topic_id"],
            "profile": self.profile["profile_name"],
            "profile_id": self.profile["profile_id"],
            "profile_revision": self.profile["revision"],
            "previous_profile_revision": null,
            "profile_result": result,
        })
    }

    /// Sends the policy of `changed` with all else that the profile has.
    fn body(
        &self,
        program: Program,
        matches: &ArgMatches,
        changed: &Value,
    ) -> Result<Option<Value>, Error> {
        let changes = json!({"policy": changed["policy"]});
        profiles().changed(program, matches, &self.profile, &changes)
    }
}

/// The same error with the workspace, because an advice in it is only right for that one.
fn in_place(workspace: &Workspace, error: Error) -> Error {
    match error {
        Error::Operational(why) => Error::Operational(format!("in {}: {why}", workspace.label)),
        other => other,
    }
}

async fn send(client: &ProfilesClient, found: &Value, body: Value) -> SdkResult<SecurityProfile> {
    let body: CreateSecurityProfileRequest =
        serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let id = found["profile_id"].as_str().unwrap_or_default();
    client.update(id, &body, None).await
}

/// Notes the new revision in the report, and returns what to say of it.
fn note_change(report: &mut Value, answer: &SecurityProfile) -> String {
    let id = answer.profile_id.as_ref().into_option();
    let (before, now) = (report["profile_revision"].take(), number(answer));
    report["profile_id"] = json!(id);
    report["profile_revision"] = json!(now);
    report["previous_profile_revision"] = before;
    report["profile_result"] = "changed".into();
    let now = now.map_or_else(|| "a new revision".into(), |now| format!("revision {now}"));
    let id = id.map_or_else(
        || "an ID that the service did not say".into(),
        |id| format!("the ID {id}"),
    );
    format!("{now} and {id}")
}

/// Points out a change that may be lost. Each change counts one up.
fn note_gap(output: &Output, program: Program, report: &Value) {
    let numbers = ["previous_profile_revision", "profile_revision"].map(|at| report[at].as_u64());
    if let [Some(before), Some(now)] = numbers
        && now != before + 1
    {
        output.status(&format!(
            "the profile went from revision {before} to {now}, so somebody else may have changed it in between, \
             and that change may be lost; look at both with `{}`",
            program.spell("airs runtime profiles revisions")
        ));
    }
}

/// The profile in the answer to a change, if it shows the policy. The service may leave that out.
fn with_policy(answer: &SecurityProfile) -> Option<Value> {
    let answer = serde_json::to_value(answer).unwrap_or_default();
    (!answer["policy"].is_null()).then_some(answer)
}

pub(super) fn apply(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Before anything is asked.
    text(matches, "item")?;
    text(matches, "profile")?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut report = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let topics = topics();
        let workspace = topics.find_workspace(program, matches, &connection);
        let workspace = workspace.await?;
        let here = workspace.clone();
        let applied = async {
            let pair = Pair::find(program, matches, &connection, workspace).await?;
            apply_to(program, matches, &output, &connection, &pair).await
        };
        report = applied.await.map_err(|error| in_place(&here, error))?;
        Ok(())
    })?;
    output.item(APPLIED, &report)
}

async fn apply_to(
    program: Program,
    matches: &ArgMatches,
    output: &Output,
    connection: &Connection,
    pair: &Pair,
) -> Result<Value, Error> {
    let of = |name| matches.get_one::<String>(name).map(String::as_str);
    let (intent, direction) = (of("intent").unwrap_or_default(), of("direction"));
    let mut changed = pair.profile.clone();
    let put = put_in(&mut changed, direction, intent, &pair.topic)?;
    let mut report = pair.report("unchanged");
    report["topic_revision"] = pair.topic["revision"].clone();
    report["intent"] = intent.into();
    report["direction"] = json!(direction);
    let topic = format!("{}, revision {},", pair.topic(), pair.topic["revision"]);
    let list = match direction {
        Some(direction) => format!("the list `{intent}` for `{direction}` of"),
        None => format!("the list `{intent}` of"),
    };
    let target = pair.target();
    let body = pair.body(program, matches, &changed)?;
    let fits = fitting(intent);
    if !put.is_new_action && put.action != fits {
        output.status(&format!(
            "the topic guardrails there keep the action {}, which as far as is known is for texts that are about \
             none of the topics; a topic to {intent} may make no difference unless it is `{fits}`, and only \
             `{}` can change it",
            quoted(&put.action),
            program.spell("airs runtime profiles import")
        ));
    }
    let Some(body) = body else {
        output.status(&format!(
            "{topic} is in {list} {target} already; nothing changed"
        ));
        return Ok(report);
    };
    if !put.before.is_empty() {
        output.status(&format!("the profile has {}", places(&put.before)));
    }
    let had_action = !put.old_action.is_null();
    if put.is_new_action && (had_action || fits == "block") {
        let old =
            had_action.then(|| format!(" in place of the action {}", quoted(&put.old_action)));
        let then = if fits == "block" {
            "blocked"
        } else {
            "allowed"
        };
        output.status(&format!(
            "it is the only topic there, so the topic guardrails there get the action `{fits}`{}: as far as is \
             known, texts that are not about this topic are then {then}",
            old.unwrap_or_default()
        ));
    }
    if matches.get_flag("dry-run") {
        output.status(&format!(
            "dry run: would put {topic} in {list} {target}; nothing changed"
        ));
        report["profile_result"] = "would change".into();
        return Ok(report);
    }
    let answer = send(&client(connection, &pair.workspace)?, &pair.profile, body).await;
    let profile = pair.profile();
    let answer = answer.map_err(|error| {
        let is_lost = !is_refused(&error);
        let error = Error::from(error);
        Error::Operational(if is_lost {
            format!(
                "it is not known whether {profile} was changed: {error}; the same command again changes nothing \
                 if the topic is there"
            )
        } else {
            format!("{profile} was not changed: {error}")
        })
    })?;
    let is_there = |shown: Value| is_put_in(&shown, direction, intent, &pair.topic);
    if !with_policy(&answer).is_none_or(is_there) {
        return Err(Error::Operational(format!(
            "the service took the change of {profile}, but the answer of the service does not have the topic \
             with revision {} in {list} the profile, and only there; look at the profile with `{}`",
            pair.topic["revision"],
            program.spell("airs runtime profiles get")
        )));
    }
    let now = note_change(&mut report, &answer);
    output.status(&format!(
        "put {topic} in {list} {target}; the profile now has {now}"
    ));
    note_gap(output, program, &report);
    Ok(report)
}

fn quoted(action: &Value) -> String {
    match action.as_str() {
        Some(action) => format!("`{action}`"),
        None => "that they have".into(),
    }
}

/// Where a profile has a topic, and with which revision.
fn places(places: &[Place]) -> String {
    let texts: Vec<_> = places
        .iter()
        .map(|place| {
            let of = place.direction.as_ref();
            let of = of.map(|direction| format!(" for `{direction}`"));
            format!(
                "revision {} of the topic in the list `{}`{}",
                place.revision,
                place.list,
                of.unwrap_or_default()
            )
        })
        .collect();
    some(&texts, ", ")
}

/// What `revert` will do, settled before the question.
struct Plan {
    pair: Pair,
    body: Value,
    places: Vec<Place>,
    has_new_action: bool,
    may_block_all: bool,
    /// How many old revisions have the topic already, of any profile.
    old: usize,
    /// The other profiles whose latest revision has it.
    others: Vec<String>,
}

impl Plan {
    async fn settle(
        program: Program,
        matches: &ArgMatches,
        connection: &Connection,
        workspace: Workspace,
    ) -> Result<Self, Error> {
        let pair = Pair::find(program, matches, connection, workspace).await?;
        let mut changed = pair.profile.clone();
        let taken = take_out(&mut changed, pair.topic_id());
        if taken.places.is_empty() {
            let name = pair.topic["topic_name"].as_str().unwrap_or_default();
            let twin = id_of(&pair.profile, name)
                .map(|id| format!(". It has another topic of the same name, with the ID {id}"));
            return Err(Error::Operational(format!(
                "{} does not have the topic, so nothing was changed{}; `{}` deletes a topic",
                pair.profile(),
                twin.unwrap_or_default(),
                program.spell("airs runtime topics delete")
            )));
        }
        let body = pair.body(program, matches, &changed)?.ok_or_else(|| {
            Error::Operational("the profile would not change, so nothing was changed".into())
        })?;
        let client = client(connection, &pair.workspace)?;
        let latest = every(&client, true).await?;
        let all = every(&client, false).await?;
        let id = |profile: &SecurityProfile| profile.profile_id.as_ref().into_option().cloned();
        let has_topic = |profile: &&SecurityProfile| {
            serde_json::to_value(profile).is_ok_and(|profile| has(&profile, pair.topic_id()))
        };
        let is_this = |profile: &SecurityProfile| {
            let own = pair.profile["profile_id"].as_str().unwrap_or_default();
            id(profile).is_some_and(|id| IdForm::Uuid.is_same(&id, own))
        };
        let others = latest.iter().filter(|profile| !is_this(profile));
        let others = others.filter(has_topic);
        let others = others.map(|profile| profile.profile_name.clone()).collect();
        let old = all.iter().filter(|profile| {
            !is_this(profile) && !latest.iter().any(|latest| id(latest) == id(profile))
        });
        let old = old.filter(has_topic).count();
        Ok(Self {
            pair,
            body,
            places: taken.places,
            has_new_action: taken.has_new_action,
            may_block_all: taken.may_block_all,
            old,
            others,
        })
    }

    /// What still has the topic after the change of the profile.
    fn holders(&self) -> String {
        let mut holders = vec![format!(
            "revision {} of the profile",
            self.pair.profile["revision"]
        )];
        match self.old {
            0 => {}
            1 => holders.push("1 older revision of a profile".into()),
            count => holders.push(format!("{count} older revisions of profiles")),
        }
        match &self.others[..] {
            [] => {}
            [one] => holders.push(format!("the security profile {one}")),
            names => holders.push(format!("the security profiles {}", some(names, ", "))),
        }
        match holders.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, first)) => format!("{} and {last}", first.join(", ")),
            None => String::new(),
        }
    }

    /// Both steps, and why the second will most likely fail.
    fn what(&self) -> String {
        format!(
            "{} out of {} and then delete the topic, which the service will most likely refuse as long as it \
             is in {}",
            self.pair.topic(),
            self.pair.target(),
            self.holders()
        )
    }

    fn report(&self, profile: &str, topic: &str) -> Value {
        let mut report = self.pair.report(profile);
        let mut directions = Vec::new();
        for direction in self.places.iter().filter_map(|it| it.direction.as_ref()) {
            // A policy with several entries can have it more than once.
            if !directions.contains(&direction) {
                directions.push(direction);
            }
        }
        report["directions"] = json!(directions);
        report["topic_result"] = topic.into();
        report
    }
}

const NOT_KNOWN: &str = "not known";
const NOT_TRIED: &str = "not tried";

pub(super) fn revert(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Before anything is asked.
    text(matches, "item")?;
    text(matches, "profile")?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut plan = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let topics = topics();
        let workspace = topics.find_workspace(program, matches, &connection);
        let workspace = workspace.await?;
        let settled = Plan::settle(program, matches, &connection, workspace.clone()).await;
        plan = Some(settled.map_err(|error| in_place(&workspace, error))?);
        Ok(())
    })?;
    let plan = plan.ok_or_else(|| Error::Operational("the command did not finish".into()))?;
    output.status(&format!("the profile has {}", places(&plan.places)));
    if plan.has_new_action {
        output.status(
            "no other topic is left in its place there, so the topic guardrails stay without one, and their \
             action becomes `allow`: as far as is known, `block` would then stop every text",
        );
    }
    if plan.may_block_all {
        output.status(
            "only topics to block are left in its place there, and the topic guardrails keep the action \
             `block`: as far as is known, they may then block every text",
        );
    }
    let what = plan.what();
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would take {what}; nothing changed"));
        return output.item(REVERTED, &plan.report("would change", "would delete"));
    }
    let force = matches.get_flag("force");
    if force {
        output.status(&format!("this will take {what}"));
    }
    confirm(&format!("Take {what}?"), force)?;

    let mut report = plan.report(NOT_TRIED, NOT_TRIED);
    let result = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let done = take_out_and_delete(program, matches, &output, &connection, &plan, &mut report);
        let done = done.await;
        done.map_err(|error| in_place(&plan.pair.workspace, error))
    });
    if report["profile_result"] != NOT_TRIED {
        // Also when something failed: only this says what is changed.
        output.item(REVERTED, &report)?;
    }
    result?;
    output.status(&format!(
        "deleted {} in {}",
        plan.pair.topic(),
        plan.pair.workspace.label
    ));
    Ok(())
}

/// The two steps. Whoever stops has to say what is changed by then.
async fn take_out_and_delete(
    program: Program,
    matches: &ArgMatches,
    output: &Output,
    connection: &Connection,
    plan: &Plan,
    report: &mut Value,
) -> Result<(), Error> {
    let nothing = |why: String| Error::Operational(format!("nothing was changed: {why}"));
    let pair = &plan.pair;
    let clients = async {
        let profiles = client(connection, &pair.workspace)?;
        let topics: TopicsClient = connect(connection.client(Service::Apps)?)?.topics();
        let topics = topics.with_workspace(&pair.workspace.value)?;
        let now = named_by_flag(program, matches, connection, &pair.workspace).await?;
        Ok::<_, Error>((profiles, topics, now))
    };
    let (profiles, topics, now) = clients.await.map_err(|error| nothing(error.to_string()))?;
    let profile = pair.profile();
    if now != pair.profile {
        return Err(nothing(format!(
            "somebody else changed {profile} in the meantime; try again to see what this would do now"
        )));
    }

    let revisions = program.spell("airs runtime profiles revisions");
    let answer = match send(&profiles, &pair.profile, plan.body.clone()).await {
        Ok(answer) => answer,
        Err(error) if !is_refused(&error) => {
            report["profile_result"] = NOT_KNOWN.into();
            return Err(Error::Operational(format!(
                "it is not known whether {profile} was changed, and the topic was not deleted: {}; look at the \
                 profile with `{revisions}` before you try again",
                Error::from(error)
            )));
        }
        Err(error) => return Err(nothing(Error::from(error).to_string())),
    };
    if with_policy(&answer).is_some_and(|shown| has(&shown, pair.topic_id())) {
        report["profile_result"] = NOT_KNOWN.into();
        return Err(Error::Operational(format!(
            "the service took the change of {profile}, but the answer of the service still has the topic, so \
             the topic was not deleted; look at the profile with `{revisions}`"
        )));
    }
    let now = note_change(report, &answer);
    output.status(&format!(
        "took {} out of {}; the profile now has {now}",
        pair.topic(),
        pair.target()
    ));
    note_gap(output, program, report);

    // Never `force_delete`, which skips the checks of the service.
    let Err(error) = topics.delete(pair.topic_id(), None).await else {
        report["topic_result"] = "deleted".into();
        return Ok(());
    };
    let done = format!("{profile} was changed and no longer has the topic: it now has {now}");
    let (is_kept, is_lost) = (error.status() == Some(409), !is_refused(&error));
    report["topic_result"] = if is_lost { NOT_KNOWN } else { "failed" }.into();
    let error = Error::from(error);
    let delete = program.spell("airs runtime topics delete");
    Err(Error::Operational(if is_kept {
        let others = if plan.others.is_empty() {
            ""
        } else {
            "take it out of the other profiles, "
        };
        format!(
            "{done}. But {} is still there, because the service refused to delete it: {error}. Most likely it is \
             still in {}. To delete it, {others}delete the old revisions with `{}` if nobody needs them, and \
             then the topic with `{delete}`, all in the same workspace",
            pair.topic(),
            plan.holders(),
            program.spell("airs runtime profiles prune")
        )
    } else if is_lost {
        format!(
            "{done}. But it is not known whether the topic was deleted: {error}; look for it with `{}`",
            program.spell("airs runtime topics get")
        )
    } else {
        format!("{done}. But the topic was not deleted: {error}; `{delete}` tries it again")
    }))
}
