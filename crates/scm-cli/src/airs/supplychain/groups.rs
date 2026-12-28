//! `scm airs supplychain groups`: which rules models and skills have to pass. Each member of a
//! group has its own, for the models from one source or for skills. The service changes members with a call for
//! the whole group, so every answer is compared with what was there before.

use clap::{Arg, ArgAction};
use scm_sdk::airs::model_security::models::management::{
    ArtifactSecurityGroupCreateRequest, SupplyChainSecurityGroupCreateRequest,
    SupplyChainSecurityGroupPatchRequest,
};
use scm_sdk::airs::model_security::{
    ModelSecuritySupplyChainGroupsClient, SupplyChainGroupListOptions,
};
use serde::Serialize;
use serde_json::Value;

use super::settings::{self, RULES};
use super::skills::SKILL;
use super::{HOST, PAGE, SOURCES, WORKSPACE, connect, known};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource};

const ONE: &str = "supply chain group";

const MODELS: &str = "model_security_groups";
const SKILLS: &str = "skill_security_groups";

/// What the service takes of a new group, of a change and of a new member.
const TAKEN: [&str; 4] = ["name", "description", MODELS, SKILLS];
const CHANGED: [&str; 2] = ["name", "description"];
const OF_MEMBER: [&str; 2] = ["source_type", RULES];

/// The source of every skill. The service wants to be told one, and ignores it.
pub(super) const OF_SKILLS: &str = "LOCAL";

pub(super) fn groups() -> Resource<ModelSecuritySupplyChainGroupsClient> {
    Resource::new(
        Names {
            name: "groups",
            one: ONE,
            about: "Supply chain groups, each with the rules for models from several sources and for skills",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.supply_chain_security_groups()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, _| Ok(client))
    .fields([
        Field::text("description", "What it is for").in_list(),
        // Only a list has the counts, and only `get` the members.
        Field::read_only("member-count")
            .at("/artifact_sg_count")
            .in_list(),
        Field::read_only("model-source-types").in_list(),
        Field::read_only("enabled-model-rule-count").in_list(),
        Field::read_only("enabled-skill-rule-count").in_list(),
        Field::only_in_file("model-security-groups")
            .heading("Members for models")
            .only_on_create(),
        Field::only_in_file("skill-security-groups")
            .heading("Members for skills")
            .only_on_create(),
        Field::read_only("state").in_list(),
        Field::read_only("is-tombstone").heading("Deleted"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
        Field::read_only("version").only_in_json(),
        Field::read_only("tsg-id").only_in_json(),
    ])
    .help_note(
        "Such a group is for models from several sources and for skills. A group for models from one source is a \
         security group, in `model-groups`, which also shows the members for models of every supply chain group. \
         `delete` deletes them too.",
    )
    .create_needs_file()
    .create_note(
        "The file has the `name`, a `description`, and at least one member: a list of them for models, as \
         `model_security_groups`, each with its `source_type`, and at most one for skills, as \
         `skill_security_groups`. A member can have the settings of its rules, as `rule_configurations`: the ID \
         of each rule with its `state` (`DISABLED`, `ALLOWING` or `BLOCKING`) and its `field_values`. Any other \
         rule gets its default state, which need not block.\n\nThe service does not show these settings with \
         the group, so there is no `export` and no `import`. `rule-instances` shows and changes \
         them.",
    )
    .update_note(
        "The members stay as they are: `group-members` changes them, and \
         `rule-instances` the settings of their rules.",
    )
    .without_export()
    .list_leaves_out_fields()
    .filters([Arg::new("source-type")
        .long("source-type")
        .value_name("SOURCE")
        .value_parser(SOURCES)
        .action(ArgAction::Append)
        .help("Show only groups with a member for models from this source; can be repeated")])
    .prepare(prepare)
    .list_by_offset(PAGE, async |client, query, offset| {
        let sources = query.filter_values::<String>("source-type");
        let mut page = SupplyChainGroupListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.source_types = Some(sources).filter(|sources| !sources.is_empty());
        let options = without_response_defaults()?;
        let answer = client.list(&page, Some(&options)).await?;
        let total = known(answer.pagination.total_items);
        let more = goes_on(total, offset, answer.supply_chain_security_groups.len())?;
        Ok((answer.supply_chain_security_groups, more))
    })
    .get(async |client, id| client.get(&id, Some(&without_response_defaults()?)).await)
    .create_checked(async |client, body: SupplyChainSecurityGroupCreateRequest| {
        let sent = as_json(&body)?;
        let created = client.create(&body, Some(&without_response_defaults()?)).await?;
        check_new_group(&sent, &as_json(&created)?)?;
        Ok(created)
    })
    .update_checked(
        async |client, found, body: SupplyChainSecurityGroupPatchRequest| {
            let sent = as_json(&body)?;
            let changed = client
                .update(&found.id, &body, Some(&without_response_defaults()?))
                .await?;
            let answer = as_json(&changed)?;
            let mut expected = found.item.clone();
            for (field, value) in sent.as_object().into_iter().flatten() {
                expected[field] = value.clone();
            }
            check_texts(&expected, &answer)?;
            if members_of(&found.item).is_some() {
                check_others(&found.item, &answer, None)?;
            }
            Ok(changed)
        },
    )
    .delete(async |client, found| {
        client
            .delete(&found.id, Some(&without_response_defaults()?))
            .await
    })
    .deleted_softly("/is_tombstone")
    .delete_warning(async |client, found| {
        let group = client.get(&found.id, Some(&without_response_defaults()?)).await?;
        let members = serde_json::to_value(group).ok().as_ref().and_then(members_of);
        Ok(Some(match members.map(|members| members.len()) {
            Some(1) => "with its 1 member".into(),
            Some(count) => format!("with its {count} members"),
            None => "with its members; the service did not say how many".into(),
        }))
    })
}

/// Finishes a new group or a change. Refuses what would not count as it is meant.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if current.is_some() {
        settings::refuse_others(body, &CHANGED, ONE)?;
        return refuse_wrong(SupplyChainSecurityGroupPatchRequest::SCHEMA, ONE, body);
    }
    settings::refuse_others(body, &TAKEN, ONE)?;
    let mut count = 0;
    for (list, is_skill) in [(MODELS, false), (SKILLS, true)] {
        let Some(members) = body.get_mut(list).filter(|members| !members.is_null()) else {
            continue;
        };
        let members = members
            .as_array_mut()
            .ok_or_else(|| Error::Operational(format!("`{list}` must be a list of members")))?;
        if is_skill && members.len() > 1 {
            return Err(Error::Operational(format!(
                "a {ONE} can have only one member for skills, and `{list}` has {}",
                members.len()
            )));
        }
        for member in members.iter_mut() {
            if !member.is_object() {
                return Err(Error::Operational(format!(
                    "`{list}` must have an object for each member"
                )));
            }
            prepare_member(member, is_skill)?;
        }
        count += members.len();
    }
    if count == 0 {
        return Err(Error::Operational(format!(
            "a {ONE} needs at least one member, in `{MODELS}` or `{SKILLS}`"
        )));
    }
    refuse_wrong(SupplyChainSecurityGroupCreateRequest::SCHEMA, ONE, body)
}

/// Finishes what the service takes of a new member, or refuses it. A source of skills is an error if it is not
/// the one that they have, because the member would be for the skills from everywhere.
pub(super) fn prepare_member(member: &mut Value, is_skill: bool) -> Result<(), Error> {
    const MEMBER: &str = "member of the supply chain group";
    settings::refuse_others(member, &OF_MEMBER, MEMBER)?;
    let source = member["source_type"].as_str();
    if is_skill {
        if !member["source_type"].is_null() && source != Some(OF_SKILLS) {
            return Err(Error::Operational(format!(
                "`source_type` must not be there for skills, or be {OF_SKILLS}: a member for skills is for all \
                 of them"
            )));
        }
        member["source_type"] = OF_SKILLS.into();
    } else if !source.is_some_and(|source| SOURCES.contains(&source)) {
        return Err(Error::Operational(format!(
            "`source_type` of a member for models is required, and must be one of {}",
            SOURCES.join(", ")
        )));
    }
    settings::refuse_unknown_rules(member)?;
    refuse_wrong(ArtifactSecurityGroupCreateRequest::SCHEMA, MEMBER, member)
}

/// Both kinds of members of a group from `get`. Nothing if the service does not name one kind: that is not the
/// same as none of it.
pub(super) fn members_of(group: &Value) -> Option<Vec<Value>> {
    let mut all = Vec::new();
    for list in [MODELS, SKILLS] {
        all.extend(group.get(list)?.as_array()?.iter().cloned());
    }
    Some(all)
}

/// The same for the answer to a change.
pub(super) fn members_after(group: &Value) -> Result<Vec<Value>, Error> {
    members_of(group).ok_or_else(|| {
        Error::may_have_acted("the service answered without all members of the supply chain group")
    })
}

pub(super) fn is_member(member: &Value, id: &str) -> bool {
    let own = member["artifact_sg_uuid"].as_str();
    own.is_some_and(|own| IdForm::Uuid.is_same(own, id))
}

/// Fails if a member that was in the group `before`, other than `changed`, is not the same `after`. Its version
/// and its state may be others: nobody says whether they count changes of the group too.
pub(super) fn check_others(
    before: &Value,
    after: &Value,
    changed: Option<&str>,
) -> Result<(), Error> {
    let after = members_after(after)?;
    for member in members_of(before).unwrap_or_default() {
        let id = member["artifact_sg_uuid"].as_str().unwrap_or_default();
        if changed.is_some_and(|changed| is_member(&member, changed)) {
            continue;
        }
        let same = ["artifact_type", "source_type", "enabled_rule_count"];
        let is_there = after.iter().any(|other| {
            is_member(other, id) && same.iter().all(|field| other[field] == member[field])
        });
        if !is_there {
            return Err(Error::may_have_acted(&format!(
                "the service answered without the member {id} as it was before, which should not change"
            )));
        }
    }
    Ok(())
}

/// Fails if the name or the description in `after` is not that in `before`, which may lack them.
pub(super) fn check_texts(before: &Value, after: &Value) -> Result<(), Error> {
    let other = CHANGED.into_iter().find(|field| {
        let text = |group: &Value| group[field].as_str().map(|text| text.trim().to_owned());
        text(before).is_some_and(|before| text(after) != Some(before))
    });
    other.map_or(Ok(()), |field| {
        Err(Error::may_have_acted(&format!(
            "the service answered with another `{field}` of the supply chain group than expected"
        )))
    })
}

/// Fails if the service answers with another group than the one that was sent.
fn check_new_group(sent: &Value, created: &Value) -> Result<(), Error> {
    check_texts(sent, created)?;
    for (list, kind) in [(MODELS, "models"), (SKILLS, "skills")] {
        // The service may say that skills have no source.
        let sources = |group: &Value| {
            let members = group[list].as_array().into_iter().flatten();
            let mut sources: Vec<Option<String>> = members
                .map(|member| {
                    let source = member["source_type"].as_str().filter(|_| list == MODELS);
                    source.map(str::to_owned)
                })
                .collect();
            sources.sort();
            sources
        };
        if sources(sent) != sources(created) {
            return Err(Error::may_have_acted(&format!(
                "the service answered with a supply chain group whose members for {kind} are not those that were \
                 sent"
            )));
        }
    }
    Ok(())
}

/// What the SDK sends or has read.
pub(super) fn as_json(value: &impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(value)
        .map_err(|_| Error::Operational("the supply chain group cannot be read".into()))
}

/// Whether `kind` is that of skills.
pub(super) fn is_skill(kind: &Value) -> bool {
    kind == SKILL
}
