//! `scm airs gateway guardrails`: what the AI Gateway checks, in one workspace.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/v2/guardrails";
const WEB: &str = "5e000000-0000-4000-8000-00000000000b";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const NOT_SHOWN: &str = "[redacted]";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// Every request says in which workspace it acts.
fn in_web(expect: Expect) -> Expect {
    expect.query("workspace_id", WEB)
}

/// As the list has it, which leaves out what is checked.
fn listed(number: usize, name: &str, slug: &str, target: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "slug": slug, "target": target, "organisation_id": uuid(900),
        "status": "active", "owner_id": uuid(901), "updated_by": null, "workspace_id": WEB,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-02T10:00:00Z", "object": "guardrail",
    })
}

fn breakwater() -> Value {
    listed(1, "Breakwater", "breakwater-1c", "llm")
}

/// The service has fields that nobody can send.
fn actions(deny: bool) -> Value {
    json!({"deny": deny, "async": false, "sequential": false, "soft_deny_200": false, "on_success": null,
        "on_fail": null})
}

fn sent_actions(deny: bool) -> Value {
    json!({"deny": deny, "async": false})
}

/// What the service has for a guardrail with these checks.
fn there(checks: Value) -> Value {
    let mut item = breakwater();
    item["checks"] = checks;
    item["actions"] = actions(true);
    item["version_id"] = uuid(501).into();
    item
}

fn check(id: &str, name: &str, parameters: Value) -> Value {
    json!({"id": id, "name": name, "is_enabled": true, "parameters": parameters})
}

fn words() -> Value {
    check(
        "default.contains",
        "No anchors",
        json!({"words": ["anchor", "winch"], "operator": "none"}),
    )
}

fn webhook(headers: Value) -> Value {
    check(
        "default.webhook",
        "Lighthouse",
        json!({"webhookURL": "https://light.example/ask", "headers": headers, "timeout": 900}),
    )
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn list(world: &World, items: &[Value]) {
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(in_web(Expect::get(PATH)), 200, answer);
}

fn get(world: &World, item: &Value) {
    world.expect(in_web(Expect::get(path(1))), 200, item.clone());
}

/// The list and the guardrail, as a change reads it by its name.
fn found(world: &World, item: &Value) {
    list(world, &[breakwater()]);
    get(world, item);
}

/// All that the service takes in a change.
fn body(name: &str, checks: &Value) -> Value {
    json!({"name": name, "checks": checks, "actions": sent_actions(true)})
}

fn put(world: &World, body: Value) {
    let answer = json!({"id": uuid(1), "slug": "breakwater-1c", "version_id": uuid(502)});
    world.expect(in_web(Expect::put(path(1)).json(body)), 200, answer);
}

fn receipt() -> Value {
    json!({"id": uuid(1), "version_id": uuid(501), "slug": "breakwater-1c", "object": "guardrail"})
}

/// Runs `scm airs gateway guardrails <words> --workspace <web>`, with a trace, which must not have a secret either.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = [
        "airs",
        "gateway",
        "guardrails",
        "--debug",
        "--output",
        "json",
    ];
    let args = [&args, words, &["--workspace", WEB]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn import(world: &World, file: &Value) -> Run {
    run_with(world, &["import", "--file", "-"], &file.to_string())
}

/// A file with new checks for the guardrail.
fn file(checks: Value) -> Value {
    json!([{"name": "Breakwater", "checks": checks}])
}

/// What was said about an import of one guardrail that was refused.
#[track_caller]
fn refused(run: &Run) -> String {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

#[track_caller]
fn has_no_secret(world: &World, runs: &[&Run]) {
    for run in runs {
        let (data, said) = (run.stdout_text(), run.stderr_text());
        assert!(!data.contains("s3cret"), "{data}");
        assert!(!said.contains("s3cret"), "{said}");
    }
    assert!(!traced(world).contains("s3cret"));
}

// The workspace and the list.

#[test]
fn a_workspace_is_required() {
    let world = world(0);
    let args = ["airs", "gateway", "guardrails", "list"];
    let error = failure(&done(world.runner(&args).run()), 2);
    assert!(error.contains("--workspace"), "{error}");
    world.done();
}

#[test]
fn the_list_is_what_the_service_says() {
    let world = world(1);
    let all = [
        breakwater(),
        listed(2, "Lock gate", "lock-gate-4", "mcp_tools"),
    ];
    list(&world, &all);
    assert_eq!(data(&run(&world, &["list"])), Value::from(all.to_vec()));
    world.done();
}

/// The SDK asks for no page, and the service sends at most 100 without one.
#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    for (more, words) in [
        (json!({"total": 7}), ["1", "7"]),
        (json!({"total": 0}), ["1", "0"]),
        (json!({"total": 1, "has_more": true}), ["more", "more"]),
    ] {
        let world = world(1);
        let mut answer = json!({"object": "list", "data": [breakwater()]});
        answer
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        world.expect(in_web(Expect::get(PATH)), 200, answer);
        let error = failure(&run(&world, &["list"]), 1);
        assert!(
            words.iter().all(|word| error.contains(word)),
            "{more}: {error}"
        );
        world.done();
    }
}

/// The vendor documents the total, and the SDK reads no list without it.
#[test]
fn without_a_total_the_list_fails_and_changes_nothing() {
    let world = world(1);
    let answer = json!({"object": "list", "data": [breakwater()]});
    world.expect(in_web(Expect::get(PATH)), 200, answer);
    let words = ["delete", "Breakwater", "--force"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

#[test]
fn two_guardrails_with_one_name_are_told_apart_by_slug_or_id() {
    let world = world(2);
    let both = [
        breakwater(),
        listed(2, "Breakwater", "breakwater-9f", "llm"),
    ];
    list(&world, &both);
    let error = failure(&run(&world, &["get", "Breakwater"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    list(&world, &both);
    get(&world, &there(json!([words()])));
    let item = data(&run(&world, &["get", "breakwater-1c"]));
    assert_eq!(item["id"], uuid(1));
    world.done();
}

#[test]
fn a_guardrail_of_another_workspace_is_refused() {
    let world = world(1);
    get(
        &world,
        &with(there(json!([words()])), "workspace_id", LAB.into()),
    );
    let error = failure(&run(&world, &["delete", &uuid(1), "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    world.done();
}

// What is shown.

/// Without it, nobody can read what a guardrail does.
#[test]
fn harmless_parameters_are_shown() {
    let checks = json!([
        words(),
        check(
            "default.regexMatch",
            "Berth numbers",
            json!({"rule": "^[A-Z]{2}-[0-9]{4,12}$", "not": true})
        ),
        check(
            "default.modelWhitelist",
            "Models",
            json!({"models": ["gull-4.1-mini-2026-10-01"]})
        ),
        check(
            "default.jwt",
            "Sign-in",
            json!({"jwksUri": "https://keys.example/set", "headerKey": "x-pass", "maxTokenAge": "2h",
                   "algorithms": ["ES256"]})
        ),
        check(
            "panw-prisma-airs.intercept",
            "AIRS",
            json!({
                "profile_name": "harbour-strict-2026", "ai_model": "gull", "app_name": "harbour-office-4",
                "base_url": "https://scan.example/v1", "forwardHeaders": ["X-Berth"], "profile_id": uuid(77),
                "region": "de", "scan_scope": "user_messages",
            })
        ),
        check(
            "default.jsonSchema",
            "Shape",
            json!({"schema": {"type": "object", "required": ["password"], "properties": {
                "password": {"type": "string", "description": "As the harbour master typed it"}}}})
        ),
        check(
            "portkey.pii",
            "Private",
            json!({"categories": ["EMAIL_ADDRESS"], "redact": true})
        ),
        check(
            "acuvity.scan",
            "Tongues",
            json!({"language": true, "language_values": "english"})
        ),
        webhook(json!({})),
    ]);
    let world = world(1);
    let mut item = there(checks);
    item["actions"]["on_fail"] =
        json!({"feedback": {"value": -5, "weight": 1, "metadata": "storm"}});
    found(&world, &item);
    assert_eq!(data(&run(&world, &["get", "Breakwater"])), item);
    world.done();
}

/// Secrets under names that the vendor uses, that look like one, and that nobody knows.
#[test]
fn a_secret_in_a_check_is_in_no_output() {
    let checks = json!([
        webhook(json!({"Authorization": "Bearer s3cret-pass-1", "name": "s3cret-name-2"})),
        check(
            "harbour.scan",
            "Scan",
            json!({"credentials": {"apiKey": "s3cret-key-3", "region": "s3cret-region-4"},
                   "berths": ["s3cret-berth-5"], "profile_name": ["s3cret-list-6"], "level": 3})
        ),
        check(
            "default.contains",
            "Canary",
            json!({"words": ["anchor", "sk_s3cret0123456789abcdef"], "operator": "any"})
        ),
        check(
            "default.webhook",
            "Chat",
            json!({"webhookURL": "https://chat.example/hooks/T01/s3cret8zQ4mW1xB7nL0"})
        ),
        check(
            "default.webhook",
            "Signed",
            json!({"webhookURL": "https://ada:s3cret-user-7@light.example/ask?sig=s3cret-sig-8"})
        ),
        check(
            "default.jsonSchema",
            "Shape",
            json!({"schema": {"properties": {"pin": {"type": "string", "default": "s3cret-pin-9"}}}})
        ),
        // Names that the vendor documents, but for other checks.
        check(
            "harbour.scan",
            "Sonar",
            json!({"keys": ["s3cret-keys-1"], "profile": "s3cret-profile-2", "words": ["s3cret-word-3"],
                   "webhookURL": "https://light.example/s3cret"})
        ),
        check(
            "default.webhook",
            "Letters",
            json!({"webhookURL": "https://chat.example/hooks/s3cretAbCdEfGhIjKlMnOpQr"})
        ),
        check(
            "default.webhook",
            "Short",
            json!({"webhookURL": "https://chat.example/hooks/s3cret8zQ4"})
        ),
    ]);
    let world = world(3);
    for _ in 0..3 {
        found(&world, &there(checks.clone()));
    }
    let json = run(&world, &["get", "Breakwater"]);
    let item = data(&json);
    let shown = |pointer: &str| item.pointer(pointer).cloned().unwrap_or_default();
    for (pointer, value) in [
        (
            "/checks/0/parameters/headers",
            json!({"Authorization": NOT_SHOWN, "name": NOT_SHOWN}),
        ),
        (
            "/checks/0/parameters/webhookURL",
            json!("https://light.example/ask"),
        ),
        ("/checks/1/name", json!("Scan")),
        (
            "/checks/1/parameters",
            json!({"credentials": {"apiKey": NOT_SHOWN, "region": NOT_SHOWN}, "berths": [NOT_SHOWN],
                   "profile_name": [NOT_SHOWN], "level": 3}),
        ),
        ("/checks/2/parameters/words", json!(["anchor", NOT_SHOWN])),
        ("/checks/3/parameters/webhookURL", json!(NOT_SHOWN)),
        (
            "/checks/5/parameters/schema/properties/pin/type",
            json!("string"),
        ),
        (
            "/checks/6/parameters",
            json!({"keys": [NOT_SHOWN], "profile": NOT_SHOWN, "words": [NOT_SHOWN], "webhookURL": NOT_SHOWN}),
        ),
        ("/checks/7/parameters/webhookURL", json!(NOT_SHOWN)),
        ("/checks/8/parameters/webhookURL", json!(NOT_SHOWN)),
        ("/actions/deny", json!(true)),
    ] {
        assert_eq!(shown(pointer), value, "{pointer}");
    }
    let signed = shown("/checks/4/parameters/webhookURL");
    assert!(
        signed
            .as_str()
            .is_some_and(|text| text.contains("light.example/ask")),
        "{signed}"
    );
    let pretty = run(&world, &["get", "Breakwater", "--output", "pretty"]);
    assert!(
        pretty.stdout_text().contains("Lighthouse"),
        "{}",
        pretty.stdout_text()
    );
    let export = run(&world, &["export"]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    has_no_secret(&world, &[&json, &pretty, &export]);
    world.done();
}

// A new one.

#[test]
fn a_new_guardrail_gets_the_workspace_and_is_read_again() {
    let world = world(1);
    let checks =
        json!([{"id": "default.webhook", "parameters": {"headers": {"X-Pass": "s3cret-pass-1"}}}]);
    let new = json!({"name": "Breakwater", "checks": checks, "actions": {"deny": true}, "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    // The service may add to a new one.
    let after = there(json!([with(checks[0].clone(), "is_enabled", true.into())]));
    get(&world, &after);
    let file =
        json!({"name": "Breakwater", "checks": checks, "actions": {"deny": true}}).to_string();
    let dry = run_with(&world, &["create", "--file", "-", "--dry-run"], &file);
    data(&dry);
    let run = run_with(&world, &["create", "--file", "-"], &file);
    assert_eq!(data(&run)["id"], uuid(1));
    has_no_secret(&world, &[&dry, &run]);
    world.done();
}

/// Only one for MCP tools can do without checks. It does nothing until it has a server.
#[test]
fn a_guardrail_for_mcp_tools_needs_no_file() {
    let world = world(1);
    let new = json!({"name": "Breakwater", "target": "mcp_tools", "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    let mut after = there(json!([]));
    after["target"] = "mcp_tools".into();
    after["actions"] = actions(false);
    after["mcp_server_mappings"] = json!([]);
    get(&world, &after);
    let words = ["create", "--name", "Breakwater", "--target", "mcp_tools"];
    let run = run(&world, &words);
    assert_eq!(data(&run)["target"], "mcp_tools");
    assert!(
        run.stderr_text().contains("set-mcp-server"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// The service takes no empty list, and an export of such a guardrail has one.
#[test]
fn an_empty_list_of_checks_is_left_out_for_mcp_tools() {
    let world = world(0);
    let file =
        json!({"name": "Lock", "target": "mcp_tools", "checks": [], "actions": {"deny": false}});
    let run = run_with(
        &world,
        &["create", "--file", "-", "--dry-run"],
        &file.to_string(),
    );
    assert_eq!(data(&run).get("checks"), None);
    world.done();
}

#[test]
fn the_last_check_cannot_be_removed() {
    let world = world(1);
    found(&world, &there(json!([words()])));
    let error = refused(&import(&world, &file(json!([]))));
    assert!(error.contains("is_enabled: false"), "{error}");
    world.done();
}

#[test]
fn a_new_guardrail_that_the_service_would_not_take_is_refused_before_it_is_sent() {
    let all = json!({"name": "Breakwater", "checks": [words()], "actions": {"deny": true}});
    for (field, value, why) in [
        ("checks", Value::Null, "`checks`"),
        ("actions", Value::Null, "`actions`"),
        ("checks", json!([]), "`checks`"),
        ("checks", json!([{"name": "No ID"}]), "`checks.0.id`"),
        ("checks", json!(["default.contains"]), "`checks.0`"),
        ("checks", json!("default.contains"), "`checks`"),
        ("target", json!("ships"), "`target`"),
        (
            "actions",
            json!({"deny": true, "dney": false}),
            "`actions.dney`",
        ),
        (
            "actions",
            json!({"on_fail": {"feedback": {"value": 1, "weight": 1, "metadata": "", "tone": "x"}}}),
            "`actions.on_fail.feedback.tone`",
        ),
        (
            "checks",
            json!([{"id": "default.contains", "paramters": {"words": ["s3cret-word-1"]}}]),
            "`checks.0.paramters`",
        ),
        (
            "checks",
            json!([webhook(json!({"X-Pass": NOT_SHOWN}))]),
            "headers",
        ),
        (
            "checks",
            json!([webhook(json!({"X-Pass": "s3****-1"}))]),
            "headers",
        ),
    ] {
        let world = world(0);
        let file = with(all.clone(), field, value.clone()).to_string();
        let run = run_with(&world, &["create", "--file", "-", "--dry-run"], &file);
        let error = failure(&run, 1);
        assert!(error.contains(why), "{value}: {error}");
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    world.expect(in_web(Expect::post(PATH).any_body()), 502, json!({}));
    let words = ["create", "--name", "Breakwater", "--target", "mcp_tools"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

// Changes.

/// Nobody says whether the service keeps what a change leaves out.
#[test]
fn a_change_of_the_name_sends_the_checks_with_their_secrets_back() {
    let world = world(1);
    let checks = json!([webhook(json!({"X-Pass": "s3cret-pass-1"})), words()]);
    found(&world, &there(checks.clone()));
    put(&world, body("Mole", &checks));
    get(&world, &with(there(checks), "name", "Mole".into()));
    let run = run(&world, &["update", "Breakwater", "--name", "Mole"]);
    assert_eq!(data(&run)["name"], "Mole");
    has_no_secret(&world, &[&run]);
    world.done();
}

/// The service takes no empty list, and has none to lose.
#[test]
fn a_guardrail_without_checks_can_get_another_name() {
    let world = world(1);
    let item = with(there(json!([])), "target", "mcp_tools".into());
    list(&world, &[with(breakwater(), "target", "mcp_tools".into())]);
    get(&world, &item);
    put(
        &world,
        json!({"name": "Mole", "actions": sent_actions(true)}),
    );
    get(&world, &with(item, "name", "Mole".into()));
    // The vendor does not say that the mappings are always there, so nobody knows whether it has any.
    let run = run(&world, &["update", "Breakwater", "--name", "Mole"]);
    data(&run);
    let said = run.stderr_text();
    assert!(!said.contains("checks nothing"), "{said}");
    world.done();
}

/// No document has them in a request, so they are sent only if leaving them out could turn them off.
#[test]
fn what_nobody_documents_in_the_actions_goes_back() {
    let odd = json!({"feedback": {"value": -5, "weight": 1, "metadata": "storm", "tone": 3}, "horn": true});
    for (field, value) in [
        ("sequential", json!(true)),
        ("soft_deny_200", json!(true)),
        ("berth", json!(false)),
        ("on_fail", odd),
    ] {
        let world = world(1);
        let checks = json!([words()]);
        let mut item = there(checks.clone());
        item["actions"][field] = value.clone();
        found(&world, &item);
        let mut sent = body("Mole", &checks);
        sent["actions"][field] = value;
        put(&world, sent);
        get(&world, &with(item, "name", "Mole".into()));
        data(&run(&world, &["update", "Breakwater", "--name", "Mole"]));
        world.done();
    }
}

#[test]
fn a_change_that_turns_off_what_nobody_documents_is_an_error() {
    let world = world(1);
    let checks = json!([words()]);
    let mut item = there(checks.clone());
    item["actions"]["sequential"] = true.into();
    found(&world, &item);
    let mut sent = body("Mole", &checks);
    sent["actions"]["sequential"] = true.into();
    put(&world, sent);
    get(&world, &with(there(checks), "name", "Mole".into()));
    let run = run(&world, &["update", "Breakwater", "--name", "Mole"]);
    let error = failure(&run, 1);
    assert!(error.contains("`actions`"), "{error}");
    world.done();
}

/// The service may keep what a request leaves out, so only an explicit false says that it is to go off.
#[test]
fn what_nobody_documents_can_be_turned_off() {
    for (name, off) in [
        ("sequential", json!(false)),
        ("sequential", Value::Null),
        ("soft_deny_200", json!(false)),
    ] {
        let world = world(1);
        let checks = json!([words()]);
        let mut item = there(checks.clone());
        item["actions"][name] = true.into();
        found(&world, &item);
        let mut sent = body("Breakwater", &checks);
        sent["actions"][name] = false.into();
        put(&world, sent);
        get(&world, &there(checks));
        let change = json!([{"name": "Breakwater", "actions": {name: off}}]);
        let run = import(&world, &change);
        assert_eq!(data(&run)[0]["result"], "updated");
        world.done();
    }
}

/// `soft_deny_200` in the actions, or nothing for a service that does not show it.
fn reported(item: &Value, value: Option<&Value>) -> Value {
    let mut item = item.clone();
    if let Some(actions) = item["actions"].as_object_mut() {
        actions.remove("soft_deny_200");
        actions.extend(value.map(|value| ("soft_deny_200".to_owned(), value.clone())));
    }
    item
}

/// False, null and nothing mean the same in every answer. In a file, false and null do, and what it leaves out stays.
#[test]
fn what_nobody_documents_is_off_in_three_ways() {
    let checks = json!([words()]);
    let item = there(checks.clone());
    let (off, null) = (json!(false), Value::Null);
    for before in [None, Some(&null), Some(&off)] {
        for wanted in [&null, &off] {
            let world = world(1);
            found(&world, &reported(&item, before));
            let change = json!([{"name": "Breakwater", "actions": {"soft_deny_200": wanted}}]);
            let run = import(&world, &change);
            assert_eq!(run.code(), Some(0), "{before:?}: {}", run.stdout_text());
            assert_eq!(data(&run)[0]["result"], "unchanged", "{before:?}");
            world.done();
        }
        for (now, code) in [
            (None, 0),
            (Some(&null), 0),
            (Some(&off), 0),
            (Some(&json!(true)), 1),
        ] {
            let world = world(1);
            found(&world, &reported(&item, before));
            put(&world, body("Mole", &checks));
            let after = with(item.clone(), "name", "Mole".into());
            get(&world, &reported(&after, now));
            let run = run(&world, &["update", "Breakwater", "--name", "Mole"]);
            let said = run.stderr_text();
            assert_eq!(run.code(), Some(code), "{before:?} {now:?}: {said}");
            assert_eq!(said.contains("`actions` is not"), code == 1, "{said}");
            world.done();
        }
    }
}

#[test]
fn a_new_guardrail_can_have_what_the_service_reports() {
    let world = world(0);
    let actions = json!({"deny": true, "sequential": true, "soft_deny_200": false});
    let file = json!({"name": "Breakwater", "checks": [words()], "actions": actions});
    let words = ["create", "--file", "-", "--dry-run", "--output", "json"];
    let run = run_with(&world, &words, &file.to_string());
    assert_eq!(data(&run)["actions"]["sequential"], true);
    world.done();
}

#[test]
fn what_cannot_go_back_stops_every_change() {
    let mut odd = there(json!([words()]));
    odd["checks"][0]["berth"] = "north".into();
    let masked = there(json!([webhook(json!({"X-Pass": "zq****7f"}))]));
    for (item, why) in [(odd, "`checks.0.berth`"), (masked, "X-Pass")] {
        let world = world(1);
        found(&world, &item);
        let words = ["update", "Breakwater", "--name", "Mole"];
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

#[test]
fn a_change_that_did_something_else_is_an_error() {
    let checks = json!([words()]);
    let after = with(there(checks.clone()), "name", "Mole".into());
    for (after, field) in [
        (there(checks.clone()), "`name`"),
        (with(after.clone(), "checks", json!([])), "`checks`"),
        (with(after, "actions", actions(false)), "`actions`"),
    ] {
        let world = world(1);
        found(&world, &there(checks.clone()));
        put(&world, body("Mole", &checks));
        get(&world, &after);
        let words = ["update", "Breakwater", "--name", "Mole"];
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(field), "{error}");
        world.done();
    }
}

// Export and import.

#[test]
fn an_export_comes_back_unchanged_and_makes_a_new_one() {
    let world = world(3);
    let checks = json!([words()]);
    found(&world, &there(checks.clone()));
    let file = run(&world, &["export"]).stdout_text().into_owned();
    found(&world, &there(checks.clone()));
    let words = ["import", "--file", "-"];
    let report = data(&run_with(&world, &words, &file));
    assert_eq!(report[0]["result"], "unchanged");
    list(&world, &[]);
    let new = json!({"name": "Breakwater", "target": "llm", "checks": checks, "actions": sent_actions(true),
                     "workspace_id": WEB});
    world.expect(in_web(Expect::post(PATH).json(new)), 200, receipt());
    get(&world, &there(checks));
    let report = data(&run_with(&world, &words, &file));
    assert_eq!(report[0]["result"], "created");
    world.done();
}

/// The vendor documents that a check is enabled if nothing says otherwise, and the service always shows it.
#[test]
fn a_file_need_not_say_what_the_service_adds() {
    let world = world(2);
    found(&world, &there(json!([words()])));
    let mut short = words();
    short.as_object_mut().unwrap().remove("is_enabled");
    let report = data(&import(&world, &file(json!([short.clone()]))));
    assert_eq!(report[0]["result"], "unchanged");

    let gibberish = json!({"id": "portkey.gibberish"});
    let whole = json!({"id": "portkey.gibberish", "is_enabled": true, "parameters": {}});
    let after = json!([words(), whole]);
    found(&world, &there(json!([words()])));
    put(&world, body("Breakwater", &after));
    get(&world, &there(after));
    let report = data(&import(&world, &file(json!([short, gibberish]))));
    assert_eq!(report[0]["result"], "updated");
    world.done();
}

#[test]
fn actions_are_merged_and_null_takes_feedback_away() {
    let world = world(2);
    let storm = json!({"feedback": {"value": -5, "weight": 1, "metadata": "storm"}});
    let mut before = there(json!([words()]));
    before["actions"]["on_fail"] = storm.clone();
    found(&world, &before);
    let mut sent = body("Breakwater", &json!([words()]));
    sent["actions"] = json!({"deny": false, "async": false, "on_fail": storm});
    put(&world, sent);
    let mut after = before.clone();
    after["actions"]["deny"] = false.into();
    get(&world, &after);
    let change = json!([{"name": "Breakwater", "actions": {"deny": false}}]);
    assert_eq!(data(&import(&world, &change))[0]["result"], "updated");

    found(&world, &before);
    put(&world, body("Breakwater", &json!([words()])));
    get(&world, &there(json!([words()])));
    let change = json!([{"name": "Breakwater", "actions": {"on_fail": null, "on_success": null}}]);
    assert_eq!(data(&import(&world, &change))[0]["result"], "updated");
    world.done();
}

/// The service always has these, so a change without them could not come out as asked for.
#[test]
fn what_actions_always_have_cannot_be_taken_away() {
    for (actions, place) in [
        (Value::Null, "`actions`"),
        (json!({"deny": null}), "`actions.deny`"),
        (json!({"async": null}), "`actions.async`"),
    ] {
        let change = json!([{"name": "Breakwater", "actions": actions}]).to_string();
        let words = ["import", "--file", "-", "--dry-run"];
        for words in [&words[..], &words[..3]] {
            let world = world(1);
            found(&world, &there(json!([self::words()])));
            let error = refused(&run_with(&world, words, &change));
            assert!(error.contains(place), "{error}");
            world.done();
        }
    }
}

/// Null for what the service adds by itself is like leaving it out.
#[test]
fn a_check_with_null_is_enabled_is_enabled() {
    let world = world(1);
    let gibberish = |on| json!({"id": "portkey.gibberish", "is_enabled": on, "parameters": {}});
    let after = json!([words(), gibberish(json!(true))]);
    found(&world, &there(json!([words()])));
    put(&world, body("Breakwater", &after));
    get(&world, &there(after));
    let file = file(json!([words(), gibberish(Value::Null)]));
    assert_eq!(data(&import(&world, &file))[0]["result"], "updated");
    world.done();
}

#[test]
fn the_target_cannot_change() {
    let world = world(1);
    found(&world, &there(json!([words()])));
    let change = json!([{"name": "Breakwater", "target": "mcp_tools"}]);
    let error = refused(&import(&world, &change));
    assert!(error.contains("`target`"), "{error}");
    world.done();
}

/// A list in the file takes the place of the whole list.
#[test]
fn a_check_that_would_lose_a_secret_is_refused() {
    let pass = json!({"X-Pass": "s3cret-pass-1"});
    let bare = |parameters| check("default.webhook", "Lighthouse", parameters);
    let url = "https://light.example/ask";
    for checks in [
        json!([webhook(json!({}))]),
        json!([bare(json!({"webhookURL": url}))]),
        // At another place, under another name, or without one.
        json!([words(), bare(json!({"webhookURL": url}))]),
        json!([check(
            "default.webhook",
            "Beacon",
            json!({"webhookURL": url})
        )]),
        json!([{"id": "default.webhook"}]),
        // Another one that has it says nothing about this one.
        json!([
            check(
                "default.webhook",
                "Beacon",
                json!({"webhookURL": url, "headers": pass})
            ),
            bare(json!({"webhookURL": url})),
        ]),
    ] {
        let world = world(1);
        found(&world, &there(json!([webhook(pass.clone()), words()])));
        let run = import(&world, &file(checks.clone()));
        let error = refused(&run);
        assert!(error.contains("headers.X-Pass"), "{checks}: {error}");
        assert!(error.contains("default.webhook"), "{checks}: {error}");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

/// The rest of such an address is shown, so it is not hidden as a whole.
#[test]
fn an_address_with_a_password_is_not_lost_either() {
    let signed = |url: &str| check("default.webhook", "Signed", json!({ "webhookURL": url }));
    let there = there(json!([signed("https://ada:s3cret-7@light.example/ask")]));
    let world = world(1);
    found(&world, &there);
    let without = check("default.webhook", "Signed", json!({"timeout": 5}));
    let run = import(&world, &file(json!([without])));
    let error = refused(&run);
    assert!(error.contains("parameters.webhookURL"), "{error}");
    has_no_secret(&world, &[&run]);
    world.done();
}

/// Nobody can type in again what a file has lost, so an entry of a list is no exception, nor is another type.
#[test]
fn a_hidden_text_is_not_lost_in_a_list_or_by_another_type() {
    let canary = |words| check("default.contains", "Canary", json!({ "words": words }));
    let key = "sk_s3cret0123456789abcdef";
    let scan = |parameters| check("harbour.scan", "Scan", parameters);
    let berth = |name: &str| json!({"berth": name, "level": 1});
    for (had, now, place) in [
        (
            canary(json!(["anchor", key])),
            canary(json!(["anchor", "winch"])),
            "entry of `parameters.words`",
        ),
        (
            canary(json!(["anchor", key])),
            canary(json!("anchor")),
            "entry of `parameters.words`",
        ),
        (
            scan(json!({"credentials": ["s3cret-a", "s3cret-b"]})),
            scan(json!({"credentials": []})),
            "entry of `parameters.credentials`",
        ),
        (
            webhook(json!({"X-Pass": "s3cret-pass-1"})),
            webhook(json!([])),
            "`parameters.headers.X-Pass`",
        ),
        (
            scan(json!({"token": "s3cret-a"})),
            scan(json!({"token": {}})),
            "`parameters.token`",
        ),
        // One new object cannot stand for two.
        (
            scan(json!({"berths": [berth("s3cret-a"), berth("s3cret-b")]})),
            scan(json!({"berths": [berth("s3cret-c")]})),
            "entry of `parameters.berths`",
        ),
        (
            scan(json!({"berths": [berth("s3cret-a"), berth("s3cret-b")]})),
            scan(json!({"berths": [berth("s3cret-a")]})),
            "entry of `parameters.berths`",
        ),
    ] {
        for words in [
            &["import", "--file", "-", "--dry-run"][..],
            &["import", "--file", "-"],
        ] {
            let world = world(1);
            found(&world, &there(json!([had.clone()])));
            let run = run_with(&world, words, &file(json!([now.clone()])).to_string());
            let error = refused(&run);
            assert!(error.contains(place), "{now}: {error}");
            has_no_secret(&world, &[&run]);
            world.done();
        }
    }
}

/// What nobody hides can go, and null says that the rest is to go.
#[test]
fn a_list_can_lose_what_is_shown_and_all_of_it_by_null() {
    let canary = |parameters| check("default.contains", "Canary", parameters);
    let key = "sk_s3cret0123456789abcdef";
    for (now, sent) in [
        (json!({"words": [key, "winch"]}), None),
        (json!({"words": null}), Some(json!({}))),
    ] {
        let world = world(1);
        let had = canary(json!({"words": ["anchor", key]}));
        found(&world, &there(json!([had])));
        let sent = json!([canary(sent.unwrap_or_else(|| now.clone()))]);
        put(&world, body("Breakwater", &sent));
        get(&world, &there(sent));
        let run = import(&world, &file(json!([canary(now)])));
        assert_eq!(data(&run)[0]["result"], "updated");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

#[test]
fn checks_can_be_moved_added_and_removed_around_a_secret() {
    let pass = |value: &str| webhook(json!({"X-Pass": value}));
    let kept = pass("s3cret-pass-1");
    let second = check(
        "default.webhook",
        "Beacon",
        json!({"webhookURL": "https://b.example/"}),
    );
    let none = webhook(json!({"X-Pass": null}));
    for (checks, sent) in [
        (json!([words(), kept]), None),
        (json!([kept, second]), None),
        (json!([pass("s3cret-pass-2"), second]), None),
        (json!([words()]), None),
        (
            json!([none, words()]),
            Some(json!([webhook(json!({})), words()])),
        ),
    ] {
        let sent = sent.unwrap_or_else(|| checks.clone());
        let world = world(1);
        found(&world, &there(json!([kept, words()])));
        put(&world, body("Breakwater", &sent));
        get(&world, &there(sent));
        let run = import(&world, &file(checks.clone()));
        assert_eq!(run.code(), Some(0), "{checks}: {}", refused(&run));
        assert_eq!(data(&run)[0]["result"], "updated");
        has_no_secret(&world, &[&run]);
        world.done();
    }
}

// Delete.

#[test]
fn a_deletion_says_what_may_still_use_the_guardrail() {
    let world = world(2);
    for target in ["llm", "mcp_tools"] {
        list(&world, &[with(breakwater(), "target", target.into())]);
        let run = run(&world, &["delete", "Breakwater", "--dry-run"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(said.contains("configs") && said.contains(WEB), "{said}");
        assert_eq!(
            said.contains("MCP servers"),
            target == "mcp_tools",
            "{said}"
        );
    }
    world.done();
}

#[test]
fn a_guardrail_is_deleted() {
    let world = world(2);
    list(&world, &[breakwater()]);
    world.expect(in_web(Expect::delete(path(1))), 200, json!({}));
    let run = run(&world, &["delete", "Breakwater", "--force"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

// What the service leaves out, as a real one did.

/// Only what somebody has set, and `failOnError`, which nobody has.
fn bare(deny: bool, parameters: Value) -> Value {
    let mut item = there(json!([bare_check(parameters)]));
    item["actions"] = json!({ "deny": deny });
    item
}

fn bare_check(parameters: Value) -> Value {
    json!({"id": "default.contains", "name": "No anchors", "parameters": parameters})
}

fn asked_words() -> Value {
    json!({"words": ["anchor", "winch"], "operator": "none"})
}

fn own_words() -> Value {
    json!({"words": ["anchor", "winch"], "operator": "none", "failOnError": true})
}

/// The SDK cannot read such an answer, so there is a second request for it.
fn get_twice(world: &World, item: &Value) {
    get(world, item);
    get(world, item);
}

/// The SDK reads an answer without `async`, `sequential`, `deny` and `is_enabled`, but still insists on others.
#[test]
fn what_the_sdk_cannot_read_is_read_again() {
    let mut without_parameters = bare(true, own_words());
    let check = without_parameters["checks"][0].as_object_mut().unwrap();
    check.remove("parameters");
    let mut without_organisation = bare(true, own_words());
    let fields = without_organisation.as_object_mut().unwrap();
    fields.remove("organisation_id");
    let mut with_null = bare(true, own_words());
    with_null["actions"]["async"] = Value::Null;
    let mut without_deny = bare(true, own_words());
    without_deny["actions"] = json!({});
    for (item, is_twice) in [
        (without_parameters, true),
        (without_organisation, true),
        (with_null, true),
        (without_deny, false),
    ] {
        let world = world(1);
        list(&world, &[breakwater()]);
        get(&world, &item);
        if is_twice {
            get(&world, &item);
        }
        assert_eq!(data(&run(&world, &["get", "Breakwater"])), item);
        world.done();
    }
}

#[test]
fn a_new_guardrail_without_what_nobody_set_is_shown_like_that() {
    let world = world(1);
    let file = json!({"name": "Breakwater", "checks": [bare_check(asked_words())], "actions": {"deny": true}});
    let mut body = file.clone();
    body["workspace_id"] = WEB.into();
    world.expect(in_web(Expect::post(PATH).json(body)), 200, receipt());
    get(&world, &bare(true, own_words()));
    let run = run_with(&world, &["create", "--file", "-"], &file.to_string());
    assert_eq!(data(&run), bare(true, own_words()));
    world.done();
}

#[test]
fn a_change_does_not_send_what_the_service_leaves_out() {
    let world = world(3);
    let there = bare(true, own_words());
    list(&world, &[breakwater()]);
    get(&world, &there);
    assert_eq!(data(&run(&world, &["get", "Breakwater"])), there);

    list(&world, &[breakwater()]);
    get(&world, &there);
    let checks = json!([bare_check(own_words())]);
    let body = json!({"name": "Breakwater", "checks": checks, "actions": {"deny": false}});
    put(&world, body);
    get(&world, &bare(false, own_words()));
    let change = json!([{"name": "Breakwater", "actions": {"deny": false}}]);
    assert_eq!(data(&import(&world, &change))[0]["result"], "updated");

    list(&world, &[breakwater()]);
    get(&world, &there);
    put(
        &world,
        json!({"name": "Mole", "checks": checks, "actions": {"deny": true}}),
    );
    get(&world, &with(there, "name", "Mole".into()));
    let run = run(&world, &["update", "Breakwater", "--name", "Mole"]);
    assert_eq!(data(&run)["name"], "Mole");
    world.done();
}

/// `async` is off if nobody says otherwise, and so is `deny`.
#[test]
fn off_is_what_the_service_leaves_out() {
    let world = world(2);
    let there = bare(true, own_words());
    for value in [json!(false), Value::Null] {
        list(&world, &[breakwater()]);
        get(&world, &there);
        let change = json!([{"name": "Breakwater", "actions": {"async": value}}]);
        assert_eq!(data(&import(&world, &change))[0]["result"], "unchanged");
    }
    world.done();
}

/// What the service adds to a check, and `is_enabled` that it leaves out, are no difference. Anything else is.
#[test]
fn what_the_service_adds_to_a_check_is_no_fault() {
    let mut off = bare(true, own_words());
    off["checks"][0]["is_enabled"] = false.into();
    let other = json!({"words": ["anchor"], "operator": "none", "failOnError": true});
    let one = json!({"words": ["buoy"], "operator": "all"});
    let mut now = one.clone();
    now["failOnError"] = true.into();
    for (after, code) in [(bare(true, now), 0), (bare(true, other), 1), (off, 1)] {
        let world = world(1);
        list(&world, &[breakwater()]);
        get(&world, &bare(true, own_words()));
        let mut sent = bare_check(one.clone());
        sent["is_enabled"] = true.into();
        put(
            &world,
            json!({"name": "Breakwater", "checks": [sent], "actions": {"deny": true}}),
        );
        get(&world, &after);
        let run = import(&world, &file(json!([bare_check(one.clone())])));
        let said = format!("{}{}", run.stdout_text(), run.stderr_text());
        assert_eq!(run.code(), Some(code), "{said}");
        assert_eq!(said.contains("`checks` is not"), code == 1, "{said}");
        world.done();
    }
}

/// Without the workspace, nobody knows whether it is one that the command may touch.
#[test]
fn a_raw_answer_needs_its_workspace_too() {
    for workspace in [LAB.into(), Value::Null] {
        let world = world(1);
        list(&world, &[breakwater()]);
        let mut item = with(bare(true, own_words()), "workspace_id", workspace);
        item["organisation_id"] = Value::Null;
        get_twice(&world, &item);
        let error = failure(&run(&world, &["get", "Breakwater"]), 1);
        assert!(error.contains("another workspace"), "{error}");
        world.done();
    }
}

/// Nobody set `failOnError` in the file from which the guardrail came, and the same file again changes nothing.
#[test]
fn what_the_service_added_to_a_check_need_not_be_in_the_file() {
    let world = world(2);
    let there = bare(true, own_words());
    list(&world, &[breakwater()]);
    get(&world, &there);
    let again = file(json!([bare_check(asked_words())]));
    assert_eq!(data(&import(&world, &again))[0]["result"], "unchanged");

    let mut off = own_words();
    off["failOnError"] = false.into();
    list(&world, &[breakwater()]);
    get(&world, &bare(true, off.clone()));
    let mut sent = bare_check(asked_words());
    sent["is_enabled"] = true.into();
    put(
        &world,
        json!({"name": "Breakwater", "checks": [sent], "actions": {"deny": true}}),
    );
    // It should have gone, and is still off.
    get(&world, &bare(true, off));
    let error = refused(&import(&world, &again));
    assert!(error.contains("`checks` is not"), "{error}");
    world.done();
}

/// To say that a check is enabled changes nothing, and another check is not a reason to send that.
#[test]
fn a_check_that_is_enabled_need_not_say_so() {
    let there = bare(true, own_words());
    let mut said = bare_check(own_words());
    said["is_enabled"] = true.into();
    let world = world(2);
    list(&world, &[breakwater()]);
    get(&world, &there);
    let report = data(&import(&world, &file(json!([said.clone()]))));
    assert_eq!(report[0]["result"], "unchanged");

    list(&world, &[breakwater()]);
    get(&world, &there);
    let new = webhook(json!({}));
    let checks = json!([bare_check(own_words()), new]);
    put(
        &world,
        json!({"name": "Breakwater", "checks": checks, "actions": {"deny": true}}),
    );
    get(&world, &with(there, "checks", checks));
    let report = data(&import(&world, &file(json!([said, new]))));
    assert_eq!(report[0]["result"], "updated");
    world.done();
}

/// The service may add something to the actions, but nothing that `scm` knows may be turned on without a word.
#[test]
fn a_known_action_that_comes_by_itself_is_an_error_beside_another_change() {
    let on_fail = json!({"feedback": {"value": -1, "weight": 1, "metadata": "storm"}});
    let there = bare(true, own_words());
    for before in [None, Some(false)] {
        for (name, value, code) in [
            ("soft_deny_200", json!(false), 0),
            ("soft_deny_200", json!(true), 1),
            ("sequential", json!(true), 1),
            ("async", json!(true), 1),
            ("on_success", on_fail.clone(), 1),
            ("quay_number", json!(4), 0),
        ] {
            let mut item = there.clone();
            if let Some(before) = before {
                item["actions"]["soft_deny_200"] = before.into();
            }
            let world = world(1);
            list(&world, &[breakwater()]);
            get(&world, &item);
            let mut body = body("Breakwater", &there["checks"]);
            body["actions"] = json!({"deny": true, "on_fail": on_fail});
            put(&world, body);
            item["actions"]["on_fail"] = on_fail.clone();
            item["actions"][name] = value;
            get(&world, &item);
            let change = json!([{"name": "Breakwater", "actions": {"on_fail": on_fail}}]);
            let run = import(&world, &change);
            let said = format!("{}{}", run.stdout_text(), run.stderr_text());
            assert_eq!(run.code(), Some(code), "{name}: {said}");
            assert_eq!(said.contains("`actions` is not"), code == 1, "{said}");
            world.done();
        }
    }
}

/// No rule finds a secret in a text, so such an answer is not shown.
#[test]
fn checks_or_actions_in_another_form_are_an_error_that_shows_nothing() {
    for (field, value) in [
        ("checks", json!(r#"[{"parameters":{"apiKey":"s3cret-a"}}]"#)),
        ("checks", json!({"parameters": {"apiKey": "s3cret-b"}})),
        ("actions", json!("s3cret-c")),
        ("actions", json!(["s3cret-d"])),
    ] {
        for words in ["get Breakwater", "export"] {
            let world = world(1);
            list(&world, &[breakwater()]);
            get_twice(&world, &with(bare(true, own_words()), field, value.clone()));
            let run = run(&world, &words.split(' ').collect::<Vec<_>>());
            let error = failure(&run, 1);
            assert!(
                error.contains(&format!("`{field}` is missing or not")),
                "{error}"
            );
            has_no_secret(&world, &[&run]);
            world.done();
        }
    }
}

/// A new one for MCP tools has no actions, and to say that they are off changes nothing.
#[test]
fn actions_that_are_off_are_the_same_as_none_for_mcp_tools() {
    let mut gate = listed(1, "Lock gate", "lock-gate-4", "mcp_tools");
    for actions in [None, Some(Value::Null)] {
        if let Some(actions) = actions {
            gate["actions"] = actions;
        }
        for (asked, sent) in [
            (json!({"deny": false}), None),
            (
                json!({"deny": false, "async": false, "soft_deny_200": false}),
                None,
            ),
            (
                json!({"deny": true, "async": false}),
                Some(json!({"deny": true})),
            ),
        ] {
            let world = world(1);
            list(
                &world,
                &[listed(1, "Lock gate", "lock-gate-4", "mcp_tools")],
            );
            get_twice(&world, &gate);
            if let Some(sent) = &sent {
                put(&world, json!({"name": "Lock gate", "actions": sent}));
                get_twice(&world, &with(gate.clone(), "actions", sent.clone()));
            }
            let run = import(&world, &json!([{"name": "Lock gate", "actions": asked}]));
            assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
            let result = if sent.is_some() {
                "updated"
            } else {
                "unchanged"
            };
            assert_eq!(data(&run)[0]["result"], result);
            world.done();
        }
    }
}

/// `scm` asks for a file with both, so it has to send what that says.
#[test]
fn actions_that_are_off_are_sent_if_the_service_shows_none_for_models() {
    let off = json!({"deny": false, "async": false});
    let mut unseen = bare(true, own_words());
    unseen.as_object_mut().unwrap().remove("actions");
    let world = world(1);
    list(&world, &[breakwater()]);
    get_twice(&world, &unseen);
    let checks = json!([bare_check(own_words())]);
    put(
        &world,
        json!({"name": "Breakwater", "checks": checks, "actions": off}),
    );
    get(&world, &bare(false, own_words()));
    let change = json!([{"name": "Breakwater", "checks": checks, "actions": off}]);
    assert_eq!(data(&import(&world, &change))[0]["result"], "updated");
    world.done();
}
