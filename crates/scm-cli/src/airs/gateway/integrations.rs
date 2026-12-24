//! `scm airs gateway integrations`: an account at an AI provider, with its credentials, for the whole tenant.
//!
//! No document says what the service returns in the place of a secret, or whether a change keeps what it leaves out. A
//! real one kept `key`, and nobody has tried the rest. So a change sends all that was read, and is refused if a secret
//! in `configurations` could get lost.

use clap::Arg;
use scm_sdk::Result as SdkResult;
use scm_sdk::airs::gateway::models::{
    GatewayIntegrationCreateRequest, GatewayIntegrationUpdateRequest,
};
use scm_sdk::airs::gateway::{GatewayIntegrationsListOptions, mcp_tags_filter};
use serde_json::Value;

use super::ai_providers::ai_providers;
use super::integration_models::with_models;
use super::integration_settings::{Settings, Sign, has_parts, read, settle};
use super::integration_workspaces::{ForProviders, with_workspaces};
use super::item_lists::Holder;
use super::{Gateway, HOST, or_raw, page_or_raw, paged, read_of};
use crate::airs::refuse_wrong;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags::{self, Pair};
use crate::resource::{Field, FirstPage, IdForm, Identity, Names, Resource, WhenUnchanged};

const ONE: &str = "integration";
const PATH: &str = "/integrations";

/// What the service takes in a change, without the key, and what says that there is a secret in `configurations`.
/// An ID is of no use without its secret, whatever else is set.
const SETTINGS: Settings = Settings {
    one: ONE,
    taken: &[
        "name",
        "description",
        "configurations",
        "secret_mappings",
        "pricing_adjustments",
        "tags",
    ],
    signs: &[
        Sign::of(
            "/configurations/aws_auth_type",
            Some("accessKey"),
            "aws_secret_access_key",
        ),
        Sign::of(
            "/configurations/aws_access_key_id",
            None,
            "aws_secret_access_key",
        ),
        Sign::of(
            "/configurations/azure_auth_mode",
            Some("entra"),
            "azure_entra_client_secret",
        ),
        Sign::of(
            "/configurations/azure_entra_client_id",
            None,
            "azure_entra_client_secret",
        ),
        Sign::of(
            "/configurations/vertex_auth_type",
            Some("serviceAccount"),
            "vertex_service_account_json",
        ),
        Sign::of(
            "/configurations/provider_auth_type",
            Some("oauthClientCredentials"),
            "oauth_client_secret",
        ),
        // The vendor's documents need the client secret for this one too.
        Sign::of(
            "/configurations/provider_auth_type",
            Some("wif"),
            "oauth_client_secret",
        ),
        Sign::of(
            "/configurations/oauth_client_id",
            None,
            "oauth_client_secret",
        ),
    ],
};

const KEY_NOT_NAMED: &str = "The service never shows `key`, so a change that does not name it leaves it out. The \
                             service keeps the key then. To be sure, scm looks at `masked_key` before and after, and \
                             fails if that is not the same. An integration without a `masked_key` gives no sign of it.";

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
    .change_note(KEY_NOT_NAMED)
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
    with_workspaces::<ForProviders>(with_models(with_secrets(with_calls(resource))))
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
                .await;
            let at = (page, query.size);
            let request = gateway.read_page_of_integrations(PATH, at, options.r#type, options.tags);
            let page = page_or_raw(&gateway.admin(), answer, request).await?;
            let (items, total, has_more) = page;
            let more = paged(total, has_more, at, items.len())?;
            Ok((items.iter().map(read).collect::<SdkResult<Vec<Value>>>()?, more))
        })
        .get(async |gateway, id| {
            let integrations = gateway.client.integrations();
            let defaults = without_response_defaults()?;
            let answer = integrations.get(&id, Some(&defaults)).await;
            read(&or_raw(&gateway.admin(), answer, read_of(PATH, &[&id])?).await?)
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

/// Completes the body of a new integration, and that of a change with what the integration has.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    SETTINGS.prepare(body, current)?;
    if current.is_none() && body.get("create_default_provider").is_none() {
        // The vendor's default is true, and that would make a provider that nobody asked for.
        body["create_default_provider"] = false.into();
    }
    Ok(())
}
