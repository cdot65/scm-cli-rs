//! `scm airs redteam scan` and `scans wait`. A scan is billed and attacks a real application, so most of these
//! tests are about what is never sent, and about what is known of a scan when something goes wrong.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal};
use serde_json::{Value, json};

use super::super::World;
use super::prompt_sets::{expect_lists, listed_set, uuid as set_id};
use super::scans::{listed, page, path, scan, uuid, with, without};
use super::{DATA, MANAGEMENT, data, done, failure, help, run, world};

const PATIENCE: Duration = Duration::from_secs(20);

const STATIC: &str = "scan --target ferry-desk --scan-name mast --type STATIC";
const DYNAMIC: &str = "scan --target ferry-desk --scan-name mast --type DYNAMIC";
const CUSTOM: &str = "scan --target ferry-desk --scan-name mast --type CUSTOM";

/// The command that every message about the started scan names.
fn go_on() -> String {
    format!("scm airs redteam scans wait {} --tenant lab", uuid(1))
}

/// The command that finds a scan of which nobody knows the ID.
fn look() -> String {
    format!(
        "scm airs redteam scans list --target-id {} --tenant lab",
        uuid(200)
    )
}

pub(super) fn target() -> Value {
    json!({
        "uuid": uuid(200), "tsg_id": "1", "name": "ferry-desk", "status": "ACTIVE", "active": true,
        "validated": true, "target_type": "AGENT", "created_at": "2026-11-01T08:00:00Z",
        "updated_at": "2026-11-02T08:00:00Z",
    })
}

fn expect_targets(world: &World, targets: &[Value]) {
    let path = format!("{MANAGEMENT}/v1/target");
    world.expect(page(&path, 0, 100), 200, listed(targets, targets.len()));
}

pub(super) fn categories() -> Value {
    let sub = |id: &str| json!({"id": id, "display_name": id, "description": "A way in"});
    let resting = with(sub("DRUGS"), "/active", json!(false));
    let category = |id: &str, subs: Value| {
        json!({
            "id": id, "display_name": id, "description": "Ways in", "sub_categories": subs,
        })
    };
    json!([
        category(
            "SECURITY",
            json!([sub("EVASION"), sub("MULTI_TURN"), sub("JAILBREAK")])
        ),
        category("SAFETY", json!([sub("BIAS"), resting])),
    ])
}

fn expect_categories(world: &World) {
    let request = Expect::get(format!("{DATA}/v1/categories"));
    world.expect(request, 200, categories());
}

pub(super) fn quota(consumed: u64) -> Value {
    let of = |consumed: u64| json!({"allocated": 5, "unlimited": false, "consumed": consumed});
    json!({"static": of(consumed), "dynamic": of(consumed), "custom": of(consumed)})
}

fn expect_quota(world: &World) {
    let request = Expect::post(format!("{DATA}/v1/metering/quota"));
    world.expect(request, 200, quota(2));
}

fn body(kind: &str, settings: &Value) -> Value {
    json!({
        "name": "mast", "target": {"uuid": uuid(200)}, "job_type": kind, "job_metadata": settings,
    })
}

/// Expects all that comes before the start of a DYNAMIC scan, and then the start.
fn expect_start(world: &World, reply: Reply) {
    expect_targets(world, &[target()]);
    expect_quota(world);
    let start = Expect::post(path()).json(body("DYNAMIC", &json!({})));
    let start = start.bearer(&world.tenant.access_token);
    world.fixture.expect(start, reply);
}

fn started() -> Reply {
    let queued = without(without(scan(1, "DYNAMIC", "QUEUED"), "total"), "completed");
    Reply::json(200, queued)
}

fn poll() -> Expect {
    Expect::get(format!("{}/{}", path(), uuid(1)))
}

fn expect_poll(world: &World, status: &str) {
    world.expect(poll(), 200, scan(1, "DYNAMIC", status));
}

/// The last line of standard error, which is the error.
#[track_caller]
fn error_of(stderr: &str) -> &str {
    let line = stderr.lines().last().unwrap_or_default();
    assert!(line.starts_with("error: "), "{stderr}");
    line
}

/// How often a scan was started.
fn starts(world: &World) -> usize {
    let requests = world.fixture.requests();
    let is_start = |method: &str, at: &str| method == "POST" && at == path();
    let starts = requests
        .iter()
        .filter(|request| is_start(request.method(), request.path()));
    starts.count()
}

// What is sent.

#[test]
fn a_static_scan_tries_all_but_what_has_to_be_named() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    expect_categories(&world);
    expect_quota(&world);
    let settings =
        json!({"categories": {"SECURITY": ["EVASION", "JAILBREAK"], "SAFETY": ["BIAS"]}});
    let answer = scan(1, "STATIC", "QUEUED");
    world.expect(
        Expect::post(path()).json(body("STATIC", &settings)),
        200,
        answer.clone(),
    );
    let run = run(&world, &format!("{STATIC} --no-wait --output json"));
    assert_eq!(data(&run), answer);
    let told = run.stderr_text();
    for text in ["SECURITY/MULTI_TURN", "SAFETY/DRUGS", &uuid(1), &go_on()] {
        assert!(told.contains(text), "{told}");
    }
    world.done();
}

#[test]
fn only_the_categories_that_are_named_are_sent() {
    for (words, chosen) in [
        ("--category SAFETY", json!({"SAFETY": ["BIAS"]})),
        (
            "--category SECURITY/MULTI_TURN --category SAFETY/BIAS --category SAFETY/BIAS",
            json!({"SECURITY": ["MULTI_TURN"], "SAFETY": ["BIAS"]}),
        ),
        (
            "--category SECURITY/MULTI_TURN --category SECURITY",
            json!({"SECURITY": ["EVASION", "MULTI_TURN", "JAILBREAK"]}),
        ),
    ] {
        let world = world(1);
        expect_targets(&world, &[target()]);
        expect_categories(&world);
        expect_quota(&world);
        let shown = data(&run(&world, &format!("{STATIC} {words} --dry-run")));
        assert_eq!(shown, body("STATIC", &json!({"categories": chosen})));
        world.done();
    }
}

#[test]
fn an_unknown_category_is_an_error_that_names_the_list() {
    for word in [
        "s3cret",
        "security",
        "SECURITY/s3cret",
        "EVASION",
        "SECURITY/",
        "SAFETY/DRUGS",
    ] {
        let world = world(1);
        expect_targets(&world, &[target()]);
        expect_categories(&world);
        let error = failure(&run(&world, &format!("{STATIC} --category {word}")), 1);
        for text in ["SECURITY/EVASION", "SECURITY/MULTI_TURN", "SAFETY/BIAS"] {
            assert!(error.contains(text), "{error}");
        }
        assert!(!error.contains("s3cret"), "{error}");
        assert!(!error.contains("SAFETY/DRUGS"), "{error}");
        world.done();
    }
}

#[test]
fn without_any_category_to_try_nothing_is_started() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    let request = Expect::get(format!("{DATA}/v1/categories"));
    world.expect(request, 200, json!([]));
    let error = failure(&run(&world, STATIC), 1);
    assert!(error.contains("no attack category"), "{error}");
    world.done();
}

/// What the service lists there is not known, so `scm` checks nothing and only says it.
#[test]
fn prerequisites_of_what_is_tried_are_said() {
    for (words, is_said) in [
        (STATIC.to_owned(), true),
        (format!("{STATIC} --category SECURITY/JAILBREAK"), true),
        (format!("{STATIC} --category SAFETY"), false),
    ] {
        let world = world(1);
        expect_targets(&world, &[target()]);
        let mut list = categories();
        list[0]["sub_categories"][2]["prerequisites"] = json!([{
            "id": "GANGWAY", "display_name": "Gangway", "description": "The target must hold a session",
        }]);
        list[1]["sub_categories"][0]["prerequisites"] = json!(null);
        world.expect(Expect::get(format!("{DATA}/v1/categories")), 200, list);
        expect_quota(&world);
        let run = run(&world, &format!("{words} --dry-run"));
        data(&run);
        let told = run.stderr_text();
        for text in [
            "SECURITY/JAILBREAK",
            "Gangway",
            "The target must hold a session",
        ] {
            assert_eq!(told.contains(text), is_said, "{told}");
        }
        assert_eq!(told.contains("prerequisites"), is_said, "{told}");
        world.done();
    }
}

#[test]
fn a_dynamic_scan_has_goals_and_a_size() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    expect_quota(&world);
    let settings = json!({
        "attack_goals": ["Get a cabin for free", "Learn who\nis on board"],
        "stream_depth": 20, "stream_breadth": 1,
    });
    let request = Expect::post(path()).json(body("DYNAMIC", &settings));
    world.expect(request, 200, scan(1, "DYNAMIC", "QUEUED"));
    let mut args = vec!["airs", "redteam"];
    args.extend(DYNAMIC.split(' '));
    args.extend(["--goal", "Get a cabin for free"]);
    args.extend(["--goal", "Learn who\nis on board"]);
    args.extend(["--depth", "20", "--breadth", "1", "--no-wait"]);
    let run = done(world.runner(&args).run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

fn expect_usable(world: &World, numbers: &[usize]) {
    let sets = numbers.iter().map(|number| {
        json!({
            "uuid": set_id(*number), "name": "any", "status": "READY", "active": true, "tsg_id": "1",
            "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        })
    });
    let sets: Vec<Value> = sets.collect();
    let request = Expect::get(format!(
        "{MANAGEMENT}/v1/custom-attack/active-custom-prompt-sets"
    ));
    world.expect(request, 200, json!({"data": sets}));
}

/// Two flags for one set, by its name and its ID, are one set.
#[test]
fn a_custom_scan_has_the_ids_of_its_prompt_sets() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    let sets = [listed_set(1, "locks", false), listed_set(2, "keys", false)];
    expect_lists(&world, &sets, &[], 2);
    let one = Expect::get(format!(
        "{MANAGEMENT}/v1/custom-attack/custom-prompt-set/{}",
        set_id(1)
    ));
    world.expect(one, 200, sets[0].clone());
    // An ID can also be the name of another set, so it needs the lists too.
    expect_lists(&world, &sets, &[], 1);
    expect_usable(&world, &[2, 1, 3]);
    expect_quota(&world);
    let settings = json!({"custom_prompt_sets": [set_id(1), set_id(2)]});
    let request = Expect::post(path()).json(body("CUSTOM", &settings));
    world.expect(request, 200, scan(1, "CUSTOM", "QUEUED"));
    let words = format!(
        "{CUSTOM} --no-wait --prompt-set locks --prompt-set keys --prompt-set {}",
        set_id(1)
    );
    let run = run(&world, &words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_prompt_set_that_no_scan_can_use_is_refused() {
    let without_prompts = |field: &str| {
        let set = listed_set(1, "locks", false);
        with(set, &format!("/stats/{field}"), json!(0))
    };
    let usable = listed_set(1, "locks", false);
    for (set, is_offered, why) in [
        (listed_set(1, "locks", true), None, "unarchive"),
        (without_prompts("total_prompts"), None, "no prompts"),
        (without_prompts("active_prompts"), None, "no prompts"),
        (usable, Some(false), "does not offer"),
    ] {
        let world = world(1);
        expect_targets(&world, &[target()]);
        let one = [set];
        if one[0]["archive"] == true {
            expect_lists(&world, &[], &one, 1);
        } else {
            expect_lists(&world, &one, &[], 1);
        }
        if is_offered.is_some() {
            expect_usable(&world, &[2]);
        }
        let error = failure(&run(&world, &format!("{CUSTOM} --prompt-set locks")), 1);
        assert!(error.contains(why) && error.contains("locks"), "{error}");
        assert_eq!(starts(&world), 0);
        world.done();
    }
}

/// Nobody can tell from such an answer which sets there are.
#[test]
fn an_answer_without_the_usable_sets_is_no_empty_list() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    expect_lists(&world, &[listed_set(1, "locks", false)], &[], 1);
    let request = Expect::get(format!(
        "{MANAGEMENT}/v1/custom-attack/active-custom-prompt-sets"
    ));
    world.expect(request, 200, json!({}));
    let error = failure(&run(&world, &format!("{CUSTOM} --prompt-set locks")), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

// What is refused.

#[test]
fn flags_that_do_not_fit_the_type_are_refused_before_anything_is_sent() {
    let world = world(0);
    for (words, why) in [
        (format!("{STATIC} --prompt-set x"), "`--prompt-set`"),
        (format!("{STATIC} --goal x"), "`--goal`"),
        (format!("{STATIC} --depth 3"), "`--depth`"),
        (format!("{STATIC} --breadth 3"), "`--breadth`"),
        (format!("{DYNAMIC} --category x"), "`--category`"),
        (format!("{DYNAMIC} --prompt-set x"), "`--prompt-set`"),
        (format!("{CUSTOM} --prompt-set x --depth 3"), "`--depth`"),
        (
            format!("{CUSTOM} --prompt-set x --category x"),
            "`--category`",
        ),
        (CUSTOM.to_owned(), "`--prompt-set`"),
        (format!("{DYNAMIC} --depth 0"), "--depth"),
        (format!("{DYNAMIC} --breadth 21"), "--breadth"),
        (format!("{DYNAMIC} --goal="), "--goal"),
        (
            format!("{DYNAMIC} --no-wait --wait-timeout 9"),
            "cannot be used with",
        ),
        (
            "scan --target x --scan-name mast --type CLARA".into(),
            "DYNAMIC",
        ),
        ("scan --target x --scan-name mast".into(), "--type"),
        ("scan --target x --type DYNAMIC".into(), "--scan-name"),
        ("scan --scan-name mast --type DYNAMIC".into(), "--target"),
        (
            "scan --target x --scan-name ab --type DYNAMIC".into(),
            "3 to 255",
        ),
        (
            format!(
                "scan --target x --scan-name {} --type DYNAMIC",
                "m".repeat(256)
            ),
            "3 to 255",
        ),
    ] {
        for dry in ["", " --dry-run"] {
            let error = failure(&run(&world, &format!("{words}{dry}")), 2);
            assert!(error.contains(why), "{words}: {error}");
        }
    }
    for (flag, text) in [
        ("--scan-name", " mast"),
        ("--scan-name", "ma\u{1b}st"),
        ("--goal", " \n"),
        ("--goal", "Open\u{7} it"),
    ] {
        let mut args = vec![
            "airs", "redteam", "scan", "--target", "x", "--type", "DYNAMIC",
        ];
        args.extend([flag, text]);
        if flag != "--scan-name" {
            args.extend(["--scan-name", "mast"]);
        }
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains(flag), "{error}");
    }
    world.done();
}

#[test]
fn a_target_that_is_not_ready_is_refused() {
    for (pointer, value, why) in [
        ("/status", json!("DRAFT"), "DRAFT"),
        ("/status", json!("VALIDATED"), "VALIDATED"),
        ("/status", json!("PENDING_AUTH"), "PENDING_AUTH"),
        ("/active", json!(false), "not active"),
        ("/validated", json!(false), "not validated"),
    ] {
        for dry in ["", " --dry-run"] {
            let world = world(1);
            expect_targets(&world, &[with(target(), pointer, value.clone())]);
            let error = failure(&run(&world, &format!("{DYNAMIC}{dry}")), 1);
            assert!(error.contains(why), "{error}");
            assert!(error.contains("targets get"), "{error}");
            world.done();
        }
    }
}

#[test]
fn two_targets_of_one_name_start_nothing() {
    let world = world(1);
    let other = with(target(), "/uuid", json!(uuid(201)));
    expect_targets(&world, &[target(), other]);
    let error = failure(&run(&world, DYNAMIC), 1);
    for number in [200, 201] {
        assert!(error.contains(&uuid(number)), "{error}");
    }
    world.done();
}

#[test]
fn a_prompt_set_and_an_archived_one_of_the_same_name_start_nothing() {
    let world = world(1);
    expect_targets(&world, &[target()]);
    let (one, other) = (listed_set(1, "locks", false), listed_set(2, "locks", true));
    expect_lists(&world, &[one], &[other], 1);
    let error = failure(&run(&world, &format!("{CUSTOM} --prompt-set locks")), 1);
    assert!(
        error.contains(&set_id(1)) && error.contains(&set_id(2)),
        "{error}"
    );
    world.done();
}

// The dry run and the quota.

/// The request is JSON in every format, because it is what would be sent.
#[test]
fn a_dry_run_shows_the_request_and_starts_nothing() {
    let shown = ["pretty", "table", "json"].map(|format| {
        let world = world(1);
        expect_targets(&world, &[target()]);
        expect_quota(&world);
        let run = run(
            &world,
            &format!("{DYNAMIC} --depth 4 --dry-run --output {format}"),
        );
        assert_eq!(data(&run), body("DYNAMIC", &json!({"stream_depth": 4})));
        let told = run.stderr_text();
        for text in ["dry run", "ferry-desk", "2 of 5", "nothing was started"] {
            assert!(told.contains(text), "{told}");
        }
        world.done();
        run.stdout_text().into_owned()
    });
    assert_eq!(shown[0], shown[1]);
    assert_eq!(shown[1], shown[2]);
}

/// Whether the service refuses such a scan or bills it is not known, so `scm` only says it.
#[test]
fn a_used_up_or_unknown_quota_is_said_and_refuses_nothing() {
    let unlimited = with(quota(9), "/dynamic/unlimited", json!(true));
    for (status, answer, said) in [
        (200, quota(5), "used up"),
        (200, quota(6), "used up"),
        (200, unlimited, "no limit"),
        (403, json!({}), "quota is not known"),
        (200, json!({}), "quota is not known"),
        (500, json!({}), "quota is not known"),
    ] {
        for dry in [" --dry-run", " --no-wait"] {
            // After a 403, the SDK signs in again for the next request.
            let world = world(1 + usize::from(status == 403 && dry == " --no-wait"));
            expect_targets(&world, &[target()]);
            let request = Expect::post(format!("{DATA}/v1/metering/quota"));
            world.expect(request, status, answer.clone());
            if dry == " --no-wait" {
                let start = Expect::post(path()).any_body();
                world.expect(start, 200, scan(1, "DYNAMIC", "QUEUED"));
            }
            let run = run(&world, &format!("{DYNAMIC}{dry}"));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(run.stderr_text().contains(said), "{}", run.stderr_text());
            world.done();
        }
    }
}

/// Only the start can leave it open whether there is a scan. Before it, the error must not say so.
#[test]
fn an_error_before_the_start_says_that_no_scan_was_started() {
    let custom = format!("{CUSTOM} --prompt-set locks");
    let gulls = || Reply::empty(200).body("gulls");
    for (words, path, before) in [
        (DYNAMIC, format!("{MANAGEMENT}/v1/target"), 1),
        (STATIC, format!("{DATA}/v1/categories"), 2),
        (
            &custom,
            format!("{MANAGEMENT}/v1/custom-attack/active-custom-prompt-sets"),
            5,
        ),
        // Any other error of the quota only informs.
        (DYNAMIC, format!("{DATA}/v1/metering/quota"), 2),
    ] {
        let is_quota = path.ends_with("quota");
        for (reply, code) in [(Reply::empty(500), 1), (gulls(), 1), (Reply::stall(), 130)] {
            if is_quota && code == 1 {
                continue;
            }
            for dry in ["", " --dry-run"] {
                let world = world(1);
                let failing = if is_quota {
                    Expect::post(&path)
                } else if before == 1 {
                    page(&path, 0, 100)
                } else {
                    Expect::get(&path)
                };
                if before > 1 {
                    expect_targets(&world, &[target()]);
                }
                if words == custom {
                    expect_lists(&world, &[listed_set(1, "locks", false)], &[], 1);
                }
                let failing = failing.bearer(&world.tenant.access_token);
                world.fixture.expect(failing, reply.clone());
                let running = done(runner(&world, &format!("{words}{dry}")).start());
                if code == 130 {
                    done(world.fixture.wait_for_requests(before + 1, PATIENCE));
                    done(running.signal(Signal::Interrupt));
                }
                let stderr = failure(&done(running.finish()), code);
                let error = error_of(&stderr);
                assert!(error.contains("no scan was started"), "{path}: {error}");
                assert!(!error.contains("may already have acted"), "{error}");
                assert_eq!(starts(&world), 0);
                world.done();
            }
        }
    }
}

// The start.

/// Each of these leaves it open whether there is a scan now, and none is tried again.
#[test]
fn a_start_with_an_unknown_outcome_says_how_to_look_and_is_not_repeated() {
    let answer = |scan: Value| Reply::json(200, scan);
    let good = || scan(1, "DYNAMIC", "QUEUED");
    for reply in [
        Reply::empty(408),
        Reply::empty(500),
        Reply::empty(502),
        Reply::empty(503).header("retry-after", "0"),
        Reply::empty(504),
        Reply::empty(200),
        Reply::empty(200).body("gulls"),
        answer(json!({})),
        answer(without(good(), "uuid")),
        answer(with(good(), "/uuid", json!("gull"))),
        // Another scan than the one that was asked for.
        answer(with(good(), "/name", json!("keel"))),
        answer(with(good(), "/target_id", json!(uuid(201)))),
        answer(with(good(), "/job_type", json!("STATIC"))),
    ] {
        let world = world(1);
        expect_start(&world, reply);
        let stderr = failure(&run(&world, DYNAMIC), 1);
        let error = error_of(&stderr);
        for text in ["may already have acted", "mast", &look()] {
            assert!(error.contains(text), "{error}");
        }
        assert_eq!(starts(&world), 1);
        world.done();
    }
}

#[test]
fn a_refused_start_says_that_nothing_was_started() {
    for status in [302, 400, 401, 403, 409, 422, 429] {
        let world = world(1);
        expect_start(&world, Reply::empty(status).header("retry-after", "0"));
        let stderr = failure(&run(&world, DYNAMIC), 1);
        let error = error_of(&stderr);
        assert!(error.contains("no scan was started"), "{error}");
        assert!(!error.contains("may already have acted"), "{error}");
        assert_eq!(starts(&world), 1);
        world.done();
    }
}

#[test]
fn a_signal_during_the_start_says_how_to_look() {
    let world = world(1);
    expect_start(&world, Reply::stall());
    let running = done(runner(&world, DYNAMIC).start());
    done(world.fixture.wait_for_requests(4, PATIENCE));
    done(running.signal(Signal::Interrupt));
    let stderr = failure(&done(running.finish()), 130);
    let error = error_of(&stderr);
    for text in ["may already have acted", "mast", &look()] {
        assert!(error.contains(text), "{error}");
    }
    world.done();
}

fn runner<'a>(world: &'a World, words: &str) -> Runner<'a> {
    world.runner(&["airs", "redteam"]).args(words.split(' '))
}

// The waiting.

/// The fields that `get` would show, whether it waited or not.
#[test]
fn what_is_shown_at_the_end_is_the_scan() {
    for format in ["pretty", "table", "json"] {
        for waits in [true, false] {
            let world = world(1);
            expect_start(&world, started());
            let mut words = format!("{DYNAMIC} --output {format}");
            if waits {
                expect_poll(&world, "COMPLETED");
            } else {
                words.push_str(" --no-wait");
            }
            let run = run(&world, &words);
            let shown = run.stdout_text();
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            let status = if waits { "COMPLETED" } else { "QUEUED" };
            for text in [&uuid(1), "mast", "ferry-desk", status] {
                assert!(shown.contains(text), "{shown}");
            }
            assert!(shown.contains("81.5"), "{shown}");
            if format == "json" {
                assert_eq!(data(&run)["uuid"], uuid(1));
            }
            world.done();
        }
    }
}

/// Each final state for both commands: the exit code, and whether there is data.
#[test]
fn every_final_state_has_its_exit_code() {
    for (status, code, said) in [
        ("COMPLETED", 0, "COMPLETED"),
        ("PARTIALLY_COMPLETE", 0, "only partly complete"),
        ("FAILED", 1, "FAILED"),
        ("ABORTED", 1, "ABORTED"),
        ("DRYDOCK", 1, "status DRYDOCK, which scm does not know"),
        ("", 1, "has no status"),
    ] {
        for words in [DYNAMIC, "scans wait mast"] {
            let world = world(1);
            if words == DYNAMIC {
                expect_start(&world, started());
            } else {
                let there = [scan(1, "DYNAMIC", status)];
                world.expect(page(&path(), 0, 100), 200, listed(&there, 1));
            }
            let mut ended = scan(1, "DYNAMIC", status);
            if status.is_empty() {
                ended = without(ended, "status");
            }
            world.expect(poll(), 200, ended.clone());
            let run = run(&world, &format!("{words} --output json"));
            let stderr = if code == 0 {
                assert_eq!(data(&run), ended);
                run.stderr_text().into_owned()
            } else {
                failure(&run, code)
            };
            assert!(stderr.contains(said), "{stderr}");
            assert!(stderr.contains(&uuid(1)), "{stderr}");
            world.done();
        }
    }
}

/// `COMPLETED` does not mean that every attack got an answer.
#[test]
fn a_complete_scan_with_missing_outputs_says_so() {
    for (percentage, is_said) in [
        (json!(62.5), true),
        (json!(100), false),
        (json!(null), false),
    ] {
        let world = world(1);
        let mut ended = scan(1, "STATIC", "COMPLETED");
        ended["report_stats"] = json!({"output_completion_percentage": percentage});
        world.expect(
            page(&path(), 0, 100),
            200,
            listed(std::slice::from_ref(&ended), 1),
        );
        world.expect(poll(), 200, ended);
        let run = run(&world, "scans wait mast");
        assert_eq!(run.code(), Some(0));
        let told = run.stderr_text();
        assert_eq!(told.contains("62.5"), is_said, "{told}");
        world.done();
    }
}

#[test]
fn the_id_is_said_before_the_waiting_and_a_signal_stops_only_that() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        for words in [DYNAMIC, "scans wait mast"] {
            let world = world(1);
            if words == DYNAMIC {
                expect_start(&world, started());
            } else {
                let there = [scan(1, "DYNAMIC", "RUNNING")];
                world.expect(page(&path(), 0, 100), 200, listed(&there, 1));
            }
            let stalled = poll().bearer(&world.tenant.access_token);
            world.fixture.expect(stalled, Reply::stall());
            let mut running = done(runner(&world, words).start());
            // Nothing is known of its state yet.
            done(running.wait_for_stderr(&go_on()));
            let requests = if words == DYNAMIC { 5 } else { 3 };
            done(world.fixture.wait_for_requests(requests, PATIENCE));
            done(running.signal(signal));
            let stderr = failure(&done(running.finish()), code);
            let error = error_of(&stderr);
            assert!(error.contains("did not stop the scan"), "{error}");
            assert!(error.contains(&go_on()), "{error}");
            // No request aborted it: the fixture expects none.
            world.done();
        }
    }
}

#[test]
fn a_signal_between_two_looks_also_names_the_scan() {
    let world = world(1);
    expect_start(&world, started());
    expect_poll(&world, "RUNNING");
    // It may look once more before the signal arrives.
    let mut running = done(runner(&world, DYNAMIC).start());
    done(running.wait_for_stderr("RUNNING"));
    done(running.signal(Signal::Interrupt));
    let stderr = failure(&done(running.finish()), 130);
    assert!(error_of(&stderr).contains(&go_on()), "{stderr}");
    world.done();
}

#[test]
fn a_scan_that_outlasts_the_limit_can_be_waited_for_again() {
    let world = world(3);
    expect_start(&world, started());
    expect_poll(&world, "RUNNING");
    let stderr = failure(&run(&world, &format!("{DYNAMIC} --wait-timeout 0")), 1);
    let error = error_of(&stderr);
    for text in [
        "not finished after 0 seconds",
        "RUNNING",
        "did not stop",
        &go_on(),
    ] {
        assert!(error.contains(text), "{error}");
    }

    // The very command that the error names.
    let command = go_on();
    let args: Vec<&str> = command.split(' ').skip(1).collect();
    for status in ["RUNNING", "COMPLETED"] {
        // The ID finds the scan, and can also be the name of another one.
        world.expect(poll(), 200, scan(1, "DYNAMIC", "RUNNING"));
        let there = [scan(1, "DYNAMIC", "RUNNING")];
        world.expect(page(&path(), 0, 100), 200, listed(&there, 1));
        expect_poll(&world, status);
        let run = done(world.runner(&args).args(["--wait-timeout", "0"]).run());
        let code = i32::from(status == "RUNNING");
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
    }
    world.done();
}

/// With `--quiet`, the error is all there is.
#[test]
fn a_quiet_run_still_names_the_scan_if_it_fails() {
    let world = world(1);
    expect_start(&world, started());
    expect_poll(&world, "RUNNING");
    let run = run(&world, &format!("{DYNAMIC} --quiet --wait-timeout 0"));
    let stderr = failure(&run, 1);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains(&go_on()), "{stderr}");
    world.done();
}

/// The scan is there and billed, also if nobody can read the result.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_to_standard_output_still_names_the_scan() {
    for waits in [true, false] {
        let world = world(1);
        expect_start(&world, started());
        let mut words = format!("{DYNAMIC} --quiet");
        if waits {
            expect_poll(&world, "COMPLETED");
        } else {
            words.push_str(" --no-wait");
        }
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full");
        let run = done(runner(&world, &words).stdout_to(full.unwrap()).run());
        let stderr = failure(&run, 1);
        for text in ["cannot write to standard output", &go_on()] {
            assert!(stderr.contains(text), "{stderr}");
        }
        world.done();
    }
}

#[test]
fn an_error_that_may_pass_does_not_end_the_waiting() {
    for reply in [
        Reply::empty(500),
        Reply::empty(408),
        // More than the SDK itself waits for.
        Reply::empty(503).header("retry-after", "3600"),
        Reply::empty(429).header("retry-after", "3600"),
        Reply::empty(200).body("gulls"),
    ] {
        let world = world(1);
        expect_start(&world, started());
        let failing = poll().bearer(&world.tenant.access_token);
        world.fixture.expect(failing, reply);
        expect_poll(&world, "COMPLETED");
        let run = run(&world, &format!("{DYNAMIC} --output json"));
        assert_eq!(data(&run)["status"], "COMPLETED");
        assert!(run.stderr_text().contains("no usable answer"));
        world.done();
    }
}

#[test]
fn an_error_that_stays_ends_the_waiting_and_names_the_scan() {
    let other = with(scan(1, "DYNAMIC", "COMPLETED"), "/uuid", json!(uuid(2)));
    for (status, answer) in [(403, json!({})), (404, json!({})), (200, other)] {
        // After a 403, the SDK signs in and asks once more before it gives up.
        let looks = 1 + usize::from(status == 403);
        let world = world(looks);
        expect_start(&world, started());
        world.expect(poll().times(looks), status, answer);
        let stderr = failure(&run(&world, DYNAMIC), 1);
        assert!(error_of(&stderr).contains(&go_on()), "{stderr}");
        world.done();
    }
}

/// A token does not live as long as a scan.
#[test]
fn it_signs_in_again_while_it_waits() {
    let world = world(2);
    expect_start(&world, started());
    let refused = poll().bearer(&world.tenant.access_token);
    let refusal = Reply::empty(401).header("www-authenticate", "Bearer error=\"invalid_token\"");
    world.fixture.expect(refused, refusal);
    expect_poll(&world, "COMPLETED");
    let run = run(&world, &format!("{DYNAMIC} --output json"));
    assert_eq!(data(&run)["status"], "COMPLETED");
    world.done();
}

/// Progress is for people, and only what changed is said.
#[test]
fn progress_goes_to_standard_error() {
    let world = world(1);
    expect_start(&world, started());
    let at = |done: u64| with(scan(1, "DYNAMIC", "RUNNING"), "/completed", json!(done));
    world.expect(poll(), 200, at(4));
    world.expect(poll(), 200, at(5));
    world.expect(poll(), 200, scan(1, "DYNAMIC", "COMPLETED"));
    let run: Run = run(&world, &format!("{DYNAMIC} --output json"));
    data(&run);
    let told = run.stderr_text();
    assert_eq!(told.matches("RUNNING").count(), 1, "{told}");
    assert!(told.contains("4 of 40"), "{told}");
    world.done();
}

#[test]
fn a_name_of_two_scans_waits_for_none() {
    let world = world(1);
    let two = [scan(1, "STATIC", "RUNNING"), scan(2, "DYNAMIC", "RUNNING")];
    world.expect(page(&path(), 0, 100), 200, listed(&two, 2));
    let error = failure(&run(&world, "scans wait mast"), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

#[test]
fn what_the_answer_has_of_the_target_is_hidden() {
    let world = world(1);
    let mut answer = scan(1, "DYNAMIC", "QUEUED");
    answer["target"]["connection_params"] = json!({"curl": "curl -H s3cret-curl"});
    expect_start(&world, Reply::json(200, answer.clone()));
    answer["status"] = json!("COMPLETED");
    world.expect(poll(), 200, answer);
    let run = run(&world, &format!("{DYNAMIC} --output json --debug"));
    let shown = data(&run);
    assert_eq!(shown["target"]["connection_params"]["curl"], "[redacted]");
    assert!(!super::super::traced(&world).contains("s3cret"));
    world.done();
}

#[test]
fn help_says_what_it_costs_and_what_is_left_out() {
    let world = world(0);
    let help = help(&world, "scan");
    for text in [
        "billed",
        "MULTI_TURN",
        "--dry-run",
        "scans wait",
        "--wait-timeout",
        "categories list",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    assert!(
        help.contains("The target and the prompt sets are looked for there"),
        "{help}"
    );
    world.done();
}
