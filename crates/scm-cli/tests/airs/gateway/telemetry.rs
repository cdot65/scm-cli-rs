//! `scm airs gateway telemetry <metric> get`.

use std::sync::mpsc;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::{World, data, done, failure, traced};

pub(super) const UUID: &str = "00000000-0000-4000-8000-000000000021";
pub(super) const SLUG: &str = "ws-pier-7f";
pub(super) const KEY: &str = "00000000-0000-4000-8000-0000000000a1";
pub(super) const OTHER_KEY: &str = "00000000-0000-4000-8000-0000000000a2";

/// Far ahead, because a window that starts more than 365 days ago is refused.
pub(super) const START: &str = "2126-03-01T01:30:00+01:30";
pub(super) const END: &str = "2126-03-04T12:00:00Z";

/// The four that take filters.
const FILTERED: [&str; 4] = ["cost", "requests", "latency", "tokens"];

/// The `data` of an answer for each metric, with a field that neither the SDK nor `scm` knows. In one answer no
/// two fields have the same value, so that a number under the wrong heading shows.
fn answers() -> [(&'static str, Value); 18] {
    let count = json!({"records": [{"x": "2126-03-01", "y": 31}], "total": 47});
    let mut answers = [
        (
            "cost",
            json!({"records": [{"x": "2126-03-01", "y": 41.25, "avg": 0.375}], "total": 52.5, "avg": 0.625}),
        ),
        (
            "requests",
            json!({
                "records": [{
                    "x": "2126-03-01", "y": 31, "llm_count": 16, "mcp_count": 10, "a2a_count": 5,
                }],
                "total": 47, "total_llm_count": 24, "total_mcp_count": 15, "total_a2a_count": 8,
            }),
        ),
        (
            "latency",
            json!({
                "records": [{"x": "2126-03-01", "y": 812.5, "p50": 640, "p90": 1210, "p99": 2050}],
                "total": 797.5, "p50": 615, "p90": 1190, "p99": 1980,
            }),
        ),
        (
            "tokens",
            json!({
                "records": [{
                    "x": "2126-03-01", "y": 5120, "total_request_units": 4096,
                    "total_response_units": 1024, "avg": 165.5,
                }],
                "total": 7300, "avg": 155.25, "total_request_units": 5800, "total_response_units": 1500,
            }),
        ),
        (
            "errors",
            json!({
                "records": [{
                    "x": "2126-03-01", "y": 31, "llm_error_count": 16, "mcp_error_count": 10,
                    "a2a_error_count": 5,
                }],
                "total": 47, "total_llm_error_count": 24, "total_mcp_error_count": 15,
                "total_a2a_error_count": 8,
            }),
        ),
        ("users", count.clone()),
        (
            "user-trends",
            json!({
                "summary": {"total": 31, "unique": 4, "avg": 7.75},
                "trend": [{"x": "2126-03-01", "y": 6.25}],
            }),
        ),
        (
            "error-trends",
            json!({"summary": {"errorPercent": 6.5}, "trend": [{"x": "2126-03-01", "y": 5.75}]}),
        ),
        (
            "error-category-trends",
            json!({
                "summary": {"totalErrors": 17, "totalUniqueErrorCodes": 2},
                "trend": [{"response_status_code": 446, "count": 13}],
            }),
        ),
        (
            "grouped-errors",
            json!({
                "trend": [{"x": "2126-03-01", "y": [{"response_status_code": 446, "count": 13}]}],
                "total": 17,
            }),
        ),
        (
            "rescued-retries",
            json!({
                "trend": [{"x": "2126-03-01", "y": [[1, 3]]}], "total": 14,
                "trends": [{"x": "2126-03-01", "retry": [[1, 2]], "fallback": [9]}],
                "retryTotal": 3, "fallbackTotal": 11,
            }),
        ),
        (
            "cache-summary",
            json!({"summary": {
                "cacheHits": 19, "avgCacheLatency": 23.5, "totalRequests": 310, "cacheSpeedup": 8.5,
            }}),
        ),
        (
            "cache-hit-trend",
            json!({
                "trend": [{
                    "x": "2126-03-01", "simpleHits": 12, "semanticHits": 7, "hitRate": 6.125,
                    "cumulativeSimpleHitSavings": 3.75, "cumulativeSemanticHitSavings": 1.25,
                }],
                "total": 310, "summary": {"totalCacheHits": 23, "hitRate": 7.5},
            }),
        ),
        ("feedback-trend", count.clone()),
        ("feedback-weighted", count),
        (
            "feedback-score-distribution",
            json!({"records": [{"x": -3, "y": 9}], "total": 12}),
        ),
        (
            "feedback-models",
            json!({"records": [{
                "x": "pilot-large", "y": {"avgWeightedFeedback": 0.625, "feedbackCount": 9},
            }]}),
        ),
        (
            "filter-boundaries",
            json!({
                "total_units_max": 9000, "total_units_min": 12, "cost_max": 41.25, "cost_min": 0.125,
                "unique_ai_models": [{"ai_model": "pilot-large", "ai_organisation": "lighthouse"}],
                "unique_status_codes": [200, 446], "unique_environments": ["quayside"],
                "unique_prompt_ids": ["prompt-tide"], "unique_configs": ["config-ebb"],
                "unique_metadata_keys": ["berth"], "unique_virtual_keys": [], "unique_api_keys": [],
            }),
        ),
    ];
    for (_, data) in &mut answers {
        data["isQuotaExceeded"] = false.into();
        data["a_new_field"] = json!({"total_tokens": 1200});
    }
    answers
}

fn answer(metric: &str) -> Value {
    let mut answers = answers().into_iter();
    let found = answers.find(|(name, _)| *name == metric);
    json!({"success": true, "data": found.map(|(_, data)| data)})
}

fn path(metric: &str) -> String {
    if metric == "filter-boundaries" {
        return "/ai_gw/v2/analytics/filter-boundaries".into();
    }
    format!("/ai_gw/v2/logs/charts/{metric}")
}

pub(super) fn listed() -> Value {
    json!({"object": "list", "total": 1, "has_more": false, "data": [{
        "id": UUID, "slug": SLUG, "name": "pier", "icon": null, "description": null,
        "created_at": "2126-02-01T10:00:00Z", "last_updated_at": "2126-02-01T10:00:00Z",
        "is_default": 0, "status": "active", "scope_name": "harbour", "object": "workspace",
    }]})
}

/// A request about the workspace, with times that are in UTC.
fn chart(world: &World, metric: &str, start: &str, end: &str) -> Expect {
    let chart = Expect::get(path(metric))
        .header("x-tsg-id", &*world.tenant.tsg_id)
        .query("workspaceSlug", SLUG)
        .query("timeOfGenerationMin", start)
        .query("timeOfGenerationMax", end);
    if metric == "filter-boundaries" {
        return chart;
    }
    chart.query("organisationId", &*world.tenant.tsg_id)
}

/// Only `apps`: a UUID needs no other service, and a request to one would leave this machine.
pub(super) fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

#[track_caller]
fn get(world: &World, metric: &str, more: &[&str]) -> Run {
    let mut args = vec!["airs", "gateway", "telemetry", metric, "get"];
    args.extend(["--workspace", UUID]);
    args.extend(more);
    done(world.runner(&args).run())
}

/// Runs the command for the window of `START` and `END`, and gives it this answer.
#[track_caller]
fn shown(metric: &str, status: u16, answer: &Value, more: &[&str]) -> Run {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let chart = chart(
        &world,
        metric,
        "2126-03-01T00:00:00+00:00",
        "2126-03-04T12:00:00+00:00",
    );
    // The header says that it is no use to sign in again.
    let reply = Reply::json(status, answer.clone()).header("x-opa-decision", "false");
    let chart = chart.bearer(&world.tenant.access_token);
    world.fixture.expect(chart, reply);
    let mut args = vec!["--start", START, "--end", END];
    args.extend(more);
    let run = get(&world, metric, &args);
    world.done();
    run
}

#[track_caller]
fn help(metric: &str) -> String {
    let args = ["airs", "gateway", "telemetry", metric, "get", "--help"];
    let run = done(world(0).runner(&args).run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    run.stdout_text().into_owned()
}

/// The answer is shown as the service gave it, also what nobody knows, and a number of tokens is no secret.
#[test]
fn each_metric_has_its_own_path_and_json_is_the_whole_answer() {
    for (metric, _) in answers() {
        let mut answer = answer(metric);
        if metric == "filter-boundaries" {
            // What is new there may be a key.
            answer["data"]["a_new_field"] = Value::Null;
        }
        let run = shown(metric, 200, &answer, &["--output", "json"]);
        assert_eq!(data(&run), answer, "{metric}");
        assert_eq!(run.stderr_text(), "", "{metric}");
    }
}

/// Each block of the output as lines of `heading: value`, whether it is a table or not.
pub(super) fn blocks(format: &str, text: &str) -> Vec<Vec<String>> {
    let cells = |line: &str| -> Vec<String> {
        let cells = line.split("  ").map(str::trim);
        let cells = cells.filter(|cell| !cell.is_empty());
        cells.map(str::to_owned).collect()
    };
    let blocks = text.trim_end().split("\n\n");
    blocks
        .map(|block| {
            if format == "pretty" {
                return block.lines().map(|line| cells(line).join(" ")).collect();
            }
            let rows: Vec<_> = block.lines().map(cells).collect();
            let [headings, values] = &rows[..] else {
                panic!("not a heading and one row:\n{block}");
            };
            assert_eq!(headings.len(), values.len(), "{block}");
            let pairs = headings.iter().zip(values);
            pairs
                .map(|(heading, value)| format!("{heading}: {value}"))
                .collect()
        })
        .collect()
}

/// The units are in the headings, because a cost in cents is easily taken for one in dollars.
#[test]
fn pretty_and_table_show_each_value_under_its_heading() {
    let expected: [(&str, &[&str], &[&str]); 18] = [
        (
            "cost",
            &["Total (cents): 52.5", "Average (cents): 0.625"],
            &[
                "Time: 2126-03-01",
                "Cost (cents): 41.25",
                "Average (cents): 0.375",
            ],
        ),
        (
            "requests",
            &["Total requests: 47", "LLM: 24", "MCP: 15", "A2A: 8"],
            &[
                "Time: 2126-03-01",
                "Requests: 31",
                "LLM: 16",
                "MCP: 10",
                "A2A: 5",
            ],
        ),
        (
            "latency",
            &[
                "Average (ms): 797.5",
                "p50 (ms): 615",
                "p90 (ms): 1190",
                "p99 (ms): 1980",
            ],
            &[
                "Time: 2126-03-01",
                "Average (ms): 812.5",
                "p50 (ms): 640",
                "p90 (ms): 1210",
                "p99 (ms): 2050",
            ],
        ),
        (
            "tokens",
            &[
                "Total tokens: 7300",
                "Average tokens: 155.25",
                "Request tokens: 5800",
                "Response tokens: 1500",
            ],
            &[
                "Time: 2126-03-01",
                "Tokens: 5120",
                "Average tokens: 165.5",
                "Request tokens: 4096",
                "Response tokens: 1024",
            ],
        ),
        (
            "errors",
            &["Total errors: 47", "LLM: 24", "MCP: 15", "A2A: 8"],
            &[
                "Time: 2126-03-01",
                "Errors: 31",
                "LLM: 16",
                "MCP: 10",
                "A2A: 5",
            ],
        ),
        (
            "users",
            &["Total users: 47"],
            &["Time: 2126-03-01", "Users: 31"],
        ),
        (
            "user-trends",
            &[
                "Total requests: 31",
                "Unique users: 4",
                "Requests per user: 7.75",
            ],
            &["Time: 2126-03-01", "Requests per user: 6.25"],
        ),
        (
            "error-trends",
            &["Errors (%): 6.5"],
            &["Time: 2126-03-01", "Error rate (%): 5.75"],
        ),
        (
            "error-category-trends",
            &["Total errors: 17", "Status codes: 2"],
            &["Status code: 446", "Errors: 13"],
        ),
        (
            "grouped-errors",
            &["Total errors: 17"],
            &[
                "Time: 2126-03-01",
                r#"Errors by status code: [{"count":13,"response_status_code":446}]"#,
            ],
        ),
        (
            "rescued-retries",
            &["Total: 14", "Retries: 3", "Fallbacks: 11"],
            &["Time: 2126-03-01", "Retries: [[1,2]]", "Fallbacks: [9]"],
        ),
        (
            "cache-summary",
            &[
                "Cache hits: 19",
                "Average cache latency (ms): 23.5",
                "Total requests: 310",
                "Cache speedup: 8.5",
            ],
            &[],
        ),
        (
            "cache-hit-trend",
            &["Total: 310", "Cache hits: 23", "Hit rate: 7.5"],
            &[
                "Time: 2126-03-01",
                "Simple hits: 12",
                "Semantic hits: 7",
                "Hit rate: 6.125",
                "Simple savings (cents): 3.75",
                "Semantic savings (cents): 1.25",
            ],
        ),
        (
            "feedback-trend",
            &["Total feedback: 47"],
            &["Time: 2126-03-01", "Feedback: 31"],
        ),
        (
            "feedback-weighted",
            &["Average weighted feedback: 47"],
            &["Time: 2126-03-01", "Average weighted feedback: 31"],
        ),
        (
            "feedback-score-distribution",
            &["Total feedback: 12"],
            &["Score: -3", "Feedback: 9"],
        ),
        (
            "feedback-models",
            &[],
            &[
                "Model: pilot-large",
                "Average weighted feedback: 0.625",
                "Feedback: 9",
            ],
        ),
        (
            "filter-boundaries",
            &[
                "Lowest tokens: 12",
                "Highest tokens: 9000",
                "Lowest cost (cents): 0.125",
                "Highest cost (cents): 41.25",
                "Status codes: [200,446]",
                r#"Environments: ["quayside"]"#,
                r#"Prompt IDs: ["prompt-tide"]"#,
                r#"Configs: ["config-ebb"]"#,
                r#"Metadata keys: ["berth"]"#,
                r#"API keys: ["[redacted]"]"#,
                r#"Virtual keys: ["[redacted]","[redacted]"]"#,
            ],
            &["Provider: lighthouse", "Model: pilot-large"],
        ),
    ];
    for (metric, summary, points) in expected {
        let mut answer = answer(metric);
        if metric == "filter-boundaries" {
            answer["data"]["unique_api_keys"] = json!(["barge"]);
            answer["data"]["unique_virtual_keys"] = json!(["dinghy", "skiff"]);
        }
        let mut expected = vec![[summary, &["Quota exceeded: false"]].concat()];
        if !points.is_empty() {
            expected.push(points.to_vec());
        }
        for format in ["pretty", "table"] {
            let run = shown(metric, 200, &answer, &["--output", format]);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert_eq!(
                blocks(format, &run.stdout_text()),
                expected,
                "{metric} {format}"
            );
        }
    }
}

#[test]
fn help_names_the_units_and_what_null_means() {
    for (metric, unit) in [
        ("cost", "cents"),
        ("latency", "milliseconds"),
        ("cache-summary", "milliseconds"),
        ("cache-hit-trend", "cents"),
        ("filter-boundaries", "cents"),
        ("error-trends", "percent"),
        ("grouped-errors", "as the service sends it, in JSON"),
        ("rescued-retries", "as the service sends it, in JSON"),
        ("filter-boundaries", "nobody knows what they contain"),
        ("errors", "null"),
        ("errors", "[default: 7]"),
    ] {
        let help = help(metric);
        assert!(help.contains(unit), "{metric} {unit}\n{help}");
    }
}

/// The name comes from the Workspace Service, and the slug from the gateway.
#[test]
fn the_workspace_can_be_named_by_its_name_or_slug() {
    for typed in ["pier", SLUG] {
        let world = done(World::new(&["sase", "apps"], 1));
        let items = if typed == "pier" {
            vec![json!({
                "id": UUID, "tsg_id": "1", "name": "pier", "description": null, "scope_name": "harbour",
                "is_default": false, "status": "active", "created_at": "2126-02-01T10:00:00Z",
                "updated_at": "2126-02-01T10:00:00Z", "created_by": "kim", "updated_by": "kim",
            })]
        } else {
            Vec::new()
        };
        let service = Expect::get("/airs/workspace/v1/workspaces")
            .query("exact_name", typed)
            .query("offset", "0")
            .query("limit", "100");
        let total = items.len();
        let list = json!({"workspaces": items, "total_count": total, "offset": 0, "limit": 100});
        world.expect(service, 200, list);
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
        let times = ("2126-03-01T00:00:00+00:00", "2126-03-04T12:00:00+00:00");
        let users = chart(&world, "users", times.0, times.1);
        world.expect(users, 200, answer("users"));
        let args = [
            "airs",
            "gateway",
            "telemetry",
            "users",
            "get",
            "--workspace",
            typed,
            "--start",
            START,
            "--end",
            END,
            "--output",
            "json",
        ];
        assert_eq!(data(&done(world.runner(&args).run())), answer("users"));
        world.done();
    }
}

#[test]
fn an_unknown_workspace_is_an_error_and_nothing_else_is_asked() {
    let world = world(1);
    let nothing = json!({"object": "list", "total": 0, "has_more": false, "data": []});
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, nothing);
    let error = failure(&get(&world, "cost", &[]), 1);
    assert!(error.contains("lists no workspace with that ID"), "{error}");
    world.done();
}

/// The clock is read between the start and the end of the run, and only once.
#[test]
fn without_an_end_the_window_ends_when_the_command_runs() {
    let parse = |text: &str| OffsetDateTime::parse(text, &Rfc3339).unwrap();
    let since = days_ago(30);
    for (more, days) in [
        (&[][..], Some(7)),
        (&["--days", "2"], Some(2)),
        (&["--days", "365"], Some(365)),
        (&["--start", &since], None),
    ] {
        let world = world(1);
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
        let (starts, ends) = (mpsc::channel(), mpsc::channel());
        let chart = Expect::get(path("errors"))
            .header("x-tsg-id", &*world.tenant.tsg_id)
            .query("workspaceSlug", SLUG)
            .query("organisationId", &*world.tenant.tsg_id)
            .query_where("timeOfGenerationMin", move |time| {
                starts.0.send(time.to_owned()).is_ok()
            })
            .query_where("timeOfGenerationMax", move |time| {
                ends.0.send(time.to_owned()).is_ok()
            });
        world.expect(chart, 200, answer("errors"));
        let before = OffsetDateTime::now_utc();
        data(&get(
            &world,
            "errors",
            &[&["--output", "json"], more].concat(),
        ));
        let after = OffsetDateTime::now_utc();
        world.done();
        let start = parse(&starts.1.try_recv().unwrap());
        let end = parse(&ends.1.try_recv().unwrap());
        // The SDK sends whole seconds.
        assert!(end > before - Duration::SECOND && end <= after, "{end}");
        let expected = days.map_or_else(|| parse(&since), |days| end - Duration::days(days));
        assert_eq!(start, expected, "{more:?}");
    }
}

pub(super) fn days_ago(days: i64) -> String {
    let time = OffsetDateTime::now_utc() - Duration::days(days);
    let whole = time.replace_nanosecond(0).unwrap_or(time);
    whole.format(&Rfc3339).unwrap_or_default()
}

/// The service leaves out what is older without a word, and sends a zero if all of it is.
#[test]
fn a_window_that_the_service_would_cut_is_refused_before_any_request() {
    let world = world(0);
    let [long_ago, two_years, recent] = [3000, 730, 30].map(days_ago);
    for more in [
        &["--days", "366"][..],
        &["--start", &two_years],
        &["--start", &two_years, "--end", &recent],
        &["--days", "1", "--end", &long_ago],
    ] {
        for metric in ["cost", "users"] {
            let error = failure(&get(&world, metric, more), 2);
            assert!(error.contains("only the last 365 days"), "{error}");
        }
    }
    world.done();
}

/// The window counts back from `--end`.
#[test]
fn days_count_back_from_the_end() {
    for (more, start) in [
        (&[][..], "2126-02-25T12:00:00+00:00"),
        (&["--days", "2"], "2126-03-02T12:00:00+00:00"),
    ] {
        let world = world(1);
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
        let chart = chart(&world, "errors", start, "2126-03-04T12:00:00+00:00");
        world.expect(chart, 200, answer("errors"));
        let mut args = vec!["--end", END, "--output", "json"];
        args.extend(more);
        data(&get(&world, "errors", &args));
        world.done();
    }
}

#[test]
fn a_wrong_window_is_refused_before_any_request() {
    let world = world(0);
    for (more, why) in [
        (
            &["--start", END, "--end", START][..],
            "`--start` is later than `--end`",
        ),
        (
            &["--start", "9000-01-01T00:00:00Z"],
            "`--start` is in the future",
        ),
        (
            &["--days", "3", "--start", START],
            "cannot be used with the other arguments",
        ),
        (&["--days", "0"], "whole numbers from 1"),
        (&["--days", "4000000000"], "years 0 to 9999"),
        (
            &["--start", "0000-01-01T00:00:00+01:00", "--end", END],
            "years 0 to 9999",
        ),
        (&["--end", "9999-12-31T23:59:59-01:00"], "years 0 to 9999"),
        (&["--start", "2126-03-01"], "offset from UTC"),
    ] {
        for metric in ["cost", "users"] {
            let error = failure(&get(&world, metric, more), 2);
            assert!(error.contains(why), "{more:?}: {error}");
        }
    }
    let args = ["airs", "gateway", "telemetry", "cost", "get"];
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(
        error.contains("`--workspace <WORKSPACE>` is required"),
        "{error}"
    );
    world.done();
}

#[test]
fn every_filter_is_passed_on() {
    let args = [
        "--trace-id",
        "tide & moon",
        "--metadata",
        "note=a=b, \"c\"",
        "--metadata",
        "berth=7",
        "--status-code",
        "446",
        "--status-code",
        "200",
        "--api-key-id",
        KEY,
        "--api-key-id",
        OTHER_KEY,
        "--model",
        "lighthouse__pilot-large",
        "--model",
        "beacon__small__2",
        "--min-tokens",
        "0",
        "--max-tokens",
        "9000",
        "--min-cost",
        "0.125",
        "--max-cost",
        "41.5",
    ];
    for metric in FILTERED {
        let world = world(1);
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
        let chart = chart(
            &world,
            metric,
            "2126-03-01T00:00:00+00:00",
            "2126-03-04T12:00:00+00:00",
        )
        .query("traceId", "tide & moon")
        .query("metadata", r#"{"berth":"7","note":"a=b, \"c\""}"#)
        .query("statusCode", "446,200")
        .query("apiKeyIds", format!("{KEY},{OTHER_KEY}"))
        .query("aiOrgModel", "lighthouse__pilot-large,beacon__small__2")
        .query("totalUnitsMin", "0")
        .query("totalUnitsMax", "9000")
        .query("costMin", "0.125")
        .query("costMax", "41.5");
        world.expect(chart, 200, answer(metric));
        let mut more = vec![
            "--start", START, "--end", END, "--output", "json", "--debug",
        ];
        more.extend(args);
        assert_eq!(data(&get(&world, metric, &more)), answer(metric));
        let trace = traced(&world);
        assert!(!trace.contains("berth") && !trace.contains(KEY), "{trace}");
        world.done();
    }
}

#[test]
fn a_wrong_filter_is_refused_before_any_request() {
    let world = world(0);
    for more in [
        &["--trace-id", ""][..],
        &["--trace-id", "  "],
        &["--metadata", "s3cret"],
        &["--metadata", "=s3cret"],
        &["--metadata", "s3cret="],
        &["--metadata", "s3cret=1", "--metadata", "s3cret=2"],
        &["--metadata", "__proto__=s3cret"],
        &["--status-code", "4xx"],
        &["--status-code", "200,446"],
        &["--api-key-id", "s3cret"],
        &["--model", "s3cret"],
        &["--model", "s3cret__"],
        &["--model", "s3cret__a,s3cret__b"],
        &["--min-tokens", "1.5"],
        &["--max-tokens", "9007199254740992"],
        &["--min-cost", "inf"],
        &["--max-cost", "NaN"],
        &["--min-cost=-1"],
    ] {
        let error = failure(&get(&world, "cost", more), 2);
        assert!(!error.contains("s3cret"), "{more:?}: {error}");
        assert!(
            error.contains(more[0].split('=').next().unwrap()),
            "{more:?}: {error}"
        );
    }
    for (more, why) in [
        (
            ["--min-cost", "0.5", "--max-cost", "0.25"],
            "`--min-cost` is higher than `--max-cost`",
        ),
        (
            ["--min-tokens", "2", "--max-tokens", "1"],
            "`--min-tokens` is higher than `--max-tokens`",
        ),
    ] {
        let error = failure(&get(&world, "latency", &more), 2);
        assert!(error.contains(why), "{error}");
    }
    world.done();
}

/// Otherwise the numbers would look filtered.
#[test]
fn a_metric_without_filters_does_not_know_them() {
    let world = world(0);
    for (metric, _) in answers() {
        let help = help(metric);
        for (flag, value) in [
            ("--trace-id", "tide"),
            ("--metadata", "berth=7"),
            ("--status-code", "446"),
            ("--api-key-id", KEY),
            ("--model", "lighthouse__pilot-large"),
            ("--min-tokens", "1"),
            ("--max-tokens", "2"),
            ("--min-cost", "1"),
            ("--max-cost", "2"),
        ] {
            let is_filtered = FILTERED.contains(&metric);
            assert_eq!(
                help.contains(&format!("{flag} <")),
                is_filtered,
                "{metric} {flag}"
            );
            // One command shows what clap does with a flag that help does not have.
            if metric == "errors" {
                let error = failure(&get(&world, metric, &[flag, value]), 2);
                assert!(error.contains("unexpected argument"), "{error}");
            }
        }
    }
    world.done();
}

#[test]
fn an_exceeded_quota_is_always_a_message() {
    const QUOTA: &str = "a quota was exceeded, so these numbers may be too low";
    for (metric, _) in answers() {
        let mut answer = answer(metric);
        answer["data"]["isQuotaExceeded"] = true.into();
        let run = shown(metric, 200, &answer, &["--output", "json"]);
        assert_eq!(data(&run)["data"]["isQuotaExceeded"], true);
        assert!(
            run.stderr_text().contains(QUOTA),
            "{metric}: {}",
            run.stderr_text()
        );
    }
    let mut answer = answer("cost");
    answer["data"]["isQuotaExceeded"] = true.into();
    for format in ["pretty", "table"] {
        let run = shown("cost", 200, &answer, &["--output", format]);
        assert!(run.stderr_text().contains(QUOTA), "{}", run.stderr_text());
        // A status message, which `--quiet` leaves out. The data still says it.
        let run = shown("cost", 200, &answer, &["--output", format, "--quiet"]);
        assert_eq!(run.stderr_text(), "");
        let shown = run.stdout_text();
        assert!(
            shown.contains("Quota exceeded") && shown.contains("true"),
            "{shown}"
        );
    }
}

#[test]
fn no_data_is_never_zero() {
    let latency = json!({"success": true, "data": {
        "records": [], "total": null, "p50": null, "p90": null, "p99": null, "isQuotaExceeded": false,
    }});
    let run = shown("latency", 200, &latency, &["--output", "json"]);
    assert_eq!(data(&run), latency);
    let run = shown("latency", 200, &latency, &[]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = run.stdout_text();
    assert!(
        !text.contains('0') || !text.replace("p50", "").replace("p90", "").contains('0'),
        "{text}"
    );
    assert_eq!(
        text.lines().filter(|line| line.ends_with(" -")).count(),
        4,
        "{text}"
    );
    // A count that the service leaves out is not there in JSON either.
    let mut requests = answer("requests");
    let fields = requests["data"].as_object_mut().unwrap();
    fields.remove("total_mcp_count");
    let run = shown("requests", 200, &requests, &["--output", "json"]);
    assert_eq!(data(&run)["data"].get("total_mcp_count"), None);
}

/// An answer that lacks what it should have is not filled in.
#[test]
fn an_answer_that_failed_or_lacks_something_shows_nothing() {
    let mut failed = answer("cost");
    failed["success"] = false.into();
    failed["message"] = "s3cret".into();
    let error = failure(&shown("cost", 200, &failed, &["--output", "json"]), 1);
    assert!(
        error.contains("the service says that the request failed"),
        "{error}"
    );
    assert!(!error.contains("s3cret"), "{error}");
    for field in ["records", "total", "isQuotaExceeded"] {
        let mut answer = answer("cost");
        answer["data"].as_object_mut().unwrap().remove(field);
        let error = failure(&shown("cost", 200, &answer, &["--output", "json"]), 1);
        assert!(
            error.contains("a response scm does not understand"),
            "{error}"
        );
    }
}

#[test]
fn a_refusal_says_what_may_be_missing() {
    let mut refused = json!({"success": false, "data": {"message": "s3cret", "errorCode": "AB03"}});
    let (with_code, without) = ("lacks a grant", "may have no access to this workspace");
    for (code, expected, other) in [("AB03", with_code, without), ("AB99", without, with_code)] {
        refused["data"]["errorCode"] = code.into();
        let error = failure(&shown("cost", 403, &refused, &[]), 1);
        assert!(
            error.contains("not allowed to do this (HTTP 403)"),
            "{error}"
        );
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains(other), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
}

/// Nobody knows what is in them. An ordinary word there does not change the rest of the answer, but what looks
/// like a key is hidden wherever it is.
#[test]
fn filter_boundaries_hides_the_keys_in_every_format() {
    let mut answer = answer("filter-boundaries");
    let fields = &mut answer["data"];
    fields["unique_api_keys"] = json!(["quayside", "s3cret-api-0001"]);
    fields["unique_virtual_keys"] = json!(["s3cret-virtual-0002"]);
    fields["unique_prompt_ids"] = json!(["prompt-tide", "s3cret-api-0001"]);
    fields["unique_new_keys"] = json!({"s3cret-new-0003": 4});
    fields["unique_ai_models"][0]["slug"] = "s3cret-model-0004".into();
    answer["note"] = "s3cret-note-0005".into();
    for format in ["json", "pretty", "table"] {
        let run = shown("filter-boundaries", 200, &answer, &["--output", format]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        assert!(!text.contains("s3cret"), "{text}");
        assert!(
            text.contains("quayside") && text.contains("pilot-large"),
            "{text}"
        );
        let message = "API keys, virtual keys and fields that scm does not know are hidden";
        assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
        if format == "json" {
            let shown = data(&run);
            let fields = &shown["data"];
            assert_eq!(
                fields["unique_api_keys"],
                json!(["[redacted]", "[redacted]"])
            );
            assert_eq!(fields["unique_virtual_keys"], json!(["[redacted]"]));
            assert_eq!(fields["unique_environments"], json!(["quayside"]));
            assert_eq!(fields["unique_metadata_keys"], json!(["berth"]));
        }
    }
}
