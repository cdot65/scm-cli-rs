//! `scm airs runtime applications`: what the dashboard knows about applications that were scanned.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const APPS: &str = "/aisec/v1/mgmt/dashboard/v2/apps";

pub fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// A request to the dashboard for the last `days`.
pub fn ask(world: &World, path: &str, days: &str) -> Expect {
    let unit = if days == "1" { "day" } else { "days" };
    Expect::get(format!("{APPS}/{path}"))
        .query("time_interval", days)
        .query("time_unit", unit)
        .header("x-tsg-id", &world.tenant.tsg_id)
}

fn page(world: &World, days: &str, offset: &str, limit: &str) -> Expect {
    ask(world, "applicationsoverview", days)
        .query("offset", offset)
        .query("limit", limit)
}

/// An application in the list, with a field that neither `scm` nor the SDK knows.
pub fn row(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "cloud": "harbour", "source": "gateway",
        "created_at": "2026-03-02T08:15:00Z", "sessions_total": 41, "sessions_violated": 6,
        "sessions": [{"bucket_number": 0, "date": "2026-12-01", "total": 41, "violated": 6}],
        "tide": {"now": "low"},
    })
}

/// The service lists these on one page, as often as it is asked.
pub fn listed(world: &World, days: &str, times: usize, rows: &[Value]) {
    let answer = json!({"items": rows, "pagination": {"total_items": rows.len()}});
    world.expect(page(world, days, "0", "100").times(times), 200, answer);
}

/// What the service says about one application.
pub fn application(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "cloud": "harbour", "source": "gateway",
        "created_at": "2026-03-02T08:15:00Z", "profiles": ["strict"],
        "token_stats": {
            "average_daily_tokens": 12.5, "average_daily_tokens_scale": "K",
            "monthly_total_tokens": 3.25, "monthly_total_tokens_scale": "M",
        },
        "session_stats": {"total": 41, "violating": 6, "last_session_id": "s-77"},
        "tide": "low",
    })
}

pub fn breakdown() -> Value {
    json!({
        "detection_type_violation_breakdown": [
            {"detection_type": "url_filter",
             "violation_breakdown": {"critical": 2, "high": 0, "medium": 3, "low": 1, "total": 6}},
            {"detection_type": "toxic_text", "violation_breakdown": {"high": 4}},
        ],
        "total_violating": 9,
    })
}

/// A request about one application.
pub fn about(world: &World, path: &str, days: &str, id: &str, name: &str) -> Expect {
    ask(world, path, days)
        .query("appid", id)
        .query("appname", name)
}

/// Runs `scm airs runtime applications <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs runtime applications {words}");
    let args: Vec<&str> = words.split(' ').collect();
    done(world.runner(&args).run())
}

/// The numbers of days that `command` does not take, and what the error says instead.
#[track_caller]
pub fn refuses(world: &World, command: &str, days: &[&str], accepted: &str) {
    for days in days {
        let words = format!("airs runtime {command} --days {days}");
        let args: Vec<&str> = words.split(' ').collect();
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("`--days <N>`"), "{words}: {error}");
        let accepted = format!("accepted values: {accepted}\n");
        assert!(error.contains(&accepted), "{words}: {error}");
    }
}

#[test]
fn a_list_goes_on_after_a_short_page_and_keeps_its_window() {
    for (flag, days) in [
        ("", "30"),
        (" --days 1", "1"),
        (" --days 7", "7"),
        (" --days 60", "60"),
    ] {
        let world = world(1);
        let rows = [row("p-1", "ferry"), row("p-2", "crane"), row("p-3", "buoy")];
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
    for pagination in [json!({"skip": 0}), json!({})] {
        let world = world(1);
        for (offset, rows) in [
            ("0", vec![row("p-1", "ferry")]),
            ("1", vec![row("p-2", "crane")]),
            ("2", vec![]),
        ] {
            let mut answer = json!({"items": rows, "pagination": pagination});
            if offset == "1" {
                answer = json!({"items": rows});
            }
            world.expect(page(&world, "30", offset, "100"), 200, answer);
        }
        let all = data(&run(&world, "list --all --output json"));
        assert_eq!(all, json!([row("p-1", "ferry"), row("p-2", "crane")]));
        world.done();
    }
}

#[test]
fn a_limit_an_offset_and_a_search_work_with_the_window() {
    let world = world(2);
    let answer = json!({"items": [row("p-2", "crane")], "pagination": {"total_items": 3}});
    world.expect(page(&world, "7", "1", "1"), 200, answer);
    let one = run(&world, "list --days 7 --offset 1 --limit 1 --output table");
    let table = one.stdout_text();
    for text in [
        "crane",
        "p-2",
        "harbour",
        "gateway",
        "2026-03-02",
        "41",
        "6",
    ] {
        assert!(table.contains(text), "{table}");
    }
    assert!(one.stderr_text().contains("there may be more"));
    listed(&world, "7", 1, &[row("p-1", "ferry"), row("p-2", "crane")]);
    let found = data(&run(&world, "list --days 7 --search CRA --output json"));
    assert_eq!(found, json!([row("p-2", "crane")]));
    world.done();
}

/// The total is then lower than the offset, and still right.
#[test]
fn an_offset_past_the_end_is_an_empty_list() {
    let world = world(1);
    let answer = json!({"items": [], "pagination": {"total_items": 3}});
    world.expect(page(&world, "30", "5", "100"), 200, answer);
    let none = run(&world, "list --offset 5 --output json");
    assert_eq!(data(&none), json!([]));
    world.done();
}

/// These commands print an answer of the service that no field describes.
#[test]
fn a_text_that_looks_like_a_secret_is_hidden_in_every_answer() {
    let world = world(5);
    let with_key = |mut answer: Value| {
        answer["api_key"] = json!("invented-s3cret");
        answer
    };
    listed(&world, "60", 3, &[row("p-1", "ferry")]);
    let of_one = "applicationviolationbreakdown";
    let request = about(&world, "application", "30", "p-1", "ferry");
    let answer = with_key(application("p-1", "ferry"));
    world.expect(request.times(2), 200, answer);
    let request = about(&world, of_one, "30", "p-1", "ferry");
    world.expect(request.times(2), 200, with_key(breakdown()));
    let answer = json!({"applications": [with_key(ranked("a", 3))]});
    world.expect(ask(&world, "topapplicationsviolations", "1"), 200, answer);
    let bucket = json!({"bucket_number": 0, "date": "2026-12-01", "violation_breakdown": {}});
    let answer = json!({"violations": [with_key(bucket)]});
    world.expect(ask(&world, "applicationsviolationstrend", "1"), 200, answer);
    for (command, places) in [
        ("applications get ferry", &["/api_key"][..]),
        ("applications violations ferry", &["/api_key"]),
        ("applications ranking", &["/0/api_key"]),
        ("applications trend", &["/0/api_key"]),
        (
            "customer-apps consumption ferry",
            &["/application/api_key", "/violations/api_key"],
        ),
    ] {
        let words = format!("airs runtime {command} --output json");
        let args: Vec<&str> = words.split(' ').collect();
        let shown = data(&done(world.runner(&args).run()));
        for place in places {
            assert_eq!(shown.pointer(place), Some(&json!("[redacted]")), "{words}");
        }
    }
    world.done();
}

#[test]
fn a_list_that_does_not_add_up_is_an_error() {
    let rows = [row("p-1", "ferry"), row("p-2", "crane")];
    let (unknown, more) = ("does not understand", "more items than it announced");
    for (answer, why) in [
        (json!({}), unknown),
        (json!({"items": null}), unknown),
        (json!({"pagination": {"total_items": 0}}), unknown),
        (
            json!({"items": rows, "pagination": {"total_items": -1}}),
            unknown,
        ),
        (
            json!({"items": rows, "pagination": {"total_items": 2.5}}),
            unknown,
        ),
        // Nobody knows then how many there are.
        (
            json!({"items": rows, "pagination": {"total_items": 0}}),
            more,
        ),
        (
            json!({"items": rows, "pagination": {"total_items": 1}}),
            more,
        ),
    ] {
        let world = world(1);
        world.expect(page(&world, "30", "0", "100"), 200, answer);
        let error = failure(&run(&world, "list --all"), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

/// A number that the service did not send is not 0.
#[test]
fn a_missing_number_is_never_shown_as_zero() {
    let world = world(5);
    let bare = json!({"id": "p-1", "name": "ferry", "sessions_total": null});
    listed(&world, "30", 2, std::slice::from_ref(&bare));
    assert_eq!(data(&run(&world, "list --output json")), json!([bare]));
    let table = run(&world, "list --output table");
    assert!(
        !table.stdout_text().contains('0'),
        "{}",
        table.stdout_text()
    );

    let nothing = json!({"id": "p-1", "name": "ferry", "token_stats": null, "session_stats": null});
    listed(&world, "60", 3, &[bare]);
    let request = about(&world, "application", "30", "p-1", "ferry");
    world.expect(request.times(2), 200, nothing.clone());
    assert_eq!(data(&run(&world, "get ferry --output json")), nothing);
    let shown = run(&world, "get ferry");
    assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
    assert!(
        !shown.stdout_text().contains('0'),
        "{}",
        shown.stdout_text()
    );
    assert!(shown.stdout_text().contains("Sessions:"));

    let entries = json!({"detection_type_violation_breakdown": [{"detection_type": "url_filter"}]});
    let request = about(
        &world,
        "applicationviolationbreakdown",
        "30",
        "p-1",
        "ferry",
    );
    world.expect(request, 200, entries);
    let shown = run(&world, "violations ferry --output table");
    assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
    let text = shown.stdout_text();
    assert!(text.contains("url_filter") && !text.contains('0'), "{text}");
    let total: Vec<&str> = text.lines().take(2).collect();
    assert_eq!(total, ["Total violating", "-"]);
    world.done();
}

/// The service wants both, and the user gives either.
#[test]
fn one_is_found_by_its_name_or_its_id() {
    let world = world(6);
    // Whatever the window is, the longest list says what there is.
    listed(&world, "60", 6, &[row("p-1", "ferry"), row("p-2", "crane")]);
    for (word, flag, days) in [
        ("crane", "", "30"),
        ("p-2", " --days 7", "7"),
        ("p-2", " --days 60", "60"),
    ] {
        let answer = application("p-2", "crane");
        world.expect(
            about(&world, "application", days, "p-2", "crane"),
            200,
            answer.clone(),
        );
        let one = data(&run(&world, &format!("get {word} --output json{flag}")));
        assert_eq!(one, answer);
        let request = about(
            &world,
            "applicationviolationbreakdown",
            days,
            "p-2",
            "crane",
        );
        world.expect(request, 200, breakdown());
        let one = data(&run(
            &world,
            &format!("violations {word} --output json{flag}"),
        ));
        assert_eq!(one, breakdown());
    }
    world.done();
}

#[test]
fn people_see_the_numbers_with_their_scale_and_a_row_for_each_detection_type() {
    let world = world(3);
    listed(&world, "60", 3, &[row("p-2", "crane")]);
    let answer = application("p-2", "crane");
    world.expect(
        about(&world, "application", "30", "p-2", "crane"),
        200,
        answer,
    );
    let shown = run(&world, "get crane");
    let text = shown.stdout_text();
    for line in [
        "Average daily tokens: 12.5",
        "Daily scale: K",
        "Monthly tokens: 3.25",
        "Monthly scale: M",
    ] {
        let words: Vec<&str> = text.split_whitespace().collect();
        assert!(words.join(" ").contains(line), "{text}");
    }
    let request = about(
        &world,
        "applicationviolationbreakdown",
        "30",
        "p-2",
        "crane",
    );
    world.expect(request.times(2), 200, breakdown());
    // The total is data, not a status message.
    let shown = run(&world, "violations crane --output table --quiet");
    let rows: Vec<Vec<String>> = shown
        .stdout_text()
        .lines()
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .collect();
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert_eq!(rows[..3], [vec!["Total", "violating"], vec!["9"], vec![]]);
    assert_eq!(rows[4], ["url_filter", "2", "0", "3", "1", "6"]);
    assert_eq!(rows[5], ["toxic_text", "-", "4", "-", "-", "-"]);
    let shown = run(&world, "violations crane");
    let text = shown.stdout_text();
    assert!(
        text.starts_with("Total violating: 9\n\nDetection type: url_filter\n"),
        "{text}"
    );
    assert_eq!(shown.stderr_text(), "");
    world.done();
}

#[test]
fn a_total_without_rows_is_shown() {
    let world = world(1);
    listed(&world, "60", 1, &[row("p-1", "ferry")]);
    let of_one = "applicationviolationbreakdown";
    let answer = json!({"detection_type_violation_breakdown": [], "total_violating": 7});
    world.expect(about(&world, of_one, "30", "p-1", "ferry"), 200, answer);
    let shown = run(&world, "violations ferry");
    assert_eq!(shown.stdout_text(), "Total violating: 7\n");
    world.done();
}

#[test]
fn an_ambiguous_or_unknown_application_is_an_error_before_anything_is_asked_about_it() {
    let world = world(10);
    let rows = [
        row("p-1", "ferry"),
        row("p-2", "crane"),
        // One name with two IDs, one ID with two names, and an ID that is also a name.
        row("p-3", "ferry"),
        row("p-2", "winch"),
        row("p-4", "p-1"),
    ];
    listed(&world, "60", 10, &rows);
    for verb in ["get", "violations"] {
        for (word, ids) in [
            ("ferry", ["p-1", "p-3"]),
            ("p-2", ["crane", "winch"]),
            ("p-1", ["ferry", "p-4"]),
        ] {
            let error = failure(&run(&world, &format!("{verb} {word}")), 1);
            assert!(error.contains("2 items match"), "{error}");
            assert!(ids.iter().all(|id| error.contains(id)), "{error}");
        }
        let error = failure(&run(&world, &format!("{verb} s3cret")), 1);
        assert!(
            error.contains("there is no application with that name or ID"),
            "{error}"
        );
        assert!(
            error.contains("the last 60 days") && !error.contains("s3cret"),
            "{error}"
        );
    }
    // The name says which of the two it is.
    let request = about(&world, "application", "30", "p-2", "winch");
    world.expect(request, 200, application("p-2", "winch"));
    assert_eq!(
        data(&run(&world, "get winch --output json"))["name"],
        "winch"
    );
    let request = about(
        &world,
        "applicationviolationbreakdown",
        "30",
        "p-2",
        "winch",
    );
    world.expect(request, 200, breakdown());
    data(&run(&world, "violations winch --output json"));
    world.done();
}

#[test]
fn an_answer_about_another_application_or_without_its_data_is_an_error() {
    let full = application("p-1", "ferry");
    let mut without_tokens = full.clone();
    without_tokens
        .as_object_mut()
        .unwrap()
        .remove("token_stats");
    for (answer, problem) in [
        (application("p-9", "ferry"), "another application"),
        (application("p-1", "crane"), "another application"),
        (without_tokens, "does not understand"),
        (json!({}), "does not understand"),
    ] {
        let world = world(1);
        listed(&world, "60", 1, &[row("p-1", "ferry")]);
        world.expect(
            about(&world, "application", "30", "p-1", "ferry"),
            200,
            answer,
        );
        let error = failure(&run(&world, "get ferry"), 1);
        assert!(error.contains(problem), "{error}");
        world.done();
    }
    let world = world(1);
    listed(&world, "60", 1, &[row("p-1", "ferry")]);
    let request = about(
        &world,
        "applicationviolationbreakdown",
        "30",
        "p-1",
        "ferry",
    );
    world.expect(request, 200, json!({"total_violating": 0}));
    let error = failure(&run(&world, "violations ferry"), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

/// The service cannot be asked about it.
#[test]
fn an_application_without_a_name_is_listed_but_cannot_be_shown() {
    let world = world(2);
    let nameless = json!({"id": "p-1", "name": null});
    listed(&world, "30", 1, std::slice::from_ref(&nameless));
    assert_eq!(data(&run(&world, "list --output json")), json!([nameless]));
    listed(&world, "60", 1, &[nameless]);
    let error = failure(&run(&world, "get p-1"), 1);
    assert!(error.contains("without its ID or its name"), "{error}");
    world.done();
}

fn ranked(id: &str, total: u32) -> Value {
    json!({
        "id": id, "name": format!("app {id}"), "total_violations": total,
        "policy_violations": [{"detection_type": "url_filter", "total": total}],
    })
}

#[test]
fn the_ranking_starts_with_the_most_violations() {
    for (flag, days) in [("", "1"), (" --days 14", "14")] {
        let world = world(3);
        let answer = json!({"applications": [ranked("a", 3), ranked("b", 12), ranked("c", 3)]});
        let request = ask(&world, "topapplicationsviolations", days);
        world.expect(request.times(3), 200, answer);
        let all = run(&world, &format!("ranking --output json{flag}"));
        assert_eq!(
            data(&all),
            json!([ranked("b", 12), ranked("a", 3), ranked("c", 3)])
        );
        assert_eq!(all.stderr_text(), "");
        let some = run(&world, &format!("ranking --limit 2 --output json{flag}"));
        assert_eq!(data(&some), json!([ranked("b", 12), ranked("a", 3)]));
        let status = some.stderr_text();
        assert!(
            status.contains("showing 2 of the 3 applications that the service sent"),
            "{status}"
        );
        let table = run(&world, &format!("ranking --output table{flag}"));
        assert!(
            table.stdout_text().contains("app b  b   12"),
            "{}",
            table.stdout_text()
        );
        world.done();
    }
}

#[test]
fn the_trend_has_a_row_for_each_date() {
    for (flag, days) in [("", "1"), (" --days 90", "90")] {
        let world = world(2);
        let violations = json!([
            {"bucket_number": 0, "date": "2026-12-01", "violation_breakdown": {"critical": 5, "total": 8}},
            {"bucket_number": 1, "date": "2026-12-02", "violation_breakdown": {"low": 0, "total": 0}},
        ]);
        let request = ask(&world, "applicationsviolationstrend", days);
        world.expect(request.times(2), 200, json!({"violations": violations}));
        assert_eq!(
            data(&run(&world, &format!("trend --output json{flag}"))),
            violations
        );
        let table = run(&world, &format!("trend --output table{flag}"));
        let table = table.stdout_text();
        let rows: Vec<Vec<&str>> = table
            .lines()
            .map(|line| line.split_whitespace().collect())
            .collect();
        assert_eq!(rows[1], ["2026-12-01", "5", "-", "-", "-", "8"]);
        assert_eq!(rows[2], ["2026-12-02", "-", "-", "-", "0", "0"]);
        world.done();
    }
}

#[test]
fn statistics_without_their_list_are_an_error() {
    for (verb, path) in [
        ("ranking", "topapplicationsviolations"),
        ("trend", "applicationsviolationstrend"),
    ] {
        let world = world(1);
        world.expect(ask(&world, path, "1"), 200, json!({}));
        let error = failure(&run(&world, verb), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

#[test]
fn each_command_refuses_the_days_that_its_call_does_not_take() {
    let world = world(0);
    refuses(
        &world,
        "applications list",
        &["0", "2", "90", "1.5"],
        "1, 7, 30, 60",
    );
    refuses(
        &world,
        "applications get ferry",
        &["0", "1", "90"],
        "7, 30, 60",
    );
    refuses(
        &world,
        "applications violations ferry",
        &["1", "31"],
        "7, 30, 60",
    );
    for command in ["applications ranking", "applications trend"] {
        refuses(
            &world,
            command,
            &["0", "1.5", "week"],
            "whole numbers from 1",
        );
    }
    world.done();
}

/// They can be scanned without being registered, which a user would not expect.
#[test]
fn help_says_where_an_application_comes_from() {
    let world = world(0);
    for verb in ["get", "violations"] {
        let help = run(&world, &format!("{verb} --help"));
        let help = help
            .stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            help.contains("need not be a registered customer app"),
            "{help}"
        );
        assert!(help.contains("the last 60 days"), "{help}");
        assert!(
            help.contains("[default: 30] [possible values: 7, 30, 60]"),
            "{help}"
        );
    }
    for verb in ["", "list ", "ranking ", "trend "] {
        let help = run(&world, &format!("{verb}--help"));
        let help = help.stdout_text();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains("need not be registered customer apps"),
            "{verb}: {help}"
        );
        // Nothing in its answer tells.
        let is_part = help.contains("may leave some out");
        assert_eq!(is_part, verb == "ranking ", "{verb}: {help}");
    }
    let help = run(&world, "trend --help");
    let help = help.stdout_text();
    assert!(
        help.contains("any whole number from 1 [default: 1]"),
        "{help}"
    );
    for verb in ["create", "update", "replace", "delete", "export", "import"] {
        let error = failure(&run(&world, verb), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
