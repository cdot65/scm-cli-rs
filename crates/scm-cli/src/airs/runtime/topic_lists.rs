//! The lists of custom topics in the policy of a security profile: puts one topic in, or takes it out.
//!
//! Only what is about this topic changes. Everything else stays as the service sent it, in the same order, also
//! what nobody knows yet.
//!
//! A policy has one of two layouts. The older one has its protections in `model-configuration`, which does not
//! tell the directions apart. The newer one has a part for each direction in `content-type-configurations`. In
//! both, a part has a list `model-protection`, and one entry of it, the guardrail, has the lists of topics. Each
//! of those has an action, `block` or `allow`. So has the guardrail, and as far as is known that one is for a
//! text that is about none of the topics.

use serde_json::{Map, Value, json};

use crate::error::Error;
use crate::resource::IdForm;

/// The directions that the newer layout has a part for.
pub(super) const DIRECTIONS: [&str; 4] = ["prompt", "response", "tool-call", "tool-response"];

/// The name of the protection that has the lists of topics.
const GUARDRAIL: &str = "topic-guardrails";

const OLDER: &str = "model-configuration";
const NEWER: &str = "content-type-configurations";

/// The only known `content-type-mode`.
const PER_DIRECTION: &str = "per_content_type";

/// Where a profile had the topic.
pub(super) struct Place {
    /// None in the older layout.
    pub(super) direction: Option<String>,
    /// The action of the list.
    pub(super) list: String,
    pub(super) revision: Value,
    id: String,
}

/// What putting a topic in found, and what it did besides.
pub(super) struct PutIn {
    pub(super) before: Vec<Place>,
    /// The action that the guardrail has now.
    pub(super) action: Value,
    /// The one that it had before. Null if there was none.
    pub(super) old_action: Value,
    /// These two are not the same.
    pub(super) is_new_action: bool,
}

/// What taking a topic out found.
pub(super) struct TakenOut {
    pub(super) places: Vec<Place>,
    /// A guardrail lost its last topic, and its action had to become `allow`.
    pub(super) has_new_action: bool,
    /// A guardrail with the action `block` lost its last topic to allow, and has only others left.
    pub(super) may_block_all: bool,
}

/// What the guardrail does with other texts, so that a topic with this intent makes a difference.
pub(super) fn fitting(intent: &str) -> &'static str {
    if intent == "block" { "allow" } else { "block" }
}

/// Whether a policy that came in an answer has the topic.
pub(super) fn has(profile: &Value, id: &str) -> bool {
    !take_out(&mut profile.clone(), id).places.is_empty()
}

/// Whether a policy that came in an answer has the topic where `put_in` puts it, and nowhere else in this part.
pub(super) fn is_put_in(
    profile: &Value,
    direction: Option<&str>,
    intent: &str,
    topic: &Value,
) -> bool {
    let put = put_in(&mut profile.clone(), direction, intent, topic);
    put.is_ok_and(|put| match &put.before[..] {
        [place] => place.list == intent && place.revision == topic["revision"],
        _ => false,
    })
}

/// Makes `topic` be in the list `intent` once, with its name and revision, and in no other list of this part.
pub(super) fn put_in(
    profile: &mut Value,
    direction: Option<&str>,
    intent: &str,
    topic: &Value,
) -> Result<PutIn, Error> {
    let id = text(topic, "topic_id");
    let is_own = |entry: &Value| IdForm::Uuid.is_same(text(entry, "topic_id"), id);
    let protections = list_at(part(profile, direction)?, "model-protection")?;
    let has_topics = |protection: &Value| lists_of(protection).flat_map(topics).next().is_some();
    let mut found = protections
        .iter()
        .enumerate()
        .filter(|(_, protection)| protection["name"] == GUARDRAIL || has_topics(protection));
    let (first, second) = (found.next().map(|(index, _)| index), found.next().is_some());
    if second {
        return Err(refused(
            "the profile has topics in more than one place of this part, and nothing says which one counts",
        ));
    }
    let index = first.unwrap_or_else(|| {
        // With `options`, as a live service took it.
        protections.push(json!({"name": GUARDRAIL, "options": [], "topic-list": []}));
        protections.len() - 1
    });
    let guardrail = protections[index]
        .as_object_mut()
        .ok_or_else(|| refused(NOT_UNDERSTOOD))?;
    let lists = list_at(guardrail, "topic-list")?;

    let mut before = Vec::new();
    let mut own = Vec::new();
    let mut has_others = false;
    for (at, list) in lists.iter().enumerate() {
        for (position, entry) in topics(list).enumerate() {
            if is_own(entry) {
                before.push(place(direction, list, entry));
                own.push(((at, position), list["action"] == intent, entry.clone()));
            } else if entry["topic_name"] == topic["topic_name"] {
                return Err(Error::Operational(format!(
                    "the profile has another topic of the same name there, with the ID {}, and the answers of \
                     the scanner have only names; take that one out first",
                    text(entry, "topic_id")
                )));
            } else {
                has_others = true;
            }
        }
    }
    let stays = own.iter().find(|(_, is_in_list, _)| *is_in_list);
    let is_moved = stays.is_none();
    let kept = stays.map(|(at, _, _)| *at);
    // One that moves keeps its other fields too.
    let entry = stays.or(own.first()).map(|(_, _, entry)| entry.clone());
    let mut entry = entry.unwrap_or_else(|| json!({"topic_id": id}));
    entry["topic_name"] = topic["topic_name"].clone();
    entry["revision"] = topic["revision"].clone();
    let mut entry = Some(entry);
    for (at, list) in lists.iter_mut().enumerate() {
        let mut position = 0;
        change(list, |old| {
            let here = Some((at, position));
            position += 1;
            if !is_own(&old) {
                Some(old)
            } else if here == kept {
                entry.take()
            } else {
                None
            }
        });
    }
    if let Some(entry) = entry {
        match lists.iter_mut().find(|list| list["action"] == intent) {
            Some(list) => match &mut list["topic"] {
                Value::Array(topics) => topics.push(entry),
                none => *none = json!([entry]),
            },
            None => lists.push(json!({"action": intent, "topic": [entry]})),
        }
    }
    let action = guardrail.get("action").cloned().unwrap_or_default();
    let fits = fitting(intent);
    // Without another topic, it is only about this one. If that was in its list already, it stays as it is.
    let is_new_action = !has_others && is_moved && action != fits;
    if is_new_action {
        guardrail.insert("action".into(), fits.into());
    }
    Ok(PutIn {
        before,
        action: if is_new_action {
            fits.into()
        } else {
            action.clone()
        },
        old_action: action,
        is_new_action,
    })
}

/// Takes the topic out of every list in the policy, whatever its layout is.
pub(super) fn take_out(profile: &mut Value, id: &str) -> TakenOut {
    take_out_each(profile, &|entry| {
        IdForm::Uuid.is_same(text(entry, "topic_id"), id)
    })
}

/// The ID of the first topic with this name in the policy.
pub(super) fn id_of(profile: &Value, name: &str) -> Option<String> {
    let taken = take_out_each(&mut profile.clone(), &|entry| entry["topic_name"] == name);
    taken.places.into_iter().next().map(|place| place.id)
}

fn take_out_each(profile: &mut Value, is_meant: &dyn Fn(&Value) -> bool) -> TakenOut {
    let mut taken = TakenOut {
        places: Vec::new(),
        has_new_action: false,
        may_block_all: false,
    };
    let entries = profile.pointer_mut("/policy/ai-security-profiles");
    for entry in entries.and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(older) = entry.get_mut(OLDER) {
            take_out_of(older, None, is_meant, &mut taken);
        }
        let newer = entry.get_mut(NEWER).and_then(Value::as_object_mut);
        for (direction, part) in newer.into_iter().flatten() {
            take_out_of(part, Some(direction), is_meant, &mut taken);
        }
    }
    taken
}

fn take_out_of(
    part: &mut Value,
    direction: Option<&str>,
    is_meant: &dyn Fn(&Value) -> bool,
    taken: &mut TakenOut,
) {
    let protections = part
        .get_mut("model-protection")
        .and_then(Value::as_array_mut);
    for protection in protections.into_iter().flatten() {
        let lists = protection
            .get_mut("topic-list")
            .and_then(Value::as_array_mut);
        let Some(lists) = lists else { continue };
        let before = taken.places.len();
        for list in lists.iter_mut() {
            let own = topics(list).filter(|entry| is_meant(entry));
            taken
                .places
                .extend(own.map(|entry| place(direction, list, entry)));
            change(list, |entry| (!is_meant(&entry)).then_some(entry));
        }
        let is_empty = lists.iter().flat_map(topics).next().is_none();
        // With `block` and no topic, it could block everything.
        if taken.places.len() > before
            && is_empty
            && let Some(action) = protection
                .get_mut("action")
                .filter(|action| **action != "allow")
        {
            *action = "allow".into();
            taken.has_new_action = true;
        }
        let was_allowed = taken.places[before..]
            .iter()
            .any(|place| place.list == "allow");
        let mut left = lists_of(protection).filter(|list| topics(list).next().is_some());
        if was_allowed
            && !is_empty
            && protection["action"] == "block"
            && left.all(|list| list["action"] == "block")
        {
            taken.may_block_all = true;
        }
    }
}

/// The one part of the policy that `direction` means. Never makes a layout out of the other one.
fn part<'a>(
    profile: &'a mut Value,
    direction: Option<&str>,
) -> Result<&'a mut Map<String, Value>, Error> {
    let entries = profile.pointer_mut("/policy/ai-security-profiles");
    let entries = entries.and_then(Value::as_array_mut);
    let entry = match entries.map(Vec::as_mut_slice) {
        Some([entry]) => entry,
        None | Some([]) => {
            return Err(refused(
                "the policy has no entry in `ai-security-profiles`, so nothing says which layout it has",
            ));
        }
        Some(_) => {
            return Err(refused(
                "the policy has more than one entry in `ai-security-profiles`, and nothing says which one the \
                 topic is for; change it with `profiles import`",
            ));
        }
    };
    let mode = &entry["content-type-mode"];
    if !mode.is_null() && mode != PER_DIRECTION {
        return Err(refused(
            "the policy has a `content-type-mode` that scm does not know",
        ));
    }
    let has_directions = entry[NEWER].as_object().is_some_and(|has| !has.is_empty());
    match (!mode.is_null() || has_directions, direction) {
        (true, None) => Err(refused(
            "the policy has protections of its own for each direction, so say with `--direction` which one gets \
             the topic",
        )),
        (false, Some(_)) => Err(refused(
            "the policy has the older layout, which does not tell the directions apart, and scm never turns one \
             layout into the other; leave out `--direction` to put the topic in for all of them",
        )),
        (true, Some(direction)) => {
            let older = entry[OLDER]["model-protection"].as_array();
            let lists = older.into_iter().flatten();
            let mut lists = lists.flat_map(|it| it["topic-list"].as_array().into_iter().flatten());
            if lists.any(|list| topics(list).next().is_some()) {
                return Err(refused(
                    "the policy has topics in both layouts, and nothing says which one counts",
                ));
            }
            let part = entry
                .get_mut(NEWER)
                .and_then(|parts| parts.get_mut(direction));
            part.and_then(Value::as_object_mut).ok_or_else(|| {
                Error::Operational(format!("the policy has no `{direction}` in `{NEWER}`"))
            })
        }
        (false, None) => {
            let part = entry.get_mut(OLDER).and_then(Value::as_object_mut);
            part.ok_or_else(|| {
                Error::Operational(format!("the policy has neither `{OLDER}` nor `{NEWER}`"))
            })
        }
    }
}

/// The list at `key`, which is made if there is none.
fn list_at<'a>(fields: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Vec<Value>, Error> {
    let list = fields.entry(key).or_insert(Value::Null);
    if list.is_null() {
        *list = json!([]);
    }
    list.as_array_mut().ok_or_else(|| refused(NOT_UNDERSTOOD))
}

const NOT_UNDERSTOOD: &str =
    "the policy has something in the place of a list that scm does not understand";

/// The lists of topics in a protection.
fn lists_of(protection: &Value) -> impl Iterator<Item = &Value> {
    protection["topic-list"].as_array().into_iter().flatten()
}

/// The topics in a list. The service has null where there are none.
fn topics(list: &Value) -> impl Iterator<Item = &Value> {
    list["topic"].as_array().into_iter().flatten()
}

/// Puts each topic of the list through `work`. If none is left, the list has null, as the service writes it.
fn change(list: &mut Value, work: impl FnMut(Value) -> Option<Value>) {
    let Some(topics) = list.get_mut("topic") else {
        return;
    };
    if let Value::Array(old) = topics
        && !old.is_empty()
    {
        let new: Vec<Value> = std::mem::take(old).into_iter().filter_map(work).collect();
        *topics = if new.is_empty() {
            Value::Null
        } else {
            new.into()
        };
    }
}

fn place(direction: Option<&str>, list: &Value, entry: &Value) -> Place {
    Place {
        direction: direction.map(Into::into),
        list: text(list, "action").into(),
        revision: entry["revision"].clone(),
        id: text(entry, "topic_id").into(),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn refused(why: &str) -> Error {
    Error::Operational(why.into())
}
