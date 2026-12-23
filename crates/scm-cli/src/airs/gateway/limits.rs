//! What `usage-limits` and `rate-limits` of `scm airs gateway` share: rules for whatever fits their conditions, in
//! one workspace. A [`Limit`] says which fields each has. The rules for a field are here also if only usage limits
//! have it, such as `credit_limit` or a period: they do nothing where it is absent.

use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::api_keys::is_in;
use super::{Gateway, HOST, paged};
use crate::airs::refuse_wrong;
use crate::error::Error;
use crate::flags;
use crate::redact::looks_random;
use crate::resource::{
    Failure, Field, IdForm, Identity, MOST_DIGITS, More, Names, Need, Resource, WorkspaceForm,
    is_same,
};

/// The most on one page.
pub(super) const MOST: u32 = 100;

/// What the two kinds have in their file, for the help of both.
macro_rules! about_conditions {
    () => {
        "Each entry of `conditions` has a `key` and a `value`, which can be a list of which one is enough, and can \
         have `excludes`. Nobody says whether all conditions have to fit or one is enough. Known keys are `api_key`, `virtual_key`, `provider`, `config`, `prompt`, `model`, \
         `workspace_id` and `metadata.<name>`, and for MCP servers `mcp_server` and `mcp_tool`. There may be others, \
         so scm sends what you give. An `api_key` is the ID of a key and never the key itself. `*` is every value: a \
         limit whose conditions all say that is for everything in the workspace, and scm says so, also for \
         `--dry-run`. Each entry of `group_by` has a `key`, and each value of it is counted by itself: with `api_key`, \
         every key has the whole limit for itself. scm does not look whether what a condition names is there."
    };
}
pub(super) use about_conditions;

pub(super) const CHANGE_NOTE: &str = "It is not proven that the service keeps what a change leaves out, so scm \
    sends back all that the service takes and shows, and looks afterwards whether anything else is different.";

const EXPORT_NOTE: &str = "The file does not say how much was used. IDs and \
    other names in its conditions are those of the workspace that it comes from, so look at them before you import \
    it elsewhere. A limit without a name needs one before `import` can take it, which `update --name` gives it. The \
    service takes no `description` for a new limit, and no `periodic_reset_days`: remove them from the file before \
    you import it where the limit is not there. For a usage limit, `update` can set them afterwards.";

const DELETE_HELP: &str = "Whatever the limit was for can then be used without it. The vendor's documents do not \
    say whether the service erases the limit or archives it: `list --status archived` may show it then. No command \
    brings it back.";

/// What a condition can have in a request.
const PARTS: [&str; 3] = ["key", "value", "excludes"];

const NEXT_RESET: &str = "next_usage_reset_at";
/// What decides when that is.
const PERIODS: [&str; 2] = ["periodic_reset", "periodic_reset_days"];

/// One of the two kinds.
pub(super) trait Limit: 'static {
    const NAMES: Names;
    /// What the service takes in a change, but for the time of the next reset.
    const TAKEN: &'static [&'static str];
    /// What `get` can show and a new one cannot have.
    const NOT_IN_NEW: &'static [&'static str];
    /// The numbers, of which the first is the limit.
    const AMOUNTS: &'static [&'static str];
    const NEW: &'static str;
    const CHANGE: &'static str;

    fn fields() -> Vec<Field>;
}

/// All of a kind but its calls and its help.
pub(super) fn limits<L: Limit>() -> Resource<Gateway> {
    let resource = Resource::new(
        L::NAMES,
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        HOST,
        Gateway::connect,
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, |gateway, id| {
        gateway.in_workspace(&id)
    })
    .fields(L::fields())
    .fields([
        Field::only_in_file("conditions").required(),
        Field::only_in_file("group-by").required().only_on_create(),
        Field::read_only("status").in_list(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at").only_in_json(),
        Field::read_only("created-by").only_in_json(),
        Field::read_only("workspace-id").only_in_json(),
        Field::read_only("organisation-id").only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    // A real answer has the first two.
    .untyped("/description")
    .untyped("/created_by")
    .untyped("/object")
    .hides_unknown_fields()
    .hides_unknown_parts("/conditions".into(), PARTS)
    .hides_unknown_parts("/group_by".into(), ["key"])
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .finds_only("active ones")
    .update_from_file()
    .change_note(CHANGE_NOTE)
    .export_note(EXPORT_NOTE)
    .delete_help(DELETE_HELP)
    .settle(settle::<L>)
    .settle_export(|limit| {
        // The workspace is the one that the command names, and the time passes.
        if let Some(fields) = limit.as_object_mut() {
            for name in ["workspace_id", NEXT_RESET, "last_reset_at"] {
                fields.remove(name);
            }
        }
    })
    .prepare(prepare::<L>)
    .prepare_with(|gateway, body, current| {
        let workspace = gateway.client.workspace_id().unwrap_or_default();
        // What was there already is not for the user to repair.
        if current.is_none_or(|current| current["conditions"] != body["conditions"]) {
            refuse_useless(workspace, &body["conditions"])?;
        }
        let schema = if current.is_some() {
            L::CHANGE
        } else {
            body["workspace_id"] = workspace.into();
            L::NEW
        };
        refuse_wrong(schema, L::NAMES.one, body)
    })
    .saved_note(saved_note::<L>)
    .difference_note(difference_note);
    resource.delete_warning(async |_, _| {
        Ok(Some(
            "after which it no longer limits anything that it was for".into(),
        ))
    })
}

// Answers.

/// The limits on one page, and whether there are more.
pub(super) fn listed<L: Limit>(
    gateway: &Gateway,
    answer: &impl Serialize,
    page: (u64, u32),
) -> Result<(Vec<Value>, More), Failure> {
    let unreadable = || SdkError::new(ErrorKind::Decode);
    let answer = serde_json::to_value(answer).map_err(|_| unreadable())?;
    // Without the field, an empty list would look as if there were no limits.
    let sent = answer["data"].as_array().ok_or_else(unreadable)?;
    // A real tenant left totals out that the vendor documents.
    let more = match &answer["total"] {
        Value::Null => More::Unknown,
        total => {
            let total = serde_json::from_value(total.clone()).map_err(|_| unreadable())?;
            paged(total, answer["has_more"] == true, page, sent.len())?
        }
    };
    let workspace = gateway.client.workspace_id().unwrap_or_default();
    // A deletion has only what the list says.
    if sent
        .iter()
        .any(|limit| is_in(workspace, limit) == Some(false))
    {
        return Err(Failure::Own(Error::Operational(format!(
            "the service listed a {} of another workspace than the one given",
            L::NAMES.one
        ))));
    }
    let items = sent.iter().map(read).collect::<SdkResult<_>>()?;
    Ok((items, more))
}

/// One limit, if it is in the workspace.
pub(super) fn one<L: Limit>(gateway: &Gateway, answer: &impl Serialize) -> Result<Value, Failure> {
    let limit = read(answer)?;
    let workspace = gateway.client.workspace_id().unwrap_or_default();
    if is_in(workspace, &limit) == Some(false) {
        let other = limit["workspace_id"].as_str().unwrap_or_default();
        let refused = gateway.refuse_other_workspace(L::NAMES.one, other);
        refused.map_err(Failure::Own)?;
    }
    Ok(limit)
}

/// What was read, in one form for what the service can say in several.
fn read(limit: &impl Serialize) -> SdkResult<Value> {
    let unreadable = || SdkError::new(ErrorKind::Decode);
    let mut limit = serde_json::to_value(limit).map_err(|_| unreadable())?;
    let fields = limit.as_object_mut().ok_or_else(unreadable)?;
    // It names whoever used something, which `list-entities` shows to those who ask for it.
    fields.remove("value_key_usage_map");
    settle_forms(&mut limit);
    Ok(limit)
}

/// One form for what the service or a file can say in several. What no form fits stays, and is refused.
fn settle_forms(limit: &mut Value) {
    let conditions = limit.get_mut("conditions").and_then(Value::as_array_mut);
    for condition in conditions.into_iter().flatten() {
        let Some(parts) = condition.as_object_mut() else {
            continue;
        };
        parts.retain(|_, value| !value.is_null());
        for part in ["value", "excludes"] {
            if let Some(value) = parts.get_mut(part)
                && let Some([one]) = value.as_array().map(Vec::as_slice)
            {
                *value = one.clone();
            }
        }
        // It leaves nothing out.
        parts.retain(|part, value| part != "excludes" || (value != "" && *value != json!([])));
    }
    if let Some(description) = limit.get_mut("description")
        && description == ""
    {
        *description = Value::Null;
    }
    if let Some(next) = limit.get_mut(NEXT_RESET)
        && let Some(utc) = next.as_str().and_then(time).and_then(flags::in_utc)
    {
        *next = utc.into();
    }
}

fn time(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

// Requests.

fn settle<L: Limit>(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let one = L::NAMES.one;
    let refuse = |what: String| Err(Error::Operational(what));
    if !given["reset_usage_for_value"].is_null() {
        return refuse(
            "`reset_usage_for_value` is an order and no property of a limit; remove the field, and use the command \
             `reset-entity`"
                .into(),
        );
    }
    settle_forms(after);
    let mut given = given.clone();
    settle_forms(&mut given);
    let (next, now) = (&given[NEXT_RESET], &before[NEXT_RESET]);
    // The service has moved on since the file was made, or is to find the time itself.
    let is_over = next
        .as_str()
        .and_then(time)
        .is_some_and(|time| time <= OffsetDateTime::now_utc());
    if !next.is_null() && next != now && !is_over {
        return refuse(format!(
            "`{NEXT_RESET}` is not what the {one} has, and scm cannot set it; remove the field"
        ));
    }
    let is_taken = |field: &str| !before.is_null() && L::TAKEN.contains(&field);
    let lost = L::NOT_IN_NEW.iter().find(|field| {
        !given[**field].is_null() && given[**field] != before[**field] && !is_taken(field)
    });
    match lost {
        Some(field) if L::TAKEN.contains(field) => refuse(format!(
            "the service takes no `{field}` for a new {one}; leave it out, and set it afterwards with `update`"
        )),
        Some(field) => refuse(format!(
            "the service takes no `{field}` for a {one}; remove the field"
        )),
        None => Ok(()),
    }
}

/// Completes a change with what the limit has, because nobody says whether the service keeps what is left out. Only
/// `create` has no `current`.
fn prepare<L: Limit>(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(format!(
            "the definition of a {} must be an object",
            L::NAMES.one
        )));
    };
    for name in L::AMOUNTS {
        let Some(amount) = fields.get(*name).and_then(Value::as_f64) else {
            continue;
        };
        if amount < 0.0 {
            return Err(Error::Operational(format!("`{name}` cannot be negative")));
        }
        if amount >= 1e15 {
            return Err(Error::Operational(format!(
                "`{name}` has more than {MOST_DIGITS} digits, so another number could be sent"
            )));
        }
    }
    let Some(current) = current else {
        fields.retain(|_, value| !value.is_null());
        return Ok(());
    };
    for name in L::TAKEN {
        let is_lost = *name == "conditions" && !can_send(&current[name]);
        if !fields.contains_key(*name) && !current[name].is_null() && !is_lost {
            fields.insert((*name).into(), current[name].clone());
        }
    }
    // Another period leads to another time, which the service has to find.
    let is_as_before = |period: &&str| is_same(fields.get(*period), current.get(*period));
    if PERIODS.iter().all(is_as_before) && !current[NEXT_RESET].is_null() {
        fields.insert(NEXT_RESET.into(), current[NEXT_RESET].clone());
    }
    Ok(())
}

/// Whether a request has room for these conditions, as they were read.
fn can_send(conditions: &Value) -> bool {
    let is_known = |condition: &Value| {
        let parts = condition.as_object();
        parts.is_some_and(|parts| parts.keys().all(|part| PARTS.contains(&part.as_str())))
    };
    let conditions = conditions.as_array();
    conditions.is_some_and(|all| !all.is_empty() && all.iter().all(is_known))
}

/// What a part of a condition names: one text, or each of a list.
fn named(part: &Value) -> Vec<&str> {
    let list = part.as_array().map(Vec::as_slice);
    let list = list.unwrap_or(std::slice::from_ref(part));
    list.iter().filter_map(Value::as_str).collect()
}

/// Fails if a condition fits nothing in the workspace, or has a key in the place of its ID.
fn refuse_useless(workspace: &str, conditions: &Value) -> Result<(), Error> {
    for condition in conditions.as_array().into_iter().flatten() {
        let values = named(&condition["value"]);
        let is_elsewhere =
            |id: &&str| IdForm::Uuid.fits(id) && !IdForm::Uuid.is_same(id, workspace);
        if condition["key"] == "workspace_id"
            && !values.is_empty()
            && values.iter().all(is_elsewhere)
        {
            return Err(Error::Operational(
                "a condition names another workspace with `workspace_id`, so the limit would be for nothing in the \
                 one given; change the condition or `--workspace`"
                    .into(),
            ));
        }
        let mut all = values.into_iter().chain(named(&condition["excludes"]));
        if condition["key"] == "api_key" && all.any(|id| !IdForm::Uuid.fits(id) && looks_random(id))
        {
            return Err(Error::Operational(
                "a condition for `api_key` needs the ID of a key, as `service-api-keys list` and `user-api-keys \
                 list` show it, and never the key itself"
                    .into(),
            ));
        }
    }
    Ok(())
}

// What to know of a limit.

/// Whether no condition leaves anything of the workspace out.
fn is_for_all(limit: &Value) -> bool {
    let conditions = limit["conditions"].as_array();
    conditions.is_some_and(|conditions| {
        conditions.iter().all(|condition| {
            let values = named(&condition["value"]);
            let is_this = |id: &&str| {
                let workspace = limit["workspace_id"].as_str();
                workspace.is_some_and(|workspace| IdForm::Uuid.is_same(id, workspace))
            };
            let is_workspace = condition["key"] == "workspace_id" && values.iter().any(is_this);
            condition["excludes"].is_null() && (values.contains(&"*") || is_workspace)
        })
    })
}

/// Whether a condition names a workspace in a way that does not tell which one it is.
fn has_unknown_workspace(limit: &Value) -> bool {
    let conditions = limit["conditions"].as_array();
    conditions.into_iter().flatten().any(|condition| {
        let values = named(&condition["value"]);
        let is_unknown = |id: &&str| *id != "*" && !IdForm::Uuid.fits(id);
        condition["key"] == "workspace_id" && values.iter().any(is_unknown)
    })
}

fn saved_note<L: Limit>(limit: &Value) -> Option<String> {
    let mut notes = Vec::new();
    if is_for_all(limit) {
        notes.push(
            "no condition leaves anything out, so the limit is for everything in the workspace"
                .to_owned(),
        );
    } else if has_unknown_workspace(limit) {
        notes.push(
            "a condition has a `workspace_id` that is no UUID, so scm cannot tell whether the limit is for this \
             workspace"
                .to_owned(),
        );
    }
    let name = L::AMOUNTS.first()?;
    let amount = limit[name].as_f64()?;
    if amount == 0.0 {
        notes.push(format!(
            "`{name}` is 0, and nobody says whether that stops everything or limits nothing"
        ));
    }
    if limit["alert_threshold"]
        .as_f64()
        .is_some_and(|threshold| threshold >= amount)
    {
        notes.push(format!(
            "`alert_threshold` is not below `{name}`, so nobody is warned before that is reached, and the service \
             may refuse it"
        ));
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

fn difference_note(before: &Value, after: &Value) -> Option<String> {
    let mut notes = Vec::new();
    let credit = |limit: &Value| limit["credit_limit"].as_f64();
    if let (Some(old), Some(new)) = (credit(before), credit(after))
        && new < old
    {
        notes.push(
            "whoever has used more than the new `credit_limit` is probably stopped at once"
                .to_owned(),
        );
    }
    let is_other = |period: &&str| !is_same(before.get(*period), after.get(*period));
    if PERIODS.iter().any(is_other) {
        notes.push(
            "nobody says whether what was used so far still counts with another period".to_owned(),
        );
    }
    if !can_send(&before["conditions"]) && before["conditions"] == after["conditions"] {
        notes.push(
            "scm cannot send the `conditions` as the service shows them, so it leaves them out, and looks afterwards \
             whether they are still there"
                .to_owned(),
        );
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// The values of a field for its filter of `list`.
pub(super) fn filter(
    name: &'static str,
    values: &'static [&'static str],
    help: &'static str,
) -> clap::Arg {
    clap::Arg::new(name)
        .long(name)
        .value_name("VALUE")
        .value_parser(values.to_vec())
        .help(help)
}

/// The list leaves archived ones out unless it is asked for them.
pub(super) fn status() -> clap::Arg {
    filter(
        "status",
        &["active", "archived"],
        "Show only those with this status; without it, the active ones",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_for_all_only_if_no_condition_says_otherwise() {
        let is_for_all =
            |conditions| is_for_all(&json!({ "conditions": conditions, "workspace_id": "x" }));
        assert!(is_for_all(json!([{"key": "model", "value": ["a", "*"]}])));
        assert!(is_for_all(json!([{"key": "workspace_id", "value": "x"}])));
        for conditions in [
            json!([{"key": "model", "value": "a*"}]),
            json!([{"key": "model"}]),
            json!([{"key": "workspace_id", "value": "x", "excludes": "y"}]),
            json!([{"key": "workspace_id", "value": "y"}]),
            Value::Null,
        ] {
            assert!(!is_for_all(conditions));
        }
    }
}
