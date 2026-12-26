//! The area `ztna`: ZTNA Connector. Firewalls have none of it.
//!
//! A request names the region of the registered tenant or that of `--region`, but those for captures and tech support
//! files (`diagnostic_files.rs`), for the images, and for the plan of an upgrade name none. A write of a connector, a
//! group or what a group leads to answers with nothing, not even an ID, and its deletion is only requested.

mod applications;
mod connector_groups;
mod connector_images;
mod connectors;
mod diagnostic_files;
mod discovered_applications;
mod license;
mod onboarding;
mod packet_captures;
mod subnets;
mod tech_support_files;
mod upgrades;
mod wildcards;
mod with_groups;

use clap::{Arg, ArgMatches, Command};
use scm_sdk::data::JsonValue;
use scm_sdk::prisma_access::ztna::{
    ZtnaClient, ZtnaFilterOptions, ZtnaListOptions, ZtnaPage, ZtnaResource,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Value, json};

use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::{self, HIDDEN};
use crate::resource::{
    Area, Field, Identity, More, Names, Query, Resource, WhenUnchanged, hide_suspects, is_mask,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

/// What a file can have as well, because `get` and an export show it.
const ID: &str = "oid";

/// How many items to ask for at once. The vendor names no most.
const PAGE: u32 = 100;

/// The most characters of a name and of a description, by the vendor's document.
const LONGEST: usize = 64;

const LAST: &str =
    "nobody has tried yet whether a change of ZTNA Connector acts at once or needs a push";

/// A macro, because `concat!` takes no constant.
macro_rules! not_tried {
    () => {
        "Nobody has seen this work with a real tenant yet: the only one that was asked refused every list with HTTP 424, most \
         likely because it has no license for ZTNA Connector."
    };
}
use not_tried;

const NOT_TRIED: &str = not_tried!();

/// What the help begins with, but for the commands of an upgrade.
macro_rules! note {
    () => {
        concat!(
            $crate::sase::ztna::not_tried!(),
            "

The requests go to one region: that of the registered tenant, which `scm tenant update <name> --region <region>` \
sets, or the one of `--region`. Without either it stops. A wrong region can look like one where nothing is. \
Only those for the plan of an upgrade name none."
        )
    };
}
use note;

/// Secrets in the status of a connector and of a group. Nobody says what they are for.
const TOKENS: [&str; 2] = ["token_secret", "token_active"];

pub(crate) fn area() -> Area {
    Area::new(
        "ztna",
        "ZTNA Connector: connectors, their groups and upgrades, what they lead to, captures and tech support files, \
         license and onboarding",
    )
    .help_note(NOT_TRIED)
    .resource(applications::applications())
    .resource(connector_groups::connector_groups())
    .resource(connectors::connectors())
    .resource(connector_images::connector_images())
    .resource(discovered_applications::discovered_applications())
    .resource(subnets::subnets())
    .resource(wildcards::wildcards())
    .resource(packet_captures::packet_captures())
    .resource(tech_support_files::tech_support_files())
    .resource(license::license())
    .resource(onboarding::onboarding())
}

/// What all resources here have in common.
fn resource(names: Names, identity: Identity) -> Resource<ZtnaClient> {
    Resource::new(names, identity, Service::Sase, ZtnaClient::new)
        .region_of_tenant(ZtnaClient::with_region)
        .done_note(LAST)
}

/// Hides the tokens of a connector or a group, also in the lists of what belongs to it.
fn with_tokens(resource: Resource<ZtnaClient>) -> Resource<ZtnaClient> {
    resource
        .fields([
            Field::read_only("token-secret").only_in_json(),
            Field::read_only("token-active").only_in_json(),
        ])
        .secret_at("/token_secret", WhenUnchanged::LeaveOut)
        .secret_at("/token_active", WhenUnchanged::LeaveOut)
        // The vendor's document has them at the top, and the SDK speaks of a status with them in it.
        .secret_at("/status/token_secret", WhenUnchanged::LeaveOut)
        .secret_at("/status/token_active", WhenUnchanged::LeaveOut)
        // Neither describes all that the other fields have in them.
        .secret_text_unless("/*/**", WhenUnchanged::LeaveOut, |_, place, _| {
            !place.split('/').any(names_token)
        })
}

/// The options of a page, with the `--filter` that was typed.
fn options(query: &Query, offset: u64) -> Result<ZtnaListOptions, Error> {
    let offset = u32::try_from(offset).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let options = ZtnaListOptions::new()
        .with_offset(offset)
        .with_limit(query.size);
    let Some(flags::Pair { key, value }) = query.filter("filter") else {
        return Ok(options);
    };
    refuse_token("filter", &key)?;
    let filter = json!({"field": key, "filter": value});
    Ok(options.with_filters(filter.to_string()))
}

/// What came, and how many there are. The SDK takes an answer without `data` for an empty page, so one without a total
/// could be anything.
fn page<T>(page: ZtnaPage<T>, offset: u64) -> Result<(Vec<T>, More), Error> {
    let total = page.total.into_option();
    let total = total.and_then(|total| u64::try_from(total).ok());
    let total = total.ok_or_else(|| {
        Error::Operational(
            "the service did not say how many items the list has, so some could be missing".into(),
        )
    })?;
    // An offset past the end gives an empty page, which is no contradiction.
    let is_past = !page.data.is_empty() && total < offset.saturating_add(page.data.len() as u64);
    let more = if is_past {
        More::Passed
    } else {
        More::Total(total)
    };
    Ok((page.data, more))
}

/// The same for a list in an answer that also has the group that it belongs to.
fn page_in(answer: &ZtnaResource, list: &str, offset: u64) -> Result<(Vec<Value>, More), Error> {
    let list_of = answer.as_value().get(list).cloned();
    let list_of = list_of.and_then(|list| serde_json::from_value(list).ok());
    let list_of: ZtnaPage<Value> = list_of.ok_or_else(|| {
        Error::Operational(format!(
            "the service sent an answer without the list `{list}`"
        ))
    })?;
    page(list_of, offset)
}

/// Fails if `flag` asks for a token: its values are secrets, and a filter could be used to guess one.
fn refuse_token(flag: &str, field: &str) -> Result<(), Error> {
    if names_token(field) {
        return Err(Error::Usage(format!(
            "`--{flag}` does not take this field, because what it has is a secret"
        )));
    }
    Ok(())
}

/// Whether `field` has the name of a token in it, however it is spelled, as in `status.tokenActive`. Nobody knows which
/// spellings the service takes.
fn names_token(field: &str) -> bool {
    let plain = |name: &str| -> String {
        let letters = name.chars().filter(|letter| letter.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let field = plain(field);
    TOKENS.iter().any(|token| field.contains(&plain(token)))
}

/// Hides each token inside `value`. By its name alone, nobody would take `token_active` for a secret.
fn hide_tokens(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(hide_tokens),
        Value::Object(fields) => {
            for (name, value) in fields {
                if !names_token(name) {
                    hide_tokens(value);
                    continue;
                }
                if let Some(text) = value.as_str().filter(|text| !is_mask(text)) {
                    // One that is too short is hidden only here.
                    let _ = redact::learn(text);
                }
                *value = HIDDEN.into();
            }
        }
        _ => {}
    }
}

/// The command `filter-values`.
fn filter_values_command() -> Command {
    let field = Arg::new("field")
        .long("field")
        .value_name("FIELD")
        .value_parser(clap::builder::NonEmptyStringValueParser::new())
        .help("Show the values of this field, and not the fields");
    Command::new("filter-values")
        .about("List the fields that `--filter` takes, or the values of one")
        .args([field, flags::search(), flags::region()])
        .after_help(note!())
}

/// Shows what `call` answers with.
fn filter_values(
    program: Program,
    matches: &ArgMatches,
    call: impl AsyncFnOnce(ZtnaClient, ZtnaFilterOptions) -> SdkResult<Vec<JsonValue>>,
) -> Result<(), Error> {
    let text = |flag| matches.get_one::<String>(flag);
    for flag in ["field", "search"] {
        let is_odd = |text: &String| text.trim() != text || text.contains(char::is_control);
        if text(flag).is_some_and(is_odd) {
            return Err(Error::Usage(format!(
                "`--{flag}` takes no text with a space at its beginning or end, or with a control character"
            )));
        }
    }
    let mut options = ZtnaFilterOptions::new();
    if let Some(field) = text("field") {
        refuse_token("field", field)?;
        options = options.with_field(field);
    }
    if let Some(search) = text("search") {
        options = options.with_search(search);
    }

    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let region = tenant.region(program, text("region").map(String::as_str))?;
    let mut values = Vec::new();
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(Service::Sase)?;
        let client = ZtnaClient::new(client)?.with_region(&region)?;
        values = call(client, options).await?;
        Ok(())
    })?;

    // Under the name of its field, so that a secret is known by that.
    let name = text("field").map_or("value", String::as_str);
    let rows = values.iter().map(|value| {
        let mut value = value.as_value().clone();
        hide_tokens(&mut value);
        let hidden = hide_suspects(&json!({name: value}));
        json!({"value": hidden[name]})
    });
    let rows: Vec<Value> = rows.collect();
    let heading = if text("field").is_some() {
        "Value"
    } else {
        "Field"
    };
    let output = Output::new(&globals);
    output.list(
        &[Column::owned(heading.into(), "/value".into(), None)],
        &rows,
    )?;
    if rows.is_empty() {
        output.status(&format!(
            "the service sent nothing for the region {region}; a wrong region can look like this"
        ));
    }
    Ok(())
}

/// Fails if a name or a description is longer than the vendor takes.
fn check_lengths(body: &Value) -> Result<(), Error> {
    let is_long = |field: &&str| {
        let text = body[*field].as_str().unwrap_or_default();
        text.chars().count() > LONGEST
    };
    match ["name", "description"].iter().find(|field| is_long(field)) {
        Some(field) => Err(Error::Operational(format!(
            "`{field}` has more than {LONGEST} characters, which the service does not take"
        ))),
        None => Ok(()),
    }
}

/// Fails if a file has a field that is neither `taken` nor set by the service: it could be a misspelled one. What the
/// service itself has in the item is none.
fn refuse_unknown(
    before: &Value,
    given: &Value,
    taken: &[&str],
    set_by_service: &[&str],
) -> Result<(), Error> {
    let is_known = |name: &str| taken.contains(&name) || set_by_service.contains(&name);
    let mut fields = given.as_object().into_iter().flatten();
    if fields.all(|(name, value)| is_known(name) || before.get(name) == Some(value)) {
        return Ok(());
    }
    let taken = taken.iter().filter(|name| **name != ID);
    let taken: Vec<String> = taken.map(|name| format!("`{name}`")).collect();
    Err(Error::Operational(format!(
        "it has a field that scm does not know; it takes {}",
        taken.join(", ")
    )))
}

/// Leaves only the fields in `names`. The status moves on by itself, and has the tokens.
fn keep_only(item: &mut Value, names: &[&str]) {
    if let Some(fields) = item.as_object_mut() {
        fields.retain(|name, _| names.contains(&name.as_str()));
    }
}
