//! `scm airs redteam adapters`: scripts that carry the prompts of a scan to a target. The service runs a script when
//! it is saved, on a channel into the network of the customer, unless it is told not to.
//!
//! A change sends the whole adapter. It deletes each variable that it leaves out, and null keeps the value that the
//! service has, which is all that `scm` can say of a secret. The vendor documents both.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::red_team::models::{
    AdapterCreateRequest, AdapterUpdateRequest, AdapterValidateRequest,
};
use scm_sdk::airs::red_team::{
    AdapterListOptions, AdapterOperationOptions, AdapterStatusFilter, RedTeamClient,
    TargetListOptions,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Map, Value, json};

use super::{
    HOST, WORKSPACE, connect, in_workspace, is_plain_variable, item, refuse_failure, to_json, wrong,
};
use crate::airs::{goes_on, known, refuse_wrong, whole};
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::PRIVATE;
use crate::resource::{
    Field, Found, IdForm, Identity, Names, Need, Resource, WITHOUT_THE_FLAG, WhenUnchanged,
    has_mask, is_plain, read_bytes, read_definitions,
};
use crate::shortcut::Program;

const SCRIPT: &str = "script_b64";
const CHANNEL: &str = "network_broker_channel_uuid";
const VARIABLES: &str = "variables";
const PROMPT: &str = "prompt";

/// What the service takes of an adapter.
const TAKEN: [&str; 6] = ["name", "description", SCRIPT, CHANNEL, VARIABLES, PROMPT];

/// The largest script. As base64 it is a third larger, and the SDK sends at most 8 MiB.
const LARGEST_SCRIPT: u64 = 5 * 1024 * 1024;

/// The longest name of a variable that the service takes.
const LONGEST_KEY: usize = 255;

const RUNS: &str = "the script of each adapter that it saves, on the channel of that adapter into your network, \
                    with the prompt and the variables";

/// The same for `validate`.
const RUNS_ONE: &str =
    "the script on the channel into your network, with the prompt and the variables";

const RUN_AGAIN: &str = "`update` with `--prompt` alone runs its script";

const SHOW_OUTPUTS: &str = "show-outputs";

/// What the answer to a run has.
const OUTCOME: [Column; 4] = [
    Column::new("Validated", "/validated"),
    Column::new("Output", "/stdout"),
    Column::new("Errors", "/stderr"),
    Column::new("Traceback", "/traceback"),
];

/// The client, and whether an adapter is saved without a run.
pub(super) struct Adapters {
    client: RedTeamClient,
    is_draft: bool,
}

impl Adapters {
    /// The service runs the script if a request does not say.
    fn operation(&self) -> AdapterOperationOptions {
        let mut operation = AdapterOperationOptions::default();
        operation.validate = Some(!self.is_draft);
        operation
    }
}

pub(super) fn adapters() -> Resource<Adapters> {
    Resource::new(
        Names {
            name: "adapters",
            one: "adapter",
            about: "Adapters of targets",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| {
            Ok(Adapters {
                client: connect(client)?,
                is_draft: false,
            })
        },
    )
    .workspace(Need::Optional, WORKSPACE, |adapters, scope| {
        Ok(Adapters {
            client: adapters.client.with_workspace(&scope)?,
            ..adapters
        })
    })
    .fields([
        Field::text("description", "What the adapter is for"),
        Field::from_file("script-file", read_script, "the script")
            .at("/script_b64")
            .heading("Script")
            .required()
            .only_in_json(),
        Field::text(
            "channel-id",
            "The ID of the channel on which the script runs; only a draft can do without",
        )
        .at("/network_broker_channel_uuid")
        .heading("Channel"),
        Field::from_file(
            "variables-file",
            read_variables,
            "the whole list of the variables of the script",
        )
        .at("/variables")
        .heading("Variables"),
        Field::text(
            PROMPT,
            "The prompt for the run of the script; the service does not keep it",
        )
        .required()
        .multiline()
        .never_returned(),
        Field::read_only("status").in_list(),
        Field::read_only("target-count")
            .heading("Targets")
            .only_if_there(),
        Field::read_only("created-at"),
        Field::read_only("updated-at").in_list(),
        Field::read_only("tsg-id").only_in_json(),
        Field::read_only("created-by-user-id").only_in_json(),
        Field::read_only("updated-by-user-id").only_in_json(),
    ])
    // `settle` makes null of each secret, which the service documents to keep it.
    .secret_unless(
        "/variables/*/value",
        WhenUnchanged::SendBack,
        is_plain_variable,
    )
    .draft(RUNS, RUN_AGAIN, needs_channel, |adapters| {
        Ok(Adapters {
            is_draft: true,
            ..adapters
        })
    })
    .create_note(
        "The file of `--variables-file` is a list in YAML or JSON. Each variable has a `key`, a `type`, which is \
         `VAR` or `SECRET`, and a `value`. In the file of `--file` the same list is `variables`, the channel is \
         `network_broker_channel_uuid`, and the script is `script_b64`, its bytes as base64.",
    )
    .update_note(
        "With `--prompt` alone the service runs the script as it is, which makes a draft ACTIVE. \
         `--variables-file` has the whole list: a `SECRET` variable without a `value` keeps the one that the \
         service has, one that has only a `key` and `remove: true` is deleted, and a list that leaves a secret one \
         out is refused.",
    )
    .export_note(
        "A secret in the text of a script is in the file as it is, because scm cannot tell it from the rest. The value of \
         a `SECRET` variable is not: an adapter that is there keeps the one it has, and a new one needs it in the \
         file.",
    )
    .check_export(refuse_partial)
    .settle(settle)
    .prepare(prepare)
    .filters([Arg::new("status")
        .long("status")
        .value_name("STATUS")
        .value_parser(PossibleValuesParser::new(["DRAFT", "ACTIVE"]))
        .help("Show only adapters with this status")])
    .list_by_offset(100, async |adapters: Adapters, query, offset| {
        let mut page = AdapterListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.status = query.filter::<String>("status").map(|status| {
            if status == "DRAFT" {
                AdapterStatusFilter::Draft
            } else {
                AdapterStatusFilter::Active
            }
        });
        let options = without_response_defaults()?;
        let client = adapters.client.adapters();
        let answer = client.list(&page, Some(&options)).await?;
        // An answer without the list is no empty list.
        let adapters = answer.data.into_option();
        let adapters = adapters.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        let more = goes_on(known(answer.pagination.total_items), offset, adapters.len())?;
        Ok((adapters, more))
    })
    .list_is_not_enough_to_change()
    .get(async |adapters, id| {
        let options = without_response_defaults()?;
        adapters.client.adapters().get(&id, Some(&options)).await
    })
    .create_checked(async |adapters, body: AdapterCreateRequest| {
        let options = without_response_defaults()?;
        let client = adapters.client.adapters();
        let operation = adapters.operation();
        let made = client.create(&body, Some(&operation), Some(&options)).await?;
        check_answer(None, adapters.is_draft, &to_json(&body)?, &to_json(&made)?)?;
        Ok(made)
    })
    .replace_checked(async |adapters, found, body: AdapterUpdateRequest| {
        let options = without_response_defaults()?;
        let client = adapters.client.adapters();
        let operation = adapters.operation();
        let changed = client
            .update(&found.id, &body, Some(&operation), Some(&options))
            .await?;
        let (sent, answer) = (to_json(&body)?, to_json(&changed)?);
        check_answer(Some(&found.id), adapters.is_draft, &sent, &answer)?;
        Ok(changed)
    })
    .delete_warning(who_uses)
    .delete_checked(async |adapters, found| {
        let options = without_response_defaults()?;
        let client = adapters.client.adapters();
        let answer = client.delete(&found.id, Some(&options)).await?;
        answer.as_ref().map_or(Ok(()), refuse_failure)
    })
    .hand_written(validate_command(), validate)
}

fn read_script(path: &Path) -> Result<Value, Error> {
    let script = read_bytes(path, LARGEST_SCRIPT)?;
    if script.is_empty() {
        return wrong("the script is empty");
    }
    Ok(STANDARD.encode(script).into())
}

fn read_variables(path: &Path) -> Result<Value, Error> {
    read_definitions(path).map(Value::from)
}

/// The base64 text without line breaks, which many tools put into it. Nothing if it is not base64.
fn canonical(script: &str) -> Option<String> {
    // A space is never in base64, and without it the text of a script can look like some.
    let text = script.trim().replace(['\r', '\n'], "");
    let bytes = STANDARD.decode(text).ok()?;
    Some(STANDARD.encode(bytes))
}

/// Whether the value of a variable is not there, although the service has one.
fn is_kept_back(variable: &Value) -> bool {
    match &variable["value"] {
        Value::String(text) => !is_plain_variable(variable, "") || is_masked(text),
        _ => true,
    }
}

/// A `*` alone is an ordinary value, as for the shared secrets.
fn is_masked(text: &str) -> bool {
    has_mask(text) && text.chars().count() > 2
}

fn key_of(variable: &Value) -> &str {
    variable["key"].as_str().unwrap_or_default()
}

/// What an answer about an adapter leaves out, which is not the same as having none of it. The SDK refuses one
/// without a script.
fn left_out(adapter: &Value) -> impl Iterator<Item = &'static str> {
    let fields = ["description", CHANNEL, VARIABLES].into_iter();
    fields.filter(|field| adapter.get(field).is_none())
}

fn refuse_partial(adapter: &Value) -> Result<(), Error> {
    left_out(adapter).next().map_or(Ok(()), |field| {
        wrong(format!(
            "the service did not show `{field}` of the adapter `{}`, so an export would only look complete; \
             nothing was exported",
            adapter["name"].as_str().unwrap_or_default()
        ))
    })
}

/// The variables of an adapter as a change sends them. A value that the service does not show is null, which
/// keeps it. A field that `scm` does not know stays, for `prepare` to refuse.
fn stored_variables(adapter: &Value) -> Vec<Value> {
    let stored = adapter[VARIABLES].as_array().into_iter().flatten();
    let stored = stored.map(|variable| {
        let value = if is_kept_back(variable) {
            &Value::Null
        } else {
            &variable["value"]
        };
        let mut stored = json!({"key": variable["key"], "type": variable["type"], "value": value});
        copy_unknown(variable, &mut stored);
        stored
    });
    stored.collect()
}

/// Copies the fields of the variable `from` that `to` does not have.
fn copy_unknown(from: &Value, to: &mut Value) {
    for (field, value) in from.as_object().into_iter().flatten() {
        if field != "is_redacted" && to.get(field).is_none() {
            to[field] = value.clone();
        }
    }
}

/// The variables that the user gave, as a request has them, with the names of those to remove. `stored` are those of
/// the adapter.
fn given_variables(given: &Value, stored: &[Value]) -> Result<(Vec<Value>, Vec<String>), Error> {
    let Some(given) = given.as_array() else {
        return wrong(format!("`{VARIABLES}` must be a list"));
    };
    let mut variables = Vec::new();
    let mut removed = Vec::new();
    for variable in given {
        let Some(fields) = variable.as_object() else {
            return wrong(format!("each of `{VARIABLES}` must be an object"));
        };
        let key = key_of(variable);
        if !is_plain(key) || key.chars().count() > LONGEST_KEY {
            return wrong(format!(
                "each of `{VARIABLES}` needs a `key`, a name of at most {LONGEST_KEY} characters"
            ));
        }
        if variables.iter().any(|other| key_of(other) == key)
            || removed.iter().any(|gone| gone == key)
        {
            return wrong(format!("the variable `{key}` is in `{VARIABLES}` twice"));
        }
        const FIELDS: [&str; 5] = ["key", "type", "value", "is_redacted", "remove"];
        if let Some(field) = fields
            .keys()
            .find(|field| !FIELDS.contains(&field.as_str()))
        {
            return wrong(format!(
                "the service does not take the field `{field}` of the variable `{key}`"
            ));
        }
        match &variable["remove"] {
            Value::Null | Value::Bool(false) => {}
            Value::Bool(true) => {
                removed.push(key.to_owned());
                continue;
            }
            _ => {
                return wrong(format!(
                    "`remove` of the variable `{key}` must be true or false"
                ));
            }
        }
        let kind = &variable["type"];
        if kind != "VAR" && kind != "SECRET" {
            return wrong(format!(
                "the `type` of the variable `{key}` must be `VAR` or `SECRET`"
            ));
        }
        let value = match &variable["value"] {
            Value::String(text) if is_masked(text) => {
                return wrong(format!(
                    "the value of the variable `{key}` has a mask, as a service shows in place of a secret; put \
                     in the real one, or leave it out to keep what the service has"
                ));
            }
            Value::String(text) if kind == "VAR" || !text.is_empty() => text.as_str().into(),
            Value::String(_) | Value::Null => {
                let is_there = |old: &Value| key_of(old) == key && old["type"] == *kind;
                let can_keep = |old: &&Value| is_there(old) && old["value"].is_null();
                if !variable["value"].is_null() || stored.iter().filter(can_keep).count() != 1 {
                    return wrong(format!(
                        "the variable `{key}` needs its value: the service has none for it that it could keep"
                    ));
                }
                Value::Null
            }
            _ => {
                return wrong(format!(
                    "the value of the variable `{key}` must be text; put it in quotes"
                ));
            }
        };
        variables.push(json!({"key": key, "type": kind, "value": value}));
    }
    Ok((variables, removed))
}

/// Fails if the service has variables that a request cannot name: of a type or with a field that `scm` does not
/// know, or two with one name.
fn refuse_ambiguous(stored: &[Value]) -> Result<(), Error> {
    for (index, variable) in stored.iter().enumerate() {
        let key = key_of(variable);
        if variable["type"] != "VAR" && variable["type"] != "SECRET" {
            return wrong(format!(
                "the adapter has the variable `{key}` of a type that scm does not know and cannot send, so it would \
                 be lost"
            ));
        }
        let mut fields = variable.as_object().into_iter().flat_map(Map::keys);
        if let Some(field) =
            fields.find(|field| !["key", "type", "value"].contains(&field.as_str()))
        {
            return wrong(format!(
                "the variable `{key}` of the adapter has the field `{field}`, which scm does not know and cannot \
                 send, so it would be lost"
            ));
        }
        if stored[..index].iter().any(|other| key_of(other) == key) {
            return wrong(format!(
                "the adapter has the variable `{key}` twice, and nothing says which one a request keeps"
            ));
        }
    }
    Ok(())
}

/// Finds out what a change does to what the service has in another form or does not show. For a new adapter,
/// `before` is null.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    match given.get(SCRIPT) {
        None | Some(Value::Null) => {}
        Some(Value::String(script)) => match canonical(script) {
            Some(script) if script.is_empty() => return wrong("the script is empty"),
            Some(_) => {}
            None => return wrong(format!("`{SCRIPT}` is not base64")),
        },
        Some(_) => return wrong(format!("`{SCRIPT}` must be text")),
    }
    for adapter in [&mut *before, &mut *after] {
        if let Some(script) = adapter
            .get(SCRIPT)
            .and_then(Value::as_str)
            .and_then(canonical)
        {
            adapter[SCRIPT] = script.into();
        }
    }
    let hidden: Vec<_> = match before {
        Value::Null => Vec::new(),
        _ => left_out(before).collect(),
    };
    for field in &hidden {
        if *field == VARIABLES && given.get(VARIABLES) != Some(&Value::Null) {
            return wrong(format!(
                "the service did not show the variables of the adapter, so the change could delete some without a \
                 word, also secret ones; only `import` or `replace` with `{VARIABLES}: null`, which deletes all, can change it"
            ));
        }
        if given.get(field).is_none() {
            return wrong(format!(
                "the service did not show `{field}` of the adapter, so the change could lose it; give it, or null \
                 in the file of `import` or `replace` if there is to be none"
            ));
        }
    }
    let stored = stored_variables(before);
    let mut variables = match given.get(VARIABLES) {
        // All of them, and with a word.
        Some(Value::Null) => Vec::new(),
        // A replacement leaves out what a change does not.
        None if after.get(VARIABLES).is_some() => stored.clone(),
        given => {
            let none = json!([]);
            let (variables, removed) = given_variables(given.unwrap_or(&none), &stored)?;
            let is_lost = |old: &&Value| {
                let is_named = variables.iter().any(|new| key_of(new) == key_of(old));
                !is_plain_variable(old, "")
                    && !is_named
                    && !removed.iter().any(|gone| gone == key_of(old))
            };
            if let Some(lost) = stored.iter().find(is_lost) {
                return wrong(format!(
                    "the change leaves out the secret variable `{}`, which would delete it, and nothing can show its \
                     value again; put it in without a value to keep it, or with `remove: true` to delete it",
                    key_of(lost)
                ));
            }
            variables
        }
    };
    for variable in &mut variables {
        let key = key_of(variable).to_owned();
        for old in stored.iter().filter(|old| key_of(old) == key) {
            copy_unknown(old, variable);
        }
    }
    let sorted = |variables: &[Value]| {
        let mut variables = variables.to_vec();
        variables.sort_by(|one, other| key_of(one).cmp(key_of(other)));
        variables
    };
    // The order says nothing.
    let is_same = sorted(&variables) == sorted(&stored);
    after[VARIABLES] = if is_same { stored.clone() } else { variables }.into();
    let Some(now) = before.as_object_mut() else {
        return Ok(());
    };
    if !hidden.contains(&VARIABLES) {
        now.insert(VARIABLES.into(), stored.into());
    }
    let is_prompt_alone = given
        .as_object()
        .is_some_and(|given| given.keys().all(|field| field == PROMPT));
    // It is no part of the adapter. Alone, it asks for another run.
    if let Some(prompt) = after.get(PROMPT).filter(|_| !is_prompt_alone) {
        now.insert(PROMPT.into(), prompt.clone());
    }
    Ok(())
}

/// Refuses a body that the service or the SDK would, or that would lose something.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let fields = body.as_object().into_iter().flat_map(Map::keys);
    let mut unknown = fields.filter(|field| !TAKEN.contains(&field.as_str()));
    if let Some(field) = unknown.next() {
        return wrong(format!(
            "the service does not take the field `{field}` of an adapter, as far as scm knows, so it would be lost"
        ));
    }
    refuse_ambiguous(body[VARIABLES].as_array().map_or(&[], Vec::as_slice))?;
    if body[PROMPT].is_null() {
        return wrong(format!(
            "each change of an adapter needs a `{PROMPT}`, because the service does not keep the one before; give \
             `--prompt`, or `{PROMPT}` in the file"
        ));
    }
    if body[SCRIPT].is_null() {
        return wrong(format!(
            "the service did not show the script of the adapter, so it has to be given again, with `--script-file` \
             or as `{SCRIPT}` in the file"
        ));
    }
    if body[CHANNEL]
        .as_str()
        .is_some_and(|id| !IdForm::Uuid.fits(id))
    {
        return wrong(format!("`{CHANNEL}` must be the ID of the channel, a UUID"));
    }
    // A new adapter has the same fields.
    refuse_wrong("AdapterUpdateRequestSchema", "adapter", body)
}

/// The vendor says that a script can run only with a channel.
fn needs_channel(body: &Value) -> Result<(), Error> {
    if body[CHANNEL].is_string() {
        return Ok(());
    }
    wrong(
        "the service runs the script on the channel of the adapter, and there is none; give one with `--channel-id`, \
         or save a draft without a run with `--draft`",
    )
}

/// Fails if the answer is about another adapter than the one that was sent, or says that the script did not pass.
fn check_answer(
    id: Option<&str>,
    is_draft: bool,
    sent: &Value,
    answer: &Value,
) -> Result<(), Error> {
    let own = answer["uuid"].as_str().unwrap_or_default();
    let is_same = id.map_or_else(
        || IdForm::Uuid.fits(own),
        |id| IdForm::Uuid.is_same(id, own),
    );
    if !is_same || answer["name"] != sent["name"] {
        return Err(Error::may_have_acted(
            "the service answered with another adapter, or with another name than the one sent",
        ));
    }
    if !is_draft && answer["status"] == "DRAFT" {
        return wrong(
            "the service saved the adapter, but only as a DRAFT, so the script did not pass; `validate` can show \
             why, and `update` with `--prompt` alone runs it again",
        );
    }
    Ok(())
}

/// What is known of what a deletion leaves without its adapter.
async fn who_uses(adapters: Adapters, found: Found) -> SdkResult<Option<String>> {
    let mut page = TargetListOptions::default();
    (page.skip, page.limit) = (Some(0), Some(1));
    page.adapter_uuid = Some(found.id);
    let options = without_response_defaults()?;
    let client = adapters.client.targets();
    let answer = client.list(&page, Some(&options)).await?;
    const THEN: &str = ", and the service does not say what becomes of that";
    let targets = match known(answer.pagination.total_items).map(whole) {
        None => format!("the service did not say how many targets use it{THEN}"),
        Some(total) => match total? {
            0 => "no target uses it".to_owned(),
            1 => format!("1 target uses it{THEN}"),
            total => format!("{total} targets use it{THEN}"),
        },
    };
    Ok(Some(format!(
        "which is gone for good, with its script and variables; {targets}"
    )))
}

fn validate_command() -> Command {
    let file = |name: &'static str, help: &'static str| {
        let flag = Arg::new(name).long(name).value_name("PATH").help(help);
        flag.value_parser(value_parser!(PathBuf))
    };
    Command::new("validate")
        .about("Run the script of an adapter, or a new one, and say whether it works")
        .args([
            flags::item().required(false),
            file(
                "script-file",
                "Run the script in this file, and not that of the adapter",
            )
            .required_unless_present("item"),
            Arg::new("channel-id")
                .long("channel-id")
                .value_name("UUID")
                .value_parser(crate::airs::id_of_filter)
                .required_unless_present("item")
                .help("Run it on the channel with this ID, and not on that of the adapter"),
            file(
                "variables-file",
                "Run it with the variables in this file, and not with those of the adapter",
            ),
            Arg::new(PROMPT)
                .long(PROMPT)
                .value_name("TEXT")
                .required(true)
                .help("The prompt that the script gets"),
            Arg::new(SHOW_OUTPUTS)
                .long(SHOW_OUTPUTS)
                .action(ArgAction::SetTrue)
                .help("Show what the script wrote, which can have secrets in it"),
            flags::dry_run(),
            flags::workspace(),
        ])
        .after_help(format!(
            "The service runs the script on the channel into your network, with the prompt and the variables, and \
             saves nothing. A script that does not pass is an error. The file of `--variables-file` is as for \
             `create`; for an adapter that is there, a `SECRET` variable without a `value` gets the one that the \
             service has. What the script wrote comes from it and from what it reached. `scm` hides the secrets \
             in it that it knows, and those that only the service has are not among them.\n\n{WITHOUT_THE_FLAG} \
             The adapter and the channel are looked for there."
        ))
}

fn validate(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let read = |flag: &str, read: fn(&Path) -> Result<Value, Error>| {
        let path = matches.get_one::<PathBuf>(flag);
        let value = path.map(|path| read(path)).transpose();
        value.map_err(|error| Error::Operational(format!("`--{flag}`: {error}")))
    };
    let prompt = matches.get_one::<String>(PROMPT).map_or("", String::as_str);
    if prompt.trim().is_empty() {
        return wrong(format!("`--{PROMPT}` must not be empty"));
    }
    let script = read("script-file", read_script)?;
    let variables = read("variables-file", read_variables)?;
    let resource = adapters();
    if let Some(variables) = &variables {
        resource.learn_given(program, matches, &json!({VARIABLES: variables}))?;
    }
    let channel = matches
        .get_one::<String>("channel-id")
        .map(|id| id.as_str().into());
    let body = |adapter: &Value| {
        let stored = stored_variables(adapter);
        let variables = match &variables {
            // Nothing is saved, so one that is left out is not lost.
            Some(given) => given_variables(given, &stored)?.0,
            None if adapter.is_object() && left_out(adapter).any(|field| field == VARIABLES) => {
                return wrong(
                    "the service did not show the variables of the adapter, so the script would run without them; \
                     give them with `--variables-file`",
                );
            }
            None => {
                refuse_ambiguous(&stored)?;
                stored
            }
        };
        let mut body = json!({
            SCRIPT: script.as_ref().unwrap_or(&adapter[SCRIPT]),
            CHANNEL: channel.as_ref().unwrap_or(&adapter[CHANNEL]),
            VARIABLES: variables, PROMPT: prompt,
        });
        if let Some(id) = adapter["uuid"].as_str() {
            body["adapter_uuid"] = id.into();
        }
        if !body[CHANNEL].is_string() {
            return wrong(
                "the adapter has no channel to run the script on; give one with `--channel-id`",
            );
        }
        refuse_wrong("AdapterValidateRequestSchema", "script", &body)?;
        let request: AdapterValidateRequest =
            serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        Ok(request)
    };
    let output = Output::new(&Globals::from_matches(matches));
    let is_dry = matches.get_flag("dry-run");
    // Without an adapter, all of it can be checked before anything is asked.
    let own = match matches.contains_id("item") {
        true => None,
        false => Some(body(&Value::Null)?),
    };
    let answer = in_workspace(program, matches, async |connection, client, workspace| {
        let client = client.adapters();
        let body = match own {
            Some(body) => body,
            None => {
                let typed = item(matches);
                let found = resource.find(program, matches, connection, Some(workspace), typed);
                let mut adapter = found.await?;
                let id = adapter["uuid"].as_str();
                let id = id
                    .ok_or_else(|| SdkError::new(ErrorKind::Decode))?
                    .to_owned();
                // One that was found by its ID is the whole one already.
                if adapter.get(SCRIPT).is_none() {
                    let options = without_response_defaults()?;
                    adapter = to_json(&client.get(&id, Some(&options)).await?)?;
                }
                // From here on, nothing shows its secrets.
                resource.hide(program, matches, &adapter);
                let own = adapter["uuid"].as_str();
                if !own.is_some_and(|own| IdForm::Uuid.is_same(&id, own)) {
                    return wrong(
                        "the service answered with another adapter than the one asked for",
                    );
                }
                body(&adapter)?
            }
        };
        let place = &workspace.label;
        if is_dry {
            output.status(&format!(
                "dry run: the service would run {RUNS_ONE}, in {place}; nothing was run"
            ));
            return Ok(None);
        }
        output.status(&format!(
            "the service runs {RUNS_ONE}, in {place}; this saves nothing"
        ));
        let options = without_response_defaults()?;
        let answer = client.validate(&body, Some(&options)).await?;
        Ok(Some(to_json(&answer)?))
    })?;
    let Some(answer) = answer else {
        return Ok(());
    };
    show_outcome(&output, &answer, matches.get_flag(SHOW_OUTPUTS))
}

/// Shows whether the script passed, which HTTP does not say, and what it wrote only if it `shows_outputs`.
fn show_outcome(output: &Output, answer: &Value, shows_outputs: bool) -> Result<(), Error> {
    let mut outcome = json!({"validated": answer["validated"]});
    let mut is_hidden = false;
    for field in ["stdout", "stderr", "traceback"] {
        let text = &answer[field];
        let hides = !shows_outputs && !text.is_null() && text != "";
        is_hidden |= hides;
        outcome[field] = if hides { PRIVATE.into() } else { text.clone() };
    }
    output.item(&OUTCOME, &outcome)?;
    let more = if is_hidden {
        "; `--show-outputs` shows what it wrote, which can have secrets in it"
    } else {
        ""
    };
    if answer["validated"] == true {
        output.status(&format!(
            "the script passed, and the service saved nothing{more}"
        ));
        return Ok(());
    }
    wrong(format!("the script did not pass{more}"))
}
