//! `scm airs runtime profiles`: security profiles. Every change makes a new revision with an ID of its own,
//! and the older ones stay.

use scm_sdk::airs::management::models::SecurityProfile;
use scm_sdk::airs::management::{PaginationOptions, ProfilesClient};
use scm_sdk::data::Optional;
use scm_sdk::error::DiagnosticPathSegment;
use scm_sdk::validation::{self, Mode};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::Value;

use super::{connect, profile_prune, profile_revisions};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::resource::{Field, Found, IdForm, Identity, More, Names, Resource};
use crate::tenant::Service;

/// What the SDK checks a profile with before it sends one.
const SCHEMA: &str = "typescript:0.35.0:CreateSecurityProfileRequestSchema";

/// What the service sets itself, so that it is not sent back.
const SET_BY_SERVICE: &[&str] = &[
    "profile_id",
    "revision",
    "csp_id",
    "tsg_id",
    "created_by",
    "updated_by",
    "last_modified_ts",
];

/// Where a policy has its protections, in one layout and in the other.
const LAYOUTS: [&str; 2] = ["model-configuration", "content-type-configurations"];

/// How many profiles to ask for at once.
const PAGE: u32 = 100;

/// As in the shared lists: a few empty pages may come before the next profile, but not for ever.
const MOST_EMPTY_PAGES: u32 = 100;

pub(super) fn profiles() -> Resource<ProfilesClient> {
    Resource::new(
        Names {
            name: "profiles",
            one: "security profile",
            about: "Security profiles",
        },
        Identity::id(IdForm::Uuid, "/profile_id")
            .named("/profile_name")
            .id_changes(),
        Service::Apps,
        |client| Ok(connect(client)?.profiles()),
    )
    .fields([
        Field::read_only("revision").in_list(),
        Field::boolean("active", "Whether the profile is active").in_list(),
        Field::only_in_file("policy").required().only_in_json(),
        // No answer to a list has it, so a row for it would look as if the profile had none.
        Field::only_in_file("dlp-tenant-id").only_in_json(),
        Field::read_only("csp-id").heading("CSP ID"),
        Field::read_only("tsg-id"),
        Field::read_only("created-by"),
        Field::read_only("updated-by"),
        Field::read_only("last-modified-ts").heading("Last modified"),
    ])
    .change_note(
        "Note that the service does not show the `dlp_tenant_id` of a profile, so a change has none unless a \
         file gives it. What the service then does with the DLP tenant of the profile is not known.",
    )
    .delete_help(
        "This deletes only the latest revision. The one before it, if there is one, then becomes the latest.",
    )
    .prepare(prepare)
    .list_by_offset(PAGE, async |client, query, offset| {
        let (profiles, next) = page(&client, true, offset, query.size).await?;
        Ok((profiles, More::NextOffset(next)))
    })
    .create(async |client, body| client.create(&body, None).await)
    // Nobody says whether the service keeps what a change leaves out, so `prepare` adds all of it.
    .update(async |client, found, body| client.update(&found.id, &body, None).await)
    .delete(async |client, found| client.delete(&found.id, None).await)
    .delete_warning(async |client, found| before_deletion(&client, &found).await.map(Some))
    .delete_note(async |client, found| after_deletion(&client, &found).await.map(Some))
    .action(
        profile_revisions::command(),
        profile_revisions::SHOWS,
        async |client, found, _| profile_revisions::revisions(client, found).await,
    )
    .hand_written(profile_prune::command(), profile_prune::run)
}

/// A page of the profiles, and where the next one starts. Without `latest`, every revision is one of them.
async fn page(
    client: &ProfilesClient,
    latest: bool,
    offset: u64,
    size: u32,
) -> SdkResult<(Vec<SecurityProfile>, Option<u64>)> {
    let mut page = PaginationOptions::default();
    (page.offset, page.limit, page.latest) = (offset, size, Some(latest));
    let options = without_response_defaults()?;
    let answer = client.list(page, Some(&options)).await?;
    // An answer without the list is no empty list.
    let profiles = answer.ai_profiles.into_option().ok_or_else(unknown)?;
    let next = answer.next_offset.into_option();
    let next = next.map(|next| next.as_u64().ok_or_else(unknown));
    Ok((profiles, next.transpose()?))
}

fn unknown() -> SdkError {
    SdkError::new(ErrorKind::Decode)
}

/// Every profile, or every revision of them, from all pages. A page with nothing new on it means that the service
/// does not go on, so it is an error: a part is never taken for all.
pub(super) async fn every(
    client: &ProfilesClient,
    latest: bool,
) -> SdkResult<Vec<SecurityProfile>> {
    let mut offset = 0;
    let mut empty_pages = 0;
    let mut all: Vec<SecurityProfile> = Vec::new();
    loop {
        let (profiles, next) = page(client, latest, offset, PAGE).await?;
        let (before, is_empty) = (all.len(), profiles.is_empty());
        for profile in profiles {
            // One can move to the next page while the list is read.
            if !all.contains(&profile) {
                all.push(profile);
            }
        }
        empty_pages = if is_empty { empty_pages + 1 } else { 0 };
        if (!is_empty && all.len() == before) || empty_pages > MOST_EMPTY_PAGES {
            return Err(unknown());
        }
        match next.unwrap_or(0) {
            0 => return Ok(all),
            next if next > offset => offset = next,
            _ => return Err(unknown()),
        }
    }
}

/// Every profile with the name of `found`, or every revision of them.
pub(super) async fn namesakes(
    client: &ProfilesClient,
    found: &Found,
    latest: bool,
) -> SdkResult<Vec<SecurityProfile>> {
    let name = found.item["profile_name"].as_str();
    let mut same = every(client, latest).await?;
    same.retain(|profile| Some(&*profile.profile_name) == name);
    Ok(same)
}

/// The highest revision of `profiles`.
fn latest_of(profiles: &[SecurityProfile]) -> SdkResult<Option<(u64, &SecurityProfile)>> {
    let mut latest = None;
    for profile in profiles {
        let revision = profile_revisions::number(profile).ok_or_else(unknown)?;
        if latest.is_none_or(|(highest, _)| revision > highest) {
            latest = Some((revision, profile));
        }
    }
    Ok(latest)
}

/// The service deletes one revision, and then the one before it is the profile.
async fn before_deletion(client: &ProfilesClient, found: &Found) -> SdkResult<String> {
    let mut others = namesakes(client, found, false).await?;
    others.retain(|other| !is_same(other, found));
    Ok(match latest_of(&others)? {
        None => "which has no other revision with that name".into(),
        Some((next, _)) => format!(
            "but only its revision {}: revision {next} stays and then becomes the latest",
            found.item["revision"]
        ),
    })
}

async fn after_deletion(client: &ProfilesClient, found: &Found) -> SdkResult<String> {
    let left = namesakes(client, found, true).await?;
    Ok(match latest_of(&left)? {
        None => "no security profile has that name any more".into(),
        Some((_, profile)) if is_same(profile, found) => {
            "the service still lists the one that was deleted, so look again before you rely on it"
                .into()
        }
        Some((revision, profile)) => format!(
            "a security profile with that name is still there: its latest revision is now {revision} (ID {})",
            profile
                .profile_id
                .as_ref()
                .into_option()
                .map_or("unknown", String::as_str)
        ),
    })
}

pub(super) fn is_same(profile: &SecurityProfile, found: &Found) -> bool {
    matches!(&profile.profile_id, Optional::Value(id) if id.eq_ignore_ascii_case(&found.id))
}

/// Completes a change with what the profile has, and refuses what the SDK would not send and a policy that
/// would lose its layout.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if let (Some(fields), Some(Value::Object(current))) = (body.as_object_mut(), current) {
        for (key, value) in current {
            if !SET_BY_SERVICE.contains(&&**key) {
                fields.entry(key).or_insert_with(|| value.clone());
            }
        }
    }
    if let Some((index, lost)) = current.and_then(|current| lost_layout(current, body)) {
        return Err(Error::Operational(format!(
            "the profile has `{lost}` in `policy.ai-security-profiles.{index}`, and the file leaves it out or \
             empty there; scm never turns one layout of a policy into the other, so create a profile with \
             another name for it"
        )));
    }
    match validation::parse(SCHEMA, body.clone(), Mode::Request) {
        Ok(_) => Ok(()),
        Err(error) => Err(refused(&error)),
    }
}

/// The first entry of the policy that would lose its layout with `body`, and that layout.
fn lost_layout(current: &Value, body: &Value) -> Option<(usize, &'static str)> {
    let (now, given) = (entries(current), entries(body));
    now.iter().enumerate().find_map(|(index, entry)| {
        let model = entry.get("model-type").and_then(Value::as_str);
        let same = |other: &&Value| other.get("model-type").and_then(Value::as_str) == model;
        let is_unique =
            now.iter().filter(same).count() == 1 && given.iter().filter(same).count() <= 1;
        // Where the model does not say which entry it is, the place does.
        let then = if model.is_some() && is_unique {
            given.iter().find(same)
        } else {
            given.get(index)
        };
        let is_lost = |layout: &&str| {
            let of = |entry: &'_ Value| entry.get(layout).map(|has| (!has.is_null(), has_any(has)));
            let (is_there, has_some) = of(entry).unwrap_or_default();
            let (stays, keeps_some) = then.and_then(of).unwrap_or_default();
            (is_there && !stays) || (has_some && !keeps_some)
        };
        LAYOUTS.into_iter().find(is_lost).map(|lost| (index, lost))
    })
}

fn entries(profile: &Value) -> &[Value] {
    let entries = profile["policy"]["ai-security-profiles"].as_array();
    entries.map_or(&[], Vec::as_slice)
}

/// Whether there is anything in `value` but empty objects and lists.
pub(super) fn has_any(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(list) => list.iter().any(has_any),
        Value::Object(fields) => fields.values().any(has_any),
        _ => true,
    }
}

/// Names the field that the SDK refuses. It is one that the SDK knows, so it is no secret.
fn refused(error: &SdkError) -> Error {
    let path = error.diagnostic().map(|diagnostic| diagnostic.path());
    let words = path
        .unwrap_or_default()
        .iter()
        .map(|segment| match segment {
            DiagnosticPathSegment::Field(name) => name.clone(),
            DiagnosticPathSegment::Index(index) => index.to_string(),
            _ => "*".into(),
        });
    let words: Vec<String> = words.collect();
    Error::Operational(if words.is_empty() {
        "the profile is not one that the service takes".into()
    } else {
        format!(
            "`{}` is missing or not what the service takes",
            words.join(".")
        )
    })
}
