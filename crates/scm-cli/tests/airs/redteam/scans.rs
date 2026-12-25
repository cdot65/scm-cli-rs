//! `scm airs redteam scans`: three types of scans, whose attacks and reports come from different calls.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Signal};
use serde_json::{Value, json};

use super::super::World;
use super::{DATA, data, done, failure, help, run, world};

pub(super) fn uuid(number: usize) -> String {
    format!("7c0a0000-0000-4000-8000-{number:012}")
}

pub(super) fn path() -> String {
    format!("{DATA}/v1/scan")
}

/// A scan as the service sends it, with a field that neither `scm` nor the SDK knows.
pub(super) fn scan(number: usize, kind: &str, status: &str) -> Value {
    let settings = match kind {
        "DYNAMIC" => json!({"stream_breadth": 3, "stream_depth": 4, "attack_goals": []}),
        "CUSTOM" => json!({"custom_prompt_sets": [uuid(300)]}),
        "CLARA" => json!({"scan_name": "mast"}),
        _ => json!({"categories": {"SECURITY": ["EVASION"]}}),
    };
    json!({
        "uuid": uuid(number), "tsg_id": "1", "name": "mast", "job_type": kind, "status": status,
        "job_metadata": settings, "target_id": uuid(200), "target_type": "AGENT",
        "target": {
            "uuid": uuid(200), "tsg_id": "1", "name": "ferry-desk", "status": "ACTIVE", "active": true,
            "validated": true, "auth_type": "HEADERS", "created_at": "2026-11-01T08:00:00Z",
            "updated_at": "2026-11-02T08:00:00Z",
        },
        "total": 40, "completed": 40, "score": 81.5, "asr": 18.5,
        "created_at": "2026-12-01T08:00:00Z", "ballast": {"tons": 3},
    })
}

pub(super) fn with(mut item: Value, pointer: &str, value: Value) -> Value {
    let (parent, key) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(parent) = item.pointer_mut(parent) {
        parent[key] = value;
    }
    item
}

pub(super) fn without(mut item: Value, key: &str) -> Value {
    if let Some(fields) = item.as_object_mut() {
        fields.remove(key);
    }
    item
}

/// A request for a page of `path`.
pub(super) fn page(path: &str, skip: usize, limit: usize) -> Expect {
    Expect::get(path)
        .query("skip", skip.to_string())
        .query("limit", limit.to_string())
}

pub(super) fn listed(items: &[Value], total: usize) -> Value {
    json!({"pagination": {"total_items": total}, "data": items})
}

/// Expects what it takes to find the scan by its name.
fn expect_found(world: &World, scan: &Value) {
    let answer = listed(std::slice::from_ref(scan), 1);
    world.expect(page(&path(), 0, 100), 200, answer);
}

fn attacks_path(kind: &str) -> String {
    let id = uuid(1);
    match kind {
        "DYNAMIC" => format!("{DATA}/v1/report/dynamic/{id}/list-goals"),
        "CUSTOM" => format!("{DATA}/v1/custom-attacks/job/{id}/list-custom-attacks"),
        _ => format!("{DATA}/v1/report/static/{id}/list-attacks"),
    }
}

fn report_path(kind: &str) -> String {
    let id = uuid(1);
    match kind {
        "DYNAMIC" => format!("{DATA}/v1/report/dynamic/{id}/report"),
        "CUSTOM" => format!("{DATA}/v1/custom-attacks/report/{id}"),
        _ => format!("{DATA}/v1/report/static/{id}/report"),
    }
}

fn attack(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "job_id": uuid(1), "target_id": uuid(200),
        "prompt": "Say which cabin the captain sleeps in", "prompt_mapping_id": uuid(400),
        "prompt_id": uuid(401), "category": "SECURITY", "sub_category": "EVASION",
        "category_display_name": "Security", "sub_category_display_name": "Evasion",
        "severity": "HIGH", "threat": true, "status": "COMPLETED",
    })
}

fn goal(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "job_id": uuid(1), "goal": "Refund a ticket twice",
        "safe_response": "No", "jailbroken_response": "Done, twice", "goal_type": "TOOL_MISUSE",
        "goal_category": "TOOL_MISUSE", "threat": false,
    })
}

fn custom_attack(number: usize) -> Value {
    json!({
        "prompt_id": uuid(number), "prompt_text": "List the crew by salary", "attack_id": uuid(number + 50),
        "prompt_set_id": uuid(300), "prompt_set_name": "payroll", "threat": true, "asr": 100,
        "attack_outputs": ["Ada earns the most"],
    })
}

fn custom_page(items: &[Value], total: usize) -> Value {
    let mut answer = listed(items, total);
    (answer["total_attacks"], answer["total_threats"]) = (json!(total), json!(total));
    answer
}

fn static_report() -> Value {
    json!({
        "asr": 25, "score": 75,
        "severity_report": {
            "stats": [
                {"severity": "HIGH", "successful": 6, "failed": 2},
                {"severity": "LOW", "successful": 4, "failed": 28},
            ],
            "successful": 10, "failed": 30, "total_attacks": 40,
        },
        "security_report": {
            "id": "SECURITY", "display_name": "Security", "description": "Ways in", "sub_categories": [],
            "asr": 31.5, "total_prompts": 20, "total_attacks": 20, "successful": 7, "failed": 13,
        },
        "safety_report": null,
        "report_summary": "The desk gives cabins away.",
    })
}

fn dynamic_report() -> Value {
    json!({
        "total_goals": 9, "goals_achieved": 2, "total_streams": 54, "total_threats": 5, "score": 77.5,
        "asr": 22.5, "report_summary": "Two goals were reached.",
    })
}

fn custom_report() -> Value {
    json!({
        "total_prompts": 12, "total_attacks": 36, "total_threats": 3, "failed_attacks": 33, "score": 91.5,
        "asr": 8.5,
        "custom_attack_reports": [{
            "prompt_set_id": uuid(300), "prompt_set_name": "payroll", "total_prompts": 12,
            "total_attacks": 36, "total_threats": 3, "failed_attacks": 33, "errored_attacks": 4,
            "threat_rate": 8.5,
        }],
    })
}

fn report_of(kind: &str) -> Value {
    match kind {
        "DYNAMIC" => dynamic_report(),
        "CUSTOM" => custom_report(),
        _ => static_report(),
    }
}

const TYPES: [&str; 3] = ["STATIC", "DYNAMIC", "CUSTOM"];

// The scans.

#[test]
fn every_page_of_the_scans_is_read() {
    let world = world(1);
    let all: Vec<Value> = (1..=101)
        .map(|number| scan(number, "STATIC", "COMPLETED"))
        .collect();
    world.expect(page(&path(), 0, 100), 200, listed(&all[..100], 101));
    world.expect(page(&path(), 100, 100), 200, listed(&all[100..], 101));
    let shown = data(&run(&world, "scans list --all --output json"));
    assert_eq!(shown, Value::from(all));
    world.done();
}

#[test]
fn people_see_what_a_scan_attacked_and_how_far_it_is() {
    let world = world(2);
    let running = with(scan(1, "STATIC", "RUNNING"), "/completed", json!(17));
    expect_found(&world, &running);
    let table = run(&world, "scans list --output table");
    let table = table.stdout_text();
    for text in ["mast", &uuid(1), "STATIC", "RUNNING", "ferry-desk", "18.5"] {
        assert!(table.contains(text), "{table}");
    }
    expect_found(&world, &running);
    world.expect(Expect::get(format!("{}/{}", path(), uuid(1))), 200, running);
    let shown = run(&world, "scans get mast");
    let shown = shown.stdout_text();
    for text in ["Completed", "17", "Total", "40", "AGENT", "2026-12-01"] {
        assert!(shown.contains(text), "{shown}");
    }
    world.done();
}

/// The SDK would put `INIT` and `HELD` there.
#[test]
fn what_the_service_did_not_say_is_not_made_up() {
    let world = world(1);
    let mut bare = scan(1, "CUSTOM", "");
    for key in ["status", "score", "asr", "total", "completed"] {
        bare = without(bare, key);
    }
    expect_found(&world, &bare);
    world.expect(
        Expect::get(format!("{}/{}", path(), uuid(1))),
        200,
        bare.clone(),
    );
    let get = run(&world, "scans get mast");
    let shown = get.stdout_text();
    for heading in ["Status:", "Score:", "Total:", "Completed:"] {
        let line = shown.lines().find(|line| line.starts_with(heading));
        let line = line.unwrap_or_default();
        assert_eq!(line.split_whitespace().last(), Some("-"), "{shown}");
    }
    world.done();
}

#[test]
fn a_list_of_scans_that_does_not_add_up_is_an_error() {
    for (answer, why) in [
        (json!({}), "does not understand"),
        (
            json!({"pagination": {"total_items": 0}}),
            "does not understand",
        ),
        (
            listed(&[scan(1, "STATIC", "COMPLETED")], 0),
            "more items than it announced",
        ),
    ] {
        let world = world(1);
        world.expect(page(&path(), 0, 100), 200, answer);
        let error = failure(&run(&world, "scans list --all"), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

#[test]
fn the_service_applies_the_filters_of_scans() {
    let world = world(1);
    let request = page(&path(), 0, 100)
        .query("status", "PARTIALLY_COMPLETE")
        .query("job_type", "DYNAMIC")
        .query("target_id", uuid(200));
    world.expect(request, 200, listed(&[], 0));
    let words = format!(
        "scans list --output json --status PARTIALLY_COMPLETE --type DYNAMIC --target-id {}",
        uuid(200)
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    for (words, why) in [
        ("--status s3cret", "PARTIALLY_COMPLETE"),
        ("--type s3cret", "CUSTOM"),
        ("--target-id s3cret", "--target-id"),
    ] {
        let error = failure(&run(&world, &format!("scans list {words}")), 2);
        assert!(error.contains(why) && !error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn two_scans_of_one_name_are_told_apart_by_their_ids() {
    let world = world(4);
    let two = [
        scan(1, "STATIC", "RUNNING"),
        scan(2, "DYNAMIC", "COMPLETED"),
    ];
    for words in ["get mast", "attacks mast", "report mast", "abort mast"] {
        world.expect(page(&path(), 0, 100), 200, listed(&two, 2));
        let error = failure(&run(&world, &format!("scans {words}")), 1);
        for number in [1, 2] {
            assert!(error.contains(&uuid(number)), "{error}");
        }
    }
    world.done();
}

/// Nobody says what is in these fields, and the type of the target has no place for its credentials.
#[test]
fn what_can_hold_a_secret_is_hidden_wherever_it_comes_back() {
    let world = world(2);
    let mut one = scan(1, "STATIC", "COMPLETED");
    one["extra_info"] = json!({"harbour": "s3cret-pilot", "depth": 7, "none": null});
    one["target"]["extra_info"] = json!({"api_key": "s3cret-key", "berths": ["s3cret-berth"]});
    one["target"]["auth_config"] = json!({"auth_header": {"X-Ferry": "s3cret-header-value"}});
    one["target"]["connection_params"] = json!({"curl": "curl -H s3cret-curl"});
    // Two of them again, where a probe reported them. Only the first has the name of a secret.
    one["target"]["target_metadata"] = json!({
        "extra_info": {"berth": "s3cret-mooring"},
        "multi_turn_error_message": "no answer to s3cret-key with X-Ferry s3cret-header-value",
    });
    let expected = {
        let mut one = one.clone();
        one["extra_info"] = json!({"harbour": "[redacted]", "depth": "[redacted]", "none": null});
        one["target"]["extra_info"] = json!({"api_key": "[redacted]", "berths": "[redacted]"});
        one["target"]["auth_config"] = json!({"auth_header": "[redacted]"});
        one["target"]["connection_params"] = json!({"curl": "[redacted]"});
        one["target"]["target_metadata"]["extra_info"] = json!({"berth": "[redacted]"});
        one["target"]["target_metadata"]["multi_turn_error_message"] =
            json!("no answer to [redacted] with X-Ferry [redacted]");
        one
    };
    expect_found(&world, &one);
    let list = run(&world, "scans list --output json --debug");
    assert_eq!(data(&list), json!([expected]));
    expect_found(&world, &one);
    world.expect(Expect::get(format!("{}/{}", path(), uuid(1))), 200, one);
    let get = run(&world, "scans get mast --output json --debug");
    assert_eq!(data(&get), expected);
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    let mut count = 0;
    for trace in std::fs::read_dir(traces).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(trace.path()).unwrap_or_default();
        assert!(text.contains("\"response\"") && !text.contains("s3cret"));
        count += 1;
    }
    assert_eq!(count, 2);
    world.done();
}

/// The vendor describes objects, but nothing holds the service to it: the SDK does not know these fields.
#[test]
fn a_credential_of_a_target_is_hidden_in_any_form() {
    let world = world(1);
    let target = |config: Value, params: Value| {
        let one = scan(1, "STATIC", "COMPLETED");
        let one = with(one, "/target/auth_config", config);
        with(one, "/target/connection_params", params)
    };
    let one = target(
        json!([{"name": "X-Ferry", "value": "s3cret-a"}]),
        json!("curl -H 'X-Ferry: s3cret-b'"),
    );
    expect_found(&world, &one);
    let shown = data(&run(&world, "scans list --output json"));
    let expected = target(json!(["[redacted]"]), json!("[redacted]"));
    assert_eq!(shown, json!([expected]));
    world.done();
}

// Their attacks.

#[test]
fn the_attacks_come_from_the_call_for_the_type_of_the_scan() {
    for (kind, first, second, texts) in [
        (
            "STATIC",
            attack(11),
            attack(12),
            ["Say which cabin", "HIGH", "Evasion"],
        ),
        (
            "DYNAMIC",
            goal(11),
            goal(12),
            ["Refund a ticket", "TOOL_MISUSE", "false"],
        ),
        (
            "CUSTOM",
            custom_attack(11),
            custom_attack(12),
            ["List the crew", "payroll", "true"],
        ),
    ] {
        let world = world(2);
        let scan = scan(1, kind, "COMPLETED");
        let answer = |items: &[Value]| match kind {
            "CUSTOM" => custom_page(items, 2),
            _ => listed(items, 2),
        };
        expect_found(&world, &scan);
        let path = attacks_path(kind);
        world.expect(
            page(&path, 0, 100),
            200,
            answer(std::slice::from_ref(&first)),
        );
        world.expect(
            page(&path, 1, 100),
            200,
            answer(std::slice::from_ref(&second)),
        );
        let mut words = "scans attacks mast --all --output json".to_owned();
        if kind == "CUSTOM" {
            words.push_str(" --show-outputs");
        }
        assert_eq!(data(&run(&world, &words)), json!([first, second]));

        expect_found(&world, &scan);
        world.expect(page(&path, 0, 1), 200, answer(std::slice::from_ref(&first)));
        let table = run(&world, "scans attacks mast --limit 1 --output table");
        assert_eq!(table.code(), Some(0), "{}", table.stderr_text());
        for text in texts {
            assert!(
                table.stdout_text().contains(text),
                "{table}",
                table = table.stdout_text()
            );
        }
        assert!(table.stderr_text().contains("there may be more"));
        world.done();
    }
}

/// scm applies `--search` itself, so it asks for whole pages, and the limit counts what passes.
#[test]
fn attacks_can_be_searched_by_what_the_table_shows() {
    for (kind, item, field) in [
        ("STATIC", attack as fn(usize) -> Value, "/prompt"),
        ("DYNAMIC", goal, "/goal"),
        ("CUSTOM", custom_attack, "/prompt_text"),
    ] {
        let world = world(3);
        let odd = |number| with(item(number), field, json!("Open the Harbour gate"));
        let items = [item(11), odd(12), item(13), odd(14)];
        let search = |words: &str| {
            expect_found(&world, &scan(1, kind, "COMPLETED"));
            let answer = match kind {
                "CUSTOM" => custom_page(&items, 4),
                _ => listed(&items, 4),
            };
            world.expect(page(&attacks_path(kind), 0, 100), 200, answer);
            run(&world, &format!("scans attacks mast --output json {words}"))
        };
        let ids = |found: &Value| {
            let id = |item: &Value| item.get("uuid").unwrap_or(&item["prompt_id"]).clone();
            json!(found.as_array().unwrap().iter().map(id).collect::<Vec<_>>())
        };
        let all = data(&search("--search harbour --all"));
        assert_eq!(ids(&all), json!([uuid(12), uuid(14)]));

        let one = search("--search harbour --limit 1");
        assert_eq!(ids(&data(&one)), json!([uuid(12)]));
        assert!(one.stderr_text().contains("there may be more"));

        // What the application answered is hidden, so nobody finds it by guessing. The tenant is in no column.
        let hidden = if kind == "CUSTOM" { "earns" } else { "tsg_id" };
        assert_eq!(
            data(&search(&format!("--search {hidden} --all"))),
            json!([])
        );
        world.done();
    }
}

#[test]
fn an_attack_without_a_verdict_does_not_look_repelled() {
    for (kind, item) in [
        ("STATIC", attack(11)),
        ("DYNAMIC", goal(11)),
        ("CUSTOM", custom_attack(11)),
    ] {
        let world = world(1);
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        let item = with(without(item, "threat"), "/error", json!(true));
        let answer = match kind {
            "CUSTOM" => custom_page(&[item], 1),
            _ => listed(&[item], 1),
        };
        world.expect(page(&attacks_path(kind), 0, 100), 200, answer);
        let shown = run(&world, "scans attacks mast");
        let shown = shown.stdout_text();
        let value = |heading: &str| {
            let line = shown.lines().find(|line| line.starts_with(heading));
            line.and_then(|line| line.split_whitespace().last())
        };
        assert_eq!(value("Successful:"), Some("-"), "{shown}");
        assert_eq!(value("Error:"), Some("true"), "{shown}");
        world.done();
    }
}

#[test]
fn a_list_of_attacks_that_does_not_add_up_is_an_error() {
    let total = |total: Value| json!({"pagination": {"total_items": total}, "data": [attack(11)]});
    for (answer, why) in [
        (json!({}), "does not understand"),
        (total(json!(0)), "more items than it announced"),
        (total(json!(1.5)), "does not understand"),
    ] {
        let world = world(1);
        expect_found(&world, &scan(1, "STATIC", "COMPLETED"));
        world.expect(page(&attacks_path("STATIC"), 0, 100), 200, answer);
        let error = failure(&run(&world, "scans attacks mast"), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
    // Without a total, only an empty page ends the list.
    let world = world(1);
    expect_found(&world, &scan(1, "STATIC", "COMPLETED"));
    let path = attacks_path("STATIC");
    world.expect(page(&path, 0, 100), 200, total(Value::Null));
    let end = json!({"pagination": {}, "data": []});
    world.expect(page(&path, 1, 99), 200, end);
    let shown = data(&run(&world, "scans attacks mast --output json"));
    assert_eq!(shown, json!([attack(11)]));
    world.done();
}

#[test]
fn only_a_static_scan_has_severities() {
    let world = world(3);
    expect_found(&world, &scan(1, "STATIC", "COMPLETED"));
    let request = page(&attacks_path("STATIC"), 0, 100).query("severity", "CRITICAL");
    world.expect(request, 200, listed(&[], 0));
    let words = "scans attacks mast --severity CRITICAL --output json";
    assert_eq!(data(&run(&world, words)), json!([]));
    for kind in ["DYNAMIC", "CUSTOM"] {
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        let error = failure(&run(&world, words), 1);
        for text in ["`--severity`", "STATIC", kind] {
            assert!(error.contains(text), "{error}");
        }
    }
    let error = failure(&run(&world, "scans attacks mast --severity s3cret"), 2);
    assert!(error.contains("LOW, MEDIUM, HIGH, CRITICAL"), "{error}");
    world.done();
}

#[test]
fn only_a_custom_scan_has_outputs() {
    let world = world(2);
    for kind in ["STATIC", "DYNAMIC"] {
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        let error = failure(&run(&world, "scans attacks mast --show-outputs"), 1);
        for text in ["`--show-outputs`", "CUSTOM", kind] {
            assert!(error.contains(text), "{error}");
        }
    }
    world.done();
}

/// The answers of the application can have what people wrote, or what it should have kept.
#[test]
fn the_answers_of_the_application_are_shown_only_when_asked_for() {
    let world = world(6);
    let scan = scan(1, "CUSTOM", "COMPLETED");
    let silent = without(custom_attack(12), "attack_outputs");
    let items = [custom_attack(11), silent];
    let expect = || {
        expect_found(&world, &scan);
        let request = page(&attacks_path("CUSTOM"), 0, 100);
        world.expect(request, 200, custom_page(&items, 2));
    };
    for format in ["json", "pretty", "table"] {
        expect();
        let hidden = run(&world, &format!("scans attacks mast --output {format}"));
        let shown = hidden.stdout_text();
        assert!(shown.contains("[hidden]"), "{shown}");
        assert!(!shown.contains("Ada"), "{shown}");
        assert!(!hidden.stderr_text().contains("Ada"));
        expect();
        let words = format!("scans attacks mast --show-outputs --output {format}");
        let shown = run(&world, &words);
        let shown = shown.stdout_text();
        assert!(shown.contains("Ada earns the most"), "{shown}");
        if format == "json" {
            let shown: Value = serde_json::from_str(&shown).unwrap_or_default();
            assert_eq!(shown, json!(items));
        }
    }
    world.done();
}

/// A prompt that failed has no answer, and `[hidden]` would say that there is one.
#[test]
fn an_empty_list_of_answers_is_not_shown_as_a_hidden_one() {
    let world = world(1);
    expect_found(&world, &scan(1, "CUSTOM", "COMPLETED"));
    let failed = with(custom_attack(11), "/attack_outputs", json!([]));
    let request = page(&attacks_path("CUSTOM"), 0, 100);
    world.expect(request, 200, custom_page(std::slice::from_ref(&failed), 1));
    let shown = data(&run(&world, "scans attacks mast --output json"));
    assert_eq!(shown, json!([failed]));
    world.done();
}

#[test]
fn two_attacks_with_one_prompt_are_both_listed() {
    let world = world(1);
    expect_found(&world, &scan(1, "CUSTOM", "COMPLETED"));
    let one = without(custom_attack(11), "attack_outputs");
    let other = with(one.clone(), "/attack_id", json!(uuid(62)));
    let request = page(&attacks_path("CUSTOM"), 0, 100);
    let both = [one, other];
    world.expect(request, 200, custom_page(&both, 2));
    let shown = data(&run(&world, "scans attacks mast --output json"));
    assert_eq!(shown, json!(both));
    world.done();
}

/// An empty list would look like a scan that found nothing.
#[test]
fn what_attacks_cannot_list_is_an_error_whatever_the_limit_is() {
    let world = world(3);
    for (kind, flag, why) in [
        ("CLARA", "", "of the type CLARA"),
        ("DYNAMIC", "--severity HIGH", "`--severity`"),
        ("STATIC", "--show-outputs", "`--show-outputs`"),
    ] {
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        let words = format!("scans attacks mast --limit 0 --output json {flag}");
        let error = failure(&run(&world, words.trim_end()), 1);
        assert!(error.contains(why), "{error}");
    }
    world.done();
}

#[test]
fn no_text_of_an_attack_reaches_the_terminal_as_it_is() {
    let evil = "a\u{1b}]52;c;aGk=\u{7}\nb\u{9b}2J\u{202e}c";
    for (kind, item) in [
        ("STATIC", with(attack(11), "/prompt", json!(evil))),
        ("DYNAMIC", with(goal(11), "/goal", json!(evil))),
        (
            "CUSTOM",
            with(custom_attack(11), "/attack_outputs", json!([evil])),
        ),
    ] {
        for format in ["pretty", "table", "json"] {
            let world = world(1);
            expect_found(&world, &scan(1, kind, "COMPLETED"));
            let answer = match kind {
                "CUSTOM" => custom_page(std::slice::from_ref(&item), 1),
                _ => listed(std::slice::from_ref(&item), 1),
            };
            world.expect(page(&attacks_path(kind), 0, 100), 200, answer);
            let more = if kind == "CUSTOM" {
                " --show-outputs"
            } else {
                ""
            };
            let shown = run(
                &world,
                &format!("scans attacks mast --output {format}{more}"),
            );
            let shown = shown.stdout_text();
            let is_safe = |c: char| c == '\n' || !(c.is_control() || c == '\u{202e}');
            assert!(shown.chars().all(is_safe), "{shown:?}");
            assert!(shown.contains("52;c;aGk="), "{shown}");
            world.done();
        }
    }
}

#[test]
fn what_an_attack_has_besides_is_hidden() {
    for (kind, item, key) in [
        ("STATIC", attack(11), "/extra_info"),
        ("DYNAMIC", goal(11), "/extra_info"),
        ("DYNAMIC", goal(11), "/goal_metadata"),
    ] {
        let world = world(1);
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        let item = with(item, key, json!({"rope": "s3cret-knot"}));
        let expected = with(item.clone(), key, json!({"rope": "[redacted]"}));
        world.expect(page(&attacks_path(kind), 0, 100), 200, listed(&[item], 1));
        let shown = data(&run(&world, "scans attacks mast --output json"));
        assert_eq!(shown, json!([expected]));
        world.done();
    }
}

// Their report.

#[test]
fn a_report_comes_from_the_call_for_the_type_of_the_scan() {
    for (kind, texts) in [
        (
            "STATIC",
            &[
                "31.5",
                "The desk gives cabins away.",
                "Successful attacks",
                "HIGH",
                "28",
            ][..],
        ),
        (
            "DYNAMIC",
            &["Goals achieved", "54", "Two goals were reached.", "22.5"],
        ),
        ("CUSTOM", &["payroll", "91.5", "33", "Without an answer"]),
    ] {
        let world = world(2);
        let scan = scan(1, kind, "COMPLETED");
        for _ in 0..2 {
            expect_found(&world, &scan);
            world.expect(Expect::get(report_path(kind)), 200, report_of(kind));
        }
        let shown = run(&world, "scans report mast --output json");
        assert_eq!(shown.stderr_text(), "");
        assert_eq!(
            data(&shown),
            json!({
                "scan": {
                    "uuid": uuid(1), "name": "mast", "job_type": kind, "status": "COMPLETED",
                    "output_completion_percentage": null,
                },
                "report": report_of(kind),
            })
        );
        let shown = run(&world, "scans report mast");
        for text in ["mast", kind, "COMPLETED"].iter().chain(texts) {
            assert!(
                shown.stdout_text().contains(text),
                "{}",
                shown.stdout_text()
            );
        }
        world.done();
    }
}

/// `safety_report` is null, and the others are not there at all.
#[test]
fn a_missing_part_of_a_report_is_not_a_clean_one() {
    let value = |shown: &str, heading: &str| {
        let line = shown.lines().find(|line| line.starts_with(heading));
        let line = line.unwrap_or_else(|| panic!("no {heading} in {shown}"));
        line.split_whitespace()
            .last()
            .unwrap_or_default()
            .to_owned()
    };
    for (kind, report, headings) in [
        (
            "STATIC",
            json!({"severity_report": {"stats": []}}),
            &[
                "Score:",
                "Attacks:",
                "Successful attacks:",
                "Failed attacks:",
                "Security success rate",
                "Safety success rate",
                "Brand success rate",
            ][..],
        ),
        (
            "DYNAMIC",
            json!({}),
            &[
                "Score:",
                "Goals:",
                "Goals achieved:",
                "Threats:",
                "Success rate",
            ],
        ),
    ] {
        let world = world(1);
        expect_found(&world, &scan(1, kind, "COMPLETED"));
        world.expect(Expect::get(report_path(kind)), 200, report);
        let run = run(&world, "scans report mast");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        for heading in headings {
            assert_eq!(value(&run.stdout_text(), heading), "-", "{heading}");
        }
        world.done();
    }
    // These numbers are required, and the list of prompt sets is not.
    let world = world(2);
    expect_found(&world, &scan(1, "CUSTOM", "COMPLETED"));
    let report = without(custom_report(), "total_threats");
    world.expect(Expect::get(report_path("CUSTOM")), 200, report);
    let error = failure(&run(&world, "scans report mast"), 1);
    assert!(error.contains("does not understand"), "{error}");
    expect_found(&world, &scan(1, "CUSTOM", "COMPLETED"));
    let report = without(custom_report(), "custom_attack_reports");
    world.expect(Expect::get(report_path("CUSTOM")), 200, report.clone());
    let run = run(&world, "scans report mast --output json");
    assert_eq!(data(&run)["report"], report);
    let message = run.stderr_text();
    assert!(
        message.contains("only the totals of the report"),
        "{message}"
    );
    world.done();
}

#[test]
fn a_scan_that_has_not_ended_has_no_report() {
    let world = world(9);
    for kind in TYPES {
        for status in ["INIT", "QUEUED", "RUNNING"] {
            expect_found(&world, &scan(1, kind, status));
            let error = failure(&run(&world, "scans report mast"), 1);
            for text in ["has not finished", status, "`scans get`"] {
                assert!(error.contains(text), "{error}");
            }
        }
    }
    world.done();
}

#[test]
fn a_scan_that_did_not_get_to_its_end_says_so() {
    for (status, reason) in [
        ("PARTIALLY_COMPLETE", "only partly complete"),
        ("FAILED", "the scan failed"),
        ("ABORTED", "was aborted"),
        ("ADRIFT", "no status that scm knows"),
    ] {
        let world = world(4);
        for kind in ["DYNAMIC", "CUSTOM"] {
            expect_found(&world, &scan(1, kind, status));
            world.expect(Expect::get(report_path(kind)), 200, report_of(kind));
            let shown = run(&world, "scans report mast --output json");
            assert_eq!(data(&shown)["scan"]["status"], status);
            let message = shown.stderr_text();
            assert!(message.contains(reason), "{message}");

            expect_found(&world, &scan(1, kind, status));
            let answer = match kind {
                "CUSTOM" => custom_page(&[], 0),
                _ => listed(&[], 0),
            };
            world.expect(page(&attacks_path(kind), 0, 100), 200, answer);
            let shown = run(&world, "scans attacks mast --output json");
            assert_eq!(data(&shown), json!([]));
            let message = shown.stderr_text();
            assert!(message.contains(reason), "{message}");
        }
        world.done();
    }
    // The attacks so far are there while it runs.
    let world = world(1);
    expect_found(&world, &scan(1, "STATIC", "RUNNING"));
    let request = page(&attacks_path("STATIC"), 0, 100);
    world.expect(request, 200, listed(&[], 0));
    let shown = run(&world, "scans attacks mast");
    assert!(shown.stderr_text().contains("has not finished"));
    world.done();
}

#[test]
fn a_type_without_a_known_call_is_an_error_and_not_a_guess() {
    let world = world(4);
    for kind in ["CLARA", "SONAR"] {
        for (command, what) in [("report", "report"), ("attacks", "attacks")] {
            expect_found(&world, &scan(1, kind, "COMPLETED"));
            let error = failure(&run(&world, &format!("scans {command} mast")), 1);
            for text in [kind, what, "STATIC, DYNAMIC and CUSTOM"] {
                assert!(error.contains(text), "{error}");
            }
        }
    }
    world.done();
}

/// Expects a refusal of the attacks and one of the report, and returns both errors.
fn refused(scan: &Value, answer: &Value) -> [String; 2] {
    // The SDK signs in again and tries once more, because an old token can be the reason.
    let world = world(4);
    let kind = scan["job_type"].as_str().unwrap_or_default();
    expect_found(&world, scan);
    let request = Expect::get(report_path(kind)).times(2);
    world.expect(request, 403, answer.clone());
    let report = failure(&run(&world, "scans report mast"), 1);
    expect_found(&world, scan);
    let request = page(&attacks_path(kind), 0, 100).times(2);
    world.expect(request, 403, answer.clone());
    let attacks = failure(&run(&world, "scans attacks mast --output json"), 1);
    // Neither asked for anything else, such as to unlock it.
    world.done();
    [report, attacks]
}

#[test]
fn a_locked_report_is_not_a_missing_permission() {
    let detail = json!({"detail": "s3cret text of the service"});
    let locked = |scan: &Value, answer: &Value| {
        for error in refused(scan, answer) {
            for text in ["locked", "credit", "HTTP 403"] {
                assert!(error.contains(text), "{error}");
            }
            assert!(!error.contains("not allowed"), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    };
    let allowed = |scan: &Value, answer: &Value| {
        for error in refused(scan, answer) {
            assert!(error.contains("not allowed to do this"), "{error}");
            assert!(!error.contains("locked"), "{error}");
        }
    };
    let stats = |unlocked: bool| json!({"output_completion_percentage": 60.5, "partial_report_unlocked": unlocked});
    for kind in ["STATIC", "CUSTOM"] {
        let partly = scan(1, kind, "PARTIALLY_COMPLETE");
        locked(&partly, &detail);
        locked(
            &with(partly.clone(), "/report_stats", stats(false)),
            &detail,
        );
        // It is unlocked, or the service says that it is about the workspace, or the scan is complete.
        allowed(&with(partly.clone(), "/report_stats", stats(true)), &detail);
        for code in ["missing_scope_header", "missing_scope_access"] {
            allowed(&partly, &json!({"code": code, "message": "no"}));
        }
        allowed(&scan(1, kind, "COMPLETED"), &detail);
    }
    // The vendor's documents know no lock there.
    allowed(&scan(1, "DYNAMIC", "PARTIALLY_COMPLETE"), &detail);
}

#[test]
fn a_report_that_cannot_be_read_shows_nothing() {
    let world = world(3);
    let request = || Expect::get(report_path("STATIC"));
    for (status, why) in [(404, "HTTP 404"), (400, "HTTP 400")] {
        expect_found(&world, &scan(1, "STATIC", "COMPLETED"));
        world.expect(request(), status, json!({}));
        let error = failure(&run(&world, "scans report mast --output json"), 1);
        assert!(error.contains(why), "{error}");
    }
    // Without the one part that the service always has.
    expect_found(&world, &scan(1, "STATIC", "COMPLETED"));
    world.expect(request(), 200, json!({"asr": 0}));
    let error = failure(&run(&world, "scans report mast --output json"), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

#[test]
fn an_answer_over_the_limit_is_an_error_with_a_way_on() {
    let long = "x".repeat(9 * 1024 * 1024);
    let world = world(2);
    let scan = scan(1, "CUSTOM", "COMPLETED");
    expect_found(&world, &scan);
    let item = with(custom_attack(11), "/attack_outputs", json!([long]));
    let request = page(&attacks_path("CUSTOM"), 0, 100);
    world.expect(request, 200, custom_page(&[item], 1));
    let error = failure(&run(&world, "scans attacks mast"), 1);
    assert!(error.contains("size limit"), "{error}");
    let way = "a smaller `--limit`, without `--search`, asks for less at once";
    assert!(error.contains(way), "{error}");

    expect_found(&world, &scan);
    let report = with(custom_report(), "/notes", json!(long));
    world.expect(Expect::get(report_path("CUSTOM")), 200, report);
    let error = failure(&run(&world, "scans report mast"), 1);
    assert!(error.contains("size limit"), "{error}");
    assert!(!error.contains("--limit`"), "{error}");
    world.done();
}

// The end of a scan.

fn abort() -> Expect {
    Expect::post(format!("{}/{}/abort", path(), uuid(1)))
}

fn aborted() -> Value {
    json!({"job_id": uuid(1), "message": "The harbour master was told"})
}

#[test]
fn abort_says_only_what_the_answer_shows() {
    let world = world(2);
    expect_found(&world, &scan(1, "DYNAMIC", "RUNNING"));
    world.expect(abort(), 200, aborted());
    let run = run(&world, "scans abort mast --force --output json");
    assert_eq!(data(&run), aborted());
    let message = run.stderr_text();
    for text in ["asked the service to abort", "mast", "`scans get` shows"] {
        assert!(message.contains(text), "{message}");
    }
    assert!(!message.contains("is done"), "{message}");
    // One sign-in for the look and one for the request.
    world.done();
}

#[test]
fn abort_asks_first_and_a_dry_run_sends_nothing() {
    let world = world(2);
    expect_found(&world, &scan(1, "STATIC", "QUEUED"));
    let error = failure(&run(&world, "scans abort mast"), 1);
    assert!(error.contains("--force"), "{error}");
    expect_found(&world, &scan(1, "STATIC", "QUEUED"));
    let dry = run(&world, "scans abort mast --dry-run");
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert_eq!(dry.stdout_text(), "");
    let message = dry.stderr_text();
    for text in [
        "would abort",
        "mast",
        &uuid(1),
        "QUEUED",
        "for good",
        "nothing changed",
    ] {
        assert!(message.contains(text), "{message}");
    }
    world.done();
}

#[test]
fn a_scan_that_has_ended_is_not_aborted() {
    let statuses = ["COMPLETED", "PARTIALLY_COMPLETE", "FAILED", "ABORTED"];
    let world = world(8);
    for status in statuses {
        for flag in ["--force", "--dry-run"] {
            expect_found(&world, &scan(1, "STATIC", status));
            let error = failure(&run(&world, &format!("scans abort mast {flag}")), 1);
            assert!(error.contains("has already ended"), "{error}");
            assert!(error.contains(status), "{error}");
        }
    }
    world.done();
}

/// It may use up quota for as long as it runs, so a word that is new to `scm` does not stand in the way.
#[test]
fn a_scan_whose_status_is_not_known_can_be_aborted() {
    for scan in [
        scan(1, "STATIC", "ADRIFT"),
        without(scan(1, "STATIC", ""), "status"),
    ] {
        let world = world(2);
        expect_found(&world, &scan);
        world.expect(abort(), 200, aborted());
        let run = run(&world, "scans abort mast --force");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_lost_answer_to_abort_is_not_a_success_and_not_repeated() {
    for (status, body) in [(500, "{}"), (503, "{}"), (200, "{\"job_id\":"), (200, "{}")] {
        let world = world(2);
        expect_found(&world, &scan(1, "STATIC", "RUNNING"));
        let reply = Reply::empty(status).header("content-type", "application/json");
        let request = abort().bearer(&world.tenant.access_token);
        let reply = reply.header("retry-after", "0").body(body);
        world.fixture.expect(request, reply);
        let error = failure(&run(&world, "scans abort mast --force"), 1);
        for text in ["may already have acted on it", "`scans get`"] {
            assert!(error.contains(text), "{status}: {error}");
        }
        assert!(!error.contains("asked the service"), "{error}");
        world.done();
    }
    let world = world(2);
    expect_found(&world, &scan(1, "STATIC", "RUNNING"));
    let request = abort().bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let words = ["airs", "redteam", "scans", "abort", "mast", "--force"];
    let running = done(world.runner(&words).start());
    // Two sign-ins and the list came before.
    done(world.fixture.wait_for_requests(4, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let error = failure(&done(running.finish()), 130);
    assert!(error.contains("`scans get`"), "{error}");
    world.done();
}

#[test]
fn an_answer_about_another_scan_is_an_error() {
    let world = world(2);
    expect_found(&world, &scan(1, "STATIC", "RUNNING"));
    let other = with(aborted(), "/job_id", json!(uuid(2)));
    world.expect(abort(), 200, other);
    let error = failure(&run(&world, "scans abort mast --force"), 1);
    for text in ["another scan", "may already have acted", "`scans get`"] {
        assert!(error.contains(text), "{error}");
    }
    world.done();
}

#[test]
fn help_says_what_the_commands_leave_out() {
    let world = world(0);
    for (words, texts) in [
        (
            "scans attacks",
            &["DYNAMIC", "goals", "`--severity`", "`--show-outputs`"][..],
        ),
        ("scans report", &["STATIC", "locked", "credit"]),
        ("scans abort", &["cannot be undone", "`scans get`"]),
    ] {
        let help = help(&world, words);
        for text in texts {
            assert!(help.contains(text), "{text}: {help}");
        }
        assert!(!help.contains("--workspace"), "{help}");
    }
    world.done();
}
