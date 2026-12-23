//! `scm airs gateway secret-references`: the names of secrets in AWS, Azure or HashiCorp Vault, for the whole tenant.
//! An integration names one in its `secret_mappings`, so that no key passes through `scm`.
//!
//! `auth_config`, with which the gateway signs in at the vault, is a secret as a whole, and a read has masks in it.
//! The service does not show either which workspaces may use a reference. Nobody has proven that a change keeps what
//! it leaves out, so a change that could lose one of the two is refused.

use clap::Arg;
use clap::builder::PossibleValuesParser;
use scm_sdk::airs::gateway::mcp_tags_filter;
use scm_sdk::airs::gateway::models::{
    GatewaySecretReferencesClientCreateRequest, GatewaySecretReferencesClientListOptions,
    GatewaySecretReferencesClientUpdateRequest,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::integration_settings::{self, settle_tags};
use super::{Gateway, HOST};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags::{self, Pair};
use crate::resource::{
    Field, FirstPage, IdForm, Identity, Names, Resource, WhenUnchanged, WorkspaceForm, has_mask,
    is_same,
};

const ONE: &str = "secret reference";
const ALL: &str = "allow_all_workspaces";
const SOME: &str = "allowed_workspaces";
const SIGN_IN: &str = "auth_config";

/// What a change takes of a reference beside the workspaces.
const TAKEN: [&str; 6] = [
    "name",
    "description",
    SIGN_IN,
    "secret_path",
    "secret_key",
    "tags",
];

/// The fields that are shown. `auth_config` is not among them, nor is one that nobody has documented: a real tenant
/// had a secret in such a field of another resource.
const SHOWN: [&str; 16] = [
    "id",
    "name",
    "slug",
    "description",
    "manager_type",
    "secret_path",
    "secret_key",
    ALL,
    SOME,
    "tags",
    "status",
    "organisation_id",
    "created_by",
    "created_at",
    "last_updated_at",
    "object",
];

/// A way to sign in at a vault, what it needs, and what else it takes.
type Way = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// For each kind of vault, the field that says how the gateway signs in there, and the ways that the vendor documents.
const VAULTS: [(&str, &str, &[Way]); 3] = [
    (
        "aws_sm",
        "aws_auth_type",
        &[
            (
                "accessKey",
                &["aws_access_key_id", "aws_secret_access_key", "aws_region"],
                &[],
            ),
            (
                "assumedRole",
                &["aws_role_arn", "aws_region"],
                &["aws_external_id"],
            ),
            ("serviceRole", &[], &["aws_region"]),
        ],
    ),
    (
        "azure_kv",
        "azure_auth_mode",
        &[
            (
                "entra",
                &[
                    "azure_entra_tenant_id",
                    "azure_entra_client_id",
                    "azure_entra_client_secret",
                    "azure_vault_url",
                ],
                &[],
            ),
            (
                "managed",
                &["azure_vault_url"],
                &["azure_managed_client_id"],
            ),
            ("default", &["azure_vault_url"], &[]),
        ],
    ),
    (
        "hashicorp_vault",
        "vault_auth_type",
        &[
            (
                "token",
                &["vault_addr", "vault_token"],
                &["vault_namespace"],
            ),
            (
                "approle",
                &["vault_addr", "vault_role_id", "vault_secret_id"],
                &["vault_namespace"],
            ),
            (
                "kubernetes",
                &["vault_addr", "vault_role"],
                &["vault_namespace"],
            ),
        ],
    ),
];

/// What the service puts before the name of a setting whose value it masks.
const MASKED: &str = "masked_";

pub(super) fn secret_references() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "secret-references",
            one: ONE,
            about: "Secret references to vaults of AWS, Azure and HashiCorp",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::text("slug", "A short word for it").only_on_create().in_list(),
        Field::text("manager-type", "The kind of vault")
            .required()
            .only_on_create()
            .in_list(),
        Field::text("description", "What it is for; an empty text removes it"),
        Field::text("secret-path", "Name of the secret in the vault, or the path to it").required(),
        Field::text(
            "secret-key",
            "Name of the value in the secret, if that has several; an empty text removes it",
        ),
        Field::only_in_file("auth-config").required().only_in_json(),
        Field::boolean("allow-all-workspaces", "Whether every workspace can use it"),
        Field::texts(
            "allowed-workspace",
            "A workspace that can use it, by its name, UUID or slug; these take the place of all that could before",
        )
        .at("/allowed_workspaces")
        .heading("Allowed workspaces")
        .only_if_there(),
        Field::only_in_file("tags").only_in_json(),
        Field::read_only("status").in_list(),
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("created-by"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("object").only_in_json(),
    ])
    .workspaces_at("/allowed_workspaces", WorkspaceForm::Uuid)
    .hides_unknown_parts(String::new(), SHOWN)
    // Only to name it if a file has the mark of `scm` there.
    .secret_unless("/auth_config", WhenUnchanged::SendBack, |item, name| {
        item[name].is_object()
    })
    .secret_text_unless("/auth_config/**", WhenUnchanged::SendBack, |_, place, _| {
        is_ordinary(place)
    })
    .address_at("/auth_config/azure_vault_url")
    .address_at("/auth_config/vault_addr")
    // The name of a value in the vault.
    .public_at("/secret_key")
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file()
    // No answer has the list in the vendor's documents. The SDK has a map of texts for the tags, in which the sample
    // of the check does not fit.
    .untyped("/allowed_workspaces")
    .untyped("/tags")
    .settle(settle)
    .settle_after(settle_after)
    .prepare(prepare)
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            GatewaySecretReferencesClientUpdateRequest::SCHEMA
        } else {
            body["organisation_id"] = gateway.tsg_id.as_str().into();
            GatewaySecretReferencesClientCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    })
    .difference_note(access_changes);
    with_calls(with_notes(resource))
}

/// Whether this place in a reference has a word that others have too. It is hidden there, and not wherever else it
/// turns up: `secret_path` can have the name of a region or of a role in it.
fn is_ordinary(place: &str) -> bool {
    [
        "/auth_config/aws_auth_type",
        "/auth_config/aws_external_id",
        "/auth_config/aws_region",
        "/auth_config/azure_auth_mode",
        "/auth_config/azure_vault_url",
        "/auth_config/vault_addr",
        "/auth_config/vault_auth_type",
        "/auth_config/vault_namespace",
        "/auth_config/vault_role",
    ]
    .contains(&place)
}

fn with_notes(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .help_note(
            "A reference has the name of a secret in a vault and what the gateway needs to sign in there, but not \
             what is in that secret. An integration uses it with `secret_reference_id` in its `secret_mappings`.",
        )
        .create_note(
            "The file needs `name`, `manager_type`, `secret_path` and `auth_config`. `manager_type` is `aws_sm`, \
             `azure_kv` or `hashicorp_vault`. What `auth_config` needs depends on how the gateway signs in:\n\n  \
             aws_auth_type: accessKey     aws_access_key_id, aws_secret_access_key, aws_region\n  \
             aws_auth_type: assumedRole   aws_role_arn, aws_region\n  \
             aws_auth_type: serviceRole   nothing else\n  \
             azure_auth_mode: entra       azure_entra_tenant_id, azure_entra_client_id,\n                               \
             azure_entra_client_secret, azure_vault_url\n  \
             azure_auth_mode: managed     azure_vault_url\n  \
             azure_auth_mode: default     azure_vault_url\n  \
             vault_auth_type: token       vault_addr, vault_token\n  \
             vault_auth_type: approle     vault_addr, vault_role_id, vault_secret_id\n  \
             vault_auth_type: kubernetes  vault_addr, vault_role\n\n\
             Every workspace can use the new reference, unless the file has `allowed_workspaces`, a list of names, \
             UUIDs or slugs. scm does not look whether the secret is there.",
        )
        .update_note(
            "In the file, null takes away one tag, and `tags: null` all tags. What the file leaves out stays. If the \
             service shows only masks in `auth_config`, the file needs those values in every change. If it does not \
             show which workspaces can use the reference, every change has to name them again. \
             `allowed_workspaces: []` in a file ends the use by every workspace. It is refused if only some can use \
             the reference, because the service has no request that takes it away from all of them. Null for \
             `allowed_workspaces` or `allow_all_workspaces` changes nothing.",
        )
        .change_note(
            "It is not proven that the service keeps what a change leaves out, so scm sends back all that it can \
             read, and refuses a change that could lose the sign-in or the workspaces.",
        )
        .export_note(
            "An export never has `auth_config`: `import` needs it for a new reference, and for a change if the \
             service shows only masks. Nor does it have fields that scm does not know. The UUIDs in \
             `allowed_workspaces` are those of the tenant that the file comes from.",
        )
        .delete_help(
            "Integrations, MCP integrations and providers name a reference in `secret_mappings`, and scm does not \
             look which ones do. The vendor does not say what happens then: the service may refuse the deletion, or \
             they may stop working.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which integrations, MCP integrations and providers may still name in `secret_mappings`; nobody \
                 says what happens to them then"
                    .into(),
            ))
        })
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([
            flags::tag(),
            Arg::new("manager-type")
                .long("manager-type")
                .value_name("TYPE")
                .value_parser(PossibleValuesParser::new(VAULTS.map(|(kind, _, _)| kind)))
                .help("Show only those for this kind of vault"),
        ])
        .list_by_page(FirstPage::Zero, 100, async |gateway, query, page| {
            let mut options = json!({"current_page": page, "page_size": query.size});
            if let Some(kind) = query.filter::<String>("manager-type") {
                options["manager_type"] = kind.into();
            }
            let tags = query.filter_values::<Pair>("tag").into_iter();
            let tags: Vec<_> = tags.map(|tag| (tag.key, tag.value)).collect();
            if !tags.is_empty() {
                options["tags"] = mcp_tags_filter(tags)?.into();
            }
            let options: GatewaySecretReferencesClientListOptions = serde_json::from_value(options)
                .map_err(|_| SdkError::new(ErrorKind::Validation))?;
            let references = gateway.client.secret_references();
            let defaults = without_response_defaults()?;
            let answer = references.list(&options, Some(&defaults)).await?;
            // An answer without the list is no empty list.
            let data = answer.data.into_option();
            let data = data.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
            let more = goes_on(answer.total.into_option(), 0, data.len())?;
            let items: SdkResult<Vec<Value>> = data.iter().map(read).collect();
            Ok((items?, more))
        })
        .get(async |gateway, id| {
            let references = gateway.client.secret_references();
            let defaults = without_response_defaults()?;
            read(&references.get(&id, Some(&defaults)).await?)
        })
        .create(
            async |gateway, body: GatewaySecretReferencesClientCreateRequest| {
                let references = gateway.client.secret_references();
                let defaults = without_response_defaults()?;
                references.create(&body, Some(&defaults)).await
            },
        )
        .update(
            async |gateway, found, body: GatewaySecretReferencesClientUpdateRequest| {
                let references = gateway.client.secret_references();
                let defaults = without_response_defaults()?;
                references.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| {
            let references = gateway.client.secret_references();
            references.delete(&found.id, None).await
        })
}

/// What was read, with one form for what the service can say in several.
fn read(reference: &impl Serialize) -> SdkResult<Value> {
    let mut item = integration_settings::read(reference)?;
    if let Some(settings) = item.get_mut(SIGN_IN).and_then(Value::as_object_mut) {
        settings.retain(|_, value| !value.is_null());
        let names = settings.keys();
        let masked: Vec<String> = names
            .filter(|name| name.starts_with(MASKED))
            .cloned()
            .collect();
        for name in masked {
            settings.remove(&name);
            // Whatever the mask looks like, this is one that is never sent.
            let name = &name[MASKED.len()..];
            settings.entry(name).or_insert_with(|| "***".into());
        }
    }
    // An entry can be an object with the ID in it.
    if let Some(entries) = item.get_mut(SOME).and_then(Value::as_array_mut) {
        for entry in entries {
            if entry["id"].is_string() {
                *entry = entry["id"].take();
            }
            if let Some(id) = entry.as_str().filter(|id| IdForm::Uuid.fits(id)) {
                *entry = id.to_ascii_lowercase().into();
            }
        }
    }
    Ok(item)
}

/// The workspaces that can use a reference, if it says so.
fn workspaces(reference: &Value) -> Option<Vec<&str>> {
    let entries = reference[SOME].as_array()?;
    entries.iter().map(Value::as_str).collect()
}

/// Their order means nothing.
fn sort_workspaces(fields: &mut Map<String, Value>) {
    if let Some(entries) = fields.get_mut(SOME).and_then(Value::as_array_mut) {
        entries.sort_by_key(|entry| entry.as_str().map(str::to_ascii_lowercase));
    }
}

/// The field that says how the gateway signs in, for whatever vault, and what it says.
fn way_of(settings: &Value) -> Option<(&'static str, &str)> {
    let mut vaults = VAULTS.iter();
    vaults.find_map(|(_, field, _)| Some((*field, settings[*field].as_str()?)))
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let is_for_all = given[ALL] == true;
    let names_some = workspaces(given).is_some_and(|named| !named.is_empty());
    if is_for_all && names_some {
        return Err(Error::Operational(format!(
            "`{ALL}` is true and `{SOME}` names some of them; give only one of the two"
        )));
    }
    let way = way_of(&given[SIGN_IN]);
    let kind = before["manager_type"].as_str().unwrap_or_default();
    // Nobody knows the ways of another kind of vault, so nothing is taken out there.
    let is_known = VAULTS.iter().any(|(own, _, _)| *own == kind);
    let is_other_way = is_known && way.is_some() && way != way_of(&before[SIGN_IN]);
    let Some(fields) = after.as_object_mut() else {
        return Ok(());
    };
    if !before.is_null() && given.get(SIGN_IN).is_some() {
        if is_other_way {
            // Nothing of the old one is of use.
            fields.insert(SIGN_IN.into(), given[SIGN_IN].clone());
        }
        let nothing = Value::Null;
        let old = if is_other_way {
            &nothing
        } else {
            &before[SIGN_IN]
        };
        if let Some(problem) = wrong_in_change(kind, old, &fields[SIGN_IN], &given[SIGN_IN]) {
            return Err(Error::Operational(problem));
        }
    }
    // Null says nothing of access.
    for name in [ALL, SOME] {
        if given.get(name).is_some_and(Value::is_null) {
            match before.get(name) {
                Some(now) => fields.insert(name.into(), now.clone()),
                None => fields.remove(name),
            };
        }
    }
    if is_for_all {
        fields.remove(SOME);
    } else if workspaces(given).is_some() {
        fields.insert(ALL.into(), false.into());
    }
    if before.is_null() {
        return Ok(());
    }
    for reference in [before, after] {
        let Some(fields) = reference.as_object_mut() else {
            continue;
        };
        for name in ["description", "secret_key"] {
            let text = fields.entry(name).or_insert(Value::Null);
            if text == "" {
                *text = Value::Null;
            }
        }
        settle_tags(fields.entry("tags").or_insert(Value::Null));
        sort_workspaces(fields);
    }
    Ok(())
}

/// Completes the body of a new reference, and that of a change with what the reference has. Only `create` has no
/// `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(format!(
            "the definition of a {ONE} must be an object"
        )));
    };
    let mut problems = Vec::new();
    if let Some(current) = current {
        if let Some(limit) = unknown_limit(current) {
            return Err(Error::Operational(format!(
                "the {ONE} has `{limit}`, which scm cannot send back, so the change could take that limit away; \
                 change it in Strata Cloud Manager"
            )));
        }
        for name in TAKEN {
            if !fields.contains_key(name) && !current[name].is_null() {
                fields.insert(name.into(), current[name].clone());
            }
        }
        let kind = current["manager_type"].as_str().unwrap_or_default();
        let settings = fields.get(SIGN_IN).unwrap_or(&Value::Null);
        if let Some(missing) = missing_after_read(kind, settings) {
            problems.push(format!(
                "this change could lose `{missing}`, which the service does not show or shows as a mask, and nobody \
                 knows whether it keeps what a change leaves out; use `update --file` or `import` with a file that \
                 has it in `{SIGN_IN}`"
            ));
        }
    } else {
        fields.retain(|_, value| !value.is_null());
        let kind = fields.get("manager_type").and_then(Value::as_str);
        if let Some(problem) = missing_in_new(kind.unwrap_or_default(), &fields[SIGN_IN]) {
            problems.push(problem);
        }
    }
    if let Err(problem) = settle_access(fields, current) {
        problems.push(problem);
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(Error::Operational(problems.join("; also, ")))
}

/// A field that limits the use of a reference by its name, and that no document has. An API key of a real tenant had
/// `allowed_ips`.
fn unknown_limit(reference: &Value) -> Option<&str> {
    let is_empty = |value: &Value| {
        value.is_null() || value == "" || *value == json!([]) || *value == json!({})
    };
    let mut fields = reference.as_object()?.iter();
    let limit = fields.find(|(name, value)| {
        let is_limit = name.starts_with("allowed_") || name.starts_with("denied_");
        is_limit && *name != SOME && !is_empty(value)
    });
    limit.map(|(name, _)| name.as_str())
}

/// What `settings` lack to be sent to a reference that is there.
fn missing_after_read(kind: &str, settings: &Value) -> Option<String> {
    let Some(settings) = settings.as_object().filter(|settings| !settings.is_empty()) else {
        return Some(SIGN_IN.into());
    };
    let is_masked = |value: &Value| value.as_str().is_some_and(has_mask);
    let masked = settings.iter().filter(|(_, value)| is_masked(value));
    let mut missing: Vec<&str> = masked.map(|(name, _)| name.as_str()).collect();
    let mut vaults = VAULTS.iter();
    if let Some((_, field, ways)) = vaults.find(|(own, _, _)| *own == kind) {
        let Some(way) = settings.get(*field).and_then(Value::as_str) else {
            return Some(SIGN_IN.into());
        };
        // A way that nobody has documented can go back like the others, if there is no mask in it.
        for name in lacks(settings, way, ways) {
            if !missing.contains(&name) {
                missing.push(name);
            }
        }
    }
    let missing: Vec<String> = missing
        .iter()
        .map(|name| format!("{SIGN_IN}.{name}"))
        .collect();
    (!missing.is_empty()).then(|| missing.join("` and `"))
}

/// What is wrong with the sign-in after a change for which a file gave some of it. `old` is what the service shows and
/// the change keeps, which is nothing for another way to sign in, and `settings` is what comes of the two. The SDK
/// takes any object here.
fn wrong_in_change(kind: &str, old: &Value, settings: &Value, given: &Value) -> Option<String> {
    if settings == old {
        return None;
    }
    let mut vaults = VAULTS.iter();
    let (_, field, ways) = vaults.find(|(own, _, _)| *own == kind)?;
    let is_documented = |way: &Value| ways.iter().any(|(own, _, _)| *way == *own);
    let shown = &old[*field];
    if shown.is_string() && !is_documented(shown) && settings[*field] == *shown {
        // One that the service itself shows can stay.
        return None;
    }
    if let Some(problem) = missing_in_new(kind, settings) {
        return Some(problem);
    }
    let mut ways = ways.iter();
    let (way, needs, more) = ways.find(|(own, _, _)| settings[*field] == *own)?;
    let mut given = given.as_object()?.iter();
    let is_strange = given.any(|(name, value)| {
        let mut known = [field].into_iter().chain(*needs).chain(*more);
        !value.is_null() && old.get(name).is_none() && !known.any(|known| known == name)
    });
    // The name of the strange one could be a secret in the wrong place.
    is_strange.then(|| {
        let known = needs.iter().chain(*more);
        let known: Vec<String> = known.map(|name| format!("`{SIGN_IN}.{name}`")).collect();
        format!(
            "`{SIGN_IN}` has a setting that `{way}` does not have; `{way}` takes only {}",
            listed(&known, "and")
        )
    })
}

/// What this way to sign in needs and `settings` do not have.
fn lacks(settings: &Map<String, Value>, way: &str, ways: &[Way]) -> Vec<&'static str> {
    let mut ways = ways.iter();
    let needs = ways.find(|(own, _, _)| *own == way);
    let needs = needs.into_iter().flat_map(|(_, needs, _)| *needs).copied();
    let is_set = |name: &str| {
        let value = settings.get(name);
        value.is_some_and(|value| !value.is_null() && value != "")
    };
    needs.filter(|name| !is_set(name)).collect()
}

/// What is wrong with the sign-in of a new reference. The SDK would not say which part it is.
fn missing_in_new(kind: &str, settings: &Value) -> Option<String> {
    let mut vaults = VAULTS.iter();
    let Some((_, field, ways)) = vaults.find(|(own, _, _)| *own == kind) else {
        let kinds = VAULTS.map(|(kind, _, _)| format!("`{kind}`"));
        return Some(format!("`manager_type` must be {}", listed(&kinds, "or")));
    };
    let empty = Map::new();
    let settings = settings.as_object().unwrap_or(&empty);
    let way = settings.get(*field).and_then(Value::as_str);
    let Some(way) = way.filter(|way| ways.iter().any(|(own, _, _)| own == way)) else {
        let names: Vec<String> = ways.iter().map(|(way, _, _)| format!("`{way}`")).collect();
        return Some(format!(
            "`{SIGN_IN}.{field}` must be {} for `{kind}`",
            listed(&names, "or")
        ));
    };
    let missing = lacks(settings, way, ways);
    let missing: Vec<String> = missing
        .iter()
        .map(|name| format!("`{SIGN_IN}.{name}`"))
        .collect();
    (!missing.is_empty()).then(|| format!("`{way}` also needs {}", missing.join(" and ")))
}

fn listed(names: &[String], word: &str) -> String {
    match names.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{} {word} {last}", first.join(", ")),
        _ => names.concat(),
    }
}

/// Puts into a body which workspaces can use the reference, or says why nobody knows that.
fn settle_access(fields: &mut Map<String, Value>, current: Option<&Value>) -> Result<(), String> {
    let nothing = Value::Null;
    let current = current.unwrap_or(&nothing);
    let given = fields.remove(SOME).filter(|given| !given.is_null());
    let all = fields.remove(ALL).filter(|all| !all.is_null());
    let is_for_all = match (&all, &given) {
        (Some(all), _) => all == true,
        (None, Some(_)) => false,
        // The vendor's default for a new one.
        (None, None) => current.is_null() || current[ALL] == true,
    };
    fields.insert(ALL.into(), is_for_all.into());
    if is_for_all {
        return Ok(());
    }
    let is_limited = !current.is_null() && current[ALL] != true;
    let none = json!([]);
    if is_limited && given.as_ref() == Some(&none) && current[SOME] != none {
        return Err(format!(
            "`{SOME}` is `[]`, but the service has no request that takes the {ONE} away from every workspace that can \
             use it; name at least one that may use it, or delete the {ONE}"
        ));
    }
    let named = given.as_ref().or_else(|| {
        // Only as long as nobody says anything else.
        current.get(SOME)
    });
    let is_list = |named: &&Value| {
        let mut entries = named.as_array().into_iter().flatten();
        named.is_array() && entries.all(Value::is_string)
    };
    let Some(named) = named.filter(is_list) else {
        return Err(if current.is_null() {
            format!(
                "`{ALL}` is false, and nothing says which workspaces can use the {ONE}; name them in `{SOME}`, where \
                 `[]` says that there are none"
            )
        } else {
            let (why, none) = if is_limited {
                let why = format!(
                    "this change could take the {ONE} away from the workspaces that can use it, because the service \
                     does not show which ones they are"
                );
                (why, "")
            } else {
                let why = format!(
                    "`{ALL}` is false, and nothing says which workspaces can use the {ONE}"
                );
                (why, ", where `[]` says that there are none")
            };
            format!(
                "{why}; name each with `--allowed-workspace`, or in `{SOME}` in a file{none}, or give \
                 `--allow-all-workspaces true`"
            )
        });
    };
    // The service takes no empty list.
    if named != &none {
        fields.insert(SOME.into(), named.clone());
    }
    Ok(())
}

/// How a change changes who can use the reference.
fn access_changes(before: &Value, after: &Value) -> Option<String> {
    let who = |reference: &Value| match workspaces(reference) {
        _ if reference[ALL] == true => "every workspace".to_owned(),
        Some(named) if named.is_empty() => "none".into(),
        Some(named) => format!("only {}", named.join(", ")),
        None => "some that the service does not show".into(),
    };
    let (before, after) = (who(before), who(after));
    (before != after)
        .then(|| format!("which workspaces can use the {ONE} changes from {before} to {after}"))
}

/// Leaves only what can be compared. What the service does not show says nothing.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    let has_uuids = workspaces(now)
        .is_some_and(|named| named.iter().all(|workspace| IdForm::Uuid.fits(workspace)));
    for reference in [&mut *before, &mut *result, &mut *now] {
        let Some(fields) = reference.as_object_mut() else {
            continue;
        };
        if !has_uuids {
            fields.remove(SOME);
        } else {
            sort_workspaces(fields);
        }
    }
    let shows = |reference: &Value| reference[SIGN_IN].is_object();
    if !shows(now) && !shows(before) {
        // It never shows it.
        if let Some(fields) = result.as_object_mut() {
            fields.remove(SIGN_IN);
        }
    } else if is_other_sign_in(&before[SIGN_IN], &result[SIGN_IN], &now[SIGN_IN]) {
        // The comparison sees only that there is one.
        now[SIGN_IN] = Value::Null;
    }
    if let (Some(before), Some(now)) = (before.as_object(), now.as_object_mut()) {
        // Nothing is lost by a field that nobody knows and that had nothing in it.
        let is_empty = |name: &str| before.get(name).is_none_or(Value::is_null);
        now.retain(|name, _| SHOWN.contains(&&**name) || name == SIGN_IN || !is_empty(name));
    }
}

/// Whether something in `now` is not what it was to be. A value that the service masks or leaves out does not count,
/// if it is one that it may hide.
fn is_other_sign_in(before: &Value, result: &Value, now: &Value) -> bool {
    let mut settings = result.as_object().into_iter().flatten();
    settings.any(|(name, wanted)| {
        let there = now.get(name).filter(|there| {
            let text = there.as_str();
            !text.is_some_and(has_mask)
        });
        // The service showed it before the change.
        let is_gone = now.get(name).is_none()
            && before
                .get(name)
                .is_some_and(|before| !before.as_str().is_some_and(has_mask));
        (there.is_some() || is_gone) && !is_same(Some(wanted), there)
    })
}
