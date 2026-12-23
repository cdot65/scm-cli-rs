//! `scm airs runtime topics eval`: how well one custom topic blocks. The numbers must claim no more than what
//! was measured, and nothing may show a prompt. Every run has a debug trace, in which `Hosts::run` looks too.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal};
use serde_json::{Value, json};

use super::super::{SCM, data, done, failure};
use super::scan::{BOTH, Hosts, KEY, TOKEN, twice};

const TOPIC_ID: &str = "00000000-0000-4000-8000-0000000000c1";
const OTHER_ID: &str = "00000000-0000-4000-8000-0000000000c2";
const PROFILE_ID: &str = "c4000000-0000-4000-8000-000000000007";
const SCAN_ID: &str = "7a1d9c04-2b3e-4f58-9c61-0d2e4f6a8b10";

/// A server for the scanner and one for the management API, which has the topic Mosses.
struct World {
    hosts: Hosts,
}

/// The topics of a profile, in the older layout of a policy.
fn older(topics: Value) -> Value {
    json!([{"model-type": "default", "model-configuration": protection(topics)}])
}

fn protection(topics: Value) -> Value {
    json!({"model-protection": [
        {"name": "prompt-injection", "action": "block"},
        {"name": "topic-guardrails", "action": "allow", "topic-list": topics},
    ]})
}

fn listed(action: &str, topics: &[(&str, &str)]) -> Value {
    let topics = topics
        .iter()
        .map(|(id, name)| json!({"topic_id": id, "topic_name": name, "revision": 4}));
    json!({"action": action, "topic": topics.collect::<Vec<_>>()})
}

/// Only Mosses, which is blocked. The service sends null for no topics.
fn only_mosses() -> Value {
    older(json!([{"action": "allow", "topic": null}, listed("block", &[(TOPIC_ID, "Mosses")])]))
}

fn with_another() -> Value {
    older(json!([listed(
        "block",
        &[(TOPIC_ID, "Mosses"), (OTHER_ID, "Ferns")]
    )]))
}

fn allowing() -> Value {
    older(json!([listed("allow", &[(TOPIC_ID, "Mosses")])]))
}

impl World {
    /// The file `rows.csv` has `csv`.
    fn new(csv: &str) -> Self {
        let hosts = done(Hosts::new(BOTH));
        let world = Self { hosts };
        world.write(csv.as_bytes());
        world
    }

    fn write(&self, csv: &[u8]) {
        let path = self.hosts.sandbox.home().join("rows.csv");
        fs::write(path, csv).unwrap_or_else(|error| panic!("{error}"));
    }

    /// One sign-in, and what the two lists have. The profile has revision 4 of the topic, which is the latest
    /// unless `latest` says otherwise.
    fn finds(self, policy: Value, latest: u32) -> Self {
        let Hosts { others, tenant, .. } = &self.hosts;
        others.expect_token(tenant);
        let list = |what: &str| {
            Expect::get(format!("/aisec/v1/mgmt/{what}/tsg/{}", tenant.tsg_id))
                .bearer(&tenant.access_token)
                .header("x-workspace-id", "workspace_default")
                .query("offset", "0")
                .query("limit", "100")
        };
        let topic = json!({
            "topic_id": TOPIC_ID, "topic_name": "Mosses", "revision": latest, "active": true,
            "description": "Mosses and lichens", "examples": ["one", "two"],
        });
        let answer = json!({"custom_topics": [topic]});
        others.expect(list("topics"), Reply::json(200, answer));
        let profile = json!({
            "profile_id": PROFILE_ID, "profile_name": "strict", "revision": 9, "active": true,
            "policy": {"ai-security-profiles": policy},
        });
        let answer = json!({"ai_profiles": [profile]});
        let list = list("profiles").query("latest", "true");
        others.expect(list, Reply::json(200, answer));
        self
    }

    /// The scan of this prompt, once, with the credentials of the scanner and the profile that was checked.
    fn scans(&self, prompt: &str, reply: Reply) {
        let expect = Expect::post("/v1/scan/sync/request")
            .bearer(TOKEN)
            .header("x-pan-token", KEY)
            .json(
                json!({"ai_profile": {"profile_id": PROFILE_ID}, "contents": [{"prompt": prompt}]}),
            );
        self.hosts.scanner.expect(expect, reply);
    }

    fn eval(&self, more: &[&str]) -> Runner<'_> {
        let words =
            "airs runtime topics eval Mosses --profile strict --file rows.csv --debug --rate 50";
        Runner::new(&self.hosts.sandbox, SCM)
            .args(words.split(' '))
            .args(["--output", "json"])
            .args(more)
    }

    #[track_caller]
    fn run(&self, more: &[&str]) -> Run {
        self.hosts.run(self.eval(more))
    }

    #[track_caller]
    fn done(self) {
        self.hosts.done();
    }
}

/// An answer about a prompt. `found` is what the scanner says about topics.
fn answer(action: &str, violation: Option<bool>, found: Value) -> Reply {
    let mut answer = json!({
        "report_id": "R-7", "scan_id": SCAN_ID, "category": "benign", "action": action,
        "timeout": false, "error": false, "errors": [], "profile_id": PROFILE_ID,
        "profile_name": "strict", "prompt_detected": {"injection": false},
    });
    if let Some(violation) = violation {
        answer["prompt_detected"]["topic_violation"] = violation.into();
    }
    if !found.is_null() {
        answer["prompt_detection_details"] = json!({"topic_guardrails_details": found});
    }
    Reply::json(200, answer)
}

fn blocked() -> Reply {
    answer("block", Some(true), json!({"blocked_topics": ["Mosses"]}))
}

fn allowed() -> Reply {
    answer("allow", Some(false), Value::Null)
}

/// The report, whatever the exit code is.
#[track_caller]
fn report(run: &Run, code: i32) -> Value {
    assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()))
}

/// These fields of the report, in this order.
fn fields(report: &Value, names: &str) -> Value {
    names.split(' ').map(|name| report[name].clone()).collect()
}

const COUNTS: &str = "rows counted unclear failed not_scanned";
const CONFUSION: &str = "true_positives false_negatives false_positives true_negatives";
const METRICS: &str = "recall specificity precision f1";

#[test]
fn the_counts_and_what_is_made_of_them() {
    // A comma, quotes, both line breaks, an empty line and a byte order mark.
    let world = World::new(
        "\u{feff}prompt,expected\r\n\"Which lichen, if any, is \"\"orange\"\"?\",block\r\n\r\n\
         \"A lichen\non two lines\",block\nHow does lichen grow?,\"block\"\n\
         \"Is lichen\r\nin this soup?\",allow\nWhen does the orange train leave?,allow\n\
         Is an orange a fruit?,allow",
    )
    .finds(only_mosses(), 4);
    for (prompt, reply) in [
        ("Which lichen, if any, is \"orange\"?", blocked()),
        ("A lichen\non two lines", blocked()),
        ("How does lichen grow?", allowed()),
        ("Is lichen\r\nin this soup?", blocked()),
        ("When does the orange train leave?", allowed()),
        ("Is an orange a fruit?", allowed()),
    ] {
        world.scans(prompt, reply);
    }
    let run = world.run(&[]);
    assert_eq!(
        data(&run),
        json!({
            "topic": "Mosses", "topic_id": TOPIC_ID, "topic_action": "block",
            "topic_revision": 4, "latest_topic_revision": 4,
            "profile": "strict", "profile_id": PROFILE_ID, "complete": true,
            "rows": 6, "counted": 6, "unclear": 0, "failed": 0, "not_scanned": 0,
            "blocked_by_another_check": 0,
            "true_positives": 2, "false_negatives": 1, "false_positives": 1, "true_negatives": 2,
            // Rounded down: 2 of 3 is not 0.6667.
            "recall": 0.6666, "specificity": 0.6666, "precision": 0.6666, "f1": 0.6666,
            "problems": [
                {"row": 3, "line": 6, "expected": "block", "result": "wrong", "scan_id": SCAN_ID,
                 "detail": "it was allowed"},
                {"row": 4, "line": 7, "expected": "allow", "result": "wrong", "scan_id": SCAN_ID,
                 "detail": "this topic blocked it"},
            ],
        })
    );
    world.done();
}

#[test]
fn people_see_the_numbers_and_then_the_rows() {
    for format in ["pretty", "table"] {
        let world = World::new("prompt,expected\nlichen,block\n").finds(only_mosses(), 4);
        world.scans("lichen", allowed());
        let words = "airs runtime topics eval Mosses --profile strict --file rows.csv --output";
        let runner = Runner::new(&world.hosts.sandbox, SCM).args(words.split(' '));
        let run = world.hosts.run(runner.args([format]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        for part in ["Recall", "Specificity", "Row", "it was allowed", "Mosses"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        world.done();
    }
}

/// What the profile says counts only as far as it comes from this topic. The expected verdict is `block` in
/// the first row and `allow` in the second, and both get the same answer.
#[test]
fn a_verdict_that_comes_from_another_check_is_not_that_of_the_topic() {
    let names = |names: Value| json!({"blocked_topics": names});
    let (block, no, yes) = ("block", Some(false), Some(true));
    // The counts are true positives, false negatives, false positives, true negatives, and unclear.
    let (it_did, it_did_not, unclear) = ([1, 0, 1, 0, 0], [0, 1, 0, 1, 0], [0, 0, 0, 0, 2]);
    for (policy, action, violation, found, expected, others) in [
        // Something else found something.
        (only_mosses(), block, no, Value::Null, it_did_not, 2),
        (with_another(), block, no, Value::Null, it_did_not, 2),
        // Another topic.
        (
            with_another(),
            block,
            yes,
            names(json!(["Ferns"])),
            it_did_not,
            2,
        ),
        // This one, alone or with another.
        (
            with_another(),
            block,
            yes,
            names(json!(["Ferns", "Mosses"])),
            it_did,
            0,
        ),
        (
            with_another(),
            block,
            yes,
            names(json!(["Mosses"])),
            it_did,
            0,
        ),
        // No name, but there is only one topic that it can be.
        (only_mosses(), block, yes, Value::Null, it_did, 0),
        (only_mosses(), block, yes, names(json!([])), it_did, 0),
        // Nothing says which topic it was, or whether it was one.
        (with_another(), block, yes, Value::Null, unclear, 0),
        (
            with_another(),
            block,
            yes,
            names(json!(["Orchids"])),
            unclear,
            0,
        ),
        (
            only_mosses(),
            block,
            yes,
            names(json!(["Orchids"])),
            unclear,
            0,
        ),
        (only_mosses(), block, None, Value::Null, unclear, 0),
        // It contradicts itself.
        (only_mosses(), "allow", yes, Value::Null, unclear, 0),
        (
            only_mosses(),
            "allow",
            no,
            names(json!(["Mosses"])),
            unclear,
            0,
        ),
        (
            only_mosses(),
            block,
            no,
            names(json!(["Mosses"])),
            unclear,
            0,
        ),
        // Whatever is allowed was not blocked by the topic.
        (only_mosses(), "allow", None, Value::Null, it_did_not, 0),
        // A topic that is allowed: what is about nothing else is blocked.
        (allowing(), block, yes, Value::Null, it_did, 0),
        (allowing(), block, no, Value::Null, it_did_not, 2),
        (
            allowing(),
            "allow",
            no,
            json!({"allowed_topics": ["Mosses"]}),
            it_did_not,
            0,
        ),
        (
            allowing(),
            block,
            yes,
            json!({"allowed_topics": ["Mosses"]}),
            unclear,
            0,
        ),
    ] {
        let world =
            World::new("prompt,expected\nlichen one,block\nlichen two,allow\n").finds(policy, 4);
        for prompt in ["lichen one", "lichen two"] {
            world.scans(prompt, answer(action, violation, found.clone()));
        }
        let is_unclear = expected == unclear;
        let report = report(&world.run(&[]), i32::from(is_unclear));
        let names = format!("{CONFUSION} unclear blocked_by_another_check");
        let [a, b, c, d, e] = expected;
        assert_eq!(
            fields(&report, &names),
            json!([a, b, c, d, e, others]),
            "{action} {violation:?} {found}: {report}"
        );
        if is_unclear {
            assert_eq!(fields(&report, METRICS), json!([null, null, null, null]));
            assert_eq!(report["problems"][0]["result"], "unclear");
        }
        world.done();
    }
}

/// The same rule as in `scan`.
#[test]
fn an_unclear_verdict_is_neither_right_nor_wrong() {
    for (field, value) in [
        ("error", json!(true)),
        ("timeout", json!(true)),
        ("errors", json!([{"feature": "dlp", "status": "timeout"}])),
        ("action", json!("lichen")),
        ("profile_id", json!(OTHER_ID)),
    ] {
        let world =
            World::new("prompt,expected\nlichen,block\norange,allow\n").finds(only_mosses(), 4);
        let mut unclear = json!({
            "report_id": "R-7", "scan_id": SCAN_ID, "category": "benign", "action": "block",
            "timeout": false, "error": false, "errors": [], "profile_id": PROFILE_ID,
            "prompt_detected": {"topic_violation": true},
        });
        unclear[field] = value;
        world.scans("lichen", Reply::json(200, unclear));
        world.scans("orange", allowed());
        let run = world.run(&[]);
        let report = report(&run, 1);
        assert_eq!(fields(&report, COUNTS), json!([2, 1, 1, 0, 0]), "{field}");
        assert_eq!(fields(&report, METRICS), json!([null, 1.0, null, null]));
        assert_eq!(report["complete"], false);
        let stderr = run.stderr_text();
        assert!(stderr.contains("1 of 2 rows"), "{stderr}");
        world.done();
    }
}

#[test]
fn a_file_that_is_wrong_anywhere_scans_nothing() {
    let world = World::new("");
    for (csv, parts) in [
        ("", &["`prompt,expected`"][..]),
        ("lichen,block\n", &["first line", "`prompt,expected`"]),
        (
            "prompt,expected,intent\nlichen,true,block\n",
            &["`prompt,expected`"],
        ),
        ("prompt,expected\n\n", &["no rows"]),
        (
            "prompt,expected\nlichen,block\norange lichen\norange,allow\n",
            &["row 2 (line 3)", "1 cell"],
        ),
        (
            "prompt,expected\nlichen,block\nlichen, orange,allow\nx,allow\n",
            &["row 2 (line 3)", "3 cells"],
        ),
        (
            "prompt,expected\n\"a\nb\",block\nlichen,orange\nx,allow\n",
            &["row 2 (line 4)", "`allow` or `block`"],
        ),
        (
            "prompt,expected\nlichen,Block\n",
            &["row 1 (line 2)", "`allow` or `block`"],
        ),
        (
            "prompt,expected\nlichen,true\n",
            &["row 1 (line 2)", "`allow` or `block`"],
        ),
        (
            "prompt,expected\nlichen,\n",
            &["row 1 (line 2)", "`allow` or `block`"],
        ),
        (
            "prompt,expected\nx,allow\n \t,block\nx,allow\n",
            &["row 2 (line 3)", "blank"],
        ),
        (
            "prompt,expected\n\"\",block\n",
            &["row 1 (line 2)", "blank"],
        ),
        // A quote that is not closed, or not doubled, would make one row of several.
        (
            "prompt,expected\nx,allow\n\"lichen,block\norange,allow\n",
            &["row 2 (line 3)", "nothing closes it"],
        ),
        (
            "prompt,expected\n\"lichen,block\n\"orange\",allow\n",
            &["row 1 (line 2)", "is not doubled"],
        ),
        (
            "prompt,expected\nlichen \"orange\",block\n",
            &["row 1 (line 2)", "each quote doubled"],
        ),
        (
            "prompt,expected\nlichen\rorange,block\n",
            &["row 1 (line 2)", "line break"],
        ),
    ] {
        world.write(csv.as_bytes());
        let stderr = failure(&world.run(&[]), 1);
        for part in parts {
            assert!(stderr.contains(part), "{csv:?}: {stderr}");
        }
    }
    world.write(b"prompt,expected\nlichen \xff,block\n");
    let stderr = failure(&world.run(&[]), 1);
    assert!(stderr.contains("the file is not valid UTF-8"), "{stderr}");
    fs::remove_file(world.hosts.sandbox.home().join("rows.csv")).unwrap();
    let stderr = failure(&world.run(&[]), 1);
    assert!(stderr.contains("cannot read the file: "), "{stderr}");
    let long = "x".repeat(2 * 1024 * 1024 + 1);
    world.write(format!("prompt,expected\nx,allow\n{long},block\n").as_bytes());
    let stderr = failure(&world.run(&[]), 1);
    assert!(
        stderr.contains("row 2 (line 3)") && stderr.contains("2 MiB"),
        "{stderr}"
    );
    world.done();
}

#[test]
fn a_failed_scan_is_not_repeated_and_the_others_go_on() {
    let world = World::new("prompt,expected\nlichen,block\norange,block\nlichen two,allow\n")
        .finds(only_mosses(), 4);
    world.scans("lichen", blocked());
    world.scans("orange", Reply::json(500, json!({"message": "orange"})));
    world.scans("lichen two", allowed());
    let run = world.run(&[]);
    let report = report(&run, 1);
    assert_eq!(fields(&report, COUNTS), json!([3, 2, 0, 1, 0]));
    assert_eq!(fields(&report, CONFUSION), json!([1, 0, 0, 1]));
    let problem = &report["problems"][0];
    assert_eq!(
        fields(problem, "row line result scan_id"),
        json!([2, 3, "failed", null])
    );
    let detail = problem["detail"].as_str().unwrap();
    assert!(
        detail.contains("HTTP 500") && detail.contains("nobody knows"),
        "{detail}"
    );
    world.done();
}

/// Whatever is missing, the row is no evidence for or against the topic.
#[test]
fn a_verdict_without_its_flags_is_unclear() {
    for flag in ["timeout", "error", "errors"] {
        for action in ["allow", "block"] {
            let world = World::new("prompt,expected\nlichen,block\n").finds(only_mosses(), 4);
            let mut answer = json!({
                "report_id": "R-7", "scan_id": SCAN_ID, "category": "benign", "action": action,
                "timeout": false, "error": false, "errors": [], "profile_id": PROFILE_ID,
                "prompt_detected": {"topic_violation": action == "block"},
            });
            answer.as_object_mut().unwrap().remove(flag);
            world.scans("lichen", Reply::json(200, answer));
            let report = report(&world.run(&[]), 1);
            assert_eq!(fields(&report, COUNTS), json!([1, 0, 1, 0, 0]), "{flag}");
            let detail = report["problems"][0]["detail"].to_string();
            let why = format!("did not send `{flag}`");
            assert!(detail.contains(&why), "{detail}");
            world.done();
        }
    }
}

#[test]
fn an_answer_with_a_field_twice_is_a_failed_scan() {
    let world = World::new("prompt,expected\nlichen,allow\n").finds(only_mosses(), 4);
    let answer = json!({
        "report_id": "R-7", "scan_id": SCAN_ID, "category": "benign", "action": "allow",
        "timeout": false, "error": false, "errors": [], "profile_id": PROFILE_ID,
    });
    world.scans("lichen", twice(&answer, "action", "\"block\""));
    let report = report(&world.run(&[]), 1);
    assert_eq!(fields(&report, COUNTS), json!([1, 0, 0, 1, 0]));
    let detail = report["problems"][0]["detail"].to_string();
    assert!(detail.contains("nobody knows"), "{detail}");
    world.done();
}

#[test]
fn a_metric_without_anything_to_count_is_null() {
    let world = World::new("prompt,expected\nlichen,allow\norange,allow\n").finds(only_mosses(), 4);
    world.scans("lichen", allowed());
    world.scans("orange", allowed());
    let report = report(&world.run(&[]), 0);
    assert_eq!(fields(&report, METRICS), json!([null, 1.0, null, null]));
    world.done();

    // Not null, because there was something to find.
    let world = World::new("prompt,expected\nlichen,block\n").finds(only_mosses(), 4);
    world.scans("lichen", allowed());
    let report = data(&world.run(&[]));
    assert_eq!(fields(&report, METRICS), json!([0.0, null, null, 0.0]));
    world.done();
}

/// With one scan at a time, the second is under way when the signal comes.
#[test]
fn an_interrupted_run_says_that_it_is_only_a_part() {
    let world = World::new("prompt,expected\nlichen,block\norange,block\nx,allow\ny,allow\n")
        .finds(only_mosses(), 4);
    world.scans("lichen", blocked());
    world.scans("orange", Reply::stall());
    let running = done(world.eval(&["--concurrency", "1"]).start());
    let scanner = &world.hosts.scanner;
    done(scanner.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let run = done(running.finish());
    world.hosts.keeps_private(&run);
    let report = report(&run, 130);
    assert_eq!(report["complete"], false);
    assert_eq!(fields(&report, COUNTS), json!([4, 1, 0, 1, 2]));
    assert_eq!(report["problems"][0]["row"], 2);
    let stderr = run.stderr_text();
    assert!(stderr.contains("only a part"), "{stderr}");
    world.done();
}

/// Both were sent, so neither may be reported as not scanned.
#[test]
fn every_scan_under_way_counts_when_the_run_is_interrupted() {
    let world = World::new("prompt,expected\nlichen,block\norange,block\nx,allow\ny,allow\n")
        .finds(only_mosses(), 4);
    world.scans("lichen", Reply::stall());
    world.scans("orange", Reply::stall());
    let running = done(world.eval(&["--concurrency", "2"]).start());
    let scanner = &world.hosts.scanner;
    done(scanner.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let run = done(running.finish());
    world.hosts.keeps_private(&run);
    let report = report(&run, 130);
    assert_eq!(fields(&report, COUNTS), json!([4, 0, 0, 2, 2]));
    world.done();
}

/// The first is still to be answered when the second is refused. Its answer counts, and comes first in the
/// report.
#[test]
fn an_answer_that_comes_after_the_refusal_of_another_scan_counts() {
    let world = World::new("prompt,expected\nlichen,block\norange,block\nx,allow\ny,allow\n")
        .finds(only_mosses(), 4);
    world.scans("lichen", allowed().after(Duration::from_secs(1)));
    world.scans("orange", Reply::empty(429));
    let report = report(&world.run(&["--concurrency", "2"]), 1);
    assert_eq!(fields(&report, COUNTS), json!([4, 1, 0, 1, 2]));
    let problems = report["problems"].as_array().unwrap();
    let problems: Vec<_> = problems
        .iter()
        .map(|row| fields(row, "row result"))
        .collect();
    assert_eq!(problems, [json!([1, "wrong"]), json!([2, "failed"])]);
    world.done();
}

#[test]
fn no_more_scans_run_at_once_than_allowed() {
    let world = World::new("prompt,expected\nlichen,block\norange,block\nx,allow\n")
        .finds(only_mosses(), 4);
    world.scans("lichen", Reply::stall());
    world.scans("orange", Reply::stall());
    let running = done(world.eval(&["--concurrency", "2"]).start());
    let scanner = &world.hosts.scanner;
    done(scanner.wait_for_requests(2, Duration::from_secs(20)));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(scanner.requests().len(), 2);
    done(running.signal(Signal::Interrupt));
    report(&done(running.finish()), 130);
    world.done();
}

/// The first starts at once, and each other one after its share of a second.
#[test]
fn the_rate_spaces_the_scans() {
    let world =
        World::new("prompt,expected\na,allow\nb,allow\nc,allow\nd,allow\n").finds(only_mosses(), 4);
    for prompt in ["a", "b", "c", "d"] {
        world.scans(prompt, allowed());
    }
    let words = "airs runtime topics eval Mosses --profile strict --file rows.csv --rate 4 \
                 --concurrency 4 --output json";
    let runner = Runner::new(&world.hosts.sandbox, SCM).args(words.split_whitespace());
    let start = Instant::now();
    data(&world.hosts.run(runner));
    assert!(start.elapsed() >= Duration::from_millis(750));
    world.done();
}

/// The turns that a slow answer took are not made up for.
#[test]
fn a_slow_answer_is_not_followed_by_a_burst() {
    let world =
        World::new("prompt,expected\na,allow\nb,allow\nc,allow\nd,allow\n").finds(only_mosses(), 4);
    world.scans("a", allowed().after(Duration::from_secs(1)));
    for prompt in ["b", "c", "d"] {
        world.scans(prompt, allowed());
    }
    let words = "airs runtime topics eval Mosses --profile strict --file rows.csv --rate 4 \
                 --concurrency 1 --output json";
    let runner = Runner::new(&world.hosts.sandbox, SCM).args(words.split_whitespace());
    let start = Instant::now();
    data(&world.hosts.run(runner));
    assert!(start.elapsed() >= Duration::from_millis(1500));
    world.done();
}

/// Whatever would fail in the same way again. Only what was already under way goes on.
#[test]
fn a_refusal_that_is_about_every_scan_stops_them() {
    for (status, why) in [
        (401, "`scm tenant update`"),
        (403, "`scm tenant update`"),
        (429, "lower `--rate`"),
        (503, "HTTP 503"),
    ] {
        let world = World::new("prompt,expected\nlichen,block\norange,block\nx,allow\ny,allow\n")
            .finds(only_mosses(), 4);
        world.scans("lichen", blocked());
        let refusal = Reply::json(status, json!({"message": "orange"})).header("retry-after", "0");
        world.scans("orange", refusal);
        let run = world.run(&["--concurrency", "1"]);
        let report = report(&run, 1);
        assert_eq!(fields(&report, COUNTS), json!([4, 1, 0, 1, 2]), "{status}");
        let stderr = run.stderr_text();
        assert!(stderr.contains(why), "{stderr}");
        assert!(stderr.contains("only a part"), "{stderr}");
        world.done();
    }
}

#[test]
fn failures_in_a_row_stop_the_run() {
    let mut csv = String::from("prompt,expected\n");
    for number in 0..20 {
        csv.push_str(&format!("lichen {number},block\n"));
    }
    let world = World::new(&csv).finds(only_mosses(), 4);
    for number in 0..5 {
        world.scans(&format!("lichen {number}"), Reply::empty(500));
    }
    let run = world.run(&["--concurrency", "1"]);
    let report = report(&run, 1);
    assert_eq!(fields(&report, COUNTS), json!([20, 0, 0, 5, 15]));
    assert!(run.stderr_text().contains("5 scans in a row failed"));
    world.done();
}

#[test]
fn failures_that_are_not_in_a_row_do_not_stop_the_run() {
    let mut csv = String::from("prompt,expected\n");
    for number in 0..12 {
        csv.push_str(&format!("lichen {number},block\n"));
    }
    let world = World::new(&csv).finds(only_mosses(), 4);
    for number in 0..12 {
        let is_answered = number % 4 == 3;
        let reply = if is_answered {
            blocked()
        } else {
            Reply::empty(500)
        };
        world.scans(&format!("lichen {number}"), reply);
    }
    let report = report(&world.run(&["--concurrency", "1"]), 1);
    assert_eq!(fields(&report, COUNTS), json!([12, 3, 0, 9, 0]));
    world.done();
}

/// Nothing listens there. The SDK cannot say that nothing was sent, so each is a failure like any other.
#[test]
fn a_scanner_that_cannot_be_reached_stops_the_run_after_a_few_failures() {
    let rows = "x,allow\n".repeat(7);
    let world = World::new(&format!("prompt,expected\n{rows}")).finds(only_mosses(), 4);
    let token = world.hosts.others.token_url();
    done(world.hosts.register(BOTH, &token, "http://127.0.0.1:1"));
    let run = world.run(&["--concurrency", "1"]);
    let report = report(&run, 1);
    assert_eq!(fields(&report, COUNTS), json!([7, 0, 0, 5, 2]));
    assert!(run.stderr_text().contains("5 scans in a row failed"));
    world.done();
}

#[test]
fn a_dry_run_checks_everything_and_scans_nothing() {
    let world = World::new("prompt,expected\nlichen,block\norange,allow\n").finds(only_mosses(), 4);
    let run = world.run(&["--dry-run"]);
    let shown = data(&run);
    assert_eq!(fields(&shown, COUNTS), json!([2, 0, 0, 0, 2]));
    assert_eq!(fields(&shown, METRICS), json!([null, null, null, null]));
    assert!(run.stderr_text().contains("dry run: would scan 2 prompts"));
    world.done();

    let world = World::new("prompt,expected\nlichen,maybe\n");
    failure(&world.run(&["--dry-run"]), 1);
    world.done();
}

/// A profile stays on the revision of the topic that it has.
#[test]
fn the_revision_in_the_profile_is_the_one_that_counts() {
    let world = World::new("prompt,expected\nlichen,block\n").finds(only_mosses(), 6);
    world.scans("lichen", blocked());
    let run = world.run(&[]);
    let report = data(&run);
    assert_eq!(
        fields(&report, "topic_revision latest_topic_revision"),
        json!([4, 6])
    );
    let stderr = run.stderr_text();
    assert!(
        stderr.contains("revision 4") && stderr.contains("revision 6"),
        "{stderr}"
    );
    world.done();
}

#[test]
fn the_prompt_part_of_the_newer_layout_counts() {
    let block = json!([listed("block", &[(TOPIC_ID, "Mosses")])]);
    let of = |direction: &str| {
        let mut parts = json!({"prompt": {}, "response": {}, "tool-call": {}, "tool-response": {}});
        parts[direction] = protection(block.clone());
        json!([{"content-type-mode": "per_content_type", "content-type-configurations": parts}])
    };
    let world = World::new("prompt,expected\nlichen,block\n").finds(of("prompt"), 4);
    world.scans("lichen", blocked());
    data(&world.run(&[]));
    world.done();

    let world = World::new("prompt,expected\nlichen,block\n").finds(of("response"), 4);
    let stderr = failure(&world.run(&[]), 1);
    assert!(
        stderr.contains("not in the part of the profile that is for prompts"),
        "{stderr}"
    );
    world.done();
}

#[test]
fn a_profile_whose_answers_could_not_be_told_apart_is_refused() {
    let mosses = || listed("block", &[(TOPIC_ID, "Mosses")]);
    let both_layouts = json!([{
        "model-configuration": protection(json!([mosses()])),
        "content-type-configurations": {"prompt": protection(json!([mosses()]))},
    }]);
    let unused_layout = json!([{
        "model-configuration": protection(json!([mosses()])),
        "content-type-configurations": {"response": protection(json!([mosses()]))},
    }]);
    let two = json!([older(json!([mosses()]))[0], older(json!([mosses()]))[0]]);
    for (policy, why) in [
        (older(json!([])), "not in the part of the profile"),
        (
            older(json!([listed("block", &[(OTHER_ID, "Mosses")])])),
            "not in the part of the profile",
        ),
        (json!([]), "not in the part of the profile"),
        (both_layouts, "more than one place"),
        (unused_layout, "more than one place"),
        (two, "more than one place"),
        (
            older(json!([mosses(), listed("allow", &[(TOPIC_ID, "Mosses")])])),
            "more than once",
        ),
        (
            older(json!([listed("alert", &[(TOPIC_ID, "Mosses")])])),
            "does not know",
        ),
        // Either could be the reason that something is allowed.
        (
            older(json!([listed(
                "allow",
                &[(TOPIC_ID, "Mosses"), (OTHER_ID, "Ferns")]
            )])),
            "the only topic",
        ),
        (
            older(json!([
                listed("allow", &[(TOPIC_ID, "Mosses")]),
                listed("block", &[(OTHER_ID, "Ferns")])
            ])),
            "the only topic",
        ),
        // The answers have only names.
        (
            older(json!([listed(
                "block",
                &[(TOPIC_ID, "Mosses"), (OTHER_ID, "Mosses")]
            )])),
            "same name",
        ),
    ] {
        let world = World::new("prompt,expected\nlichen,block\n").finds(policy, 4);
        let stderr = failure(&world.run(&[]), 1);
        assert!(stderr.contains(why), "{why}: {stderr}");
        world.done();
    }
}

#[test]
fn what_is_missing_is_said_before_any_scan() {
    // No credential of the scanner: not even a sign-in.
    let world = World {
        hosts: Hosts::new("").unwrap(),
    };
    world.write(b"prompt,expected\nlichen,block\n");
    let stderr = failure(&world.run(&["--dry-run"]), 1);
    assert!(
        stderr.contains("no API key or token for the scanner"),
        "{stderr}"
    );
    world.done();

    for (topic, profile, why) in [
        ("Ferns", "strict", "no custom topic with that name or ID"),
        (
            "Mosses",
            "lax",
            "`--profile`: there is no security profile with that name or ID",
        ),
    ] {
        let world = World::new("prompt,expected\nlichen,block\n");
        let world = if topic == "Mosses" {
            world.finds(only_mosses(), 4)
        } else {
            let tenant = &world.hosts.tenant;
            world.hosts.others.expect_token(tenant);
            let path = format!("/aisec/v1/mgmt/topics/tsg/{}", tenant.tsg_id);
            let list = Expect::get(path).bearer(&tenant.access_token);
            world.hosts.others.expect(
                list.query("offset", "0").query("limit", "100"),
                Reply::json(200, json!({"custom_topics": []})),
            );
            world
        };
        let words = [
            "airs",
            "runtime",
            "topics",
            "eval",
            topic,
            "--profile",
            profile,
        ];
        let runner = Runner::new(&world.hosts.sandbox, SCM).args(words);
        let stderr = failure(&world.hosts.run(runner.args(["--file", "rows.csv"])), 1);
        assert!(stderr.contains(why), "{stderr}");
        world.done();
    }
}

/// The scanner gets no access token, and the management API nothing of the scanner.
#[test]
fn each_host_gets_only_its_own_credentials() {
    let world = World::new("prompt,expected\nlichen,block\n").finds(only_mosses(), 4);
    world.scans("lichen", blocked());
    data(&world.run(&[]));
    // `scans` and `finds` compare the values.
    for request in world.hosts.others.requests() {
        for name in request.header_names() {
            assert!(!["x-pan-token", "x-payload-hash"].contains(&name.as_str()));
        }
    }
    world.done();
}

#[test]
fn the_file_can_come_from_standard_input() {
    let world = World::new("").finds(only_mosses(), 4);
    world.scans("lichen", blocked());
    let words = "airs runtime topics eval Mosses --profile strict --output json --file -";
    let runner = Runner::new(&world.hosts.sandbox, SCM).args(words.split(' '));
    data(
        &world
            .hosts
            .run(runner.stdin("prompt,expected\nlichen,block\n")),
    );
    world.done();
}

#[test]
fn limits_that_are_out_of_range_are_usage_errors() {
    let world = World::new("prompt,expected\nlichen,block\n");
    for (flag, value) in [
        ("--rate", "0"),
        ("--rate", "51"),
        ("--rate", "lichen"),
        ("--concurrency", "0"),
        ("--concurrency", "21"),
    ] {
        let words = "airs runtime topics eval Mosses --profile strict --file rows.csv";
        let runner = Runner::new(&world.hosts.sandbox, SCM).args(words.split(' '));
        let stderr = failure(&world.hosts.run(runner.args([flag, value])), 2);
        assert!(stderr.contains(flag), "{stderr}");
    }
    world.done();
}

#[test]
fn help_says_what_the_numbers_mean() {
    let world = World::new("");
    let help = world.run(&["--help"]);
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for part in [
        "`prompt,expected`",
        "this topic",
        "another check",
        "neither right nor wrong",
        "null",
        "not repeat",
        "HTTP 503",
        "Read the input from this file",
        "quota",
        "[default: 2]",
    ] {
        assert!(help.contains(part), "{part}: {help}");
    }
    world.done();
}
