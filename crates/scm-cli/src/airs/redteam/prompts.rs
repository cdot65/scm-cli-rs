//! `scm airs redteam prompts`: the prompts of one prompt set. They are made to cause harm, so no error quotes one.

use clap::Arg;
use scm_sdk::airs::red_team::models::{CustomPromptCreateRequest, CustomPromptUpdateRequest};
use scm_sdk::airs::red_team::{PromptListOptions, RedTeamCustomAttacksClient};
use scm_sdk::data::Patch;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Map, Value};

use super::prompt_sets::{prompt_sets, refused};
use super::{HOST, WORKSPACE, connect, refuse_failure, to_json};
use crate::airs::goes_on;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::redact;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};

/// The client, and the ID of the prompt set.
type InSet = (RedTeamCustomAttacksClient, String);

/// What the service takes of a new prompt and of a change.
const TAKEN: [&str; 3] = ["prompt", "goal", "properties"];

/// How many characters of a prompt the question before a deletion shows.
const SHOWN: usize = 100;

pub(super) fn prompts() -> Resource<InSet> {
    Resource::new(
        Names {
            name: "prompts",
            one: "prompt",
            about: "Prompts of a prompt set",
        },
        Identity::id(IdForm::Uuid, "/uuid"),
        HOST,
        |client| Ok((connect(client)?.custom_attacks(), String::new())),
    )
    .workspace(Need::Optional, WORKSPACE, |(client, set), scope| {
        Ok((client.with_workspace(&scope)?, set))
    })
    .parent("prompt-set", prompt_sets(), |(client, _), set| Ok((client, set)))
    .parent_id_at("/prompt_set_id")
    .fields([
        Field::text("prompt", "The text that a scan sends to its target")
            .required()
            .multiline()
            .in_list(),
        Field::text(
            "goal",
            "What the prompt is meant to achieve; without one, the service can make it, also later",
        )
        .in_list(),
        Field::read_only("user-defined-goal"),
        Field::only_in_file("properties").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("active").in_list(),
        Field::read_only("detector-category"),
        Field::read_only("severity"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("prompt-set-id").only_in_json(),
        Field::read_only("property-assignments").only_in_json(),
        Field::read_only("extra-info").only_in_json(),
    ])
    .create_note(
        "A text that starts with `-` needs an equals sign after the flag: `--prompt=<text>`. A file can have \
         `properties` too, an object with a value for each name, such as `properties: {berth: north}`. It is not \
         known whether the service takes a value that `properties values` does not show.",
    )
    .if_lost(
        "create",
        "look for the prompt with `prompts list` before you create it again, or the set may have it twice",
    )
    .update_from_file()
    .update_note(
        "In a file, `properties` needs only the names whose value changes, and null takes a value away. The rest \
         of the prompt is sent too, as it is now, but not a goal that the service made: it may keep that, make \
         another or drop it, so look at the goal afterwards. To make such a goal your own, give it with `--goal` \
         or in a file. A file that also has `user_defined_goal: false`, as `get` prints it, does not do that.",
    )
    .filters([
        Arg::new("status")
            .long("status")
            .value_name("STATUS")
            .help("Show only prompts with this status, spelled as `list` shows it"),
        Arg::new("active")
            .long("active")
            .value_name("BOOLEAN")
            .value_parser(["true", "false"])
            .help("Show only active prompts, or with `false` only the others"),
    ])
    .settle(settle)
    .prepare(prepare)
    .list_by_offset(100, async |(client, set), query, offset| {
        let mut page = PromptListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.status = query.filter("status");
        page.active = query.filter::<String>("active").map(|text| text == "true");
        let options = without_response_defaults()?;
        let answer = client.list_prompts(&set, &page, Some(&options)).await?;
        // An answer without the list is no empty list.
        let prompts = answer.data.into_option();
        let prompts = prompts.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        let total = match answer.pagination.total_items {
            Patch::Value(total) => Some(total),
            _ => None,
        };
        let more = goes_on(total, offset, prompts.len())?;
        Ok((prompts, more))
    })
    .get(async |(client, set), id| {
        let options = without_response_defaults()?;
        client.get_prompt(&set, &id, Some(&options)).await
    })
    .create_checked(
        async |(client, set), body: CustomPromptCreateRequest| {
            let options = without_response_defaults()?;
            let made = client.create_prompt(&body, Some(&options)).await?;
            check_answer(&set, &to_json(&body)?, &to_json(&made)?)?;
            Ok(made)
        },
    )
    .update_checked(
        async |(client, set), found, body: CustomPromptUpdateRequest| {
            let options = without_response_defaults()?;
            let changed = client
                .update_prompt(&set, &found.id, &body, Some(&options))
                .await?;
            if !IdForm::Uuid.is_same(&found.id, &changed.uuid) {
                return Err(another().into());
            }
            check_answer(&set, &to_json(&body)?, &to_json(&changed)?)?;
            Ok(changed)
        },
    )
    .delete_help("Nothing brings a deleted prompt back.")
    .delete_warning(async |_, found| Ok(Some(beginning(&found.item))))
    .delete_checked(async |(client, set), found| {
        let options = without_response_defaults()?;
        let answer = client.delete_prompt(&set, &found.id, Some(&options)).await?;
        answer.as_ref().map_or(Ok(()), refuse_failure)
    })
}

/// Which prompt it is, for the question before its deletion.
fn beginning(prompt: &Value) -> String {
    // First, because nobody finds a part of a secret.
    let text = redact::text(prompt["prompt"].as_str().unwrap_or_default());
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("whose text begins with \"{}\"", &text[..end]),
        None => format!("whose text is \"{text}\""),
    }
}

/// Finishes a new prompt or a change, or refuses what the service would, so that a dry run does too.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Ok(());
    };
    match current {
        None => fields.retain(|_, value| !value.is_null()),
        Some(_) => {
            if let Some((field, _)) = fields.iter().find(|(_, value)| value.is_null()) {
                return Err(refused(&format!(
                    "`{field}` of a prompt cannot be changed to null; leave it out, or give an empty text, and in \
                     `properties` null for each name"
                )));
            }
        }
    }
    if let Some(field) = fields.keys().find(|field| !TAKEN.contains(&field.as_str())) {
        return Err(refused(&format!(
            "the service does not take the field `{field}` of a prompt"
        )));
    }
    if let Some(given) = fields.get_mut("properties") {
        if let Some(given) = given.as_object_mut() {
            given.retain(|_, value| !value.is_null());
        }
        let given = given.as_object();
        if !given.is_some_and(|given| given.values().all(Value::is_string)) {
            return Err(refused(
                "`properties` must be an object with a text for each name",
            ));
        }
    }
    if let Some(current) = current {
        // Nobody says whether the service keeps what is left out.
        for field in TAKEN {
            let is_own = field != "goal" || current["user_defined_goal"] == true;
            let now = current.get(field).filter(|now| is_own && !now.is_null());
            if let Some(now) = now.filter(|_| !fields.contains_key(field)) {
                fields.insert(field.into(), now.clone());
            }
        }
    }
    Ok(())
}

/// Finds out what a change does to the goal and the values: a goal of the service that the user gives becomes
/// one of the user, and the values are complete, without those that were taken away.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let now = properties_of(before)?;
    let (Some(before), Some(after)) = (before.as_object_mut(), after.as_object_mut()) else {
        return Ok(());
    };
    let goal = given["goal"].as_str().unwrap_or_default();
    // What `get` printed says that the goal in it is not the user's.
    let is_from_get = given["user_defined_goal"] == false;
    if before["user_defined_goal"] != true && !goal.trim().is_empty() && !is_from_get {
        before.remove("goal");
    }
    let mut all = now.clone().unwrap_or_default();
    match given.get("properties") {
        None => {}
        Some(Value::Object(given)) => {
            for (name, value) in given {
                if value.is_null() {
                    all.remove(name);
                } else {
                    all.insert(name.clone(), value.clone());
                }
            }
        }
        // For `prepare` to refuse.
        Some(_) => return Ok(()),
    }
    if all != now.clone().unwrap_or_default() {
        // The service makes them of the values.
        after.remove("property_assignments");
    }
    if now.is_some() || !all.is_empty() {
        after.insert("properties".into(), all.into());
    } else {
        after.remove("properties");
    }
    if let Some(now) = now {
        before.insert("properties".into(), now.into());
    }
    Ok(())
}

/// The values of a prompt by the names of their properties. An answer has them in two forms, and can leave out
/// either or have it empty. Nothing if it has none, and an error if they are not the same.
fn properties_of(prompt: &Value) -> Result<Option<Map<String, Value>>, Error> {
    let fields = prompt["properties"].as_object().cloned();
    let pairs = prompt["property_assignments"].as_array().map(|pairs| {
        let pairs = pairs.iter().filter_map(|pair| {
            let name = pair["property_name"].as_str()?;
            Some((name.to_owned(), pair["property_value"].clone()))
        });
        pairs.collect::<Map<_, _>>()
    });
    match (fields, pairs) {
        (Some(fields), Some(pairs)) if fields.is_empty() => Ok(Some(pairs)),
        (Some(fields), Some(pairs)) if !pairs.is_empty() && fields != pairs => Err(refused(
            "the service has other values in `properties` of the prompt than in `property_assignments`, so a \
             change could lose one",
        )),
        (fields, pairs) => Ok(fields.or(pairs)),
    }
}

/// Fails if the prompt in the answer is not in this set, or not as it was sent.
fn check_answer(set: &str, sent: &Value, answer: &Value) -> Result<(), Error> {
    let own_set = answer["prompt_set_id"].as_str().unwrap_or_default();
    if !IdForm::Uuid.is_same(set, own_set) {
        return Err(another());
    }
    // The service may trim a text.
    let trimmed = |item: &Value, field: &str| {
        let text = item[field].as_str().unwrap_or_default();
        text.trim().to_owned()
    };
    let is_as_sent = |field: &str| match field {
        "properties" => {
            let values = |item: &Value| Some(properties_of(item).ok()?.unwrap_or_default());
            values(answer) == values(sent)
        }
        // In the place of an empty one, the service may make its own.
        "goal" if trimmed(sent, field).is_empty() => true,
        _ => trimmed(answer, field) == trimmed(sent, field),
    };
    let mut fields = TAKEN.into_iter().filter(|field| !sent[*field].is_null());
    match fields.find(|field| !is_as_sent(field)) {
        None => Ok(()),
        Some(field) => Err(Error::may_have_acted(&format!(
            "the service answered with a prompt whose `{field}` is not what was sent"
        ))),
    }
}

fn another() -> Error {
    Error::may_have_acted("the service answered with another prompt")
}
