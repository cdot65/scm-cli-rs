//! `scm airs supplychain`. Nobody has seen a real answer through `scm`, so much here is about answers that
//! are not as the SDK expects them.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const SCANS: &str = "/aiag/data/v1/scans";
const RULES: &str = "/aiag/mgmt/v1/rules";
const STATS: &str = "/aiag/data/v1/stats/scans";

/// What must be nowhere without `--include-content`.
const CONTENT: [&str; 9] = [
    "Pantry door",
    "The oven takes orders",
    "kitchen/oven.md",
    "node-of-oven",
    "bake_all",
    "Ask before baking",
    "let heat = 900;",
    "let heat = 180;",
    "crumbs-in-new-field",
];

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn args(words: &str) -> Vec<String> {
    let words = format!("airs supplychain {words}");
    words.split_whitespace().map(str::to_owned).collect()
}

/// Runs `scm airs supplychain <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let args = args(words);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // One test has an answer of many MiB.
    done(world.runner(&args).timeout(Duration::from_secs(180)).run())
}

#[track_caller]
fn help(world: &World, words: &str) -> String {
    let run = run(world, &format!("{words} --help"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = run.stdout_text();
    help.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn uuid(number: usize) -> String {
    format!("5e1a0000-0000-4000-8000-{number:012}")
}

fn scan(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-05-06T07:08:09Z",
        "updated_at": "2026-05-06T07:09:00Z", "name": format!("baker-{number}"),
        "git_url": "https://miller:flour-token-77@mill.example/baker.git", "artifact_type": null,
        "status": "COMPLETED", "error_message": null,
        "summary": {"vulnerability_count": 41, "attack_chain_count": 2}, "eval_outcome": "BLOCKED",
        "eval_summary": null, "eval_details": null, "duration_seconds": 12.5, "fingerprint": null,
        "scanner_version": "3", "device_metadata": {"host": "laptop-of-greta"}, "parent_uuid": null,
        "is_batch": false, "child_scan_uuids": [], "batch_summary": null,
    })
}

fn with(mut item: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().into_iter().flatten() {
        item[name] = value.clone();
    }
    item
}

/// The scan whose vulnerabilities are listed, which counts `count` of them.
fn counting(count: usize) -> Value {
    let summary = json!({"vulnerability_count": count, "attack_chain_count": 2});
    with(scan(1), json!({"summary": summary}))
}

fn finding(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-05-06T07:08:30Z",
        "updated_at": "2026-05-06T07:08:30Z", "scan_uuid": uuid(1), "title": "Pantry door",
        "description": "The oven takes orders", "vulnerability_type": "OPEN_OVEN",
        "file_path": "kitchen/oven.md", "node_id": "node-of-oven", "node_type": "function",
        "node_name": "bake_all", "remediation_description": "Ask before baking",
        "original_code": "let heat = 900;\u{1b}[2J", "suggested_code": "let heat = 180;",
        "attack_chain_count": 1, "attack_chain_uuids": [uuid(70)],
        "type_description": "An oven that anybody can open", "later": {"text": "crumbs-in-new-field"},
    })
}

fn rule(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "name": format!("closed-oven-{number}"),
        "vulnerability_types": ["OPEN_OVEN", "WARM_BUTTER"], "default_state": "BLOCKING",
        "description": "Ovens stay closed", "remediation": "Close it",
    })
}

fn listed(name: &str, items: &[Value], total: usize) -> Value {
    json!({"pagination": {"total_items": total}, name: items})
}

fn page(path: &str, skip: usize) -> Expect {
    Expect::get(path)
        .query("skip", skip.to_string())
        .query("limit", "100")
}

/// Expects the walk through the scans that comes before the vulnerabilities of one.
fn expect_scans(world: &World, scans: &[Value]) {
    world.expect(page(SCANS, 0), 200, listed("scans", scans, scans.len()));
    let end = listed("scans", &[], scans.len());
    world.expect(page(SCANS, scans.len()), 200, end);
}

fn vulnerabilities() -> Expect {
    Expect::get(format!("{SCANS}/{}/vulnerabilities", uuid(1)))
}

fn of_scan(more: &str) -> String {
    let words = format!("vulnerabilities list --scan-id {} {more}", uuid(1));
    words.trim_end().to_owned()
}

#[test]
fn scans_are_listed_without_what_is_private() {
    let world = world(3);
    let batch = json!({"is_batch": true, "child_scan_uuids": [uuid(1)], "name": "whole-bakery"});
    let new = "crumbs-in-new-field";
    let outcome = json!({
        "rule_instance_uuid": uuid(80), "rule_name": "closed-oven", "vulnerability_types": ["OPEN_OVEN"],
        "state": "BLOCKING", "outcome": "FAILED", "description": "Ovens stay closed",
        "remediation": "Close it", "vulnerability_count": 41, "later": new,
    });
    let child = json!({
        "parent_uuid": uuid(2), "later": new,
        "summary": {"vulnerability_count": 41, "attack_chain_count": 2, "later": new},
        "eval_summary": {"total_rules": 9, "blocked": 1, "allowed": 8, "later": new},
        "eval_details": {
            "rule_outcomes": [outcome], "skill_override_applied": false,
            "unknown_findings": [{"text": "crumbs-in-unknown-finding"}], "later": new,
        },
        "batch_summary": {"text": "crumbs-in-batch-summary"},
    });
    let scans = [with(scan(1), child), with(scan(2), batch)];
    expect_scans(&world, &scans);
    let shown = run(&world, "scans list --all --output json --debug");
    let items = data(&shown);
    assert_eq!(items[0]["uuid"], uuid(1));
    assert_eq!(items[0]["fingerprint"], Value::Null);
    assert_eq!(items[0]["parent_uuid"], uuid(2));
    assert_eq!(items[1]["child_scan_uuids"], json!([uuid(1)]));
    assert_eq!(items[0]["device_metadata"], "[redacted]");
    for hidden in [
        "/later",
        "/batch_summary",
        "/summary/later",
        "/eval_summary/later",
        "/eval_details/later",
        "/eval_details/unknown_findings",
        "/eval_details/rule_outcomes/0/later",
    ] {
        let shown = items[0].pointer(hidden);
        assert_eq!(shown, Some(&json!("[redacted]")), "{hidden}");
    }
    for (known, value) in [
        ("/summary/attack_chain_count", json!(2)),
        ("/eval_summary/blocked", json!(1)),
        (
            "/eval_details/rule_outcomes/0/rule_name",
            json!("closed-oven"),
        ),
    ] {
        assert_eq!(items[0].pointer(known), Some(&value), "{known}");
    }
    let everything = format!(
        "{}{}{}",
        shown.stdout_text(),
        shown.stderr_text(),
        traced(&world)
    );
    for private in [
        "miller",
        "flour-token-77",
        "laptop-of-greta",
        "crumbs-in-new-field",
        "crumbs-in-unknown-finding",
        "crumbs-in-batch-summary",
    ] {
        assert!(!everything.contains(private), "{private}: {everything}");
    }
    assert!(
        items[0]["git_url"]
            .as_str()
            .unwrap()
            .contains("mill.example/baker.git")
    );

    expect_scans(&world, &scans);
    let table = run(&world, "scans list --all");
    for text in [
        "Status",
        "COMPLETED",
        "Outcome",
        "BLOCKED",
        "41",
        "whole-bakery",
        &uuid(2),
    ] {
        assert!(
            table.stdout_text().contains(text),
            "{text}: {}",
            table.stdout_text()
        );
    }

    // Nobody can look for what is hidden.
    expect_scans(&world, &scans);
    let found = run(&world, "scans list --output json --search greta");
    assert_eq!(data(&found), json!([]));
    world.done();
}

#[test]
fn an_address_in_another_text_of_a_scan_shows_no_credentials() {
    let world = world(2);
    let address = "https://miller:flour-token-77@mill.example/baker.git/";
    let message = format!("fatal: Authentication failed for '{address}'");
    // One at a time, because what is found in one text is hidden in the other too.
    for (field, changes, kept) in [
        ("name", json!({"name": address}), "mill.example/baker.git"),
        (
            "error_message",
            json!({"name": "baker@2", "status": "FAILED", "error_message": message}),
            "Authentication failed",
        ),
    ] {
        let scan = with(with(scan(1), json!({"git_url": null})), changes);
        expect_scans(&world, std::slice::from_ref(&scan));
        let shown = run(&world, "scans list --all --output json --debug");
        let item = data(&shown)[0].clone();
        let text = item[field].as_str().unwrap();
        assert!(text.contains(kept), "{text}");
        assert!(text.contains("mill.example/baker.git"), "{text}");
        if field != "name" {
            assert_eq!(item["name"], "baker@2");
        }
        let everything = format!(
            "{}{}{}",
            shown.stdout_text(),
            shown.stderr_text(),
            traced(&world)
        );
        for private in ["miller", "flour-token-77"] {
            assert!(!everything.contains(private), "{private}: {everything}");
        }
    }
    world.done();
}

#[test]
fn the_times_of_scans_are_a_filter_of_the_service() {
    let world = world(1);
    let request = |skip| {
        page(SCANS, skip)
            .query("start_time", "2026-05-01T00:00:00Z")
            .query("end_time", "2026-05-02T00:00:00Z")
    };
    world.expect(request(0), 200, listed("scans", &[scan(1)], 1));
    world.expect(request(1), 200, listed("scans", &[], 1));
    let words =
        "scans list --all --output json --start 2026-05-01T00:00:00Z --end 2026-05-02T00:00:00Z";
    assert_eq!(data(&run(&world, words))[0]["uuid"], uuid(1));
    let backwards = "scans list --start 2026-05-03T00:00:00Z --end 2026-05-02T00:00:00Z";
    failure(&run(&world, backwards), 2);
    world.done();
}

#[test]
fn a_list_of_scans_with_too_few_or_a_smaller_total_is_no_list() {
    let world = world(3);
    let first: Vec<Value> = (1..=100).map(scan).collect();
    // It ends before its own total.
    world.expect(page(SCANS, 0), 200, listed("scans", &first, 130));
    world.expect(page(SCANS, 100), 200, listed("scans", &[], 130));
    let error = failure(&run(&world, "scans list --all"), 1);
    assert!(error.contains("100 of 130"), "{error}");
    // One was deleted between two pages.
    let second: Vec<Value> = (102..=130).map(scan).collect();
    world.expect(page(SCANS, 0), 200, listed("scans", &first, 130));
    world.expect(page(SCANS, 100), 200, listed("scans", &second, 129));
    world.expect(page(SCANS, 129), 200, listed("scans", &[], 129));
    let error = failure(&run(&world, "scans list --all"), 1);
    assert!(error.contains("missing"), "{error}");
    // The total is that of the page, so it does not end the list.
    let second: Vec<Value> = (101..=130).map(scan).collect();
    world.expect(page(SCANS, 0), 200, listed("scans", &first, 100));
    world.expect(page(SCANS, 100), 200, listed("scans", &second, 30));
    world.expect(page(SCANS, 130), 200, listed("scans", &[], 0));
    let all = data(&run(&world, "scans list --all --output json"));
    assert_eq!(all.as_array().unwrap().len(), 130);
    world.done();
}

#[test]
fn an_answer_that_cannot_be_read_is_no_empty_list() {
    let world = world(6);
    let broken = [scan(1), with(scan(2), json!({"status": null}))];
    world.expect(page(SCANS, 0), 200, listed("scans", &broken, 2));
    let error = failure(&run(&world, "scans list --output json"), 1);
    for text in [
        "scans.1.status",
        "nothing is shown",
        "does not mean that there is nothing",
    ] {
        assert!(error.contains(text), "{text}: {error}");
    }
    let no_total = json!({"pagination": {}, "scans": []});
    world.expect(page(SCANS, 0), 200, no_total);
    let error = failure(&run(&world, "scans list"), 1);
    assert!(error.contains("pagination.total_items"), "{error}");
    let broken = with(rule(1), json!({"default_state": null}));
    world.expect(page(RULES, 0), 200, listed("rules", &[broken], 1));
    let error = failure(&run(&world, "rules list"), 1);
    assert!(error.contains("rules.0.default_state"), "{error}");
    let broken = with(finding(11), json!({"file_path": null}));
    expect_scans(&world, &[scan(1)]);
    world.expect(
        vulnerabilities(),
        200,
        listed("vulnerabilities", &[broken], 1),
    );
    let error = failure(&run(&world, &of_scan("")), 1);
    assert!(error.contains("vulnerabilities.0.file_path"), "{error}");
    assert!(!error.contains("oven"), "{error}");
    let broken = json!({
        "unique_skills_scanned": {"percent_change": null},
        "total_vulnerabilities_found": {"count": 5, "percent_change": null},
        "top_vulnerability": null,
    });
    world.expect(
        Expect::get(STATS).query("time_period", "30_DAYS"),
        200,
        broken,
    );
    let error = failure(&run(&world, "stats get --output json"), 1);
    assert!(error.contains("unique_skills_scanned.count"), "{error}");
    // The scan has to be found before its vulnerabilities, so the error names the flag.
    let broken = with(scan(1), json!({"name": null}));
    world.expect(page(SCANS, 0), 200, listed("scans", &[broken], 1));
    let error = failure(&run(&world, &of_scan("")), 1);
    assert!(
        error.contains("--scan-id") && error.contains("scans.0.name"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_missing_access_does_not_look_like_a_wrong_password() {
    let world = world(8);
    // The SDK signs in again and asks once more, because a token can lose its rights.
    let refused = json!({"message": "no"});
    world.expect(page(SCANS, 0).times(2), 403, refused.clone());
    world.expect(page(RULES, 0).times(2), 403, refused.clone());
    world.expect(
        Expect::get(STATS).query("time_period", "30_DAYS").times(2),
        403,
        refused.clone(),
    );
    world.expect(page(SCANS, 0).times(2), 403, refused);
    for words in ["scans list", "rules list", "stats get", &of_scan("")] {
        let error = failure(&run(&world, words), 1);
        for text in [
            "accepted the credentials",
            "HTTP 403",
            "service account",
            "AgentGuard",
        ] {
            assert!(error.contains(text), "{text}: {error}");
        }
    }
    world.done();
}

#[test]
fn a_refused_sign_in_is_not_taken_for_a_missing_role() {
    let world = world(0);
    world.fixture.expect(
        Expect::post("/oauth2/access_token")
            .oauth_client(&world.tenant.client_id, &world.tenant.client_secret)
            .any_body(),
        Reply::json(403, json!({"error": "access_denied"})),
    );
    let error = failure(&run(&world, "stats get"), 1);
    assert!(error.contains("sign in"), "{error}");
    assert!(!error.contains("AgentGuard"), "{error}");
    world.done();
}

#[test]
fn vulnerabilities_are_listed_without_content() {
    let world = world(2);
    for words in ["--output json --debug", "--output table"] {
        expect_scans(&world, &[counting(2)]);
        let answer = listed("vulnerabilities", &[finding(11), finding(12)], 2);
        world.expect(vulnerabilities(), 200, answer);
        let shown = run(&world, &of_scan(words));
        assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
        assert!(
            shown.stdout_text().contains("OPEN_OVEN"),
            "{}",
            shown.stdout_text()
        );
        assert!(
            shown.stderr_text().contains("--include-content"),
            "{}",
            shown.stderr_text()
        );
        let everything = format!(
            "{}{}{}",
            shown.stdout_text(),
            shown.stderr_text(),
            traced(&world)
        );
        for content in CONTENT {
            assert!(!everything.contains(content), "{content}: {everything}");
        }
        if words.contains("json") {
            let first = data(&shown)[0].clone();
            let names: Vec<&String> = first.as_object().unwrap().keys().collect();
            let expected = [
                "attack_chain_count",
                "attack_chain_uuids",
                "created_at",
                "scan_uuid",
                "tsg_id",
                "updated_at",
                "uuid",
                "vulnerability_type",
            ];
            assert_eq!(names, expected);
        }
    }
    world.done();
}

#[test]
fn content_is_shown_on_request_and_never_traced() {
    let world = world(2);
    let expect = || {
        expect_scans(&world, &[counting(1)]);
        world.expect(
            vulnerabilities(),
            200,
            listed("vulnerabilities", &[finding(11)], 1),
        );
    };
    expect();
    let shown = run(&world, &of_scan("--include-content --output json --debug"));
    assert_eq!(data(&shown), json!([finding(11)]));
    assert!(!shown.stderr_text().contains("--include-content"));
    // JSON writes a control character as an escape.
    assert!(!shown.stdout().contains(&0x1b));
    for content in CONTENT {
        assert!(!traced(&world).contains(content), "{content}");
    }
    expect();
    let table = run(&world, &of_scan("--include-content"));
    for text in ["Pantry door", "kitchen/oven.md"] {
        assert!(
            table.stdout_text().contains(text),
            "{}",
            table.stdout_text()
        );
    }
    assert!(!table.stdout().contains(&0x1b));
    world.done();
}

#[test]
fn a_scan_that_is_not_there_is_not_one_without_findings() {
    let world = world(2);
    expect_scans(&world, &[scan(2)]);
    let error = failure(&run(&world, &of_scan("")), 1);
    assert!(
        error.contains("`--scan-id`: there is no scan with that ID"),
        "{error}"
    );
    expect_scans(&world, &[counting(0)]);
    world.expect(vulnerabilities(), 200, listed("vulnerabilities", &[], 0));
    let none = run(&world, &of_scan("--output json"));
    assert_eq!(data(&none), json!([]));
    assert_eq!(none.stderr_text(), "");
    // Neither of these reaches the service.
    failure(&run(&world, "vulnerabilities list"), 2);
    let error = failure(&run(&world, "vulnerabilities list --scan-id baker-1"), 2);
    assert!(!error.contains("baker-1"), "{error}");
    world.done();
}

#[test]
fn a_scan_that_did_not_finish_well_does_not_look_clean() {
    let cases = [
        (
            json!({"status": "RUNNING", "eval_outcome": "PENDING"}),
            "has not finished",
        ),
        (
            json!({"status": "RUNNING", "eval_outcome": null}),
            "has not finished",
        ),
        (json!({"status": "FAILED", "eval_outcome": null}), "failed"),
        (
            json!({"status": "COMPLETED", "eval_outcome": "ERROR"}),
            "failed",
        ),
        (
            json!({"status": "COMPLETED", "eval_outcome": null}),
            "not known",
        ),
        (
            json!({"status": "PROOFING", "eval_outcome": "ALLOWED"}),
            "not known",
        ),
        (
            json!({"is_batch": true, "child_scan_uuids": [uuid(5)]}),
            "batch",
        ),
    ];
    let world = world(cases.len());
    for (changes, expected) in cases {
        expect_scans(&world, &[with(counting(0), changes)]);
        world.expect(vulnerabilities(), 200, listed("vulnerabilities", &[], 0));
        let shown = run(&world, &of_scan("--output json"));
        assert_eq!(data(&shown), json!([]));
        assert!(
            shown.stderr_text().contains(expected),
            "{expected}: {}",
            shown.stderr_text()
        );
    }
    world.done();
}

#[test]
fn findings_that_are_missing_or_of_another_scan_are_an_error() {
    let world = world(3);
    expect_scans(&world, &[counting(2)]);
    world.expect(
        vulnerabilities(),
        200,
        listed("vulnerabilities", &[finding(11), finding(11)], 2),
    );
    let error = failure(&run(&world, &of_scan("")), 1);
    assert!(error.contains("1 of 2"), "{error}");
    let other = with(finding(11), json!({"scan_uuid": uuid(9)}));
    let answer = listed("vulnerabilities", std::slice::from_ref(&other), 1);
    expect_scans(&world, &[counting(1)]);
    world.expect(vulnerabilities(), 200, answer.clone());
    let error = failure(&run(&world, &of_scan("")), 1);
    assert!(error.contains("another scan"), "{error}");
    // Those of a batch can be of its parts.
    let batch = json!({"is_batch": true, "child_scan_uuids": [uuid(9)]});
    expect_scans(&world, &[with(counting(1), batch)]);
    world.expect(vulnerabilities(), 200, answer);
    assert_eq!(
        data(&run(&world, &of_scan("--output json")))[0]["scan_uuid"],
        uuid(9)
    );
    world.done();
}

#[test]
fn fewer_vulnerabilities_than_the_scan_counts_do_not_look_complete() {
    let world = world(5);
    let page: Vec<Value> = (11..111).map(finding).collect();
    let unknown = "it is not known how many vulnerabilities the scan has";
    for (scan, items, expected) in [
        (
            counting(41),
            &[][..],
            "counts 41 vulnerabilities, but the service sent 0",
        ),
        // The total of the answer is only that of the page.
        (
            counting(250),
            &page[..],
            "counts 250 vulnerabilities, but the service sent 100",
        ),
        (with(scan(1), json!({"summary": null})), &[][..], unknown),
    ] {
        expect_scans(&world, &[scan]);
        let answer = listed("vulnerabilities", items, items.len());
        world.expect(vulnerabilities(), 200, answer);
        let shown = run(&world, &of_scan("--all --output json"));
        assert_eq!(data(&shown).as_array().unwrap().len(), items.len());
        let status = shown.stderr_text();
        assert!(
            status.contains(expected) && status.contains("some may be missing"),
            "{expected}: {status}"
        );
    }
    // A batch can count what is listed only with its parts.
    let batch = json!({"is_batch": true, "child_scan_uuids": [uuid(9)]});
    expect_scans(&world, &[with(counting(2), batch)]);
    world.expect(vulnerabilities(), 200, listed("vulnerabilities", &[], 0));
    let shown = run(&world, &of_scan("--output json"));
    let status = shown.stderr_text();
    for text in ["listed only with the scans that are its parts", "counts 2"] {
        assert!(status.contains(text), "{text}: {status}");
    }
    // More than the scan counts is not too few.
    expect_scans(&world, &[counting(1)]);
    let answer = listed("vulnerabilities", &page[..2], 2);
    world.expect(vulnerabilities(), 200, answer);
    let shown = run(&world, &of_scan("--output json"));
    let status = shown.stderr_text();
    assert!(!status.contains("missing"), "{status}");
    world.done();
}

#[test]
fn a_limit_says_that_it_cut_the_findings() {
    let world = world(1);
    expect_scans(&world, &[counting(3)]);
    let all: Vec<Value> = (11..14).map(finding).collect();
    world.expect(vulnerabilities(), 200, listed("vulnerabilities", &all, 3));
    let shown = run(&world, &of_scan("--output json --limit 2"));
    assert_eq!(data(&shown).as_array().unwrap().len(), 2);
    assert!(
        shown
            .stderr_text()
            .contains("showing 2 vulnerabilities of 3"),
        "{}",
        shown.stderr_text()
    );
    world.done();
}

#[test]
fn findings_can_be_larger_than_other_answers_but_not_without_end() {
    let world = world(3);
    let large = |mebibytes: usize| {
        let code = "c".repeat(mebibytes * 1024 * 1024);
        let one = with(finding(11), json!({"original_code": code}));
        listed("vulnerabilities", &[one], 1)
    };
    expect_scans(&world, &[counting(1)]);
    world.expect(vulnerabilities(), 200, large(9));
    assert_eq!(
        data(&run(&world, &of_scan("--output json")))[0]["uuid"],
        uuid(11)
    );
    expect_scans(&world, &[counting(1)]);
    world.expect(vulnerabilities(), 200, large(33));
    let error = failure(&run(&world, &of_scan("--output json")), 1);
    assert!(
        error.contains("32 MiB") && error.contains("nothing is shown"),
        "{error}"
    );
    // Many small ones have too many values long before they have 32 MiB.
    let many: Vec<Value> = (0..20_000).map(finding).collect();
    let many = listed("vulnerabilities", &many, many.len());
    assert!(many.to_string().len() < 16 * 1024 * 1024);
    expect_scans(&world, &[counting(20_000)]);
    world.expect(vulnerabilities(), 200, many);
    let error = failure(&run(&world, &of_scan("--output json")), 1);
    assert!(
        error.contains("400,000 values") && error.contains("nothing is shown"),
        "{error}"
    );
    world.done();
}

#[test]
fn rules_are_read_until_a_page_is_empty() {
    let world = world(2);
    // The total is the number of items on the page.
    let first: Vec<Value> = (1..=100).map(rule).collect();
    world.expect(page(RULES, 0), 200, listed("rules", &first, 100));
    world.expect(page(RULES, 100), 200, listed("rules", &[rule(101)], 1));
    world.expect(page(RULES, 101), 200, listed("rules", &[], 0));
    let all = data(&run(&world, "rules list --all --output json"));
    assert_eq!(all.as_array().unwrap().len(), 101);
    assert_eq!(all[100], rule(101));
    // A service that ignores `skip` never comes to an end.
    world.expect(page(RULES, 0), 200, listed("rules", &[rule(1)], 1));
    world.expect(page(RULES, 1), 200, listed("rules", &[rule(1)], 1));
    let error = failure(&run(&world, "rules list --all"), 1);
    assert!(error.contains("same page twice"), "{error}");
    world.done();
}

#[test]
fn stats_show_what_is_missing_as_missing() {
    let world = world(2);
    let stats = json!({
        "unique_skills_scanned": {"count": 63, "percent_change": null},
        "total_vulnerabilities_found": {"count": 517, "percent_change": -8.5},
        "top_vulnerability": null,
    });
    let expect = || {
        let request = Expect::get(STATS).query("time_period", "30_DAYS");
        world.expect(request, 200, stats.clone());
    };
    expect();
    assert_eq!(data(&run(&world, "stats get --output json")), stats);
    expect();
    let table = run(&world, "stats get --output table");
    let table = table.stdout_text();
    for text in ["63", "517", "-8.5", "Vulnerabilities of that type"] {
        assert!(table.contains(text), "{text}: {table}");
    }
    let row = table.lines().last().unwrap();
    assert_eq!(
        row.split_whitespace().filter(|word| *word == "-").count(),
        3,
        "{table}"
    );
    world.done();
}

#[test]
fn help_says_what_the_numbers_and_lists_mean() {
    let world = world(0);
    for (words, expected) in [
        (
            "",
            &["another product than the supply chain groups of `model-security`"][..],
        ),
        (
            "scans list",
            &[
                "counts twice",
                "is_batch",
                "parent_uuid",
                "device_metadata",
                "ALLOWED",
            ],
        ),
        (
            "vulnerabilities list",
            &[
                "--scan-id",
                "32 MiB",
                "400,000 values",
                "source code",
                "exit code is 0",
            ],
        ),
        ("rules list", &["default"]),
        ("stats get", &["30 days", "not 0"]),
    ] {
        let help = help(&world, words.trim());
        for text in expected {
            assert!(help.contains(text), "{words}: {text}: {help}");
        }
    }
    for words in ["scans get x", "rules get x", "vulnerabilities get x"] {
        failure(&run(&world, words), 2);
    }
    world.done();
}

/// `supplychain_old_commands.txt` against the program and the migration page.
mod old_commands {
    use super::super::old_commands::Table;

    fn table() -> Table<'static> {
        Table::read("supplychain", include_str!("supplychain_old_commands.txt"))
    }

    #[test]
    fn every_old_command_is_here() {
        table().has_every_old_command(5);
    }

    #[test]
    fn an_old_command_that_is_still_right_works() {
        table().what_is_kept_works();
    }

    #[test]
    fn an_old_command_that_changed_says_what_to_type() {
        table().what_changed_says_what_to_type();
    }

    #[test]
    fn what_an_old_command_became_works() {
        table().what_it_became_works();
    }

    #[test]
    fn the_migration_page_says_the_same() {
        table().migration_page_says_the_same();
    }
}
