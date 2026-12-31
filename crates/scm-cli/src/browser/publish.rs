//! `publish` makes the draft of the browser configuration live, and `discard` throws it away. Both take what everybody in
//! the tenant changed, so both show the changes and ask.

use std::collections::BTreeSet;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command};
use reqwest::Method;
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::pending_changes::{CHANGES, without_draft};
use super::raw::{self, Place, own};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::Output;
use crate::prompt::confirm_after;
use crate::resource::{Failure, is_plain};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

const PUBLISH: Place = Place::new("/seb-api/v1/configuration-management/draft/publish");
const PUBLISH_PART: Place = Place::preview(
    "/seb-api/v1/configuration-management/draft/partial-publish",
    "partial-publish",
);
const DISCARD: Place = Place::preview(
    "/seb-api/v1/configuration-management/draft/discard",
    "discard-draft",
);

/// The most changes that a question names.
const MOST_NAMED: usize = 20;
/// More pages than any draft has, for a service that never ends its list.
const MOST_PAGES: usize = 1000;

const PUBLISH_NOTE: &str = "\
This publishes the whole draft of the tenant, also what others changed and may not have finished. All users of the browser \
get it. `scm` cannot undo it: to go back, change the items back and publish again. The command shows the changes and \
asks. `--dry-run` shows the same and publishes nothing.\n\n\
The service publishes nothing if the draft was changed after `scm` read it. It counts in whole seconds. To look first and \
publish later, give `--draft-update-time` the time that the dry run shows.\n\n\
With `--change`, only that change is published and the others stay in the draft. `pending-changes list --output json` has the \
IDs as `entityId`. The service has no such guard for a part, so `scm` reads the changes once more after the question and \
stops if they are others. A change in the moment after that is published too, if it is of the same item. The vendor calls \
this a preview.";

const DISCARD_NOTE: &str = "\
This throws away every change in the draft of the tenant, also what others changed. Nothing can bring them back. What is \
published stays as it is. Changes of external dynamic lists stay in the draft too. The command shows the changes and asks. \
`--dry-run` shows the same and discards nothing. To undo only your own changes, change or delete the items instead.\n\n\
The service has no guard against a change by somebody else in the meantime. So `scm` reads the changes once more after \
the question, and stops if they are others. A change in the moment after that is lost.\n\n\
The service lets only an administrator of the whole tenant do this. The vendor calls it a preview.";

pub(super) fn publish_command() -> Command {
    let text = |name: &'static str, value: &'static str| {
        let flag = Arg::new(name).long(name).value_name(value);
        flag.value_parser(NonEmptyStringValueParser::new())
    };
    Command::new("publish")
        .about("Make the draft of the browser configuration live for all users")
        .args([
            text("change", "ID").action(ArgAction::Append).help(
                "Publish only the change of the item with this ID; can be repeated, once for each",
            ),
            text("description", "TEXT").help("What is published, in at most 255 characters"),
            text("draft-update-time", "TIME")
                .conflicts_with("change")
                .help("Publish only if the draft last changed at this time, as a dry run shows it"),
            flags::dry_run(),
            flags::force(),
        ])
        .after_help(PUBLISH_NOTE)
}

pub(super) fn discard_command() -> Command {
    Command::new("discard")
        .about("Throw away every change in the draft of the browser configuration")
        .args([flags::dry_run(), flags::force()])
        .after_help(DISCARD_NOTE)
}

/// What is to happen to the draft.
enum Act<'a> {
    Publish {
        description: Option<&'a str>,
        /// The time of the draft that the user has seen.
        seen: Option<&'a str>,
    },
    PublishPart {
        description: Option<&'a str>,
        ids: Vec<&'a str>,
    },
    Discard,
}

impl Act<'_> {
    fn nothing(&self) -> &'static str {
        match self {
            Self::Discard => "nothing was discarded",
            _ => "nothing was published",
        }
    }
}

pub(super) fn publish(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let text = |flag: &str| matches.get_one::<String>(flag).map(String::as_str);
    let description = text("description");
    if description.is_some_and(|text| !is_plain(text) || text.chars().count() > 255) {
        return Err(Error::Usage(
            "`--description` needs 1 to 255 characters, without a space at the start or the end and without control \
             characters"
                .into(),
        ));
    }
    let ids = matches.get_many::<String>("change").into_iter().flatten();
    let ids: Vec<&str> = ids.map(String::as_str).collect();
    let different: BTreeSet<&&str> = ids.iter().collect();
    if different.len() != ids.len() {
        return Err(Error::Usage("`--change` has the same ID twice".into()));
    }
    let act = if ids.is_empty() {
        Act::Publish {
            description,
            seen: text("draft-update-time"),
        }
    } else {
        Act::PublishPart { description, ids }
    };
    run(program, matches, &act)
}

pub(super) fn discard(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    run(program, matches, &Act::Discard)
}

fn run(program: Program, matches: &ArgMatches, act: &Act<'_>) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let force = matches.get_flag("force");
    let nothing = act.nothing();

    let mut read = None;
    runtime::block_on(|session| async {
        let browser = client(&Connection::new(&tenant, session)?)?;
        read = Some(Draft::read(&browser).await?);
        Ok(())
    })
    .map_err(|error| error.before_the_change(nothing))?;
    let Some(draft) = read else {
        return Err(Error::Operational("the command did not finish".into()));
    };
    let chosen = draft.chosen(act)?;
    if draft.changes.is_empty() {
        output.status(&format!("the draft has no changes, so {nothing}"));
        return Ok(());
    }
    let plan = plan(&tenant, act, &draft, &chosen);
    let is_dry = matches.get_flag("dry-run");
    if is_dry || force {
        for line in &plan {
            output.status(line);
        }
    }
    if is_dry {
        output.status("dry run: nothing was sent");
        return Ok(());
    }
    let question = match act {
        Act::Publish { .. } => "Publish all of this now?",
        Act::PublishPart { .. } => "Publish these changes now?",
        Act::Discard => "Discard all of this now?",
    };
    confirm_after(&plan, question, force)?;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session);
        let browser = connection.and_then(|connection| client(&connection));
        let browser = browser.map_err(|error| error.before_the_change(nothing))?;
        // The service itself guards only a whole draft.
        if !matches!(act, Act::Publish { .. }) {
            let now = Draft::read(&browser).await;
            if now.map_err(|error| error.before_the_change(nothing))? != draft {
                return Err(Error::Operational(format!(
                    "somebody changed the draft since scm showed it, so {nothing}; run the command again"
                )));
            }
        }
        let done = send(&browser, act, &draft).await;
        output.status(&done.map_err(|failure| explained(program, act, failure))?);
        Ok(())
    })
}

fn client(connection: &Connection) -> Result<PrismaBrowserClient, Error> {
    Ok(PrismaBrowserClient::new(connection.client(Service::Sase)?)?)
}

/// What is in the draft and not published.
#[derive(PartialEq)]
struct Draft {
    /// When it last changed, in whole seconds, as the service writes it.
    time: String,
    changes: Vec<Value>,
}

impl Draft {
    /// Reads every page. If the draft changes in the meantime, it is read once more.
    async fn read(browser: &PrismaBrowserClient) -> Result<Self, Error> {
        for _ in 0..2 {
            if let Some(draft) = Self::read_once(browser).await? {
                return Ok(draft);
            }
        }
        Err(Error::Operational(
            "somebody is changing the draft, so scm could not read all of it at one time; try again later"
                .into(),
        ))
    }

    /// Nothing if the pages are not of the same draft.
    async fn read_once(browser: &PrismaBrowserClient) -> Result<Option<Self>, Failure> {
        let mut time: Option<String> = None;
        let mut changes = Vec::new();
        let mut cursor = None;
        for _ in 0..MOST_PAGES {
            let page = raw::list_and_rest(browser, CHANGES, cursor).await;
            let (items, next, rest) = page.map_err(without_draft)?;
            let Some(now) = rest["draftUpdateTime"].as_str() else {
                // Nothing to publish needs no time.
                if items.is_empty() && changes.is_empty() && next.is_none() {
                    return Ok(Some(Self {
                        time: String::new(),
                        changes,
                    }));
                }
                return Err(own(
                    "the service did not say when the draft last changed, so scm cannot tell whether it is still the same",
                ));
            };
            if time.get_or_insert_with(|| now.to_owned()) != now {
                return Ok(None);
            }
            if items.iter().any(|item| !item["entityId"].is_string()) {
                return Err(own("the service sent a change without its ID"));
            }
            changes.extend(items);
            if next.is_none() {
                return Ok(Some(Self {
                    time: time.unwrap_or_default(),
                    changes,
                }));
            }
            cursor = next;
        }
        Err(own("the list of the changes does not end"))
    }

    /// The changes that the user means, or an error if one is not there or the draft is another one than the user saw.
    fn chosen(&self, act: &Act<'_>) -> Result<Vec<&Value>, Error> {
        match act {
            Act::Publish {
                seen: Some(seen), ..
            } if *seen != self.time => Err(Error::Operational(format!(
                "the draft last changed at another time than `--draft-update-time` says{}, so nothing was published; look at \
                 it again with `--dry-run`",
                match self.time.as_str() {
                    "" => String::new(),
                    time => format!(", {time}"),
                }
            ))),
            Act::PublishPart { ids, .. } => {
                let is_there = |id: &&&str| self.changes.iter().any(|it| it["entityId"] == ***id);
                if let Some(place) = ids.iter().position(|id| !is_there(&id)) {
                    return Err(Error::Operational(format!(
                        "`--change` number {} is not the ID of an item with a change in the draft, so nothing was published",
                        place + 1
                    )));
                }
                let changes = self.changes.iter();
                let is_chosen = |it: &&Value| ids.iter().any(|id| it["entityId"] == **id);
                Ok(changes.filter(is_chosen).collect())
            }
            _ => Ok(self.changes.iter().collect()),
        }
    }
}

/// What the question and the dry run show.
fn plan(tenant: &Tenant, act: &Act<'_>, draft: &Draft, chosen: &[&Value]) -> Vec<String> {
    let text = |item: &Value, field: &str| item[field].as_str().unwrap_or("?").to_owned();
    let of = |operation: &str| {
        let is_it = |it: &&&Value| it["operation"] == operation;
        chosen.iter().filter(is_it).count()
    };
    let known = ["created", "updated", "deleted"].map(|word| (word, of(word)));
    let others = chosen.len() - known.iter().map(|(_, count)| count).sum::<usize>();
    let mut counts: Vec<String> = known
        .iter()
        .map(|(word, count)| format!("{count} {word}"))
        .collect();
    if others > 0 {
        counts.push(format!("{others} of another kind"));
    }
    let what = match act {
        Act::Publish { .. } => "publish the whole draft",
        Act::PublishPart { .. } => "publish a part of the draft",
        Act::Discard => "discard the whole draft",
    };
    let mut lines = vec![
        format!(
            "{what} of the tenant {} (TSG ID {})",
            tenant.name(),
            tenant.tsg_id()
        ),
        format!("changes: {}", counts.join(", ")),
    ];
    lines.extend(chosen.iter().take(MOST_NAMED).map(|it| {
        format!(
            "  {} {} `{}` (ID {})",
            text(it, "operation"),
            text(it, "entityType"),
            text(it, "name"),
            text(it, "entityId")
        )
    }));
    if chosen.len() > MOST_NAMED {
        lines.push(format!(
            "  and {} more, which `pending-changes list --all` shows",
            chosen.len() - MOST_NAMED
        ));
    }
    let own = tenant.client_id();
    let of_others = chosen.iter().filter(|it| it["lastUpdatedBy"] != own);
    match of_others.count() {
        0 => {}
        count => lines.push(format!(
            "{count} of these do not name the service account of scm as the last one who changed them, so they may be the \
             work of somebody else"
        )),
    }
    if chosen.len() < draft.changes.len() {
        lines.push(format!(
            "the other changes stay in the draft: {}",
            draft.changes.len() - chosen.len()
        ));
    }
    lines.push(format!("the draft last changed at {}", draft.time));
    lines.push(
        match act {
            Act::Discard => {
                "nothing can bring the changes back; those of external dynamic lists stay in the draft"
            }
            _ => {
                "all users of the browser in this tenant get this, and scm cannot undo it: to go back, change the items back and publish again"
            }
        }
        .into(),
    );
    lines
}

/// Sends the one request, and says what was done.
async fn send(
    browser: &PrismaBrowserClient,
    act: &Act<'_>,
    draft: &Draft,
) -> Result<String, Failure> {
    match act {
        Act::Publish { description, .. } => {
            let mut body = json!({"draftUpdateTime": draft.time});
            describe(&mut body, *description);
            raw::change(browser, "POST", PUBLISH, &[], &body).await?;
            Ok("published the draft of the browser configuration".into())
        }
        Act::PublishPart { description, ids } => {
            let entities: Vec<_> = ids.iter().map(|id| json!({"entityId": id})).collect();
            let mut body = json!({"entities": entities});
            describe(&mut body, *description);
            let answer = raw::change(browser, "POST", PUBLISH_PART, &[], &body).await?;
            let missing = answer["publishedEntityIds"].as_array().map(|published| {
                let is_missing = |id: &&&str| !published.iter().any(|it| it == **id);
                ids.iter().filter(is_missing).count()
            });
            match missing {
                Some(count @ 1..) => Err(Failure::Own(Error::Operational(format!(
                    "the service published something, but does not name {count} of the changes that were asked for; look at \
                     `pending-changes list`"
                )))),
                _ => Ok(format!(
                    "published {} from the draft of the browser configuration",
                    counted(ids.len())
                )),
            }
        }
        Act::Discard => {
            let answer = raw::change_without_body(browser, Method::POST, DISCARD, &[]).await?;
            let count = answer["discardedCount"].as_u64();
            let count = count.and_then(|count| usize::try_from(count).ok());
            Ok(match count {
                Some(count) => format!(
                    "discarded {} in the draft of the browser configuration",
                    counted(count)
                ),
                None => "discarded the draft of the browser configuration".into(),
            })
        }
    }
}

fn describe(body: &mut Value, description: Option<&str>) {
    if let Some(description) = description {
        body["description"] = description.into();
    }
}

fn counted(count: usize) -> String {
    match count {
        1 => "1 change".into(),
        _ => format!("{count} changes"),
    }
}

/// What a refusal of the service means here. Nobody has seen one, so this is what the vendor documents.
fn explained(program: Program, act: &Act<'_>, failure: Failure) -> Error {
    let nothing = act.nothing();
    let list = program.spell("browser pending-changes list");
    let why = match &failure {
        Failure::Sdk(error) => match (error.status(), error.service_code()) {
            (Some(409), Some("DRAFT_CHANGED")) => {
                format!("somebody changed the draft in the meantime; look at it again with `{list}`")
            }
            (Some(409), Some("PUBLISH_IN_PROGRESS")) => {
                "somebody else is publishing or discarding at this moment; try again later, and look at the changes first"
                    .into()
            }
            (Some(409 | 404), _) if matches!(act, Act::PublishPart { .. }) => {
                let status = error.status().unwrap_or_default();
                if status == 404 {
                    "a change is no longer in the draft (HTTP 404)".into()
                } else {
                    format!(
                        "another change has to go along (HTTP 409), such as a group that a rule names; `{list}` shows what \
                         there is"
                    )
                }
            }
            (Some(409), Some("CONFLICT")) => {
                "the draft has no changes any more, so somebody else was first (HTTP 409)".into()
            }
            (Some(501), _) => {
                "the service does not offer this for the tenant, or for one of the changes (HTTP 501)".into()
            }
            (Some(400), _) if !matches!(act, Act::Discard) => {
                "the service refused the draft (HTTP 400); one known cause is a limit of the tenant, such as 1000 rules in \
                 one policy"
                    .into()
            }
            (Some(403), _) if matches!(act, Act::Discard) => {
                "the service does not let this service account do it (HTTP 403); only an administrator of the whole tenant \
                 can"
                    .into()
            }
            _ => String::new(),
        },
        _ => String::new(),
    };
    if !why.is_empty() {
        return Error::Operational(format!("{nothing}: {why}"));
    }
    Error::from(failure).with_advice(&format!(
        "do not send it again before `{list}` has shown what is left in the draft"
    ))
}
