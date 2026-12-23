//! `scm airs gateway telemetry logs list`.

use std::sync::mpsc;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::telemetry::{END, KEY, SLUG, START, UUID, blocks, days_ago, listed, world};
use crate::{World, data, done, failure, traced};

const WHO: &str = "wren@harbour.example";

fn record(number: u64) -> Value {
    json!({
        "id": format!("record-{number}"), "workspace_slug": SLUG, "ai_model": "pilot-large",
        "ai_org": "lighthouse", "_user": WHO, "total_units": 1200, "cost": 0.375, "cost_unit": "cents",
        "trace_id": format!("tide-{number}"), "is_proxy_call": 0, "created_at": "2126-03-01T04:05:06Z",
        "is_success": 1, "cache_status": "MISS", "retry_success_count": 0, "mode": "single",
        "last_used_option_index": 0, "response_status_code": 446,
        "request_url": "https://models.example/private-path?berth=9", "request_method": "POST",
        "api_key_id": KEY, "license_id": "", "log_store_file_path_format": "v2",
        "metadataKey": ["berth", "skipper"], "metadataValue": ["private-berth", "private-skipper"],
        "prompt_slug": "", "feedback": [],
    })
}

/// What `scm` shows of a record without a flag.
fn hidden(number: u64) -> Value {
    let mut record = record(number);
    record["_user"] = "[hidden]".into();
    record["request_url"] = "[hidden]".into();
    record["metadataValue"] = json!(["[hidden]", "[hidden]"]);
    record
}

fn answer(records: Vec<Value>, total: u64) -> Value {
    json!({"success": true, "data": {
        "records": records, "total": total, "capturedTotal": 7, "isQuotaExceeded": false,
    }})
}

fn records(numbers: std::ops::Range<u64>) -> Vec<Value> {
    numbers.map(record).collect()
}

fn page(world: &World, number: u64, size: u64) -> Expect {
    Expect::get("/ai_gw/v2/logs")
        .header("x-tsg-id", &*world.tenant.tsg_id)
        .query("organisationId", &*world.tenant.tsg_id)
        .query("workspaceSlug", SLUG)
        .query("currentPage", number.to_string())
        .query("pageSize", size.to_string())
}

fn in_window(expect: Expect) -> Expect {
    expect
        .query("timeOfGenerationMin", "2126-03-01T00:00:00+00:00")
        .query("timeOfGenerationMax", "2126-03-04T12:00:00+00:00")
}

#[track_caller]
fn list(world: &World, more: &[&str]) -> Run {
    let mut args = vec!["airs", "gateway", "telemetry", "logs", "list"];
    args.extend(["--workspace", UUID]);
    args.extend(more);
    done(world.runner(&args).run())
}

/// Runs the command for the window of `START` and `END`, and answers with these pages, each of `size`.
#[track_caller]
fn shown(size: u64, pages: &[Value], more: &[&str]) -> Run {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    for (number, answer) in (0..).zip(pages) {
        let page = in_window(page(&world, number, size));
        world.expect(page, 200, answer.clone());
    }
    let run = list(&world, &[&["--start", START, "--end", END], more].concat());
    world.done();
    run
}

/// A window that ends now would be another one for each page if the SDK read the clock.
#[test]
fn all_pages_have_the_window_of_the_first() {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let (sender, times) = mpsc::channel();
    for (number, records) in [(0, records(0..50)), (1, records(50..52))] {
        let (starts, ends) = (sender.clone(), sender.clone());
        let page = page(&world, number, 50)
            .query_where("timeOfGenerationMin", move |time| {
                starts.send(("start", time.to_owned())).is_ok()
            })
            .query_where("timeOfGenerationMax", move |time| {
                ends.send(("end", time.to_owned())).is_ok()
            });
        // Longer than a second, which is what the SDK sends.
        let reply = Reply::json(200, answer(records, 52))
            .after(std::time::Duration::from_millis(1100 * (1 - number)));
        world
            .fixture
            .expect(page.bearer(&world.tenant.access_token), reply);
    }
    let run = list(&world, &["--all", "--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 52);
    world.done();
    let times: Vec<_> = times.try_iter().collect();
    for which in ["start", "end"] {
        let sent: Vec<_> = times.iter().filter(|(name, _)| *name == which).collect();
        assert!(
            sent.len() >= 2 && sent.iter().all(|time| *time == sent[0]),
            "{times:?}"
        );
    }
}

#[test]
fn the_limit_is_a_total() {
    let run = shown(
        3,
        &[answer(records(0..3), 47)],
        &["--limit", "3", "--output", "json"],
    );
    assert_eq!(data(&run), json!([hidden(0), hidden(1), hidden(2)]));
    let more = "showing 3 log records; there may be more, which `--all` shows";
    assert!(run.stderr_text().contains(more), "{}", run.stderr_text());

    // The size of a page stays the same, because it decides where the next one starts.
    let pages = [answer(records(0..50), 90), answer(records(50..90), 90)];
    let run = shown(50, &pages, &["--limit", "51", "--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 51);
    assert!(
        run.stderr_text().contains("showing 51 log records"),
        "{}",
        run.stderr_text()
    );

    // Nothing is asked for, but the workspace has to be there.
    let run = shown(50, &[], &["--limit", "0", "--output", "json"]);
    assert_eq!(data(&run), json!([]));

    let run = shown(50, &[answer(records(0..2), 2)], &["--output", "json"]);
    assert_eq!(data(&run), json!([hidden(0), hidden(1)]));
    assert!(
        !run.stderr_text().contains("there may be more"),
        "{}",
        run.stderr_text()
    );
}

#[test]
fn an_empty_list_is_no_error() {
    let run = shown(50, &[answer(Vec::new(), 0)], &["--output", "json"]);
    assert_eq!(data(&run), json!([]));
    assert_eq!(run.stderr_text(), "");
}

/// A record that is written during the walk moves another one to the next page.
#[test]
fn a_record_that_comes_twice_is_shown_once() {
    let first = answer(records(0..50), 51);
    let run = shown(
        50,
        &[first, answer(records(49..51), 51)],
        &["--all", "--output", "json"],
    );
    let shown = data(&run);
    let ids: Vec<_> = shown.as_array().unwrap().iter().map(|r| &r["id"]).collect();
    let expected: Vec<_> = (0..51).map(|n| json!(format!("record-{n}"))).collect();
    assert_eq!(ids, expected.iter().collect::<Vec<_>>());
}

/// The service may give fewer on each page than it was asked for.
#[test]
fn a_short_page_does_not_end_the_list() {
    let pages = [
        answer(records(0..2), 5),
        answer(records(2..4), 5),
        answer(records(4..5), 5),
    ];
    let run = shown(50, &pages, &["--output", "json"]);
    assert_eq!(data(&run).as_array().unwrap().len(), 5);
}

#[test]
fn a_list_that_does_not_add_up_is_an_error() {
    let cases: [(&[Value], &str); 6] = [
        // A new record took the place of one that was not read yet.
        (
            &[answer(records(0..2), 3), answer(records(1..3), 4)],
            "fewer different items than it announced",
        ),
        (
            &[answer(records(0..2), 5), answer(records(2..4), 4)],
            "became shorter while it was read",
        ),
        (
            &[answer(records(0..2), 3), answer(Vec::new(), 3)],
            "ended the list before its own count",
        ),
        (
            &[answer(records(0..2), 3), answer(records(0..2), 9)],
            "sent the same page twice",
        ),
        (
            &[answer(records(0..3), 2)],
            "sent more log records than it announced",
        ),
        (
            &[answer(records(0..2), 3), answer(records(2..5), 3)],
            "sent more log records than it announced",
        ),
    ];
    for (pages, why) in cases {
        let error = failure(&shown(50, pages, &["--all", "--output", "json"]), 1);
        assert!(error.contains(why), "{why}: {error}");
        assert!(!error.contains("wren"), "{error}");
    }
}

#[test]
fn pretty_and_table_show_what_most_people_need() {
    let row = [
        "Time: 2126-03-01T04:05:06Z",
        "Provider: lighthouse",
        "Model: pilot-large",
        "Status code: 446",
        "Tokens: 1200",
        "Cost (cents): 0.375",
        "Trace ID: tide-0",
    ];
    for format in ["pretty", "table"] {
        let pages = [answer(records(0..1), 1)];
        let run = shown(50, &pages, &["--output", format]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(blocks(format, &run.stdout_text()), [row.to_vec()]);
        let run = shown(50, &pages, &["--output", format, "--show-user"]);
        let user = format!("User: {WHO}");
        assert_eq!(
            blocks(format, &run.stdout_text()),
            [[&row[..], &[&user]].concat()]
        );
    }
}

#[test]
fn what_is_private_is_hidden_and_a_message_says_so() {
    let mut record = record(0);
    record["feedback"] = json!([{"value": 3, "note": "private-note"}]);
    for format in ["json", "pretty", "table"] {
        let pages = [answer(vec![record.clone()], 1)];
        let run = shown(50, &pages, &["--output", format, "--debug"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let (text, messages) = (run.stdout_text(), run.stderr_text());
        for private in ["private-", "wren"] {
            assert!(
                !text.contains(private) && !messages.contains(private),
                "{text}{messages}"
            );
        }
        for said in [
            "`--show-user` shows it",
            "metadata values, request addresses and feedback",
        ] {
            assert!(messages.contains(said), "{messages}");
        }
        if format == "json" {
            let shown = &data(&run)[0];
            assert_eq!(shown["feedback"], json!(["[hidden]"]));
            assert_eq!(shown["metadataKey"], json!(["berth", "skipper"]));
        }
    }
}

#[test]
fn the_user_is_shown_only_if_asked_for() {
    let pages = [answer(records(0..1), 1)];
    let run = shown(50, &pages, &["--output", "json", "--show-user"]);
    let mut expected = hidden(0);
    expected["_user"] = WHO.into();
    assert_eq!(data(&run), json!([expected]));
    assert!(
        !run.stderr_text().contains("--show-user"),
        "{}",
        run.stderr_text()
    );
    // No user is nothing private.
    let mut record = record(0);
    record["_user"] = "".into();
    let run = shown(50, &[answer(vec![record], 1)], &["--output", "json"]);
    assert_eq!(data(&run)[0]["_user"], "");
    assert!(
        !run.stderr_text().contains("--show-user"),
        "{}",
        run.stderr_text()
    );
}

/// They may have a prompt, an answer, a header or a key. A number is none of these.
#[test]
fn a_field_that_scm_does_not_know_is_hidden() {
    let mut record = record(0);
    record["request"] = json!({"body": {"messages": ["private prompt"]}});
    record["portkeyHeaders"] = json!([{"authorization": "s3cret-0001"}]);
    record["api_key"] = "s3cret-key-0002".into();
    // As in a field that is known: it stays there.
    record["served_model"] = "pilot-large".into();
    record["gateway_processing_time"] = 14.into();
    record["is_new"] = true.into();
    record["nothing"] = Value::Null;
    let run = shown(50, &[answer(vec![record], 1)], &["--output", "json"]);
    let shown = data(&run);
    let mut expected = hidden(0);
    expected["request"] = "[redacted]".into();
    expected["portkeyHeaders"] = json!(["[redacted]"]);
    expected["api_key"] = "[redacted]".into();
    expected["served_model"] = "[redacted]".into();
    expected["gateway_processing_time"] = 14.into();
    expected["is_new"] = true.into();
    expected["nothing"] = Value::Null;
    assert_eq!(shown, json!([expected]));
    let message = "texts in fields that scm does not know are hidden";
    assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
}

/// The vendor's documents promise only a text there.
#[test]
fn an_api_key_id_that_is_no_uuid_may_be_the_key() {
    let mut record = record(0);
    record["api_key_id"] = "s3cret-api-0001".into();
    record["license_id"] = "s3cret-license-0002".into();
    record["trace_id"] = "trace of s3cret-api-0001".into();
    let run = shown(50, &[answer(vec![record], 1)], &["--output", "json"]);
    let shown = &data(&run)[0];
    assert_eq!(shown["api_key_id"], "[redacted]");
    assert_eq!(shown["license_id"], "[redacted]");
    assert_eq!(shown["trace_id"], "trace of [redacted]");
    let message = "an API key ID or license ID that is no UUID is hidden";
    assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
}

#[test]
fn both_filters_are_passed_on() {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let page = in_window(page(&world, 0, 50))
        .query("traceId", "tide & moon")
        .query("statusCode", "446");
    world.expect(page, 200, answer(records(0..1), 1));
    let args = [
        "--start",
        START,
        "--end",
        END,
        "--trace-id",
        "tide & moon",
        "--status-code",
        "446",
        "--output",
        "json",
        "--debug",
    ];
    assert_eq!(data(&list(&world, &args)), json!([hidden(0)]));
    let trace = traced(&world);
    assert!(!trace.contains("tide") && !trace.contains(WHO), "{trace}");
    world.done();
}

/// The service would ignore them, and the list would look filtered.
#[test]
fn it_does_not_know_the_filters_of_the_metrics() {
    let world = world(0);
    for (flag, value) in [
        ("--metadata", "berth=7"),
        ("--api-key-id", KEY),
        ("--model", "lighthouse__pilot-large"),
        ("--min-tokens", "1"),
        ("--max-tokens", "2"),
        ("--min-cost", "1"),
        ("--max-cost", "2"),
        ("--offset", "1"),
    ] {
        let error = failure(&list(&world, &[flag, value]), 2);
        assert!(error.contains("unexpected argument"), "{flag}: {error}");
    }
    world.done();
}

#[test]
fn a_wrong_argument_is_refused_before_any_request() {
    let world = world(0);
    let long = "s3cret".repeat(700);
    let [two_years, long_ago] = [730, 3000].map(days_ago);
    for (more, why) in [
        (&["--trace-id", " "][..], "--trace-id"),
        (&["--trace-id", "s3cret\n"], "--trace-id"),
        (&["--trace-id", &long], "--trace-id"),
        (&["--status-code", "4xx"], "--status-code"),
        // The service takes one here.
        (
            &["--status-code", "200", "--status-code", "446"],
            "--status-code",
        ),
        (&["--all", "--limit", "3"], "cannot be used with"),
        (
            &["--start", END, "--end", START],
            "`--start` is later than `--end`",
        ),
        (
            &["--days", "3", "--start", START],
            "cannot be used with the other arguments",
        ),
        (&["--days", "366"], "nobody knows whether"),
        (&["--start", &two_years], "nobody knows whether"),
        (&["--days", "1", "--end", &long_ago], "nobody knows whether"),
    ] {
        let error = failure(&list(&world, more), 2);
        assert!(error.contains(why), "{more:?}: {error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    let args = ["airs", "gateway", "telemetry", "logs", "list"];
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(
        error.contains("`--workspace <WORKSPACE>` is required"),
        "{error}"
    );
    world.done();
}

/// No call of this plane gives one record.
#[test]
fn there_is_no_get() {
    let world = world(0);
    let args = ["airs", "gateway", "telemetry", "logs", "get", "record-1"];
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(
        error.contains("unknown command") && error.contains("telemetry logs"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_exceeded_quota_on_any_page_is_a_message() {
    for exceeded in [0, 1] {
        let mut pages = [answer(records(0..2), 3), answer(records(2..3), 3)];
        pages[exceeded]["data"]["isQuotaExceeded"] = true.into();
        let run = shown(50, &pages, &["--output", "json"]);
        assert_eq!(data(&run).as_array().unwrap().len(), 3);
        let message = "a quota was exceeded, so records may be missing";
        assert!(run.stderr_text().contains(message), "{}", run.stderr_text());
    }
}

#[test]
fn an_answer_that_failed_on_a_later_page_shows_nothing() {
    let mut failed = answer(records(2..3), 3);
    failed["success"] = false.into();
    failed["message"] = "s3cret".into();
    let pages = [answer(records(0..2), 3), failed];
    let error = failure(&shown(50, &pages, &["--output", "json"]), 1);
    assert!(
        error.contains("the service says that the request failed"),
        "{error}"
    );
    assert!(!error.contains("s3cret"), "{error}");

    let mut answer = answer(records(0..2), 2);
    answer["data"].as_object_mut().unwrap().remove("total");
    let error = failure(&shown(50, &[answer], &["--output", "json"]), 1);
    assert!(
        error.contains("a response scm does not understand"),
        "{error}"
    );
}

#[test]
fn a_refusal_says_what_may_be_missing() {
    let world = world(1);
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, listed());
    let page = in_window(page(&world, 0, 50)).bearer(&world.tenant.access_token);
    // The header says that it is no use to sign in again.
    let reply = Reply::json(403, json!({"success": false})).header("x-opa-decision", "false");
    world.fixture.expect(page, reply);
    let error = failure(&list(&world, &["--start", START, "--end", END]), 1);
    assert!(
        error.contains("may have no access to this workspace"),
        "{error}"
    );
    world.done();
}

#[test]
fn help_says_what_is_hidden_and_what_a_cost_is() {
    let world = world(0);
    let args = ["airs", "gateway", "telemetry", "logs", "list", "--help"];
    let run = done(world.runner(&args).run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = run.stdout_text();
    for said in ["cents", "private", "last 365 days", "[default: 7]"] {
        assert!(help.contains(said), "{said}\n{help}");
    }
    world.done();
}
