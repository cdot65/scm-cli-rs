//! `list-entities` and `reset-entity` of `scm airs gateway usage-limits`: whatever is counted by itself against a
//! limit, such as one API key or one person, and how much it has used.
//!
//! What an entity is called can say who somebody is. It is in the data that was asked for, and messages name an
//! entity by its ID alone. So does a reset, whose output hides it.

use clap::builder::NonEmptyStringValueParser;
use clap::builder::TypedValueParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::gateway::models::GatewayUsageLimitsClientListEntitiesOptions;
use scm_sdk::data::Optional;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Value, json};

use super::item_lists::{Holder, Site, at, find, refuse_no_item, unchanged, unfinished};
use super::limits::{MOST, filter};
use super::usage_limits::usage_limits;
use super::{Gateway, paged};
use crate::airs::is_refused;
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::{Error, explain};
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::redact::{HIDDEN, PRIVATE};
use crate::resource::{Failure, More, Resource, read_by_page};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

const USAGE_LIMIT: Holder = Holder {
    one: "usage limit",
    name: "usage-limits",
    resource: usage_limits,
    is_in_workspace: true,
};

/// All that an entity shows: what the vendor documents, and what a real answer had beside it. Nobody knows what
/// anything else could be.
const KNOWN: [&str; 8] = [
    "id",
    "value_key",
    "current_usage",
    "status",
    "is_threshold_alerts_sent",
    "is_exhausted_alerts_sent",
    "last_used_at",
    "object",
];

const COLUMNS: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Value key", "/value_key"),
    Column::new("Current usage", "/current_usage"),
    Column::new("Status", "/status"),
];

pub(super) fn with_entities(resource: Resource<Gateway>) -> Resource<Gateway> {
    let list = Command::new("list-entities")
        .about("List who or what has used how much of one usage limit")
        .args([
            flags::item(),
            flags::workspace().required(true),
            filter(
                "status",
                &["active", "exhausted"],
                "Show only those that can go on, or only those that have used up the limit",
            ),
            flags::search(),
            flags::limit(),
            flags::all().conflicts_with("limit"),
        ])
        .after_help(
            "An entity is whatever the limit counts by itself: each value of what its `group_by` names, such as one \
             API key, or one person in the metadata of requests. Each has the whole limit for itself. The value key \
             says which one it is, so it can have a name or an email address in it. The usage is in the unit of \
             `credit_limit`. Nobody says what `--search` looks at.",
        );
    let reset = Command::new("reset-entity")
        .about("Start to count what one entity has used of a usage limit from zero again")
        .args([
            flags::item(),
            Arg::new("entity")
                .long("entity")
                .value_name("ID")
                .required(true)
                .value_parser(NonEmptyStringValueParser::new().try_map(segment))
                .help("Reset the entity with this ID, as `list-entities` shows it"),
            flags::workspace().required(true),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "This asks first, and says how much the entity has used: what was used is forgotten, and an entity that \
             has used up the limit can most likely go on. The request names that entity alone. Nobody says whether the \
             time of the next reset changes. Afterwards scm looks whether the usage is lower. The value key \
             is hidden here, because it can name a person: `list-entities` shows it.",
        );
    resource
        .hand_written(list, self::list)
        .hand_written(reset, self::reset)
}

/// An ID is a part of the address of the request, where these would mean another one.
fn segment(id: String) -> Result<String, &'static str> {
    let is_id = !id.trim().is_empty() && id != "." && id != "..";
    is_id.then_some(id).ok_or("not an ID")
}

/// The entities, and whether `limit` left some out.
async fn read(
    site: &Site<'_>,
    limit: Option<u64>,
    (status, search): (Option<String>, Option<String>),
) -> Result<(Vec<Value>, bool), Error> {
    let id = site.id.clone();
    let page = async move |gateway: Gateway, size: u32, page: u64| {
        let mut options = GatewayUsageLimitsClientListEntitiesOptions::builder()
            .current_page(Optional::Value(page.into()))
            .page_size(Optional::Value(size.into()));
        if let Some(status) = &status {
            options = options.status(status.clone().into());
        }
        if let Some(search) = &search {
            options = options.search(search.clone().into());
        }
        let limits = gateway.client.usage_limits();
        let defaults = without_response_defaults()?;
        let answer = limits
            .list_entities(&id, &options.build()?, Some(&defaults))
            .await?;
        // Without the field, it would look as if nobody had used anything.
        let entities = answer.data.into_option();
        let entities = entities.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        // A real tenant left totals out that the vendor documents.
        let more = match answer.total.into_option() {
            Some(total) => paged(total, false, (page, size), entities.len())?,
            None => More::Unknown,
        };
        Ok::<_, Failure>((entities, more))
    };
    read_by_page(site.gateway.clone(), MOST, "/id", limit, page).await
}

/// An entity without what `scm` does not know.
fn shown(mut entity: Value) -> Value {
    for (name, value) in entity.as_object_mut().into_iter().flatten() {
        if !KNOWN.contains(&name.as_str()) && !value.is_null() {
            *value = HIDDEN.into();
        }
    }
    entity
}

/// The same without who it is, which nobody asks a reset for.
fn shown_by_id(entity: Value) -> Value {
    let mut entity = shown(entity);
    if let Some(who) = entity.get_mut("value_key").filter(|who| !who.is_null()) {
        *who = PRIVATE.into();
    }
    entity
}

fn list(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    refuse_no_item(matches)?;
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let limit = matches.get_one("limit").copied();
    let limit: Option<u64> = limit.filter(|_| !matches.get_flag("all"));
    let typed = |name: &str| matches.get_one::<String>(name).cloned();
    let filters = (typed("status"), typed("search"));
    let mut read = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let (site, _) = find(&USAGE_LIMIT, program, matches, &connection).await?;
        read = Some(self::read(&site, limit, filters).await?);
        Ok(())
    })?;
    let (entities, is_cut) = read.ok_or_else(unfinished)?;
    let entities: Vec<Value> = entities.into_iter().map(shown).collect();
    let output = Output::new(&globals);
    output.list(COLUMNS, &entities)?;
    if is_cut {
        output.status(&format!(
            "showing {} entities; there may be more, which `--all` shows",
            entities.len()
        ));
    }
    Ok(())
}

/// The entity with this ID, if it is there.
async fn entity(site: &Site<'_>, id: &str) -> Result<Option<Value>, Error> {
    let (entities, _) = read(site, None, (None, None)).await?;
    Ok(entities.into_iter().find(|entity| entity["id"] == id))
}

fn reset(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    refuse_no_item(matches)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // First: somebody may select another tenant while a question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let id = matches.get_one::<String>("entity");
    let id = id.map(String::as_str).unwrap_or_default();
    let mut found = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let site = find(&USAGE_LIMIT, program, matches, &connection).await;
        let (site, _) = site.map_err(unchanged)?;
        let before = entity(&site, id).await.map_err(unchanged)?;
        let before = before.ok_or_else(|| {
            Error::Operational(format!(
                "the {} has no entity with that ID; `list-entities` shows those that it has; nothing changed",
                USAGE_LIMIT.one
            ))
        })?;
        found = Some((site.id, site.workspace, site.item, before));
        Ok(())
    })?;
    let (limit, workspace, item, before) = found.ok_or_else(unfinished)?;
    let whose = match item["name"].as_str() {
        Some(name) if !name.is_empty() => format!("the usage limit {name} (ID {limit})"),
        _ => format!("the usage limit with the ID {limit}"),
    };
    let used = match &before["current_usage"] {
        Value::Null => "and the service does not say how much that is".to_owned(),
        usage => format!("which has used {usage} of {}", item["credit_limit"]),
    };
    let what = format!("the usage of the entity {id} of {whose}, {used}");
    if matches.get_flag("dry-run") {
        output.status(&format!("dry run: would reset {what}"));
        output.status("dry run: nothing changed");
        return output.item(COLUMNS, &shown_by_id(before));
    }
    confirm(&format!("Reset {what}?"), matches.get_flag("force"))?;

    let mut now = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let site = at(program, matches, &connection, limit, workspace, item)?;
        now = Some(send(&site, id, &before).await?);
        Ok(())
    })?;
    output.status(&format!("reset {what}"));
    let now = now.ok_or_else(unfinished)?.unwrap_or_else(|| {
        output.status("the entity is no longer in the list, so there is no usage to show");
        json!({ "id": id })
    });
    output.item(COLUMNS, &shown_by_id(now))
}

/// Resets one entity, and returns it as it is then, if it is still there.
async fn send(site: &Site<'_>, id: &str, before: &Value) -> Result<Option<Value>, Error> {
    let command = format!("airs gateway {} list-entities", USAGE_LIMIT.name);
    let look = format!("look at it with `{}`", site.program.spell(&command));
    let limits = site.gateway.client.usage_limits();
    let defaults = without_response_defaults()?;
    if let Err(error) = limits.reset_entity(&site.id, id, Some(&defaults)).await {
        return Err(if is_refused(&error) {
            Error::from(error)
        } else {
            Error::may_have_acted(&explain(&error)).with_advice(&format!(
                "{look} before you try again, because another reset also forgets what was used since then"
            ))
        });
    }
    let now = entity(site, id).await.map_err(|error| match error {
        Error::Operational(why) => Error::Operational(format!(
            "the service took the request, but what the entity {id} has used now could not be read: {why}; {look}"
        )),
        other => other,
    })?;
    let usage = |entity: &Value| entity["current_usage"].as_f64();
    if let Some((old, new)) = usage(before).zip(now.as_ref().and_then(usage))
        && old > 0.0
        && new >= old
    {
        return Err(Error::Operational(format!(
            "the service took the request, but the entity {id} still has a usage of {new}, and it was {old} before; \
             {look}"
        )));
    }
    Ok(now)
}
