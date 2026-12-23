//! `scm airs runtime profiles prune`: deletes old revisions of security profiles, and never the latest of one.
//!
//! What goes is settled before the question. It takes two lists that have to agree: the revisions that the
//! service calls the latest, and all of them. If they leave any doubt about which revisions belong together or
//! which one is the latest, nothing is deleted. Before each deletion the latest is looked up again.

use std::cell::RefCell;
use std::collections::BTreeSet;

use clap::{ArgMatches, Command};
use scm_sdk::airs::management::ProfilesClient;
use scm_sdk::airs::management::models::SecurityProfile;
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, RemoteOutcome};
use serde_json::{Value, json};

use super::connect;
use super::profile_revisions::number;
use super::profiles::{every, profiles as resource};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::resource::{IdForm, WITHOUT_THE_FLAG, Workspace};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

const REPORT: &[Column] = &[
    Column::new("Profile", "/profile"),
    Column::new("Revision", "/revision"),
    Column::new("ID", "/id"),
    Column::new("Result", "/result"),
    Column::new("Detail", "/detail"),
];

const FAILED: &str = "failed";

/// How many names or numbers a sentence lists.
const MOST_LISTED: usize = 20;

pub(super) fn command() -> Command {
    Command::new("prune")
        .about("Delete the old revisions of one security profile, or of all, and never the latest")
        .args([
            flags::item().required(false),
            flags::workspace(),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(format!(
            "Every change of a profile leaves the revision before it behind. An old revision still refers to \
             the topics that were in the profile, so the service may refuse to delete such a topic. It may \
             still refuse after this, for example because the latest revision has the topic too.\n\n\
             Revisions belong together by their name, because nothing else in them says so. If it can be \
             seen that this leaves a doubt, nothing is deleted. It cannot always be seen: if two profiles \
             share a name, but the service calls only one of their revisions the latest and no two have the \
             same number, revisions of both may be deleted. `revisions` shows all with one name, so look \
             there first.\n\n\
             The ID changes with every change to the item, so its name is the better choice.\n\n\
             {WITHOUT_THE_FLAG}",
        ))
}

/// One revision of a profile.
#[derive(Clone)]
struct Revision {
    /// As the service spells it.
    id: String,
    number: u64,
}

/// A profile with old revisions.
struct Profile {
    name: String,
    latest: Revision,
    /// The oldest first, so that the one that would take the place of the latest is the last to go.
    old: Vec<Revision>,
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let item = matches.get_one::<String>("item").map(String::as_str);
    let mut settled = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let resource = resource();
        let workspace = resource.find_workspace(program, matches, &connection);
        let workspace = workspace.await?;
        let profiles = settle(&client(&connection, &workspace)?, item).await?;
        settled = Some((workspace, profiles));
        Ok(())
    })?;
    let unfinished = || Error::Operational("the command did not finish".into());
    let (workspace, profiles) = settled.ok_or_else(unfinished)?;
    let count: usize = profiles.iter().map(|profile| profile.old.len()).sum();
    if count == 0 {
        output.status(&format!(
            "there are no old revisions in {}; nothing changed",
            workspace.label
        ));
        return output.list(REPORT, &[]);
    }
    let what = describe(&profiles, count, &workspace);
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would delete {what}; nothing changed"));
        return output.list(REPORT, &rows(&profiles, "would delete"));
    }
    confirm(&format!("Delete {what}?"), matches.get_flag("force"))?;

    let report = RefCell::new(Vec::new());
    let result = runtime::block_on(|session| async {
        let client = client(&Connection::new(&tenant, session)?, &workspace)?;
        let deleted = delete(&client, &profiles, &report).await;
        deleted.map_err(|error| {
            Error::Operational(format!("`prune` stopped in {}: {error}", workspace.label))
        })
    });
    let mut report = report.into_inner();
    if report.is_empty() {
        // Nothing was sent that deletes, and the error says why.
        return result;
    }
    report.extend(rows(&profiles, "not tried").split_off(report.len()));
    // Also when something failed: only this says what is gone.
    output.list(REPORT, &report)?;
    result?;
    let failed = report.iter().filter(|row| row["result"] == FAILED).count();
    if failed > 0 {
        return Err(Error::Operational(format!(
            "{failed} of {} in {} could not be deleted",
            old_revisions(count),
            workspace.label
        )));
    }
    output.status(&format!(
        "deleted {} in {}",
        old_revisions(count),
        workspace.label
    ));
    Ok(())
}

/// The client that acts in `workspace`.
pub(super) fn client(
    connection: &Connection,
    workspace: &Workspace,
) -> Result<ProfilesClient, Error> {
    let client = connect(connection.client(Service::Apps)?)?.profiles();
    Ok(client.with_workspace(&workspace.value)?)
}

/// The profiles that have old revisions: of the one that was typed, or of all.
async fn settle(client: &ProfilesClient, item: Option<&str>) -> Result<Vec<Profile>, Error> {
    let latest = every(client, true).await?;
    let one = item.map(|item| find(&latest, item)).transpose()?;
    let all = every(client, false).await?;
    let names: BTreeSet<&str> = match one {
        Some(one) => [one].into(),
        // Also those of which no revision is called the latest.
        None => latest
            .iter()
            .chain(&all)
            .map(|p| &*p.profile_name)
            .collect(),
    };
    let mut profiles = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        match Profile::new(name, &latest, &all) {
            Ok(profile) => profiles.push(profile),
            Err(why) => problems.push(format!("{name}: {why}")),
        }
    }
    if !problems.is_empty() {
        let hint = if one.is_none() {
            "; to prune only one of the other profiles, give its name"
        } else {
            ""
        };
        return Err(Error::Operational(format!(
            "nothing was deleted, because it is not clear which revisions are old. {}{hint}",
            some(&problems, "; ")
        )));
    }
    profiles.retain(|profile| !profile.old.is_empty());
    Ok(profiles)
}

fn has_id(profile: &SecurityProfile, id: &str) -> bool {
    matches!(&profile.profile_id, Optional::Value(own) if IdForm::Uuid.is_same(own, id))
}

/// The name of the profile with this name or ID.
fn find<'a>(latest: &'a [SecurityProfile], item: &str) -> Result<&'a str, Error> {
    let mut found = latest
        .iter()
        .filter(|profile| profile.profile_name == item || has_id(profile, item));
    match (found.next(), found.next()) {
        (Some(profile), None) => Ok(&profile.profile_name),
        (None, _) => Err(Error::Operational(
            "no security profile with that name or ID exists; its ID changes with every change, so its name \
             is the better choice"
                .into(),
        )),
        (Some(_), Some(_)) => Err(Error::Operational(
            "nothing was deleted: more than one security profile has that name or ID, so it is not clear \
             which revisions belong together"
                .into(),
        )),
    }
}

impl Profile {
    /// Tells the old revisions of a profile from its latest, or says why that cannot be done.
    fn new(
        name: &str,
        latest: &[SecurityProfile],
        all: &[SecurityProfile],
    ) -> Result<Self, &'static str> {
        let of = |profiles: &[SecurityProfile]| {
            let named = profiles
                .iter()
                .filter(|profile| profile.profile_name == name);
            let revisions: Option<Vec<_>> = named.map(Revision::new).collect();
            revisions.ok_or("a revision has no ID or no number that `scm` understands")
        };
        let called_latest = of(latest)?;
        let mut old = of(all)?;
        let latest_one = match &called_latest[..] {
            [one] => one.clone(),
            [] => {
                return Err(
                    "the service calls none of its revisions the latest, so they may be from before a \
                     change of the name",
                );
            }
            _ => return Err("more than one profile has this name"),
        };
        old.sort_by_key(|revision| revision.number);
        if old.windows(2).any(|pair| pair[0].number == pair[1].number) {
            return Err("two revisions have the same number, so they may be of different profiles");
        }
        if !old.pop().is_some_and(|highest| highest.is(&latest_one)) {
            return Err("its highest revision is not the one that the service calls the latest");
        }
        if old.iter().any(|revision| revision.is_in(latest)) {
            return Err("an old revision is also the latest one of a profile");
        }
        if old.iter().any(|revision| revision.count_in(all) != 1) {
            return Err("an old revision is there twice, with another number or name");
        }
        Ok(Self {
            name: name.into(),
            latest: latest_one,
            old,
        })
    }

    /// Fails unless the latest revision is still the one that it was, and `old` are old.
    fn check(&self, latest: &[SecurityProfile], old: &[Revision]) -> Result<(), Error> {
        let mut named = latest
            .iter()
            .filter(|profile| profile.profile_name == self.name);
        let now = named.next().and_then(Revision::new);
        let is_same = now.is_some_and(|now| now.is(&self.latest)) && named.next().is_none();
        if is_same && !old.iter().any(|revision| revision.is_in(latest)) {
            return Ok(());
        }
        Err(Error::Operational(format!(
            "the security profile {} changed in the meantime; look at it with `revisions` in the same \
             workspace before you try again",
            self.name
        )))
    }
}

impl Revision {
    /// None if it lacks what a deletion has to know.
    fn new(profile: &SecurityProfile) -> Option<Self> {
        let Optional::Value(id) = &profile.profile_id else {
            return None;
        };
        IdForm::Uuid.fits(id).then_some(Self {
            id: id.clone(),
            number: number(profile)?,
        })
    }

    fn is(&self, other: &Self) -> bool {
        IdForm::Uuid.is_same(&self.id, &other.id) && self.number == other.number
    }

    fn is_in(&self, profiles: &[SecurityProfile]) -> bool {
        self.count_in(profiles) > 0
    }

    /// How many of `profiles` have its ID.
    fn count_in(&self, profiles: &[SecurityProfile]) -> usize {
        let same = profiles.iter().filter(|profile| has_id(profile, &self.id));
        same.count()
    }
}

/// Deletes one revision after the other, and adds a row to `report` for each request.
async fn delete(
    client: &ProfilesClient,
    profiles: &[Profile],
    report: &RefCell<Vec<Value>>,
) -> Result<(), Error> {
    let nothing = |error: Error| Error::Operational(format!("nothing was deleted: {error}"));
    let latest = every(client, true).await;
    let latest = latest.map_err(|error| nothing(error.into()))?;
    for profile in profiles {
        profile.check(&latest, &profile.old).map_err(nothing)?;
    }
    for profile in profiles {
        for (index, revision) in profile.old.iter().enumerate() {
            // Whoever deletes the latest revision now makes an old one the latest.
            if !report.borrow().is_empty() {
                let latest = every(client, true).await?;
                profile.check(&latest, &profile.old[index..])?;
            }
            // Never `force_delete`, which skips the checks of the service.
            let answer = client.delete(&revision.id, None).await;
            let (result, detail, stop) = match answer {
                Ok(_) => ("deleted", None, None),
                Err(error) => {
                    let (result, stops) = judge(&error);
                    let is_kept = error.status() == Some(409);
                    let error = Error::from(error);
                    let detail = if is_kept {
                        format!("{error}; something may still use it")
                    } else {
                        error.to_string()
                    };
                    (result, Some(detail), stops.then_some(error))
                }
            };
            let row = row(profile, revision, result, detail);
            report.borrow_mut().push(row);
            match stop {
                Some(_) if result == UNKNOWN => {
                    return Err(Error::Operational(format!(
                        "it is not known whether revision {} of the security profile {} was deleted; look \
                         at it with `revisions` in the same workspace before you try again",
                        revision.number, profile.name
                    )));
                }
                Some(error) => return Err(error),
                None => {}
            }
        }
    }
    Ok(())
}

const UNKNOWN: &str = "not known";

/// What a failed deletion means, and whether the next one should not be tried.
fn judge(error: &SdkError) -> (&'static str, bool) {
    match (error.remote_outcome(), error.status()) {
        // HTTP 408 does not say how far the request came.
        (RemoteOutcome::Unknown, _) | (_, Some(408)) => (UNKNOWN, true),
        // Not signed in, or too many requests.
        (RemoteOutcome::Rejected, Some(401 | 429)) => (FAILED, true),
        (RemoteOutcome::Rejected, _) => (FAILED, false),
        // It was not sent, so the reason is not this revision.
        _ => (FAILED, true),
    }
}

fn row(profile: &Profile, revision: &Revision, result: &str, detail: Option<String>) -> Value {
    json!({
        "profile": profile.name,
        "revision": revision.number,
        "id": revision.id,
        "result": result,
        "detail": detail,
    })
}

/// A row for each old revision, in the order in which they go.
fn rows(profiles: &[Profile], result: &str) -> Vec<Value> {
    let rows = profiles.iter().flat_map(|profile| {
        let old = profile.old.iter();
        old.map(|revision| row(profile, revision, result, None))
    });
    rows.collect()
}

/// What goes and what stays, in a sentence.
fn describe(profiles: &[Profile], count: usize, workspace: &Workspace) -> String {
    let count = old_revisions(count);
    let place = &workspace.label;
    if let [profile] = profiles {
        let numbers: Vec<String> = profile.old.iter().map(|r| r.number.to_string()).collect();
        return format!(
            "{count} ({}) of the security profile {} in {place} and keep only the latest, revision {}",
            some(&numbers, ", "),
            profile.name,
            profile.latest.number
        );
    }
    let names: Vec<String> = profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect();
    format!(
        "{count} of {} security profiles ({}) in {place} and keep only the latest of each",
        names.len(),
        some(&names, ", ")
    )
}

fn old_revisions(count: usize) -> String {
    match count {
        1 => "1 old revision".into(),
        _ => format!("{count} old revisions"),
    }
}

/// The first ones, and how many more there are.
pub(super) fn some(texts: &[String], between: &str) -> String {
    let shown = texts[..texts.len().min(MOST_LISTED)].join(between);
    match texts.len().saturating_sub(MOST_LISTED) {
        0 => shown,
        more => format!("{shown}{between}{more} more"),
    }
}
