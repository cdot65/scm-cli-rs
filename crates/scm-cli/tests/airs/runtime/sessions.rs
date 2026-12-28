//! `scm airs runtime sessions`: what was scanned in a session. Prompts, responses and who sent them are
//! private.

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::PathBuf;
use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};
use super::applications::{listed as applications_listed, refuses, row as application_row, world};

const SESSIONS: &str = "/aisec/v1/mgmt/dashboard/v2/sessions";
const CONTENT: &str = "/aisec/v1/mgmt/reports/scancontent";

const PROMPT: &str = "Where does the night ferry moor?";
const ANSWER: &str = "At the third pier.";
const USER: &str = "deckhand-ines";
const ADDRESS: &str = "203.0.113.77";
const PRIVATE: [&str; 4] = [PROMPT, ANSWER, USER, ADDRESS];

/// Runs `scm airs runtime sessions <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs runtime sessions {words}");
    let args: Vec<&str> = words.split(' ').collect();
    done(world.runner(&args).run())
}

fn windowed(world: &World, path: &str, days: &str) -> Expect {
    let unit = if days == "1" { "day" } else { "days" };
    Expect::get(format!("{SESSIONS}/{path}"))
        .query("time_interval", days)
        .query("time_unit", unit)
        .header("x-tsg-id", &world.tenant.tsg_id)
}

fn page(world: &World, days: &str, offset: &str, limit: &str) -> Expect {
    windowed(world, "sessionsoverview", days)
        .query("offset", offset)
        .query("limit", limit)
}

/// A session in the list, with a field that neither `scm` nor the SDK knows.
fn row(id: &str, app: &str, name: &str) -> Value {
    json!({
        "session_id": id, "application_id": app, "application_name": name,
        "last_session_activity": "2026-12-04T05:06:07Z", "violation_status": "violating",
        "violation_breakdown": {"critical": 1, "low": 4, "total": 5},
        "detection_type_violation_breakdown": [], "tide": "low",
    })
}

/// The service lists these on one page, as often as it is asked, when `scm` looks for a session.
fn known(world: &World, times: usize, rows: &[Value]) {
    let answer = json!({"items": rows, "pagination": {"total_items": rows.len()}});
    world.expect(page(world, "60", "0", "100").times(times), 200, answer);
}

fn of_session(world: &World, path: &str, days: &str) -> Expect {
    windowed(world, path, days)
        .query("session_id", "voyage-9")
        .query("app_id", "p-1")
        .query("app_name", "ferry")
}

fn scan(id: &str, sub_request: u32) -> Value {
    json!({
        "application_id": "p-1", "application_name": "ferry", "session_id": "voyage-9",
        "scan_id": id, "scan_sub_req_id": sub_request, "status": "completed",
        "start_time": "2026-12-04T05:06:07Z", "profile_name": "strict", "kind": ["prompt"],
        "detection_type_violation_breakdown": [], "violation_breakdown": {"total": 3},
    })
}

fn session(scans: &[Value], total: Value) -> Value {
    json!({
        "id": "voyage-9", "application": {"id": "p-1", "name": "ferry"}, "session_actions": scans,
        "pagination": total, "cloud": "harbour", "source": "gateway", "tide": "low",
        "start_time": "2026-12-04T05:00:00Z", "violation_status": "violating",
    })
}

fn transaction_of(world: &World, scan: &str, sub_request: &str, days: &str) -> Expect {
    of_session(world, "sessiontransaction", days)
        .query("scan_id", scan)
        .query("scan_sub_req_id", sub_request)
}

fn transaction(id: &str, sub_request: u32) -> Value {
    let mut answer = scan(id, sub_request);
    answer["attributes"] = json!({
        "environment": "dock", "model_name": "lantern-2", "user_id": USER, "user_ip": ADDRESS,
    });
    answer["detection_type_violation_breakdown"] =
        json!([{"detection_type": "url_filter", "violation_breakdown": {"high": 2, "total": 2}}]);
    answer["tokens"] = json!(48);
    answer
}

fn content_of(world: &World, scan: &str, sub_request: &str) -> Expect {
    Expect::get(CONTENT)
        .query("scan_id", scan)
        .query("scan_sub_req_id", sub_request)
        .header("x-tsg-id", &world.tenant.tsg_id)
}

fn content(contents: Value) -> Value {
    json!({
        "report_id": "report-5", "scan_id": "scan-7", "sub_scan_req_id": 0,
        "transaction_id": "t-3", "scan_contents": contents,
    })
}

fn both() -> Value {
    content(json!({"prompt": PROMPT, "response": ANSWER}))
}

const ONE_SCAN: &str = "--scan-id scan-7 --scan-sub-req-id 0";

fn file(world: &World) -> PathBuf {
    world.sandbox.home().join("kept.json")
}

/// The words of a text, however they are laid out.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[track_caller]
fn shows_none(text: &str, private: &[&str]) {
    for private in private {
        assert!(!text.contains(private), "{text}");
    }
}

#[test]
fn a_list_goes_on_after_a_short_page_and_keeps_its_window() {
    for (flag, days) in [("", "1"), (" --days 7", "7"), (" --days 45", "45")] {
        let world = world(1);
        let rows = ["voyage-1", "voyage-2", "voyage-3"].map(|id| row(id, "p-1", "ferry"));
        let total = json!({"total_items": 3, "limit": 100});
        let first = json!({"items": rows[..1], "pagination": total});
        world.expect(page(&world, days, "0", "100"), 200, first);
        let second = json!({"items": rows[1..], "pagination": total});
        world.expect(page(&world, days, "1", "100"), 200, second);
        let all = data(&run(&world, &format!("list --all --output json{flag}")));
        assert_eq!(all, json!(rows));
        for request in world.fixture.requests() {
            let headers = request.header_names();
            assert!(!headers.iter().any(|name| name == "x-workspace-id"));
        }
        world.done();
    }
}

/// Then only an empty page is the end.
#[test]
fn a_list_without_a_total_is_read_until_a_page_is_empty() {
    let world = world(1);
    let rows = [
        row("voyage-1", "p-1", "ferry"),
        row("voyage-1", "p-2", "ferry"),
    ];
    for (offset, items) in [("0", &rows[..1]), ("1", &rows[1..]), ("2", &[])] {
        let answer = json!({"items": items, "pagination": {}});
        world.expect(page(&world, "1", offset, "100"), 200, answer);
    }
    // One session ID with two applications is two sessions.
    assert_eq!(data(&run(&world, "list --all --output json")), json!(rows));
    world.done();
}

#[test]
fn people_see_what_a_session_is_about() {
    let world = world(1);
    let answer =
        json!({"items": [row("voyage-9", "p-1", "ferry")], "pagination": {"total_items": 1}});
    world.expect(page(&world, "1", "0", "100"), 200, answer);
    let shown = run(&world, "list --output table");
    let table = shown.stdout_text();
    for text in ["voyage-9", "ferry", "p-1", "2026-12-04", "violating", "5"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

/// The service wants the application too, and sends the scans in pages that can be short.
#[test]
fn a_session_is_shown_with_all_its_scans() {
    let scans = [scan("scan-7", 0), scan("scan-7", 1), scan("scan-8", 0)];
    for (flag, days) in [("", "60"), (" --days 3", "3")] {
        for total in [json!({"total_items": 3}), json!({"skip": 0})] {
            let world = world(1);
            known(
                &world,
                1,
                &[
                    row("voyage-8", "p-1", "ferry"),
                    row("voyage-9", "p-1", "ferry"),
                ],
            );
            let mut pages = vec![("0", &scans[..1]), ("1", &scans[1..])];
            if total.get("total_items").is_none() {
                pages.push(("3", &[]));
            }
            for (offset, scans) in pages {
                let request = of_session(&world, "session", days)
                    .query("offset", offset)
                    .query("limit", "100");
                world.expect(request, 200, session(scans, total.clone()));
            }
            let mut whole = session(&scans, Value::Null);
            // It was that of one page.
            whole.as_object_mut().unwrap().remove("pagination");
            let shown = data(&run(&world, &format!("get voyage-9 --output json{flag}")));
            assert_eq!(shown, whole);
            world.done();
        }
    }
}

#[test]
fn people_see_a_row_for_each_scan_and_a_sub_request_of_0() {
    let world = world(1);
    known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
    let request = of_session(&world, "session", "60")
        .query("offset", "0")
        .query("limit", "100");
    let answer = session(
        &[scan("scan-7", 0), scan("scan-7", 1)],
        json!({"total_items": 2}),
    );
    world.expect(request, 200, answer);
    let shown = run(&world, "get voyage-9 --output table");
    assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
    let text = shown.stdout_text();
    assert!(text.contains("harbour"), "{text}");
    assert!(words(&text).contains("scan-7 0 completed"), "{text}");
    assert!(words(&text).contains("scan-7 1 completed"), "{text}");
    world.done();
}

#[test]
fn a_session_that_lacks_a_scan_is_an_error() {
    let world = world(1);
    known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
    for (offset, scans) in [("0", vec![scan("scan-7", 0)]), ("1", vec![])] {
        let request = of_session(&world, "session", "60")
            .query("offset", offset)
            .query("limit", "100");
        world.expect(request, 200, session(&scans, json!({"total_items": 2})));
    }
    let error = failure(&run(&world, "get voyage-9"), 1);
    assert!(error.contains("cannot be read to its end"), "{error}");
    world.done();
}

/// The session is found in 60 days, but its scans are only those of `--days`.
#[test]
fn a_session_without_scans_in_the_window_says_so() {
    for (flag, days, window) in [
        ("", "60", "60 days"),
        (" --days 3", "3", "3 days"),
        (" --days 1", "1", "1 day"),
    ] {
        for output in ["pretty", "table", "json"] {
            let world = world(1);
            known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
            let request = of_session(&world, "session", days)
                .query("offset", "0")
                .query("limit", "100");
            world.expect(request, 200, session(&[], json!({"total_items": 0})));
            let shown = run(&world, &format!("get voyage-9 --output {output}{flag}"));
            assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
            assert!(shown.stdout_text().contains("voyage-9"));
            let status = shown.stderr_text();
            assert!(
                status.contains(&format!("no scans of this session in the last {window};"))
                    && status.contains("`--days`"),
                "{status}"
            );
            world.done();
        }
    }
}

/// Nothing says which name is meant, so `scm` does not guess.
#[test]
fn an_application_with_two_names_is_an_error_that_says_what_there_are_two_of() {
    let world = world(2);
    let rows = ["ferry", "ferry-old"].map(|name| row("voyage-9", "p-1", name));
    known(&world, 1, &rows);
    let error = failure(&run(&world, "get voyage-9"), 1);
    assert!(
        error.contains("more than one session has that ID, 2 in all"),
        "{error}"
    );
    let rows = ["ferry", "ferry-old"].map(|name| application_row("p-1", name));
    applications_listed(&world, "60", 1, &rows);
    let error = failure(&run(&world, "get voyage-9 --app-id p-1"), 1);
    for text in [
        "more than one application has that ID, 2 in all",
        "name ferry; name ferry-old",
    ] {
        assert!(error.contains(text), "{error}");
    }
    let help = words(&run(&world, "get --help").stdout_text());
    assert!(
        help.contains("listed under two names of one application cannot be shown"),
        "{help}"
    );
    world.done();
}

/// No list of sessions is read then, which may be long or not go back far enough.
#[test]
fn the_application_can_be_given_by_its_id() {
    let world = world(3);
    let rows = [
        application_row("p-2", "p-1"),
        application_row("p-1", "ferry"),
    ];
    applications_listed(&world, "60", 3, &rows);
    let request = of_session(&world, "session", "90")
        .query("offset", "0")
        .query("limit", "100");
    world.expect(
        request,
        200,
        session(&[scan("scan-7", 0)], json!({"total_items": 1})),
    );
    let shown = run(&world, "get voyage-9 --app-id p-1 --days 90 --output json");
    assert_eq!(data(&shown)["id"], "voyage-9");
    let request = transaction_of(&world, "scan-7", "0", "60");
    world.expect(request, 200, transaction("scan-7", 0));
    let words = format!("transaction voyage-9 --app-id p-1 {ONE_SCAN} --output json");
    assert_eq!(data(&run(&world, &words))["scan_id"], "scan-7");
    // A name is none.
    let error = failure(&run(&world, "get voyage-9 --app-id ferry"), 1);
    assert!(
        error.contains(
            "there is no application with that ID; an ID finds only those of the last 60 days"
        ),
        "{error}"
    );
    world.done();
}

#[test]
fn an_unknown_or_ambiguous_session_is_an_error_before_anything_is_asked_about_it() {
    let world = world(4);
    let rows = [
        row("voyage-9", "p-1", "ferry"),
        row("voyage-9", "p-2", "crane"),
    ];
    known(&world, 4, &rows);
    for verb in ["get", "transaction"] {
        let more = if verb == "get" {
            ""
        } else {
            " --scan-id scan-7 --scan-sub-req-id 0"
        };
        let error = failure(&run(&world, &format!("{verb} voyage-9{more}")), 1);
        for text in [
            "more than one session has that ID, 2 in all",
            "p-1",
            "ferry",
            "p-2",
            "crane",
        ] {
            assert!(error.contains(text), "{error}");
        }
        let error = failure(&run(&world, &format!("{verb} s3cret{more}")), 1);
        assert!(
            error.contains(
                "there is no session with that ID; an ID finds only those of the last 60 days"
            ),
            "{error}"
        );
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn an_answer_about_something_else_is_an_error() {
    let change = |mut answer: Value, pointer: &str, value: Value| {
        *answer.pointer_mut(pointer).unwrap() = value;
        answer
    };
    for (pointer, value) in [
        ("/id", json!("voyage-8")),
        ("/application/id", json!("p-2")),
        ("/application/name", json!("crane")),
    ] {
        let world = world(1);
        known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
        let request = of_session(&world, "session", "60")
            .query("offset", "0")
            .query("limit", "100");
        let answer = session(&[], json!({"total_items": 0}));
        world.expect(request, 200, change(answer, pointer, value));
        let error = failure(&run(&world, "get voyage-9"), 1);
        assert!(
            error.contains("another session than the one asked for"),
            "{error}"
        );
        world.done();
    }
    // The first page is right.
    let total = json!({"total_items": 2});
    let second = session(&[scan("scan-8", 0)], total.clone());
    for (pointer, value) in [
        ("/id", json!("voyage-8")),
        ("/session_actions/0/session_id", json!("voyage-8")),
        ("/session_actions/0/application_id", json!("p-2")),
    ] {
        let world = world(1);
        known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
        let first = session(&[scan("scan-7", 0)], total.clone());
        for (offset, answer) in [("0", first), ("1", change(second.clone(), pointer, value))] {
            let request = of_session(&world, "session", "60")
                .query("offset", offset)
                .query("limit", "100");
            world.expect(request, 200, answer);
        }
        let error = failure(&run(&world, "get voyage-9"), 1);
        assert!(
            error.contains("another session than the one asked for"),
            "{error}"
        );
        world.done();
    }
    for (pointer, value) in [
        ("/session_id", json!("voyage-8")),
        ("/application_id", json!("p-2")),
        ("/application_name", json!("crane")),
        ("/scan_id", json!("scan-8")),
        ("/scan_sub_req_id", json!(1)),
    ] {
        let world = world(1);
        known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
        let answer = change(transaction("scan-7", 0), pointer, value);
        world.expect(transaction_of(&world, "scan-7", "0", "60"), 200, answer);
        let error = failure(&run(&world, &format!("transaction voyage-9 {ONE_SCAN}")), 1);
        assert!(
            error.contains("another scan than the one asked for"),
            "{error}"
        );
        shows_none(&error, &PRIVATE);
        world.done();
    }
    for (pointer, value) in [
        ("/scan_id", json!("scan-8")),
        ("/sub_scan_req_id", json!(1)),
    ] {
        let world = world(1);
        let answer = change(both(), pointer, value);
        world.expect(content_of(&world, "scan-7", "0"), 200, answer);
        let error = failure(
            &run(&world, &format!("content {ONE_SCAN} --show-content")),
            1,
        );
        assert!(
            error.contains("another scan than the one asked for"),
            "{error}"
        );
        shows_none(&error, &PRIVATE);
        world.done();
    }
}

/// That there is one is no secret.
#[test]
fn who_sent_a_prompt_is_shown_only_when_asked() {
    for output in ["pretty", "table", "json"] {
        let world = world(2);
        known(&world, 2, &[row("voyage-9", "p-1", "ferry")]);
        let request = transaction_of(&world, "scan-7", "0", "14");
        world.expect(request.times(2), 200, transaction("scan-7", 0));
        let words = format!("transaction voyage-9 {ONE_SCAN} --days 14 --output {output}");
        let hidden = run(&world, &words);
        assert_eq!(hidden.code(), Some(0), "{}", hidden.stderr_text());
        let text = hidden.stdout_text();
        shows_none(&text, &PRIVATE);
        assert!(
            text.contains("[hidden]") && text.contains("lantern-2"),
            "{text}"
        );
        assert!(text.contains("url_filter") && text.contains("48"), "{text}");
        assert!(hidden.stderr_text().contains("`--show-user` shows"));

        let shown = run(&world, &format!("{words} --show-user"));
        let text = shown.stdout_text();
        assert!(text.contains(USER) && text.contains(ADDRESS), "{text}");
        assert_eq!(shown.stderr_text(), "");
        if output == "json" {
            assert_eq!(data(&shown), transaction("scan-7", 0));
        }
        world.done();
    }
}

#[test]
fn a_transaction_without_a_user_says_so() {
    let world = world(1);
    known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
    let mut answer = transaction("scan-7", 2);
    answer["attributes"] = json!({"user_id": null});
    world.expect(
        transaction_of(&world, "scan-7", "2", "60"),
        200,
        answer.clone(),
    );
    let words = "transaction voyage-9 --scan-id scan-7 --scan-sub-req-id 2 --output json";
    let shown = run(&world, words);
    assert_eq!(data(&shown), answer);
    assert_eq!(shown.stderr_text(), "");
    world.done();
}

/// A real tenant had null for the latency of a scan with a finding.
#[test]
fn a_null_in_a_transaction_is_no_failure() {
    let world = world(1);
    known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
    let mut answer = transaction("scan-7", 0);
    answer["ai_traffic_latency_ms"] = Value::Null;
    let request = || transaction_of(&world, "scan-7", "0", "60");
    world.expect(request().times(2), 200, answer.clone());
    let shown = run(
        &world,
        &format!("transaction voyage-9 {ONE_SCAN} --output json --show-user"),
    );
    assert_eq!(data(&shown), answer);
    world.done();
}

#[test]
fn a_number_that_cannot_be_is_an_error_with_a_null_and_without() {
    for latency in [json!(12.5), Value::Null] {
        let world = world(1);
        known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
        let mut answer = transaction("scan-7", 0);
        answer["ai_traffic_latency_ms"] = latency;
        answer["tokens"] = json!(-5);
        let request = transaction_of(&world, "scan-7", "0", "60");
        world.expect(request.times(2), 200, answer);
        let error = failure(&run(&world, &format!("transaction voyage-9 {ONE_SCAN}")), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

/// Without them, it would look as if nothing was found.
#[test]
fn a_transaction_without_its_findings_is_an_error() {
    let world = world(1);
    known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
    let mut answer = transaction("scan-7", 0);
    answer["ai_traffic_latency_ms"] = Value::Null;
    answer["detection_type_violation_breakdown"] = Value::Null;
    let request = transaction_of(&world, "scan-7", "0", "60");
    world.expect(request.times(2), 200, answer);
    let error = failure(&run(&world, &format!("transaction voyage-9 {ONE_SCAN}")), 1);
    assert!(error.contains("does not understand"), "{error}");
    shows_none(&error, &PRIVATE);
    world.done();
}

/// The service may one day say more than it does now.
#[test]
fn private_data_in_an_unexpected_place_is_hidden() {
    let world = world(4);
    let mut listed = row("voyage-9", "p-1", "ferry");
    listed["user_id"] = json!(USER);
    let answer = json!({"items": [listed], "pagination": {"total_items": 1}});
    world.expect(page(&world, "1", "0", "100"), 200, answer);
    known(&world, 2, &[listed]);
    let mut one = scan("scan-7", 0);
    one["prompt"] = json!(PROMPT);
    let mut answer = session(&[one], json!({"total_items": 1}));
    answer["seen"] = json!({"user_ip": ADDRESS, "response": {"text": ANSWER}});
    let request = of_session(&world, "session", "60")
        .query("offset", "0")
        .query("limit", "100");
    world.expect(request, 200, answer);
    let mut answer = transaction("scan-7", 0);
    answer["scan_contents"] = json!({"prompt": PROMPT});
    world.expect(transaction_of(&world, "scan-7", "0", "60"), 200, answer);
    let answer = json!({
        "bucket_size_seconds": 3600, "buckets": [], "last": {"user_id": USER, "prompt": PROMPT},
    });
    world.expect(windowed(&world, "sessionschart", "1"), 200, answer);
    let transaction = format!("transaction voyage-9 {ONE_SCAN} --show-user");
    for (words, private) in [
        ("list", &PRIVATE[..]),
        ("get voyage-9", &PRIVATE),
        ("chart", &PRIVATE),
        // Only the user was asked for.
        (&transaction, &PRIVATE[..2]),
    ] {
        let shown = run(&world, &format!("{words} --output json"));
        assert!(data(&shown).to_string().contains("[hidden]"));
        shows_none(&shown.stdout_text(), private);
    }
    world.done();
}

#[test]
fn content_only_says_how_much_there_is() {
    let world = world(3);
    let mut answer = both();
    answer["scan_contents"]["tool_event"] = json!({"input": PROMPT});
    answer["note"] = json!(ANSWER);
    world.expect(content_of(&world, "scan-7", "0").times(3), 200, answer);
    for output in ["pretty", "table", "json"] {
        let shown = run(&world, &format!("content {ONE_SCAN} --output {output}"));
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        let text = shown.stdout_text();
        shows_none(&text, &PRIVATE);
        assert!(text.contains("report-5") && text.contains("32"), "{text}");
        let status = shown.stderr_text();
        shows_none(&status, &PRIVATE);
        assert!(
            status.contains("`--show-content`") && status.contains("`--to-file`"),
            "{status}"
        );
        let other = words(&text).contains("Other characters");
        assert_eq!(other, output == "pretty" || output == "table", "{text}");
        if output == "json" {
            let expected = json!({
                "report_id": "report-5", "scan_id": "scan-7", "sub_scan_req_id": 0,
                "transaction_id": "t-3",
                "characters": {"prompt": 32, "response": 18, "other": 44},
            });
            assert_eq!(data(&shown), expected);
        }
    }
    world.done();
}

/// Nothing is not the same as an empty text.
#[test]
fn content_that_is_missing_is_not_empty() {
    for (contents, sizes, any) in [
        (
            json!(null),
            json!({"prompt": null, "response": null}),
            false,
        ),
        (json!({}), json!({"prompt": null, "response": null}), false),
        (
            json!({"response": null}),
            json!({"prompt": null, "response": null}),
            false,
        ),
        (
            json!({"prompt": ""}),
            json!({"prompt": 0, "response": null}),
            true,
        ),
    ] {
        let world = world(2);
        let request = content_of(&world, "scan-7", "0");
        world.expect(request.times(2), 200, content(contents));
        let shown = run(&world, &format!("content {ONE_SCAN} --output json"));
        assert_eq!(data(&shown)["characters"], sizes);
        let none = shown
            .stderr_text()
            .contains("the service has no content for this scan");
        assert_eq!(none, !any, "{}", shown.stderr_text());

        let to = file(&world);
        let kept = run(
            &world,
            &format!("content {ONE_SCAN} --to-file {}", to.display()),
        );
        assert_eq!(kept.code(), Some(i32::from(!any)), "{}", kept.stderr_text());
        assert_eq!(to.exists(), any);
        world.done();
    }
}

#[test]
fn content_is_shown_when_asked() {
    let world = world(3);
    let request = content_of(&world, "scan-7", "0");
    world.expect(request.times(3), 200, both());
    for output in ["pretty", "table", "json"] {
        let words = format!("content {ONE_SCAN} --show-content --output {output}");
        let shown = run(&world, &words);
        let text = shown.stdout_text();
        assert!(text.contains(PROMPT) && text.contains(ANSWER), "{text}");
        assert_eq!(shown.stderr_text(), "");
        if output == "json" {
            let mut expected = both();
            expected["characters"] = json!({"prompt": 32, "response": 18});
            assert_eq!(data(&shown), expected);
        }
    }
    world.done();
}

/// Nobody knows yet what else there can be, so `pretty` and `table` only say that there is more.
#[test]
fn other_content_is_counted_and_shown_only_in_json() {
    let world = world(3);
    let answer = content(json!({"tool_event": {"input": PROMPT}, "api_key": "s3cret-harbour"}));
    let request = content_of(&world, "scan-7", "0");
    world.expect(request.times(3), 200, answer);
    for output in ["pretty", "table", "json"] {
        let line = format!("content {ONE_SCAN} --show-content --output {output}");
        let shown = run(&world, &line);
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        let (text, status) = (shown.stdout_text(), shown.stderr_text());
        // A field with the name of a secret is hidden all the same.
        shows_none(&text, &["s3cret-harbour"]);
        shows_none(&status, &[PROMPT, "s3cret-harbour"]);
        if output == "json" {
            assert_eq!(data(&shown)["scan_contents"]["tool_event"]["input"], PROMPT);
            assert_eq!(status, "");
        } else {
            assert!(words(&text).contains("Other characters"), "{text}");
            for flag in ["`--output json`", "`--to-file`"] {
                assert!(status.contains(flag), "{status}");
            }
        }
    }
    world.done();
}

/// A scan is hostile input. The file is for a program, or for somebody who knows what is in it.
#[test]
fn a_text_cannot_control_the_terminal_and_is_whole_in_a_file() {
    let hostile = "a\u{1b}[2J\u{1b}]0;owned\u{7}\r\nb\u{9b}31m\u{7f}\u{202e}c\u{e0041}";
    let long = format!("{hostile}{}", "x".repeat(5_000));
    let world = world(6);
    let answer = content(json!({"prompt": long, "response": hostile}));
    let request = content_of(&world, "scan-7", "0");
    world.expect(request.times(4), 200, answer.clone());
    let safe = |c: char| c == '\n' || !(c.is_control() || "\u{202e}\u{e0041}".contains(c));
    for output in ["pretty", "table"] {
        let words = format!("content {ONE_SCAN} --show-content --output {output}");
        let shown = run(&world, &words);
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        let text = shown.stdout_text();
        assert!(text.chars().all(safe), "{text}");
        assert!(text.contains(r"a\u{1b}[2J"), "{text}");
        // The whole of it would push everything else off the screen.
        assert!(!text.contains(&"x".repeat(2_001)), "{text}");
        assert!(text.contains("more characters]"), "{text}");
        assert!(text.contains(&long.chars().count().to_string()), "{text}");
        assert!(
            shown.stderr_text().contains("`--to-file`"),
            "{}",
            shown.stderr_text()
        );
    }
    let words = format!("content {ONE_SCAN} --show-content --output json");
    let shown = run(&world, &words);
    assert!(
        shown.stdout_text().chars().all(safe),
        "{}",
        shown.stdout_text()
    );
    assert_eq!(data(&shown)["scan_contents"], answer["scan_contents"]);

    let to = file(&world);
    let kept = run(
        &world,
        &format!("content {ONE_SCAN} --to-file {}", to.display()),
    );
    assert_eq!(kept.code(), Some(0), "{}", kept.stderr_text());
    let written: Value = serde_json::from_slice(&fs::read(&to).unwrap()).unwrap();
    assert_eq!(written, answer);

    // The names in a list come from a scan too.
    let named = row("voyage-9", "p-1", &long);
    let answer = json!({"items": [named], "pagination": {"total_items": 1}});
    world.expect(page(&world, "1", "0", "100"), 200, answer);
    let shown = run(&world, "list");
    let text = shown.stdout_text();
    assert!(
        text.chars().all(safe) && !text.contains(&"x".repeat(2_001)),
        "{text}"
    );
    known(
        &world,
        1,
        &[row("voyage-9", "p-1", &long), row("voyage-9", "p-2", &long)],
    );
    let error = failure(&run(&world, "get voyage-9"), 1);
    assert!(error.chars().all(safe) && error.len() < 5_000, "{error}");
    world.done();
}

#[test]
fn a_file_with_content_is_new_and_closed_to_others() {
    let world = world(1);
    world.expect(content_of(&world, "scan-7", "0"), 200, both());
    let to = file(&world);
    let words = format!("content {ONE_SCAN} --to-file {}", to.display());
    let kept = run(&world, &words);
    assert_eq!(kept.code(), Some(0), "{}", kept.stderr_text());
    assert_eq!(kept.stdout_text(), "");
    let status = kept.stderr_text();
    shows_none(&status, &PRIVATE);
    assert!(status.contains(&to.display().to_string()), "{status}");
    assert_eq!(fs::metadata(&to).unwrap().mode() & 0o7777, 0o600);
    let written: Value = serde_json::from_slice(&fs::read(&to).unwrap()).unwrap();
    assert_eq!(written, both());

    // No request is made for a file that cannot be: the world expects no other.
    let link = world.sandbox.home().join("link.json");
    let elsewhere = world.sandbox.home().join("elsewhere");
    symlink(&elsewhere, &link).unwrap();
    for path in [to, link, world.sandbox.home().join("none/kept.json")] {
        let words = format!("content {ONE_SCAN} --to-file {}", path.display());
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains("cannot write the file that `--to-file` names"),
            "{error}"
        );
    }
    assert!(!elsewhere.exists());
    let error = failure(&run(&world, &format!("content {ONE_SCAN} --to-file -")), 2);
    assert!(error.contains("`--to-file` needs a file"), "{error}");
    world.done();
}

#[test]
fn a_file_is_made_before_the_request_and_removed_if_that_fails() {
    let world = world(2);
    let to = file(&world);
    let words = format!(
        "airs runtime sessions content {ONE_SCAN} --to-file {}",
        to.display()
    );
    let args: Vec<&str> = words.split(' ').collect();
    let refusal = json!({"message": PROMPT});
    world.expect(content_of(&world, "scan-7", "0"), 422, refusal);
    failure(&done(world.runner(&args).run()), 1);
    assert!(!to.exists());

    let bearer = &world.tenant.access_token;
    let request = content_of(&world, "scan-7", "0").bearer(bearer);
    world.fixture.expect(request, Reply::stall());
    let running = done(world.runner(&args).start());
    done(world.fixture.wait_for_requests(4, Duration::from_secs(20)));
    assert_eq!(fs::metadata(&to).unwrap().mode() & 0o7777, 0o600);
    done(running.signal(Signal::Interrupt));
    assert_eq!(done(running.finish()).code(), Some(130));
    assert!(!to.exists());
    world.done();
}

#[test]
fn nothing_private_is_in_an_error_a_status_or_the_debug_trace() {
    let transaction_words = format!("transaction voyage-9 {ONE_SCAN}");
    let content_words = format!("content {ONE_SCAN}");
    let broken =
        json!({"scan_id": PROMPT, "attributes": USER, "scan_contents": ANSWER, "id": ADDRESS});
    let refusal =
        json!({"error": {"message": PROMPT}, "message": format!("{ANSWER} {USER} {ADDRESS}")});
    for (status, times, transaction_answer, content_answer) in [
        (200, 1, transaction("scan-7", 0), both()),
        // `scm` asks for an answer that it cannot read once more.
        (200, 2, broken.clone(), broken.clone()),
        (422, 1, refusal.clone(), refusal),
    ] {
        let world = world(2);
        known(&world, 1, &[row("voyage-9", "p-1", "ferry")]);
        let request = transaction_of(&world, "scan-7", "0", "60");
        world.expect(request.times(times), status, transaction_answer);
        world.expect(content_of(&world, "scan-7", "0"), status, content_answer);
        for words in [&transaction_words, &content_words] {
            let run = run(&world, &format!("{words} --debug"));
            let expected = i32::from(run.stdout_text().is_empty());
            assert_eq!(run.code(), Some(expected), "{}", run.stderr_text());
            shows_none(&run.stdout_text(), &PRIVATE);
            shows_none(&run.stderr_text(), &PRIVATE);
        }
        let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
        let mut paths = String::new();
        for trace in fs::read_dir(traces).unwrap() {
            let trace = fs::read_to_string(trace.unwrap().path()).unwrap();
            shows_none(&trace, &PRIVATE);
            // What was asked for says who said something, too.
            shows_none(&trace, &["voyage-9", "scan-7", "ferry"]);
            paths.push_str(&trace);
        }
        assert!(paths.contains("/sessiontransaction") && paths.contains("/scancontent"));
        world.done();
    }
}

#[test]
fn the_chart_has_a_row_for_each_part_of_the_window() {
    for (flag, days) in [("", "1"), (" --days 10", "10")] {
        let world = world(2);
        let answer = json!({
            "bucket_size_seconds": 3600,
            "buckets": [{
                "bucket_number": 0, "time": "2026-12-04T05:00:00Z", "total": 17, "violating": 0,
                "detection_type_violation_breakdown": [], "violation_breakdown": {"high": 2},
            }],
        });
        let request = windowed(&world, "sessionschart", days);
        world.expect(request.times(2), 200, answer.clone());
        let shown = run(&world, &format!("chart --output json{flag}"));
        assert_eq!(data(&shown), answer);
        let shown = run(&world, &format!("chart --output table{flag}"));
        let text = words(&shown.stdout_text());
        assert!(text.contains("3600"), "{text}");
        assert!(
            text.contains("2026-12-04T05:00:00Z 17 0 - 2 - - -"),
            "{text}"
        );
        world.done();
    }
}

#[test]
fn what_no_call_takes_is_a_usage_error() {
    let world = world(0);
    for command in [
        "sessions list",
        "sessions chart",
        "sessions get voyage-9",
        "sessions transaction voyage-9 --scan-id scan-7 --scan-sub-req-id 0",
    ] {
        refuses(
            &world,
            command,
            &["0", "1.5", "week"],
            "whole numbers from 1",
        );
    }
    for (words, problem) in [
        ("get", "`<NAME_OR_ID>`"),
        ("transaction voyage-9", "`--scan-id <ID>`"),
        (
            "transaction voyage-9 --scan-id s",
            "`--scan-sub-req-id <N>`",
        ),
        ("content --scan-sub-req-id 0", "`--scan-id <ID>`"),
        ("content --scan-id s", "`--scan-sub-req-id <N>`"),
        (
            "content --scan-id s --scan-sub-req-id -1",
            "unexpected argument",
        ),
        (
            "content --scan-id s --scan-sub-req-id 9007199254740992",
            "`--scan-sub-req-id <N>`",
        ),
        (
            "content --scan-id  --scan-sub-req-id 0",
            "`--scan-id` needs a value",
        ),
        ("get voyage-9 --app-id ", "`--app-id` needs a value"),
        (
            "content --scan-id s --scan-sub-req-id 0 --show-content --to-file kept",
            "cannot be used with",
        ),
        ("delete voyage-9", "unknown command"),
        ("export", "unknown command"),
    ] {
        let error = failure(&run(&world, words), 2);
        assert!(error.contains(problem), "{words}: {error}");
    }
    world.done();
}

#[test]
fn help_says_what_is_private_and_how_far_a_search_goes() {
    let world = world(0);
    for (verb, texts) in [
        ("get", &["the last 60 days", "`--app-id`"][..]),
        (
            "transaction",
            &["the last 60 days", "`--app-id`", "--show-user"],
        ),
        ("content", &["may be private", "how much"]),
    ] {
        let help = words(&run(&world, &format!("{verb} --help")).stdout_text());
        for text in texts {
            assert!(help.contains(text), "{verb}: {help}");
        }
    }
    world.done();
}
