//! `scm airs gateway integrations`: an account at an AI provider, with its credentials, for the whole tenant.
//!
//! No document says what the service returns in the place of a secret, or whether a change keeps what it leaves out.
//! So a change sends all that was read, and is refused if a secret in `configurations` could get lost.

use clap::Arg;
use scm_sdk::airs::gateway::models::{
    GatewayIntegrationCreateRequest, GatewayIntegrationUpdateRequest,
};
use scm_sdk::airs::gateway::{GatewayIntegrationsListOptions, mcp_tags_filter};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde::Serialize;
use serde_json::Value;

use super::ai_providers::ai_providers;
use super::integration_models::with_models;
use super::integration_workspaces::with_workspaces;
use super::item_lists::Holder;
use super::{Gateway, HOST};
use crate::airs::{goes_on, refuse_wrong};
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags::{self, Pair};
use crate::resource::{
    Field, FirstPage, IdForm, Identity, More, Names, Resource, WhenUnchanged, has_mask,
};

const ONE: &str = "integration";

/// What the service takes in a change, without the key.
const TAKEN: [&str; 6] = [
    "name",
    "description",
    "configurations",
    "secret_mappings",
    "pricing_adjustments",
    "tags",
];

/// What the service takes of a secret in a vault.
const MAPPING: [&str; 4] = [
    "target_field",
    "secret_reference_id",
    "secret_key",
    "value_format",
];

/// What says that an integration signs in with a secret in `configurations`: a setting, its value if only one says
/// so, and the secret. An ID is of no use without its secret, whatever else is set.
const SIGNS: [(&str, Option<&str>, &str); 8] = [
    ("aws_auth_type", Some("accessKey"), "aws_secret_access_key"),
    ("aws_access_key_id", None, "aws_secret_access_key"),
    (
        "azure_auth_mode",
        Some("entra"),
        "azure_entra_client_secret",
    ),
    ("azure_entra_client_id", None, "azure_entra_client_secret"),
    (
        "vertex_auth_type",
        Some("serviceAccount"),
        "vertex_service_account_json",
    ),
    (
        "provider_auth_type",
        Some("oauthClientCredentials"),
        "oauth_client_secret",
    ),
    // The vendor's documents need the client secret for this one too.
    ("provider_auth_type", Some("wif"), "oauth_client_secret"),
    ("oauth_client_id", None, "oauth_client_secret"),
];

const KEY_NOT_PROVEN: &str = "The service never shows `key`, so a change that does not name it leaves it out. It is \
                              not proven that the service then keeps the key: scm looks at `masked_key` before and \
                              after, and fails if that is not the same. An integration without a \
                              `masked_key` gives no sign of it.";

/// For the lists that an integration has.
pub(super) const INTEGRATION: Holder = Holder {
    one: ONE,
    name: "integrations",
    resource: integrations,
    is_in_workspace: false,
};

pub(super) fn integrations() -> Resource<Gateway> {
    let resource = Resource::new(
        Names {
            name: "integrations",
            one: ONE,
            about: "Integrations",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::text("slug", "A short word for it, which cannot change later")
            .required()
            .only_on_create()
            .in_list(),
        Field::text(
            "ai-provider",
            "Name, ID or slug of the AI provider, as `ai-providers list` shows it",
        )
        .at("/ai_provider_id")
        .heading("AI provider ID")
        .required()
        .only_on_create(),
        Field::text("description", "What it is for; an empty text removes it").in_list(),
        Field::secret(
            "key",
            WhenUnchanged::LeaveOut,
            "the key of the account at the AI provider",
        )
        .only_if_there(),
        Field::boolean(
            "create-default-provider",
            "Whether the service also makes a default provider, through which a workspace uses the integration; \
             without the flag, scm asks it not to",
        )
        .only_on_create()
        .only_if_there(),
        Field::text("default-provider-slug", "Slug of that provider")
            .only_on_create()
            .only_if_there(),
        Field::only_in_file("workspace-id").only_on_create(),
        Field::only_in_file("configurations").only_in_json(),
        Field::only_in_file("secret-mappings").only_in_json(),
        Field::only_in_file("tags").only_in_json(),
        Field::only_in_file("pricing-adjustments").only_in_json(),
        Field::read_only("status").in_list(),
        Field::read_only("type").in_list(),
        Field::read_only("masked-key"),
        Field::read_only("allow-all-models"),
        Field::read_only("organisation-id")
            .heading("Organisation ID")
            .only_in_json(),
        Field::read_only("owner-id").only_in_json(),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
        Field::read_only("workspaces-count").only_in_json(),
        Field::read_only("workspace-count").only_in_json(),
        Field::read_only("workspaces").only_in_json(),
        Field::read_only("global-workspace-access-settings").only_in_json(),
        Field::read_only("object").only_in_json(),
    ])
    .refers_to("/ai_provider_id", ai_providers())
    .fingerprint("/key", "/masked_key")
    .answers_with_receipt()
    .list_is_not_enough_to_change()
    .update_from_file()
    // The SDK has it as any JSON.
    .untyped("/tags")
    .create_note(
        "Most AI providers need a credential: give the key with `--key-file` or `--key-stdin`, or use `--file` for one \
         in `configurations`, or for `secret_mappings`, which names secrets in a vault.",
    )
    .update_note(
        "In the file, null takes away one tag, one header or one setting, and `tags: null` all tags. What the file \
         leaves out stays, also in an empty object such as `tags: {}`.",
    )
    .change_note(KEY_NOT_PROVEN)
    .export_note(
        "An export never has `key`: the integration that is there is not sent another, but a new one, such as in \
         another tenant, needs it put in. `ai_provider_id`, `workspace_id` and the IDs in `secret_mappings` are \
         those of the tenant that the file comes from.",
    )
    .settle(settle)
    .prepare(prepare)
    .prepare_with(|gateway, body, current| {
        let schema = if current.is_some() {
            GatewayIntegrationUpdateRequest::SCHEMA
        } else {
            body["organisation_id"] = gateway.tsg_id.as_str().into();
            GatewayIntegrationCreateRequest::SCHEMA
        };
        refuse_wrong(schema, ONE, body)
    });
    with_workspaces(with_models(with_secrets(with_calls(resource))))
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([
            flags::tag(),
            Arg::new("type")
                .long("type")
                .value_name("TYPE")
                .value_parser(["workspace", "organisation"])
                .help("Show only those that belong to one workspace, or to the whole tenant"),
        ])
        .list_in_workspace(|gateway, id| {
            Ok(Gateway {
                listed_in: Some(id),
                ..gateway
            })
        })
        // Nobody says which page is the first, or how many items one has. The total tells if this is wrong: a page
        // that comes twice, an empty one and a sum that does not fit are all errors.
        .list_by_page(FirstPage::Zero, 100, async |gateway, query, page| {
            let mut options = GatewayIntegrationsListOptions::default();
            options.current_page = Some(page);
            options.page_size = Some(query.size);
            options.workspace_id.clone_from(&gateway.listed_in);
            options.r#type = query.filter("type");
            let tags = query.filter_values::<Pair>("tag").into_iter();
            let tags: Vec<_> = tags.map(|tag| (tag.key, tag.value)).collect();
            if !tags.is_empty() {
                options.tags = Some(mcp_tags_filter(tags)?);
            }
            let defaults = without_response_defaults()?;
            let integrations = gateway.client.integrations();
            let answer = integrations
                .list_with_options(&options, Some(&defaults))
                .await?;
            let most = page
                .saturating_mul(query.size.into())
                .saturating_add(answer.data.len() as u64);
            let has_more = answer.has_more.into_option() == Some(true);
            let more = match goes_on(Some(answer.total), 0, answer.data.len())? {
                // It says that there are more than its own total.
                More::Total(total) if has_more && total <= most => More::AtLeast(Some(total)),
                more => more,
            };
            let items: SdkResult<Vec<Value>> = answer.data.iter().map(read).collect();
            Ok((items?, more))
        })
        .get(async |gateway, id| {
            let integrations = gateway.client.integrations();
            let defaults = without_response_defaults()?;
            read(&integrations.get(&id, Some(&defaults)).await?)
        })
        .create(async |gateway, body: GatewayIntegrationCreateRequest| {
            let integrations = gateway.client.integrations();
            let defaults = without_response_defaults()?;
            integrations.create(&body, Some(&defaults)).await
        })
        .update(
            async |gateway, found, body: GatewayIntegrationUpdateRequest| {
                let integrations = gateway.client.integrations();
                let defaults = without_response_defaults()?;
                integrations.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| {
            let integrations = gateway.client.integrations();
            integrations.delete(&found.id, &gateway.tsg_id, None).await
        })
        .delete_help(
            "Providers and configs may still use the integration. The vendor does not say whether the service then \
             refuses the deletion, or what happens to them.",
        )
        .delete_warning(async |_, _| {
            Ok(Some(
                "which providers and configs may still use; nobody says what happens to them then"
                    .into(),
            ))
        })
}

/// What was read, with `configurations` as an object: the SDK knows that it can be the text of one.
fn read(integration: &impl Serialize) -> SdkResult<Value> {
    let item = serde_json::to_value(integration);
    let mut item = item.map_err(|_| SdkError::new(ErrorKind::Decode))?;
    if let Some(configurations) = item.get_mut("configurations")
        && let Some(text) = configurations.as_str()
    {
        let decoded = serde_json::from_str(text).ok();
        if let Some(decoded @ (Value::Object(_) | Value::Null)) = decoded {
            *configurations = decoded;
        } else if text.is_empty() {
            *configurations = Value::Null;
        }
        // Any other text stays, and is hidden.
    }
    if let Some(tags) = item.get_mut("tags") {
        settle_tags(tags);
    }
    Ok(item)
}

fn with_secrets(resource: Resource<Gateway>) -> Resource<Gateway> {
    /// A real value goes back. Nobody knows what becomes of one that is left out.
    const KEEP: WhenUnchanged = WhenUnchanged::SendBack;
    let named = [
        "/configurations/aws_secret_access_key",
        "/configurations/azure_entra_client_secret",
        "/configurations/oauth_client_secret",
        // Each value and not the object: a whole one would make `service_account`, which every such object has, a
        // secret that is hidden in the names of fields too.
        "/configurations/vertex_service_account_json/*",
        "/configurations/custom_headers/*",
    ];
    let resource = named.into_iter().fold(resource, |resource, pointer| {
        resource.secret_at(pointer, KEEP)
    });
    let addresses = [
        "/configurations/custom_host",
        "/configurations/azure_foundry_url",
        "/configurations/huggingface_base_url",
        "/configurations/oauth_token_endpoint",
    ];
    let resource = addresses.into_iter().fold(resource, Resource::address_at);
    resource
        .address_or_name_at("/configurations/amzn_sagemaker_target_container_hostname")
        // Nobody can look into a text.
        .secret_unless("/configurations", KEEP, |item, name| item[name].is_object())
        .secret_unless(
            "/configurations/*",
            KEEP,
            |configurations, name| match name {
                "custom_headers" | "vertex_service_account_json" => {
                    configurations[name].is_object()
                }
                "azure_deployment_config" => configurations[name].is_array(),
                _ => is_harmless(name) && !has_parts(&configurations[name]),
            },
        )
        .secret_unless(
            "/configurations/azure_deployment_config/*",
            KEEP,
            |deployments, index| {
                let index = index.parse::<usize>().ok();
                index.is_none_or(|index| deployments[index].is_object())
            },
        )
        .secret_unless(
            "/configurations/azure_deployment_config/*/*",
            KEEP,
            |deployment, name| {
                const HARMLESS: [&str; 5] = [
                    "alias",
                    "azure_api_version",
                    "azure_deployment_name",
                    "azure_model_slug",
                    "is_default",
                ];
                HARMLESS.contains(&name) && !has_parts(&deployment[name])
            },
        )
        // Only what the service has masked.
        .secret_unless("/configurations/**", KEEP, |_, _| true)
        // Its name in the vault.
        .public_at("/secret_mappings/*/secret_key")
}

/// The settings of all AI providers that are no secret. Any other name could be that of one, and
/// `amzn_sagemaker_custom_attributes` is a text in which the user's model can want anything.
fn is_harmless(name: &str) -> bool {
    [
        "amzn_sagemaker_enable_explanations",
        "amzn_sagemaker_inference_component",
        "amzn_sagemaker_inference_id",
        "amzn_sagemaker_model_name",
        "amzn_sagemaker_target_container_hostname",
        "amzn_sagemaker_target_model",
        "amzn_sagemaker_target_variant",
        "anthropic_federation_rule_id",
        "anthropic_inspect_stream_for_overloaded_error",
        "anthropic_organization_id",
        "anthropic_service_account_id",
        "anthropic_workspace_id",
        "aws_access_key_id",
        "aws_auth_type",
        "aws_external_id",
        "aws_region",
        "aws_role_arn",
        "azure_api_version",
        "azure_auth_mode",
        "azure_deployment_name",
        "azure_entra_client_id",
        "azure_entra_tenant_id",
        "azure_foundry_url",
        "azure_managed_client_id",
        "azure_resource_name",
        "custom_host",
        "huggingface_base_url",
        "is_key_required",
        "oauth_audience",
        "oauth_client_id",
        "oauth_scope",
        "oauth_token_endpoint",
        "openai_identity_provider_id",
        "openai_organization",
        "openai_project",
        "openai_service_account_id",
        "provider_auth_type",
        "snowflake_account",
        "vertex_auth_type",
        "vertex_project_id",
        "vertex_region",
        "wif_identity_source",
        "workers_ai_account_id",
    ]
    .contains(&name)
}

fn has_parts(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// Null takes one tag away. The service has only texts there, and takes null for all of them.
fn settle(before: &mut Value, after: &mut Value, _: &Value) -> Result<(), Error> {
    for integration in [before, after] {
        if let Some(fields) = integration.as_object_mut() {
            settle_tags(fields.entry("tags").or_insert(Value::Null));
        }
    }
    Ok(())
}

/// No tags are null, in whichever way that is said.
fn settle_tags(tags: &mut Value) {
    if let Some(all) = tags.as_object_mut() {
        all.retain(|_, value| !value.is_null());
        if all.is_empty() {
            *tags = Value::Null;
        }
    }
}

/// Completes the body of a new integration, and that of a change with what the integration has. Only `create` has
/// no `current`.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Err(Error::Operational(
            "the definition of an integration must be an object".into(),
        ));
    };
    if let Some(current) = current {
        for field in TAKEN {
            // The service takes null for few of them, and it says nothing.
            if let Some(now) = current.get(field).filter(|now| !now.is_null())
                && !fields.contains_key(field)
            {
                let mut now = now.clone();
                if field == "secret_mappings" {
                    without_foreign_fields(&mut now);
                }
                fields.insert(field.into(), now);
            }
        }
    } else {
        // An export has null for what is not there, and the service takes it for few fields.
        fields.retain(|_, value| !value.is_null());
        // The vendor's default is true, and that would make a provider that nobody asked for.
        fields
            .entry("create_default_provider")
            .or_insert(false.into());
    }
    if let Some(description @ Value::Null) = fields.get_mut("description") {
        *description = "".into();
    }
    if current.is_none() {
        return Ok(());
    }
    let (secret, why, or) = if let Some(secret) = masked(body) {
        (
            secret,
            "the service shows only a mask there".to_owned(),
            String::new(),
        )
    } else if let Some((sign, secret)) = unshown(body) {
        let why = format!(
            "`configurations.{sign}` says that there is a secret, which the service does not show"
        );
        (
            secret,
            why,
            format!(", or that changes `configurations.{sign}` if there is none"),
        )
    } else {
        return Ok(());
    };
    Err(Error::Operational(format!(
        "this change could lose `configurations.{secret}`: {why}, and nobody knows whether it keeps what a change \
         leaves out; use `update --file` or `import` with a file that has it{or}"
    )))
}

/// The service may add fields to what it was given, and takes none of them back.
fn without_foreign_fields(mappings: &mut Value) {
    let mappings = mappings.as_array_mut().into_iter().flatten();
    for mapping in mappings.filter_map(Value::as_object_mut) {
        mapping.retain(|name, _| MAPPING.contains(&name.as_str()));
    }
}

/// The first setting with a mask in it. That comes from the service, because one in a file was refused before.
/// The shared check would refuse it too, but could not name the setting.
fn masked(body: &Value) -> Option<&str> {
    // A text such as `*` is an ordinary value.
    let is_masked = |text: &str| text.chars().count() > 2 && has_mask(text);
    let mut settings = body["configurations"].as_object().into_iter().flatten();
    let setting = settings.find(|(_, value)| has_text(value, &is_masked));
    setting.map(|(name, _)| name.as_str())
}

fn has_text(value: &Value, fits: &impl Fn(&str) -> bool) -> bool {
    match value {
        Value::String(text) => fits(text),
        Value::Array(values) => values.iter().any(|value| has_text(value, fits)),
        Value::Object(fields) => fields.values().any(|value| has_text(value, fits)),
        _ => false,
    }
}

/// The secret that an integration signs in with and that is nowhere in `body`, after the setting that says so.
fn unshown(body: &Value) -> Option<(&str, &str)> {
    let configurations = &body["configurations"];
    let mappings = body["secret_mappings"].as_array();
    let is_in_vault = |secret: &str| {
        let mut mappings = mappings.into_iter().flatten();
        mappings.any(|mapping| {
            let target = mapping["target_field"].as_str();
            // Nobody says whether it starts with `configurations`.
            target.is_some_and(|target| target.rsplit(['.', '/']).next() == Some(secret))
        })
    };
    let is_empty = |name: &str| match &configurations[name] {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    };
    let mut signs = SIGNS.iter();
    let sign = signs.find(|(sign, value, secret)| {
        let says_so = value.map_or(!is_empty(sign), |value| configurations[*sign] == value);
        says_so && is_empty(secret) && !is_in_vault(secret)
    });
    sign.map(|(sign, _, secret)| (*sign, *secret))
}
