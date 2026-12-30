//! `move` of a rule or a section. The service takes a place in one section, or outside of all of them.

use clap::builder::ValueParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::policy_rules::{busy, refuse_default, written};
use super::raw::{self, MOST, Place};
use super::version::Versioned;
use crate::error::Error;
use crate::resource::{Found, IdForm, Query, Resource, Shows, read_by_cursor};
use crate::shared::calls::move_to_place;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Rule,
    Section,
}

const NEXT_TO_DEFAULT: &str =
    "which is always the last one, so nothing can go next to it; use `--bottom`";

/// Adds `move`. `both` has the whole policy, and `one` the items of this kind.
pub(super) fn with_move(
    resource: Resource<Versioned>,
    one: &'static str,
    kind: Kind,
    (both, place): (Place, Place),
) -> Resource<Versioned> {
    let command = match kind {
        Kind::Rule => rule_command(),
        Kind::Section => section_command(),
    };
    resource
        .action(
            command,
            Shows::Item,
            async move |browser, found, matches| {
                move_one(&browser, kind, (both, place), &found, &matches).await
            },
        )
        .plan("move", move |item, matches| {
            refuse_default(item, "which is always the last one, so nothing can move it")?;
            Ok(plan(one, kind, item, matches))
        })
        .checks_another("move", |other| refuse_default(other, NEXT_TO_DEFAULT))
        .says_where("move", "top", "to the top")
        .says_where("move", "bottom", "to the bottom")
        .names_another("move", "before", "to the place before")
        .names_another("move", "after", "to the place after")
}

fn rule_command() -> Command {
    let help = [
        "Make it the first one outside of all sections, or in that of `--section-id`",
        "Make it the last one outside of all sections, or in that of `--section-id`",
        "Put it before this rule, given by its name or ID, and in the same section",
        "Put it after this rule, given by its name or ID, and in the same section",
    ];
    let section = Arg::new("section-id")
        .long("section-id")
        .value_name("ID")
        .value_parser(ValueParser::new(|text: &str| {
            match IdForm::Pulid.fits(text) {
                true => Ok(text.to_owned()),
                false => Err("not the ID of a section"),
            }
        }))
        .conflicts_with_all(["before", "after"])
        .help("The section that it goes into, by the ID that the list of the sections shows");
    move_to_place("Move one rule to another place in its policy", "RULE", help)
        .arg(section)
        .after_help(
            "What a policy does depends on the order of its rules, so look first with `--dry-run`. With `--top` or \
             `--bottom` and without `--section-id`, a rule leaves its section. The default rule stays the last one: it \
             cannot be moved, and `--bottom` puts a rule before it. This asks no question, because another `move` can \
             undo it. scm reads the policy again afterwards, and fails if the rule is not at its new place.",
        )
}

fn section_command() -> Command {
    let help = [
        "Make it the first one in the policy",
        "Make it the last one in the policy",
        "Put it before this section, given by its name or ID",
        "Put it after this section, given by its name or ID",
    ];
    move_to_place(
        "Move one section with its rules to another place in its policy",
        "SECTION",
        help,
    )
    .after_help(
        "The rules of the section go with it, and what a policy does depends on the order of its rules, so look first \
         with `--dry-run`. `--top` and `--bottom` put it before or after the rules without a section too, but the \
         default rule stays the last one. This asks no question, because another `move` can undo it. scm reads the \
         policy again afterwards, and fails if the section is not at its new place.",
    )
}

fn section_typed(kind: Kind, matches: &ArgMatches) -> Option<&String> {
    match kind {
        Kind::Rule => matches.get_one("section-id"),
        Kind::Section => None,
    }
}

fn plan(one: &str, kind: Kind, item: &Value, matches: &ArgMatches) -> String {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let mut plan = format!(
        "the {one} `{}` ({})",
        text(&item["name"]),
        text(&item["id"])
    );
    let is_alone = matches.get_flag("top") || matches.get_flag("bottom");
    if let Some(section) = section_typed(kind, matches) {
        plan.push_str(&format!(" into the section {section}"));
    } else if is_alone && !item["section"]["id"].is_null() {
        plan.push_str(&format!(
            " out of the section `{}`",
            text(&item["section"]["name"])
        ));
    }
    plan
}

/// What a move asks for.
struct Target {
    position: &'static str,
    /// The ID of what it goes next to.
    anchor: Option<String>,
    /// The section of a rule. Null is none.
    section: Value,
}

/// The body of the request, in the form that was tried with a real tenant by the SDK.
fn sent(kind: Kind, id: &str, target: &Target) -> Value {
    let word = match kind {
        Kind::Rule => "Rule",
        Kind::Section => "Section",
    };
    let mut to = json!({"position": target.position});
    if let Some(anchor) = &target.anchor {
        to["anchor"] = json!({"type": word, "id": anchor});
    }
    if kind == Kind::Rule {
        to["sectionId"] = target.section.clone();
    }
    json!({"moves": [{"subject": {"type": word, "id": id}, "target": to}]})
}

async fn move_one(
    browser: &PrismaBrowserClient,
    kind: Kind,
    (both, place): (Place, Place),
    found: &Found,
    matches: &ArgMatches,
) -> Result<Value, Error> {
    let mut section = section_typed(kind, matches).map_or(Value::Null, |id| id.as_str().into());
    if let Some(other) = found.other_id.as_ref().filter(|_| kind == Kind::Rule) {
        // It goes into the section where the other one is now.
        let mut other = raw::get(browser, place, other).await?;
        refuse_default(&other, NEXT_TO_DEFAULT)?;
        section = other["section"]["id"].take();
    }
    let target = Target {
        position: match found.other_id {
            Some(_) if matches.contains_id("before") => "before",
            Some(_) => "after",
            None if matches.get_flag("top") => "top",
            None => "bottom",
        },
        anchor: found.other_id.clone(),
        section,
    };
    let request = both.write(browser, "PATCH", Some(&sent(kind, &found.id, &target)))?;
    let answer = raw::send(browser, request.segment("positions")?).await;
    answer.map_err(busy)?;

    // From here on the service has moved it, whatever comes.
    let failed = |why: &str| {
        Error::Operational(format!(
            "the service took the move, but {why}; look at the policy with `list` before you try again"
        ))
    };
    let unread = |error: Error| {
        // Only the reading failed.
        let error = error.before_the_change("the new place is not known");
        failed(&format!("it cannot be read again: {error}"))
    };
    let now = raw::get(browser, place, &found.id).await;
    let now = now.map_err(|failure| unread(failure.into()))?;
    if now["section"]["id"] != target.section {
        return Err(failed(match target.section.is_null() {
            true => "it is still in a section",
            false => "it is not in the section where it should be",
        }));
    }
    let client = browser.clone();
    let page = async move |query: Query, cursor| {
        raw::list(&client, both, &query, cursor, Vec::new()).await
    };
    let policy = read_by_cursor(MOST, "/id", page).await.map_err(unread)?;
    match is_there(&policy, &found.id, &target) {
        true => Ok(written(now)),
        false => Err(failed("it is not at that place")),
    }
}

/// Whether `policy`, which is in its order, has the item with this ID where it should be. Only what is in the same
/// section counts, or what is outside of all of them. The default rule is always the last one.
fn is_there(policy: &[Value], id: &str, target: &Target) -> bool {
    let beside: Vec<&Value> = policy
        .iter()
        .filter(|one| one["section"]["id"] == target.section && one["isBaseline"] != true)
        .map(|one| &one["id"])
        .collect();
    let Some(now) = beside.iter().position(|one| **one == *id) else {
        return false;
    };
    let next = match target.position {
        "before" | "bottom" => beside.get(now + 1),
        _ => now.checked_sub(1).and_then(|place| beside.get(place)),
    };
    match (next, &target.anchor) {
        (Some(next), Some(anchor)) => **next == **anchor,
        (next, anchor) => next.is_none() && anchor.is_none(),
    }
}
