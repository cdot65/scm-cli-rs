//! The item argument and the common flags (DESIGN section 3), each defined once.
//!
//! A command takes them from here and never writes its own copy, so that each has the same name,
//! value name and help everywhere. A command may still say how its arguments combine, such as making
//! a scope flag required. `tests/grammar` compares every command with these definitions.

use std::path::PathBuf;

use clap::builder::{
    NonEmptyStringValueParser, PossibleValue, PossibleValuesParser, TypedValueParser, ValueParser,
};
use clap::{Arg, ArgAction, value_parser};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

pub(crate) const OUTPUT: &str = "output";
pub(crate) const QUIET: &str = "quiet";
pub(crate) const DEBUG: &str = "debug";
pub(crate) const TENANT: &str = "tenant";
pub(crate) const IF_EXISTS: &str = "if-exists";
/// A value of [`if_exists`].
pub(crate) const SKIP: &str = "skip";
/// The same.
pub(crate) const FAIL: &str = "fail";

/// The one item a command acts on. It is the command's first argument.
#[must_use]
pub fn item() -> Arg {
    Arg::new("item")
        .value_name("NAME_OR_ID")
        .required(true)
        .help("Name or ID of the item")
}

/// The input, such as a definition.
#[must_use]
pub fn file() -> Arg {
    value("file", "PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Read the input from this file, or from standard input with `-`")
}

/// Filters a list by exact name.
#[must_use]
pub fn name() -> Arg {
    value("name", "NAME").help("Show only items with exactly this name")
}

/// The name that an item gets. Only `create` and `update` have it, where nothing is filtered.
#[must_use]
pub fn new_name() -> Arg {
    value("name", "NAME")
        .value_parser(NonEmptyStringValueParser::new())
        .help("Give the item this name")
}

/// Filters a list by partial match.
#[must_use]
pub fn search() -> Arg {
    value("search", "TEXT").help("Show only items that partly match this text")
}

/// A total, never the size of a page.
#[must_use]
pub fn limit() -> Arg {
    value("limit", "N")
        .value_parser(value_parser!(u64))
        .default_value("100")
        .help("Show at most this many items in total")
}

#[must_use]
pub fn all() -> Arg {
    switch("all").help("Show every item, however many there are")
}

/// Only for a list whose API offers it.
#[must_use]
pub fn offset() -> Arg {
    value("offset", "N")
        .value_parser(value_parser!(u64))
        .help("Skip this many items first")
}

/// Only for a list whose API offers it.
#[must_use]
pub fn cursor() -> Arg {
    value("cursor", "CURSOR").help("Continue a list from this cursor")
}

/// How far back a command looks, for an API that takes only certain numbers of days. `default` is the one
/// that the command uses without the flag. Both differ from command to command, and help states them.
#[must_use]
pub fn days(takes: &'static [&'static str], default: &'static str) -> Arg {
    let takes = PossibleValuesParser::new(takes).try_map(|days| days.parse::<u32>());
    days_of(takes.into(), default).help("Look back this many days")
}

/// The same for an API that takes any number of days from 1.
#[must_use]
pub fn any_days(default: &'static str) -> Arg {
    days_of(value_parser!(u32).range(1..).into(), default)
        .help("Look back this many days, any whole number from 1")
}

/// Only for an API that lists what is between two times, and only together with [`end`].
#[must_use]
pub fn start() -> Arg {
    time("start").help("Show only what is from this time on, such as 2026-03-01T00:00:00Z")
}

#[must_use]
pub fn end() -> Arg {
    time("end").help("Show only what is up to this time, such as 2026-03-31T18:30:00+02:00")
}

/// Takes only a time with a date and an offset from UTC. Any other would mean something else on another
/// machine.
pub(crate) fn time(name: &'static str) -> Arg {
    value(name, "TIME").value_parser(|text: &str| OffsetDateTime::parse(text, &Rfc3339))
}

/// What such a flag gives, such as [`start`], as a request has it.
pub(crate) fn in_utc(time: OffsetDateTime) -> Option<String> {
    time.checked_to_offset(UtcOffset::UTC)?
        .format(&Rfc3339)
        .ok()
}

pub(crate) const IN_WORKSPACE: &str = "in-workspace";

/// A filter of `list`. It is not `--workspace`, which every command of a resource that belongs to one has.
pub(crate) fn in_workspace() -> Arg {
    value(IN_WORKSPACE, "WORKSPACE")
        .help("Show only those of this workspace: its name, UUID or slug")
}

/// What [`tag`] gives.
#[derive(Clone)]
pub(crate) struct Pair {
    pub(crate) key: String,
    pub(crate) value: String,
}

/// A filter of `list`. No comma and no further equals sign ends the value.
pub(crate) fn tag() -> Arg {
    value("tag", "KEY=VALUE")
        .value_parser(pair)
        .action(ArgAction::Append)
        .help("Show only those with this tag; can be repeated, once for each key")
}

/// The same for an API that takes a filter for one field, whose name `filter-values` shows.
pub(crate) fn field_filter() -> Arg {
    value("filter", "FIELD=VALUE").value_parser(pair).help(
        "Show only those whose field has exactly this value; `filter-values` shows the fields",
    )
}

/// Clap's text is never shown.
fn pair(text: &str) -> Result<Pair, &'static str> {
    let parts = text.split_once('=').filter(|(key, _)| !key.is_empty());
    let (key, value) = parts.ok_or("no key and value")?;
    Ok(Pair {
        key: key.into(),
        value: value.into(),
    })
}

fn days_of(takes: ValueParser, default: &'static str) -> Arg {
    value("days", "N")
        .value_parser(takes)
        .default_value(default)
}

/// Where `export` writes. Not `--to`, which rules need for the zones that traffic goes to.
#[must_use]
pub fn to_file() -> Arg {
    value("to-file", "PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Write to this file, which only you can read, instead of standard output")
}

/// How long a command waits for the service to finish what it does in the background.
#[must_use]
pub fn wait_timeout() -> Arg {
    value("wait-timeout", "SECONDS")
        .value_parser(value_parser!(u32))
        .default_value("600")
        .help("Stop if the service has not finished after this many seconds; it goes on by itself")
}

/// How long one request may take. Only for a command whose request can take longer than others may.
#[must_use]
pub fn timeout() -> Arg {
    value("timeout", "SECONDS")
        .value_parser(value_parser!(u32).range(1..=3600))
        .default_value("600")
        .help("Give up after this many seconds without the whole answer")
}

/// Where a command writes a secret that the service makes and shows only once. Never standard output.
#[must_use]
pub fn secret_output() -> Arg {
    value("secret-output", "PATH")
        .value_parser(value_parser!(PathBuf))
        .help("Write the secret, which is shown only once, to this new file that only you can read")
}

/// Only for a command whose API asks who makes the change, also where it calls that `created_by`.
#[must_use]
pub fn updated_by() -> Arg {
    value("updated-by", "WHO").help(
        "Tell the service that this is who makes the change, such as an email address; the tenant's \
         client ID unless given",
    )
}

/// Runs a destructive command without its prompt.
#[must_use]
pub fn force() -> Arg {
    switch("force").help("Do not ask for confirmation")
}

#[must_use]
pub fn dry_run() -> Arg {
    switch("dry-run").help("Show what would change without changing anything")
}

#[must_use]
pub fn workspace() -> Arg {
    value("workspace", "WORKSPACE").help("Act in the workspace with this name, UUID or slug")
}

/// For a service that otherwise answers with what the service account may use.
#[must_use]
pub fn all_in_tenant() -> Arg {
    switch("all-in-tenant").help(
        "Look at the whole tenant, which needs more access, and not only at what this service \
         account may use",
    )
}

#[must_use]
pub fn folder() -> Arg {
    container("folder", "FOLDER").help("Act in this folder")
}

#[must_use]
pub fn snippet() -> Arg {
    container("snippet", "SNIPPET").help("Act in this snippet")
}

#[must_use]
pub fn device() -> Arg {
    container("device", "DEVICE").help("Act on this device")
}

/// [`folder`] for a command that acts in several, such as a push. The grammar test lists these commands.
#[must_use]
pub fn folders() -> Arg {
    repeated(folder(), "Act in this folder")
}

/// The same for [`device`].
#[must_use]
pub fn devices() -> Arg {
    repeated(device(), "Act on this device")
}

fn repeated(flag: Arg, help: &str) -> Arg {
    flag.action(ArgAction::Append)
        .help(format!("{help}; can be repeated, once for each"))
}

/// Only `import` has it, where items live in a container.
#[must_use]
pub fn retarget() -> Arg {
    switch("retarget")
        .help("Put every item into the folder, snippet or device given, whatever the file says")
}

/// Only an `import` that can create items has it, and `workflows deploy`.
#[must_use]
pub fn if_exists() -> Arg {
    value(IF_EXISTS, "ACTION")
        .value_parser(["update", SKIP, FAIL])
        .default_value("update")
        .help("Change an item that is there already, leave it as it is, or import nothing at all if one is there")
}

/// The SDK refuses a blank name too, but its error does not say which value is wrong.
fn container(name: &'static str, value_name: &'static str) -> Arg {
    value(name, value_name).value_parser(|text: &str| {
        let is_blank = text.trim().is_empty();
        (!is_blank).then(|| text.to_owned()).ok_or("blank")
    })
}

#[must_use]
pub fn region() -> Arg {
    value("region", "REGION").help("Act in this region")
}

/// The region that a registered tenant keeps. Only `tenant add` and `tenant update` have it, where nothing acts yet.
#[must_use]
pub fn own_region() -> Arg {
    region().help(
        "Region of the tenant, such as `americas`, for commands that need one, unless they are given another",
    )
}

/// Rules come in two rulebases, and only the user knows which one is meant.
#[must_use]
pub fn rulebase() -> Arg {
    value("rulebase", "RULEBASE")
        .value_parser([
            PossibleValue::new("pre").help("The rules before those of the containers below"),
            PossibleValue::new("post").help("The rules after those of the containers below"),
        ])
        .help("Act on the rules in this rulebase")
}

/// What a service does then depends on what it saves, so the help of the command has to say it.
#[must_use]
pub fn validate() -> Arg {
    switch("validate").help("Let the service test it before it saves it; see below")
}

/// What the service does without it depends on what it saves, so the help of the command has to say it.
#[must_use]
pub fn draft() -> Arg {
    switch("draft").help("Save it as a draft, without the run described below")
}

/// Only `list` and `get` have it, for what a service keeps in two versions. No change may ever start from this one.
#[must_use]
pub fn published() -> Arg {
    switch("published").help("Show what is published, and not the draft")
}

/// The flags that may be written before or after the command. Only the root defines them;
/// [`crate::Globals`] reads them.
#[must_use]
pub fn global() -> [Arg; 4] {
    [
        value(OUTPUT, "FORMAT")
            .value_parser([
                PossibleValue::new("pretty"),
                PossibleValue::new("table"),
                PossibleValue::new("json"),
            ])
            .default_value("pretty")
            .global(true)
            .help("How to print data"),
        switch(QUIET)
            .global(true)
            .help("Print only data and errors, not status messages"),
        switch(DEBUG)
            .global(true)
            .help("Write a redacted debug trace to a private file and print its path"),
        value(TENANT, "NAME")
            .global(true)
            .help("Use this registered tenant for this command"),
    ]
}

fn value(name: &'static str, value_name: &'static str) -> Arg {
    Arg::new(name).long(name).value_name(value_name)
}

fn switch(name: &'static str) -> Arg {
    Arg::new(name).long(name).action(ArgAction::SetTrue)
}
