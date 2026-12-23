//! `scm airs runtime topics`. The service keeps every revision of a topic, and `scm` shows the latest.

use std::collections::HashSet;

use scm_sdk::airs::management::models::{CreateCustomTopicRequest, CustomTopic};
use scm_sdk::airs::management::{TopicListOptions, TopicsClient};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::{Map, Value};

use super::{WORKSPACE, connect, topic_apply, topic_eval};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};
use crate::tenant::Service;

/// The most bytes that the service takes in a text.
const LONGEST: &[(&str, usize)] = &[("topic_name", 100), ("description", 250)];
const LONGEST_EXAMPLE: usize = 250;
const LONGEST_TOGETHER: usize = 1000;

/// What the service sets.
const NOT_SENT: &[&str] = &[
    "topic_id",
    "revision",
    "created_by",
    "created_ts",
    "updated_by",
    "last_modified_ts",
];

pub(super) fn topics() -> Resource<TopicsClient> {
    Resource::new(
        Names {
            name: "topics",
            one: "custom topic",
            about: "Custom topics",
        },
        Identity::id(IdForm::Uuid, "/topic_id").named("/topic_name"),
        Service::Apps,
        |client| Ok(connect(client)?.topics()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, id| client.with_workspace(&id))
    .fields([
        Field::text("description", "What the topic covers")
            .required()
            .in_list(),
        Field::texts("example", "An example prompt, of which a topic needs 2 to 5")
            .at("/examples")
            .heading("Examples")
            .required(),
        Field::boolean("active", "Whether the topic is in use").in_list(),
        Field::read_only("revision").in_list(),
        Field::read_only("created-by"),
        Field::read_only("created-ts").heading("Created at"),
        Field::read_only("updated-by"),
        Field::read_only("last-modified-ts").heading("Last modified at"),
    ])
    .update_note(
        "A profile stays on the revision of the topic that it has, so a change here does not reach it until \
         `topics apply` puts the latest one in.",
    )
    .prepare(prepare)
    .list(async |client, _| latest(&client).await)
    .create(async |client, body: CreateCustomTopicRequest| {
        client.create(&body, Some(&without_response_defaults()?)).await
    })
    // Not the SDK's type, which needs the whole topic: only `prepare` completes the changes to one.
    .update(async |client, found, body: Map<String, Value>| {
        let body = serde_json::from_value(body.into());
        let body = body.map_err(|_| SdkError::new(ErrorKind::Validation))?;
        client.update(&found.id, &body, Some(&without_response_defaults()?)).await
    })
    .delete(async |client, found| client.delete(&found.id, None).await)
    .hand_written(topic_apply::apply_command(), topic_apply::apply)
    .hand_written(topic_apply::revert_command(), topic_apply::revert)
    .hand_written(topic_eval::command(), topic_eval::run)
}

/// The latest revision of each topic, in the order in which the service first names the topics.
///
/// The SDK can do this too, with `list_latest_by_id`, but it reads at most 10,000 revisions, all within the
/// time for one request, and does not notice a page that comes twice. A topic without an ID would still have to
/// be refused here.
///
/// A page with nothing new on it is an error, because the service is not going on.
async fn latest(client: &TopicsClient) -> SdkResult<Vec<CustomTopic>> {
    let mut topics: Vec<CustomTopic> = Vec::new();
    let mut seen = HashSet::new();
    let mut page = TopicListOptions::default();
    let unknown = || SdkError::new(ErrorKind::Decode);
    loop {
        let answer = client
            .list(page, Some(&without_response_defaults()?))
            .await?;
        let found = answer.custom_topics.into_option().ok_or_else(unknown)?;
        let is_empty = found.is_empty();
        let mut is_any_new = false;
        for topic in found {
            let id = topic.topic_id.as_ref().into_option();
            let id = id.filter(|id| !id.trim().is_empty()).ok_or_else(unknown)?;
            let revision = topic.revision.as_f64().map(f64::to_bits);
            is_any_new |= seen.insert((id.clone(), revision));
            let mut known = topics.iter_mut();
            match known.find(|known| known.topic_id == topic.topic_id) {
                Some(known) if topic.revision.as_f64() > known.revision.as_f64() => *known = topic,
                Some(_) => {}
                None => topics.push(topic),
            }
        }
        if !is_empty && !is_any_new {
            return Err(unknown());
        }
        let next = answer.next_offset.into_option();
        let next = next.map(|next| next.as_u64().ok_or_else(unknown));
        match next.transpose()?.unwrap_or(0) {
            0 => break,
            next if next > page.offset && !is_empty => page.offset = next,
            _ => return Err(unknown()),
        }
    }
    if topics.iter().any(|topic| topic.examples.is_unset()) {
        return Err(unknown());
    }
    Ok(topics)
}

/// Completes a change, because nobody says whether the service keeps what is left out, and checks what
/// the service would refuse.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if let (Some(body), Some(current)) = (body.as_object_mut(), current.and_then(Value::as_object))
    {
        for (field, now) in current {
            if !NOT_SENT.contains(&field.as_str()) {
                body.entry(field).or_insert_with(|| now.clone());
            }
        }
    }
    check_limits(body, current)?;
    // A null in a file, for one.
    let request = serde_json::from_value::<CreateCustomTopicRequest>(body.clone());
    request.map(drop).map_err(|_| {
        refused("the definition does not have the fields and types that the service takes".into())
    })
}

/// What a topic has already is left alone, because the service took it.
fn check_limits(body: &Value, current: Option<&Value>) -> Result<(), Error> {
    let is_new = |field: &str| current.is_none_or(|current| current[field] != body[field]);
    let mut together = 0;
    let mut is_any_new = is_new("examples");
    for (field, most) in LONGEST {
        let length = body[*field].as_str().map_or(0, str::len);
        if length > *most && is_new(field) {
            return Err(refused(format!("`{field}` must have at most {most} bytes")));
        }
        together += length;
        is_any_new |= is_new(field);
    }
    let Some(examples) = body["examples"].as_array() else {
        return Ok(());
    };
    let texts = examples.iter().filter_map(Value::as_str);
    let lengths = texts.clone().map(str::len);
    if is_new("examples") {
        if !(2..=5).contains(&examples.len()) {
            return Err(refused("`examples` must have 2 to 5 texts".into()));
        }
        if texts.clone().any(|text| text.trim().is_empty()) {
            return Err(refused("each of the `examples` must have some text".into()));
        }
        if lengths.clone().any(|length| length > LONGEST_EXAMPLE) {
            return Err(refused(format!(
                "each of the `examples` must have at most {LONGEST_EXAMPLE} bytes"
            )));
        }
    }
    together += lengths.sum::<usize>();
    if is_any_new && together > LONGEST_TOGETHER {
        return Err(refused(format!(
            "`topic_name`, `description` and `examples` must have at most {LONGEST_TOGETHER} bytes together"
        )));
    }
    Ok(())
}

fn refused(why: String) -> Error {
    Error::Operational(why)
}
