//! `scm airs gateway telemetry <metric> get`: what the AI Gateway counted in one workspace and one window.
//!
//! Each metric is one answer, a singleton. One table has them all, and one function asks for any of them.
//! `telemetry_logs.rs` and `telemetry_groups.rs` have the two lists, and take what they share from here.

use std::future::Future;
use std::pin::Pin;

use clap::{ArgMatches, Command};
use scm_sdk::airs::gateway::{AIGatewayChartOptions, AIGatewayTelemetryClient};
use scm_sdk::{Client, Error as SdkError, ErrorKind, RequestOptions, Result as SdkResult};
use serde_json::Value;

use super::telemetry_query::{
    ABOUT_WINDOW, TOO_LOW, Window, filter_flags, filters, note_quota, window_flags,
};
use super::{telemetry_groups, telemetry_logs};
use crate::airs::show_with_rows;
use crate::cli::Globals;
use crate::connection::{Connection, under, without_response_defaults};
use crate::error::{Error, explain};
use crate::flags;
use crate::output::{Column, Output};
use crate::redact;
use crate::resource::{Area, IdForm, Names, Need, Resource, WorkspaceForm, hide_suspects};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const HIDDEN: &str = "[redacted]";

type Answer<'a> = Pin<Box<dyn Future<Output = SdkResult<Value>> + 'a>>;

struct Metric {
    name: &'static str,
    /// What `get` shows, in the middle of a sentence.
    one: &'static str,
    about: &'static str,
    /// The end of the help of `get`, about units and what else to know.
    note: &'static str,
    ask: Ask,
    summary: &'static [Column],
    /// The pointer to the list in the answer, and its columns.
    points: Option<(&'static str, &'static [Column])>,
}

struct Ask {
    takes_filters: bool,
    call: for<'a> fn(
        &'a AIGatewayTelemetryClient,
        &'a AIGatewayChartOptions,
        &'a RequestOptions,
    ) -> Answer<'a>,
}

/// The call of the SDK for a metric. Only one that is `filtered` takes the filters, and only then has the
/// command their flags.
macro_rules! ask {
    ($call:ident) => {
        ask!(@ false, $call, |chart| &chart.window)
    };
    ($call:ident, filtered) => {
        ask!(@ true, $call, |chart| chart)
    };
    (@ $takes_filters:literal, $call:ident, |$chart:ident| $asked:expr) => {
        Ask {
            takes_filters: $takes_filters,
            call: |client, $chart, options| {
                Box::pin(async move {
                    let answer = client.$call($asked, Some(options)).await?;
                    serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode))
                })
            },
        }
    };
}

const TIME: Column = Column::new("Time", "/x");
const TOTAL_ERRORS: Column = Column::new("Total errors", "/data/total");

const NO_FAILURES: &str = "The service can also count requests with a status of 2xx as errors, so this need not be the number of \
     requests that failed.";
const CENTS: &str = "Costs are in cents, not in dollars.";
const NO_UNIT: &str = "The vendor does not document how the feedback is weighted.";

/// The headings say cents, milliseconds and percent. Where the SDK and the vendor's documents name no unit, there is none.
static METRICS: [Metric; 18] = [
    Metric {
        name: "cost",
        one: "cost in cents",
        about: "Cost of the requests, in cents",
        note: CENTS,
        ask: ask!(cost, filtered),
        summary: &[
            Column::new("Total (cents)", "/data/total"),
            Column::new("Average (cents)", "/data/avg"),
        ],
        points: Some((
            "/data/records",
            &[
                TIME,
                Column::new("Cost (cents)", "/y"),
                Column::new("Average (cents)", "/avg"),
            ],
        )),
    },
    Metric {
        name: "requests",
        one: "number of requests",
        about: "Number of requests",
        note: "",
        ask: ask!(requests, filtered),
        summary: &[
            Column::new("Total requests", "/data/total"),
            Column::new("LLM", "/data/total_llm_count"),
            Column::new("MCP", "/data/total_mcp_count"),
            Column::new("A2A", "/data/total_a2a_count"),
        ],
        points: Some((
            "/data/records",
            &[
                TIME,
                Column::new("Requests", "/y"),
                Column::new("LLM", "/llm_count"),
                Column::new("MCP", "/mcp_count"),
                Column::new("A2A", "/a2a_count"),
            ],
        )),
    },
    Metric {
        name: "latency",
        one: "latency in milliseconds",
        about: "Latency of the requests, in milliseconds",
        note: "Latencies are in milliseconds.",
        ask: ask!(latency, filtered),
        // The service calls the mean `total`.
        summary: &[
            Column::new("Average (ms)", "/data/total"),
            Column::new("p50 (ms)", "/data/p50"),
            Column::new("p90 (ms)", "/data/p90"),
            Column::new("p99 (ms)", "/data/p99"),
        ],
        points: Some((
            "/data/records",
            &[
                TIME,
                Column::new("Average (ms)", "/y"),
                Column::new("p50 (ms)", "/p50"),
                Column::new("p90 (ms)", "/p90"),
                Column::new("p99 (ms)", "/p99"),
            ],
        )),
    },
    Metric {
        name: "tokens",
        one: "number of tokens",
        about: "Number of tokens",
        note: "",
        ask: ask!(tokens, filtered),
        summary: &[
            Column::new("Total tokens", "/data/total"),
            Column::new("Average tokens", "/data/avg"),
            Column::new("Request tokens", "/data/total_request_units"),
            Column::new("Response tokens", "/data/total_response_units"),
        ],
        points: Some((
            "/data/records",
            &[
                TIME,
                Column::new("Tokens", "/y"),
                Column::new("Average tokens", "/avg"),
                Column::new("Request tokens", "/total_request_units"),
                Column::new("Response tokens", "/total_response_units"),
            ],
        )),
    },
    Metric {
        name: "errors",
        one: "number of errors",
        about: "Number of errors",
        note: NO_FAILURES,
        ask: ask!(errors),
        summary: &[
            TOTAL_ERRORS,
            Column::new("LLM", "/data/total_llm_error_count"),
            Column::new("MCP", "/data/total_mcp_error_count"),
            Column::new("A2A", "/data/total_a2a_error_count"),
        ],
        points: Some((
            "/data/records",
            &[
                TIME,
                Column::new("Errors", "/y"),
                Column::new("LLM", "/llm_error_count"),
                Column::new("MCP", "/mcp_error_count"),
                Column::new("A2A", "/a2a_error_count"),
            ],
        )),
    },
    Metric {
        name: "users",
        one: "number of users",
        about: "Number of users",
        note: "",
        ask: ask!(users),
        summary: &[Column::new("Total users", "/data/total")],
        points: Some(("/data/records", &[TIME, Column::new("Users", "/y")])),
    },
    Metric {
        name: "user-trends",
        one: "requests of each user over time",
        about: "Requests of each user, on average",
        note: "",
        ask: ask!(user_trends),
        summary: &[
            Column::new("Total requests", "/data/summary/total"),
            Column::new("Unique users", "/data/summary/unique"),
            Column::new("Requests per user", "/data/summary/avg"),
        ],
        points: Some((
            "/data/trend",
            &[TIME, Column::new("Requests per user", "/y")],
        )),
    },
    Metric {
        name: "error-trends",
        one: "share of errors over time, in percent",
        about: "Share of errors, in percent",
        note: NO_FAILURES,
        ask: ask!(error_trends),
        summary: &[Column::new("Errors (%)", "/data/summary/errorPercent")],
        points: Some(("/data/trend", &[TIME, Column::new("Error rate (%)", "/y")])),
    },
    Metric {
        name: "error-category-trends",
        one: "errors of each status code",
        about: "Errors by status code",
        note: NO_FAILURES,
        ask: ask!(error_category_trends),
        summary: &[
            Column::new("Total errors", "/data/summary/totalErrors"),
            Column::new("Status codes", "/data/summary/totalUniqueErrorCodes"),
        ],
        points: Some((
            "/data/trend",
            &[
                Column::new("Status code", "/response_status_code"),
                Column::new("Errors", "/count"),
            ],
        )),
    },
    Metric {
        name: "grouped-errors",
        one: "errors of each status code over time",
        about: "Errors by time and status code",
        note: "The service can also count requests with a status of 2xx as errors, so this need not be the \
               number of requests that failed. `pretty` and `table` show the list of status codes at each \
               time as the service sends it, in JSON.",
        ask: ask!(grouped_errors),
        summary: &[TOTAL_ERRORS],
        points: Some((
            "/data/trend",
            &[TIME, Column::new("Errors by status code", "/y")],
        )),
    },
    Metric {
        name: "rescued-retries",
        one: "requests that a retry or a fallback rescued",
        about: "Requests that a retry or a fallback rescued",
        note: "The service sends the points in two forms. `pretty` and `table` show the one that keeps retries \
               and fallbacks apart, as the service sends it, in JSON, and `--output json` has both. What is \
               in these lists is not documented.",
        ask: ask!(rescued_retries),
        summary: &[
            Column::new("Total", "/data/total"),
            Column::new("Retries", "/data/retryTotal"),
            Column::new("Fallbacks", "/data/fallbackTotal"),
        ],
        points: Some((
            "/data/trends",
            &[
                TIME,
                Column::new("Retries", "/retry"),
                Column::new("Fallbacks", "/fallback"),
            ],
        )),
    },
    Metric {
        name: "cache-summary",
        one: "use of the cache",
        about: "Use of the cache",
        note: "The latency is in milliseconds. The vendor does not document the unit of the speedup.",
        ask: ask!(cache_summary),
        summary: &[
            Column::new("Cache hits", "/data/summary/cacheHits"),
            Column::new(
                "Average cache latency (ms)",
                "/data/summary/avgCacheLatency",
            ),
            Column::new("Total requests", "/data/summary/totalRequests"),
            Column::new("Cache speedup", "/data/summary/cacheSpeedup"),
        ],
        points: None,
    },
    Metric {
        name: "cache-hit-trend",
        one: "hits of the cache over time",
        about: "Hits of the cache and what they saved",
        note: "Savings are in cents, not in dollars, and each point has the sum up to its time.",
        ask: ask!(cache_hit_trend),
        summary: &[
            Column::new("Total", "/data/total"),
            Column::new("Cache hits", "/data/summary/totalCacheHits"),
            Column::new("Hit rate", "/data/summary/hitRate"),
        ],
        points: Some((
            "/data/trend",
            &[
                TIME,
                Column::new("Simple hits", "/simpleHits"),
                Column::new("Semantic hits", "/semanticHits"),
                Column::new("Hit rate", "/hitRate"),
                Column::new("Simple savings (cents)", "/cumulativeSimpleHitSavings"),
                Column::new("Semantic savings (cents)", "/cumulativeSemanticHitSavings"),
            ],
        )),
    },
    Metric {
        name: "feedback-trend",
        one: "amount of feedback over time",
        about: "Amount of feedback",
        note: "",
        ask: ask!(feedback_trend),
        summary: &[Column::new("Total feedback", "/data/total")],
        points: Some(("/data/records", &[TIME, Column::new("Feedback", "/y")])),
    },
    Metric {
        name: "feedback-weighted",
        one: "average weighted feedback over time",
        about: "Average weighted feedback",
        note: NO_UNIT,
        ask: ask!(feedback_weighted),
        // The service calls the mean `total`, as for the latency.
        summary: &[Column::new("Average weighted feedback", "/data/total")],
        points: Some((
            "/data/records",
            &[TIME, Column::new("Average weighted feedback", "/y")],
        )),
    },
    Metric {
        name: "feedback-score-distribution",
        one: "feedback with each score",
        about: "Feedback by score",
        note: "",
        ask: ask!(feedback_score_distribution),
        summary: &[Column::new("Total feedback", "/data/total")],
        points: Some((
            "/data/records",
            &[Column::new("Score", "/x"), Column::new("Feedback", "/y")],
        )),
    },
    Metric {
        name: "feedback-models",
        one: "feedback for each model",
        about: "Feedback by model",
        note: NO_UNIT,
        ask: ask!(feedback_models),
        summary: &[],
        points: Some((
            "/data/records",
            &[
                Column::new("Model", "/x"),
                Column::new("Average weighted feedback", "/y/avgWeightedFeedback"),
                Column::new("Feedback", "/y/feedbackCount"),
            ],
        )),
    },
    Metric {
        name: BOUNDARIES,
        one: "values that the filters can have",
        about: "Values that occur, for the filters of other metrics",
        note: "Costs are in cents, not in dollars. The API keys and virtual keys are always hidden, because nobody \
               knows what they contain. So is any field that scm does not know.",
        ask: ask!(filter_boundaries),
        summary: &[
            Column::new("Lowest tokens", "/data/total_units_min"),
            Column::new("Highest tokens", "/data/total_units_max"),
            Column::new("Lowest cost (cents)", "/data/cost_min"),
            Column::new("Highest cost (cents)", "/data/cost_max"),
            Column::new("Status codes", "/data/unique_status_codes"),
            Column::new("Environments", "/data/unique_environments"),
            Column::new("Prompt IDs", "/data/unique_prompt_ids"),
            Column::new("Configs", "/data/unique_configs"),
            Column::new("Metadata keys", "/data/unique_metadata_keys"),
            Column::new("API keys", "/data/unique_api_keys"),
            Column::new("Virtual keys", "/data/unique_virtual_keys"),
        ],
        points: Some((
            "/data/unique_ai_models",
            &[
                Column::new("Provider", "/ai_organisation"),
                Column::new("Model", "/ai_model"),
            ],
        )),
    },
];

const BOUNDARIES: &str = "filter-boundaries";

/// What may be shown of the filter boundaries. Everything else may be a key.
const PUBLIC: &[&str] = &[
    "total_units_max",
    "total_units_min",
    "cost_max",
    "cost_min",
    "unique_ai_models",
    "unique_status_codes",
    "unique_environments",
    "unique_prompt_ids",
    "unique_configs",
    "unique_metadata_keys",
    "isQuotaExceeded",
];

pub(super) fn area() -> Area {
    let area = Area::new("telemetry", "What the AI Gateway counted in a workspace");
    area.areas(METRICS.iter().map(|metric| {
        let get = move |program, matches: &ArgMatches| get(metric, program, matches);
        Area::new(metric.name, metric.about).hand_written(command(metric), get)
    }))
    .areas([telemetry_logs::area(), telemetry_groups::area()])
}

/// Only for the lookup of the workspace. The commands have code of their own, because they take a window.
fn telemetry() -> Resource<AIGatewayTelemetryClient, ()> {
    let names = Names {
        name: "telemetry",
        one: "metric",
        about: "Telemetry",
    };
    Resource::singleton(names, Service::Apps, connect).workspace(
        Need::Required,
        WorkspaceForm::Slug,
        |client, _| Ok(client),
    )
}

fn connect(client: Client) -> SdkResult<AIGatewayTelemetryClient> {
    AIGatewayTelemetryClient::new(under(&client, "/ai_gw/v2")?)
}

fn command(metric: &Metric) -> Command {
    let filters = metric.ask.takes_filters.then(filter_flags);
    Command::new("get")
        .about(format!("Show the {}", metric.one))
        .arg(flags::workspace().required(true))
        .args(window_flags())
        .args(filters.into_iter().flatten())
        .after_help(
            format!("{ABOUT_WINDOW} {}", metric.note)
                .trim_end()
                .to_owned(),
        )
}

fn get(metric: &'static Metric, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // First, so that nothing is sent if it is wrong.
    let window = Window::typed(matches)?;
    window.refuse_cut()?;
    let filters = metric.ask.takes_filters.then(|| filters(matches));
    let filters = filters.transpose()?;
    let mut answer = ask(program, matches, async |client, workspace| {
        let mut chart = AIGatewayChartOptions::new(window.of(workspace))?;
        if let Some(filters) = filters {
            chart.filters = filters;
        }
        let options = without_response_defaults()?;
        let answer = (metric.ask.call)(&client, &chart, &options).await;
        answer.map_err(refused)
    })?;
    if answer["success"] != true {
        return Err(failed());
    }
    let output = Output::new(&Globals::from_matches(matches));
    if metric.name == BOUNDARIES && hide_keys(&mut answer) {
        output.status(
            "API keys, virtual keys and fields that scm does not know are hidden, because nobody \
             knows what they contain",
        );
    }
    // The data says it too, for `--quiet`.
    note_quota(&output, answer["data"]["isQuotaExceeded"] == true, TOO_LOW);
    let mut summary = metric.summary.to_vec();
    summary.push(Column::new("Quota exceeded", "/data/isQuotaExceeded"));
    let (points, columns) = metric.points.unwrap_or_default();
    show_with_rows(matches, &hide_suspects(&answer), &summary, points, columns)
}

/// Runs `work` with the client and the slug of the workspace that was typed.
pub(super) fn ask<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(AIGatewayTelemetryClient, &str) -> Result<T, Error>,
) -> Result<T, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut result = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let workspace = telemetry()
            .find_workspace(program, matches, &connection)
            .await?;
        let client = connect(connection.client(Service::Apps)?)?;
        result = Some(work(client, &workspace.value).await?);
        Ok(())
    })?;
    result.ok_or_else(|| Error::Operational("the command did not finish".into()))
}

/// For an answer that says so itself. Nothing of it is shown.
pub(super) fn failed() -> Error {
    Error::Operational(
        "the service says that the request failed, although its HTTP status is that of a success"
            .into(),
    )
}

/// The gateway has an access of its own for each workspace, beside the roles in IAM.
pub(super) fn refused(error: SdkError) -> Error {
    // That code has an explanation of its own.
    if error.status() != Some(403) || error.service_code() == Some("AB03") {
        return error.into();
    }
    Error::Operational(format!(
        "{}; the service account may have no access to this workspace in the AI Gateway",
        explain(&error)
    ))
}

/// Hides a value that is there, each one of a list by itself, and says whether there was any. An empty text and an
/// empty list have nothing to hide.
pub(super) fn hide(value: &mut Value, mark: &str) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) if text.is_empty() => false,
        Value::Array(list) => {
            let mut any = false;
            for value in list {
                any |= hide(value, mark);
            }
            any
        }
        value => {
            *value = mark.into();
            true
        }
    }
}

/// The same for what may be a key and should be its ID. A key is then hidden wherever else it is.
pub(super) fn hide_unless_id(value: &mut Value) -> bool {
    let text = value.as_str();
    if text.is_some_and(|text| IdForm::Uuid.fits(text)) {
        return false;
    }
    if let Some(text) = text.filter(|text| redact::looks_random(text)) {
        let _ = redact::learn(text);
    }
    hide(value, redact::HIDDEN)
}

/// The same for a field that scm does not know. A number is no text of a user and no key.
pub(super) fn hide_unknown(value: &mut Value) -> bool {
    !value.is_number() && !value.is_boolean() && hide(value, redact::HIDDEN)
}

/// Hides every field of the filter boundaries that is not known to be harmless, and says whether there was any.
fn hide_keys(answer: &mut Value) -> bool {
    let mut is_hidden = hide_others(answer, &["success", "data"]);
    is_hidden |= hide_others(&mut answer["data"], PUBLIC);
    let models = answer["data"]["unique_ai_models"].as_array_mut();
    for model in models.into_iter().flatten() {
        is_hidden |= hide_others(model, &["ai_model", "ai_organisation"]);
    }
    is_hidden
}

/// Hides the fields of `item` that are not `public`. A list keeps its length.
fn hide_others(item: &mut Value, public: &[&str]) -> bool {
    let mut is_hidden = false;
    let fields = item.as_object_mut().into_iter().flatten();
    for (_, value) in fields.filter(|(name, _)| !public.contains(&name.as_str())) {
        let values = match value {
            Value::Array(list) => list.iter_mut().collect(),
            other => vec![other],
        };
        for value in values.into_iter().filter(|value| !value.is_null()) {
            // An ordinary word stays visible elsewhere: it may be the name of an environment too.
            if let Some(text) = value.as_str().filter(|text| redact::looks_random(text)) {
                let _ = redact::learn(text);
            }
            *value = HIDDEN.into();
            is_hidden = true;
        }
    }
    is_hidden
}
