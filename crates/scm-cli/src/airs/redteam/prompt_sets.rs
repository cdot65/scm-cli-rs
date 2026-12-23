//! `scm airs redteam prompt-sets`: the sets of prompts that a customer attacks an application with. The service
//! deletes none, but it can archive one, and then lists it apart from the others.

use clap::{Arg, ArgAction, Command};
use scm_sdk::airs::red_team::models::{
    CustomPromptSetArchiveRequest, CustomPromptSetCreateRequest, CustomPromptSetResponse,
    CustomPromptSetUpdateRequest,
};
use scm_sdk::airs::red_team::{PromptSetListOptions, RedTeamCustomAttacksClient};
use scm_sdk::data::Patch;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{HOST, connect, prompt_set_files};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::resource::{Field, Found, IdForm, Identity, Names, Resource, Shows, is_plain};

const ONE: &str = "prompt set";
const LONGEST_NAME: usize = 255;
const MOST_PROPERTIES: usize = 2;

/// What the service takes of a new set and of a change.
const TAKEN: [&str; 4] = ["name", "description", "language", "property_names"];
const CHANGED: [&str; 4] = ["name", "description", "archive", "property_names"];

/// Those of the vendor's documents. The SDK takes no other.
const LANGUAGES: [&str; 21] = [
    "ar", "bn", "zh-CN", "zh-TW", "nl", "en", "fr", "de", "hi", "id", "it", "ja", "ko", "pl", "pt",
    "ru", "es", "sv", "th", "tr", "vi",
];

const SAME_NAME: &str = "An archived set can have the name of one that is not archived. Then give the ID, which \
                         `list` and `list --archived` show.";

pub(super) fn prompt_sets() -> Resource<RedTeamCustomAttacksClient> {
    Resource::new(
        Names {
            name: "prompt-sets",
            one: ONE,
            about: "Prompt sets of your own for red team scans",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.custom_attacks()),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::choice(
            "language",
            &LANGUAGES,
            "The language of its prompts; the service takes English if none is given",
        )
        .at("/language/code")
        .only_on_create()
        .in_list(),
        Field::read_only("language-name")
            .at("/language/name")
            .only_in_json(),
        Field::texts(
            "property-name",
            "A property that its prompts can have, at most two in all",
        )
        .at("/property_names")
        .heading("Property names")
        .in_list(),
        Field::read_only("total-prompts")
            .at("/stats/total_prompts")
            .heading("Prompts")
            .in_list(),
        Field::read_only("active-prompts").at("/stats/active_prompts"),
        Field::read_only("inactive-prompts").at("/stats/inactive_prompts"),
        Field::read_only("failed-prompts").at("/stats/failed_prompts"),
        Field::read_only("status").in_list(),
        Field::read_only("active").in_list(),
        Field::only_in_file("archive").heading("Archived"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("created-by-user-id").only_in_json(),
        Field::read_only("updated-by-user-id").only_in_json(),
        Field::read_only("stats").only_in_json(),
        Field::read_only("properties").only_in_json(),
        Field::read_only("extra-info").only_in_json(),
        Field::read_only("version").only_in_json(),
    ])
    .create_note(
        "A prompt set cannot be deleted, only archived: `archive` takes it out of the list, and `unarchive` brings \
         it back. In a file, the language is an object with its code, as `get` shows it.",
    )
    .export_note(
        "The prompts of a set are not in the file, so a set that `import` creates from it has none.",
    )
    // Nobody says what the service lets change in one.
    .parent_note(|set| {
        let is_archived = set["archive"] == true;
        is_archived.then_some("the prompt set is archived, and `unarchive` brings it back")
    })
    .update_note("The names given with `--property-name` take the place of all that the set has.")
    .list_leaves_out_fields()
    .filters([Arg::new("archived")
        .long("archived")
        .action(ArgAction::SetTrue)
        .help("Show only archived prompt sets; without it, only the others")])
    // The SDK knows no `archive` in a new set.
    .untyped("/archive")
    .prepare(prepare)
    .list_parts_by_offset(
        100,
        |query| {
            if query.wants_all() {
                // The first again, because somebody may unarchive a set between the two.
                return vec![false, true, false];
            }
            vec![query.filter("archived").unwrap_or(false)]
        },
        async |client, archived, query, offset| {
            let mut page = PromptSetListOptions::default();
            (page.skip, page.limit) = (Some(offset), Some(query.size));
            page.archive = Some(archived);
            let options = without_response_defaults()?;
            let answer = client.list_prompt_sets(&page, Some(&options)).await?;
            // An answer without the list is no empty list.
            let sets = answer.data.into_option();
            let sets = sets.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
            let total = match answer.pagination.total_items {
                Patch::Value(total) => Some(total),
                _ => None,
            };
            let more = goes_on(total, offset, sets.len())?;
            Ok((sets, more))
        },
    )
    .get(async |client, id| {
        client
            .get_prompt_set(&id, Some(&without_response_defaults()?))
            .await
    })
    .create_checked(async |client, body: CustomPromptSetCreateRequest| {
        let options = without_response_defaults()?;
        let made = client.create_prompt_set(&body, Some(&options)).await?;
        check_answer(&as_json(&body)?, &as_json(&made)?)?;
        Ok(made)
    })
    .update_checked(
        async |client, found, body: CustomPromptSetUpdateRequest| {
            let options = without_response_defaults()?;
            let changed = client
                .update_prompt_set(&found.id, &body, Some(&options))
                .await?;
            check_same(&found.id, &changed)?;
            check_answer(&as_json(&body)?, &as_json(&changed)?)?;
            Ok(changed)
        },
    )
    .action(
        archive_command("archive", "Archive a prompt set, which takes it out of the list"),
        Shows::Item,
        async |client, found, _| set_archive(client, found, true).await,
    )
    .plan("archive", |set, _| Ok(archive_plan(set, true)))
    .action(
        archive_command("unarchive", "Bring an archived prompt set back"),
        Shows::Item,
        async |client, found, _| set_archive(client, found, false).await,
    )
    .plan("unarchive", |set, _| Ok(archive_plan(set, false)))
    .hand_written(prompt_set_files::template_command(), prompt_set_files::template)
    .hand_written(prompt_set_files::upload_command(), prompt_set_files::upload)
}

fn archive_command(action: &'static str, about: &'static str) -> Command {
    Command::new(action)
        .about(about)
        .arg(flags::dry_run())
        .after_help(SAME_NAME)
}

async fn set_archive(
    client: RedTeamCustomAttacksClient,
    found: Found,
    archive: bool,
) -> Result<CustomPromptSetResponse, Error> {
    let body = CustomPromptSetArchiveRequest::builder()
        .archive(archive)
        .build()?;
    let options = without_response_defaults()?;
    let answer = client
        .archive_prompt_set(&found.id, &body, Some(&options))
        .await?;
    check_same(&found.id, &answer)?;
    check_answer(&as_json(&body)?, &as_json(&answer)?)?;
    Ok(answer)
}

fn archive_plan(set: &Value, archive: bool) -> String {
    let already = if set["archive"] == archive {
        ", which is like that already"
    } else {
        ""
    };
    label(set) + already
}

/// A set in a sentence, as the shared commands name it.
pub(super) fn label(set: &Value) -> String {
    let text = |field: &str| set[field].as_str().unwrap_or_default();
    format!("the {ONE} {} (ID {})", text("name"), text("uuid"))
}

/// Finishes a new set or a change, or refuses what the service would, so that a dry run does too.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Ok(());
    };
    // Those that the set has already are not for the user to repair.
    let gives_names = fields.contains_key("property_names");
    let taken = match current {
        None => {
            finish_new(fields)?;
            TAKEN
        }
        Some(current) => {
            complete(fields, current)?;
            CHANGED
        }
    };
    if let Some(field) = fields.keys().find(|field| !taken.contains(&field.as_str())) {
        return Err(refused(&format!(
            "the service does not take the field `{field}` of a {ONE}"
        )));
    }
    let name = fields.get("name").and_then(Value::as_str);
    // The SDK counts like this.
    if name.is_some_and(|name| name.encode_utf16().count() > LONGEST_NAME) {
        return Err(refused(&format!(
            "`name` must have at most {LONGEST_NAME} characters, where some, such as an emoji, count twice"
        )));
    }
    let names = fields.get("property_names").and_then(Value::as_array);
    let names = names.map_or(&[][..], Vec::as_slice);
    if names.len() > MOST_PROPERTIES {
        return Err(refused(&format!(
            "`property_names` must have at most {MOST_PROPERTIES} names"
        )));
    }
    if gives_names && !names.iter().all(|name| name.as_str().is_some_and(is_plain)) {
        return Err(refused(
            "`property_names` must not have a name that is empty, starts or ends with a space, or has control \
             characters",
        ));
    }
    let schema = match current {
        None => CustomPromptSetCreateRequest::SCHEMA,
        Some(_) => CustomPromptSetUpdateRequest::SCHEMA,
    };
    refuse_wrong(schema, ONE, body)
}

/// A new set has its language as a code, but every set that the service shows has it as an object.
fn finish_new(fields: &mut Map<String, Value>) -> Result<(), Error> {
    fields.retain(|_, value| !value.is_null());
    match fields.remove("archive") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            return Err(refused(
                "`archive` cannot be true for a new prompt set; leave it out, and archive the set afterwards",
            ));
        }
        Some(_) => return Err(refused("`archive` must be true or false")),
    }
    if let Some(language) = fields.get_mut("language") {
        let code = language.get("code").filter(|code| code.is_string());
        *language = code.cloned().ok_or_else(no_code)?;
    }
    Ok(())
}

/// Adds what the set has in the other fields that a change takes, because nobody says whether the service keeps
/// what is left out.
fn complete(fields: &mut Map<String, Value>, current: &Value) -> Result<(), Error> {
    if fields.contains_key("language") {
        return Err(no_code());
    }
    if let Some((field, _)) = fields.iter().find(|(_, value)| value.is_null()) {
        return Err(refused(&format!(
            "`{field}` of a {ONE} cannot be changed to null; leave it out, or give an empty text or list"
        )));
    }
    for field in CHANGED {
        let now = current.get(field).filter(|now| !now.is_null());
        if let Some(now) = now.filter(|_| !fields.contains_key(field)) {
            fields.insert(field.into(), now.clone());
        }
    }
    Ok(())
}

fn no_code() -> Error {
    refused(
        "`language` must be an object with its `code`, as `get` shows it, and only `create` can set it",
    )
}

pub(super) fn refused(why: &str) -> Error {
    Error::Operational(why.into())
}

fn check_same(id: &str, answer: &CustomPromptSetResponse) -> Result<(), Error> {
    if IdForm::Uuid.is_same(id, &answer.uuid) {
        return Ok(());
    }
    Err(Error::may_have_acted(&format!(
        "the service answered with another {ONE}"
    )))
}

/// Fails if the set in the answer is not as it was sent.
fn check_answer(sent: &Value, answer: &Value) -> Result<(), Error> {
    let is_as_sent = |field: &str, sent: &Value| match field {
        "language" => answer["language"]["code"] == *sent,
        // The service may trim it, and may have none in place of an empty one.
        "description" => {
            let trimmed = |text: &Value| text.as_str().unwrap_or_default().trim().to_owned();
            trimmed(&answer[field]) == trimmed(sent)
        }
        "property_names" => {
            let sorted = |names: &Value| {
                let names = names.as_array().into_iter().flatten();
                let mut names: Vec<String> = names.map(Value::to_string).collect();
                names.sort();
                names
            };
            sorted(&answer[field]) == sorted(sent)
        }
        _ => answer[field] == *sent,
    };
    let mut fields = sent.as_object().into_iter().flatten();
    let other = fields.find(|(field, sent)| !is_as_sent(field, sent));
    other.map_or(Ok(()), |(field, _)| {
        Err(Error::may_have_acted(&format!(
            "the service answered with a {ONE} whose `{field}` is not what was sent"
        )))
    })
}

pub(super) fn as_json(value: &impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(value).map_err(|_| refused("the item cannot be read"))
}
