//! `scm airs gateway rate-limits`: how much a workspace may use in a minute, an hour, a day or a week.

use scm_sdk::airs::gateway::models::{
    GatewayRateLimitsClientCreateRequest, GatewayRateLimitsClientGetOptions,
    GatewayRateLimitsClientListOptions, GatewayRateLimitsClientUpdateRequest,
};
use scm_sdk::data::Optional;

use super::Gateway;
use super::limits::{Limit, MOST, about_conditions, filter, limits, listed, one, status};
use crate::connection::without_response_defaults;
use crate::resource::{Field, FirstPage, Names, Resource};

const TYPES: &[&str] = &["requests", "tokens"];
const UNITS: &[&str] = &["rpm", "rph", "rpd", "rpw"];
const TARGETS: &[&str] = &["llm", "mcp_tools"];

struct Rate;

impl Limit for Rate {
    const NAMES: Names = Names {
        name: "rate-limits",
        one: "rate limit",
        about: "Rate limits of a workspace",
    };
    const TAKEN: &'static [&'static str] = &["name", "conditions", "unit", "value"];
    const NOT_IN_NEW: &'static [&'static str] = &["description"];
    const AMOUNTS: &'static [&'static str] = &["value"];
    const NEW: &'static str = GatewayRateLimitsClientCreateRequest::SCHEMA;
    const CHANGE: &'static str = GatewayRateLimitsClientUpdateRequest::SCHEMA;

    fn fields() -> Vec<Field> {
        vec![
            Field::choice("type", TYPES, "What is counted")
                .required()
                .only_on_create()
                .in_list(),
            Field::number("value", "How many requests or tokens in the time of `--unit`")
                .required()
                .in_list(),
            Field::choice(
                "unit",
                UNITS,
                "For how long that is: rpm for a minute, rph for an hour, rpd for a day or rpw for a week",
            )
            .required()
            .in_list(),
            Field::choice("target", TARGETS, "What is limited: models or the tools of MCP servers")
                .only_on_create()
                .in_list()
                .only_if_there(),
            // A real answer has it, and no request does.
            Field::read_only("description").only_if_there().must_stay(),
        ]
    }
}

pub(super) fn rate_limits() -> Resource<Gateway> {
    let resource = limits::<Rate>()
        .help_note(
            "A rate limit has conditions, and is for whatever fits them in the workspace. That is not the \
             `rate_limits` of an API key, a provider or the access of a workspace to an integration: those belong to \
             that one thing, and its own command sets them. Nobody says which counts first if several fit. \
             `usage-limits` are budgets, which can last a month or for good.",
        )
        .create_note(concat!(
            "The file needs `name`, `type`, `unit`, `value`, `conditions` and `group_by`, and can have `target`, which \
             is `llm` or `mcp_tools`, such as\n\n  \
             name: Harbour pace\n  type: requests\n  unit: rpm\n  value: 60\n  target: llm\n  \
             conditions: [{key: model, value: [model-a, model-b]}]\n  group_by: [{key: metadata.crew}]\n\n",
            about_conditions!(),
            " The unit is `rpm`, `rph`, `rpd` or `rpw`, also for tokens: per minute, hour, day or week."
        ))
        .update_note(
            "In the file, `conditions` take the place of all that are there. `type`, `target` and `group_by` cannot \
             change.",
        );
    with_calls(resource)
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([
            filter("type", TYPES, "Show only those that count this"),
            filter("unit", UNITS, "Show only those with this unit"),
            filter("target", TARGETS, "Show only those that limit this"),
            status(),
        ])
        .list_by_page_checked(FirstPage::Zero, MOST, async |gateway, query, page| {
            let mut options = GatewayRateLimitsClientListOptions::builder()
                .current_page(Optional::Value(page.into()))
                .page_size(Optional::Value(query.size.into()));
            let typed = |name| query.filter::<String>(name).map(|text| text.clone().into());
            if let Some(kind) = typed("type") {
                options = options.r#type(kind);
            }
            if let Some(unit) = typed("unit") {
                options = options.unit(unit);
            }
            if let Some(target) = typed("target") {
                options = options.target(target);
            }
            if let Some(status) = typed("status") {
                options = options.status(status);
            }
            let limits = gateway.client.rate_limits();
            let defaults = without_response_defaults()?;
            let answer = limits.list(&options.build()?, Some(&defaults)).await?;
            listed::<Rate>(&gateway, &answer, (page, query.size))
        })
        .get_checked(async |gateway, id| {
            let options = GatewayRateLimitsClientGetOptions::builder().build()?;
            let limits = gateway.client.rate_limits();
            let defaults = without_response_defaults()?;
            let limit = limits.get(&id, &options, Some(&defaults)).await?;
            one::<Rate>(&gateway, &limit)
        })
        .create(
            async |gateway, body: GatewayRateLimitsClientCreateRequest| {
                let limits = gateway.client.rate_limits();
                let defaults = without_response_defaults()?;
                limits.create(&body, Some(&defaults)).await
            },
        )
        .update(
            async |gateway, found, body: GatewayRateLimitsClientUpdateRequest| {
                let limits = gateway.client.rate_limits();
                let defaults = without_response_defaults()?;
                limits.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| gateway.client.rate_limits().delete(&found.id, None).await)
}
