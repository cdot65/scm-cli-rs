//! `scm airs gateway usage-limits`: budgets of a workspace, in tokens or in money.

use scm_sdk::airs::gateway::models::{
    GatewayUsageLimitsClientCreateRequest, GatewayUsageLimitsClientGetOptions,
    GatewayUsageLimitsClientListOptions, GatewayUsageLimitsClientUpdateRequest,
};
use scm_sdk::data::Optional;

use super::Gateway;
use super::limits::{Limit, MOST, about_conditions, filter, limits, listed, one, status};
use super::usage_limit_entities::with_entities;
use crate::connection::without_response_defaults;
use crate::resource::{Field, FirstPage, Names, Resource};

const TYPES: &[&str] = &["cost", "tokens"];

struct Usage;

impl Limit for Usage {
    const NAMES: Names = Names {
        name: "usage-limits",
        one: "usage limit",
        about: "Usage limits of a workspace",
    };
    const TAKEN: &'static [&'static str] = &[
        "name",
        "description",
        "conditions",
        "credit_limit",
        "alert_threshold",
        "periodic_reset",
        "periodic_reset_days",
    ];
    const NOT_IN_NEW: &'static [&'static str] = &["description", "periodic_reset_days"];
    const AMOUNTS: &'static [&'static str] = &["credit_limit", "alert_threshold"];
    const NEW: &'static str = GatewayUsageLimitsClientCreateRequest::SCHEMA;
    const CHANGE: &'static str = GatewayUsageLimitsClientUpdateRequest::SCHEMA;

    fn fields() -> Vec<Field> {
        vec![
            Field::choice("type", TYPES, "What is counted")
                .required()
                .only_on_create()
                .in_list(),
            Field::number(
                "credit-limit",
                "How much may be used, such as 250 or 12.5; nobody says whether money is in cents or in dollars",
            )
            .required()
            .in_list(),
            Field::number(
                "alert-threshold",
                "How much is used when a warning is due; it should be below the limit",
            ),
            Field::choice(
                "periodic-reset",
                &["monthly", "weekly"],
                "How often the count starts from zero again",
            )
            .one_of("period")
            .in_list(),
            Field::integer(
                "periodic-reset-days",
                "The same as a number of days, from 1 to 365",
            )
            .one_of("period"),
            Field::text("description", "What it is for; an empty text removes it"),
            Field::read_only("next-usage-reset-at"),
            Field::read_only("last-reset-at"),
        ]
    }
}

pub(super) fn usage_limits() -> Resource<Gateway> {
    let resource = limits::<Usage>()
        .untyped("/periodic_reset_days")
        .help_note(
            "A usage limit is a budget with conditions, for whatever fits them in the workspace. That is not the \
             `usage_limits` of an API key, a provider or the access of a workspace to an integration: those belong \
             to that one thing, and its own command sets them. Nobody says which counts first if several fit. \
             `rate-limits` are for how much in a minute, an hour, a day or a week.",
        )
        .create_note(concat!(
            "The file needs `name`, `type`, `credit_limit`, `conditions` and `group_by`, such as\n\n  \
             name: Ferry budget\n  type: tokens\n  credit_limit: 250000\n  alert_threshold: 200000\n  \
             periodic_reset: monthly\n  conditions: [{key: metadata.team, value: ferries}]\n  \
             group_by: [{key: api_key}]\n\n",
            about_conditions!(),
            " Without `periodic_reset`, the count never starts again by itself. The service takes `description` and \
             `periodic_reset_days` only from `update`. For the type `cost`, the vendor's documents do not say \
             whether `credit_limit` is in cents or in dollars; the costs in `telemetry` are in cents. So try it \
             with a small one."
        ))
        .update_note(
            "In the file, null takes away `alert_threshold`, `periodic_reset` or `periodic_reset_days`, and \
             `conditions` take the place of all that are there. `type` and `group_by` cannot change. Nobody says \
             whether whoever has used up the limit can go on at once after it is raised: `list-entities --status \
             exhausted` shows them, and `reset-entity` starts to count one from zero again. The service decides when \
             the next reset is.",
        );
    with_entities(with_calls(resource))
}

fn with_calls(resource: Resource<Gateway>) -> Resource<Gateway> {
    resource
        .filters([
            filter("type", TYPES, "Show only those that count this"),
            status(),
        ])
        .list_by_page_checked(FirstPage::Zero, MOST, async |gateway, query, page| {
            let mut options = GatewayUsageLimitsClientListOptions::builder()
                .current_page(Optional::Value(page.into()))
                .page_size(Optional::Value(query.size.into()));
            if let Some(kind) = query.filter::<String>("type") {
                options = options.r#type(kind.clone().into());
            }
            if let Some(status) = query.filter::<String>("status") {
                options = options.status(status.clone().into());
            }
            let limits = gateway.client.usage_limits();
            let defaults = without_response_defaults()?;
            let answer = limits.list(&options.build()?, Some(&defaults)).await?;
            listed::<Usage>(&gateway, &answer, (page, query.size))
        })
        .get_checked(async |gateway, id| {
            let options = GatewayUsageLimitsClientGetOptions::builder().build()?;
            let limits = gateway.client.usage_limits();
            let defaults = without_response_defaults()?;
            let limit = limits.get(&id, &options, Some(&defaults)).await?;
            one::<Usage>(&gateway, &limit)
        })
        .create(
            async |gateway, body: GatewayUsageLimitsClientCreateRequest| {
                let limits = gateway.client.usage_limits();
                let defaults = without_response_defaults()?;
                limits.create(&body, Some(&defaults)).await
            },
        )
        .update(
            async |gateway, found, body: GatewayUsageLimitsClientUpdateRequest| {
                let limits = gateway.client.usage_limits();
                let defaults = without_response_defaults()?;
                limits.update(&found.id, &body, Some(&defaults)).await
            },
        )
        .delete(async |gateway, found| gateway.client.usage_limits().delete(&found.id, None).await)
}
