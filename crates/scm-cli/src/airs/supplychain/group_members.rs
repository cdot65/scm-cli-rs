//! `scm airs supplychain group-members`: what a supply chain group has for the models from one
//! source, or for skills. The service has no call for one member: it is created and deleted by a change of the
//! group, and read with it.

use scm_sdk::airs::model_security::ModelSecuritySupplyChainGroupsClient;
use scm_sdk::airs::model_security::models::management::{
    ArtifactSGSummary, SupplyChainSecurityGroupPatchRequest,
};
use scm_sdk::validation::Mode;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::groups::{
    OF_SKILLS, as_json, check_others, check_texts, groups, is_member, is_skill, members_after,
    members_of, prepare_member,
};
use super::skills::SKILL;
use super::{HOST, SOURCES, WORKSPACE, connect};
use crate::airs::model_security::settings::{self, RULES};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Failure, Field, Found, IdForm, Identity, Names, Need, Resource};

const ONE: &str = "supply chain group member";

/// The kinds of members. The service calls them types of artifacts.
pub(super) const TYPES: [&str; 2] = [MODEL, SKILL];
const MODEL: &str = "MODEL";

const TAKEN: [&str; 3] = ["artifact_type", "source_type", RULES];

/// The client, and the ID of the group.
type InGroup = (ModelSecuritySupplyChainGroupsClient, String);

/// A new member. The service takes it in an operation of the group.
#[derive(Deserialize, Serialize)]
struct NewMember {
    artifact_type: String,
    #[serde(default)]
    source_type: Option<String>,
    #[serde(default)]
    rule_configurations: Option<Value>,
}

pub(super) fn members() -> Resource<InGroup> {
    Resource::new(
        Names {
            name: "group-members",
            one: ONE,
            about: "Members of a supply chain group, each with the rules for models from one source or for skills",
        },
        Identity::id(IdForm::Uuid, "/artifact_sg_uuid"),
        HOST,
        |client| Ok((connect(client)?.supply_chain_security_groups(), String::new())),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .parent("group", groups(), |(client, _), group| {
        Ok((client, group))
    })
    .fields([
        Field::choice("artifact-type", &TYPES, "What it is for")
            .required()
            .in_list(),
        Field::choice(
            "source-type",
            &SOURCES,
            "Where the models come from; required for models, and not for skills",
        )
        .in_list(),
        Field::only_in_file("rule-configurations").only_in_json(),
        Field::read_only("enabled-rule-count").in_list(),
        Field::read_only("state").in_list(),
        Field::read_only("version").only_in_json(),
    ])
    .create_note(
        "A group can have only one member for skills. A file can also have the settings of its rules, as \
         `rule_configurations`: the ID of each rule with its `state` (`DISABLED`, `ALLOWING` or `BLOCKING`) and \
         its `field_values`. Any other rule gets its default state, which need not block. \
         `rule-instances` shows and changes these settings later.",
    )
    .prepare(prepare)
    .plan("create", |body, _| Ok(plan(body)))
    .list(async |(client, group), _| {
        let options = without_response_defaults()?;
        let group = client.get(&group, Some(&options)).await?;
        let models = group.model_security_groups.into_option();
        let skills = group.skill_security_groups.into_option();
        // Without one of the two lists, the other would look like all members.
        let all: Option<Vec<ArtifactSGSummary>> = models
            .zip(skills)
            .map(|(models, skills)| models.into_iter().chain(skills).collect());
        all.ok_or_else(|| SdkError::new(ErrorKind::Decode))
    })
    .without_get()
    .create_checked(create)
    .check_new(async |in_group, body| {
        refuse_second_for_skills(&body, &read(&in_group).await?)
    })
    .delete_checked(delete)
    .delete_warning_checked(async |in_group, found| {
        let group = read(&in_group).await?;
        let others = others(&group, &found)?;
        let kind = &found.item["artifact_type"];
        let mut warning = format!("which is {}", for_whom(&found.item));
        if let Some(count) = found.item["enabled_rule_count"].as_u64() {
            warning.push_str(&format!(" and has {count} rules switched on"));
        }
        if !others.iter().any(|other| other["artifact_type"] == *kind) {
            let kind = if is_skill(kind) { "skills" } else { "models" };
            warning.push_str(&format!("; the group has no other member for {kind}"));
        }
        Ok(Some(warning))
    })
}

/// Finishes a new member, or refuses what would not count as it is meant.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    settings::refuse_others(body, &TAKEN, ONE)?;
    let is_skill = is_skill(&body["artifact_type"]);
    let mut payload = body.clone();
    if let Some(fields) = payload.as_object_mut() {
        fields.remove("artifact_type");
    }
    prepare_member(&mut payload, is_skill)?;
    if is_skill && let Some(fields) = body.as_object_mut() {
        // It says nothing, and the service may answer without it.
        fields.remove("source_type");
    }
    Ok(())
}

/// What a member is, before and after it is created.
fn plan(body: &Value) -> String {
    let count = body[RULES].as_object().map_or(0, serde_json::Map::len);
    let rules = match count {
        0 => "the default settings of every rule".to_owned(),
        1 => "its own settings of 1 rule and the default ones of the others".into(),
        _ => format!("its own settings of {count} rules and the default ones of the others"),
    };
    format!("a {ONE} {}, with {rules}", for_whom(body))
}

fn for_whom(member: &Value) -> String {
    if is_skill(&member["artifact_type"]) {
        return "for skills".into();
    }
    let source = member["source_type"].as_str().unwrap_or("(not known)");
    format!("for models from {source}")
}

/// The group as it is now, which has to name its members.
async fn read((client, id): &InGroup) -> Result<Value, Error> {
    let options = without_response_defaults()?;
    let group = as_json(&client.get(id, Some(&options)).await?)?;
    if members_of(&group).is_none() {
        return Err(Error::Operational(
            "nothing changed: the service did not name all members of the supply chain group"
                .into(),
        ));
    }
    Ok(group)
}

/// Sends one operation, and returns the group in the answer. `changed` is the member that it is about, if that
/// is there already. No other one may be different then.
async fn change(
    (client, id): &InGroup,
    before: &Value,
    operation: Value,
    changed: Option<&str>,
) -> Result<Value, Error> {
    let body = json!({"operations": [operation]});
    let body = SupplyChainSecurityGroupPatchRequest::parse(body, Mode::Request)?;
    let options = without_response_defaults()?;
    let after = as_json(&client.update(id, &body, Some(&options)).await?)?;
    check_texts(before, &after)?;
    check_others(before, &after, changed)?;
    Ok(after)
}

/// The service allows one. If it took a second one all the same, nobody says which of the two counts.
fn refuse_second_for_skills(body: &Value, group: &Value) -> Result<(), Error> {
    if !is_skill(&body["artifact_type"]) {
        return Ok(());
    }
    let members = members_of(group).unwrap_or_default();
    let mut skills = members.iter();
    let there = skills.find(|member| is_skill(&member["artifact_type"]));
    there.map_or(Ok(()), |there| {
        Err(Error::Operational(format!(
            "nothing changed: the supply chain group already has a member for skills, {}, and can have only one; \
             `rule-instances` changes the settings of its rules",
            there["artifact_sg_uuid"].as_str().unwrap_or_default()
        )))
    })
}

async fn create(in_group: InGroup, new: NewMember) -> Result<Value, Failure> {
    let before = read(&in_group).await?;
    let sent = as_json(&new)?;
    refuse_second_for_skills(&sent, &before)?;
    let source = new.source_type.as_deref().unwrap_or(OF_SKILLS);
    let mut payload = json!({"source_type": source});
    if let Some(rules) = new.rule_configurations {
        payload[RULES] = rules;
    }
    let operation = json!({
        "operation": "CREATE", "artifact_type": new.artifact_type, "payload": payload,
    });
    let after = change(&in_group, &before, operation, None).await?;
    let old = members_of(&before).unwrap_or_default();
    let is_old = |member: &Value| {
        let id = member["artifact_sg_uuid"].as_str().unwrap_or_default();
        old.iter().any(|old| is_member(old, id))
    };
    let mut made: Vec<Value> = members_after(&after)?;
    made.retain(|member| {
        let is_like_it = member["artifact_type"] == sent["artifact_type"]
            && (new.source_type.is_none() || member["source_type"] == source);
        is_like_it && !is_old(member)
    });
    match made.pop() {
        Some(member) if made.is_empty() => Ok(member),
        _ => Err(Error::may_have_acted(
            "the service answered with a supply chain group that does not have exactly one new member like the \
             one that was sent",
        )
        .into()),
    }
}

/// The members of the group besides the one that is to be deleted, if that can be deleted.
fn others(group: &Value, found: &Found) -> Result<Vec<Value>, Error> {
    let mut others = members_of(group).unwrap_or_default();
    let count = others.len();
    others.retain(|member| !is_member(member, &found.id));
    let problem = if others.len() == count {
        "the supply chain group no longer has this member"
    } else if others.is_empty() {
        "it is the last member of the supply chain group, which needs at least one; to delete them both, use \
         `groups delete`"
    } else if !TYPES
        .iter()
        .any(|kind| found.item["artifact_type"] == *kind)
    {
        "the member is for a type of artifact that scm does not know"
    } else {
        return Ok(others);
    };
    Err(Error::Operational(format!("nothing changed: {problem}")))
}

async fn delete(in_group: InGroup, found: Found) -> Result<(), Error> {
    let before = read(&in_group).await?;
    others(&before, &found)?;
    let operation = json!({
        "operation": "DELETE", "artifact_type": found.item["artifact_type"], "artifact_sg_uuid": found.id,
    });
    let after = change(&in_group, &before, operation, Some(&found.id)).await?;
    let mut left = members_after(&after)?.into_iter();
    if left.any(|member| is_member(&member, &found.id)) {
        return Err(Error::may_have_acted(&format!(
            "the service answered with a supply chain group that still has the member {}",
            found.id
        )));
    }
    Ok(())
}
