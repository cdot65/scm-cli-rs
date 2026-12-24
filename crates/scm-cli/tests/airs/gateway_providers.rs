//! `scm airs gateway providers`: what one workspace uses of the integrations of the AI Gateway.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/v2/providers";
const INTEGRATIONS: &str = "/ai_gw/admin/v2/integrations";
const DOCK: &str = "5e000000-0000-4000-8000-00000000000c";
const YARD: &str = "5e000000-0000-4000-8000-00000000000d";
const PIER: &str = "1a000000-0000-4000-8000-000000000001";
const MOLE: &str = "1a000000-0000-4000-8000-000000000002";
const LUMEN: &str = "a0000000-0000-4000-8000-000000000001";

const NOT_SHOWN: &str = "[redacted]";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// Every request says in which workspace it acts.
fn in_dock(expect: Expect) -> Expect {
    expect.query("workspace_id", DOCK)
}

/// As the list has it.
fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "slug": slug, "integration_id": PIER, "note": "For the cranes",
        "status": "active", "usage_limits": null, "reset_usage": null, "created_at": "2026-12-01T10:00:00Z",
        "rate_limits": [], "expires_at": null, "object": "provider",
    })
}

/// As `get` returns it.
fn whole(number: usize, name: &str, slug: &str) -> Value {
    let mut item = listed(number, name, slug);
    item["ai_provider_name"] = "lumen".into();
    item["model_config"] = json!({});
    item["key"] = "s3cret-key-1".into();
    item["masked_api_key"] = "zq*****7f".into();
    item["last_reset_at"] = Value::Null;
    item["tags"] = Value::Null;
    item
}

fn crane() -> Value {
    whole(1, "Crane", "crane")
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn list(world: &World, items: &[Value], total: usize) {
    let answer = json!({"object": "list", "total": total, "data": items});
    world.expect(in_dock(Expect::get(PATH)), 200, answer);
}

fn get(world: &World, item: &Value) {
    let id = item["id"].as_str().unwrap_or_default();
    let expect = in_dock(Expect::get(format!("{PATH}/{id}")));
    world.expect(expect, 200, item.clone());
}

/// The list and the provider, as every command on one of them reads it by its name.
fn found(world: &World, item: &Value) {
    list(world, &[listed(1, "Crane", "crane")], 1);
    get(world, item);
}

fn put(world: &World, body: Value) {
    let expect = in_dock(Expect::put(path(1)).json(body));
    world.expect(expect, 200, json!({"id": uuid(1), "slug": "crane"}));
}

fn post(world: &World, body: Value) {
    let answer = json!({"id": uuid(1), "slug": "crane", "object": "provider"});
    world.expect(in_dock(Expect::post(PATH).json(body)), 200, answer);
}

fn integration(id: &str, name: &str, slug: &str) -> Value {
    json!({
        "id": id, "name": name, "slug": slug, "owner_id": uuid(901), "status": "active",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "ai_provider_id": LUMEN,
        "organisation_id": uuid(900), "description": null, "type": "organisation", "workspace_id": null, "tags": null,
        "object": "integration",
    })
}

fn integrations(world: &World, items: &[Value]) {
    let expect = Expect::get(INTEGRATIONS)
        .query("current_page", "0")
        .query("page_size", "100");
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(expect, 200, answer);
}

fn both_integrations(world: &World) {
    integrations(
        world,
        &[
            integration(PIER, "Pier", "pier"),
            integration(MOLE, "Mole", "mole"),
        ],
    );
}

/// Runs `scm airs gateway providers <words> --workspace <DOCK>`.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    // With a trace, which must not have a secret either.
    let args = [
        "airs",
        "gateway",
        "providers",
        "--debug",
        "--output",
        "json",
    ];
    let args = [&args, words, &["--workspace", DOCK]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn update(world: &World, file: &Value) -> Run {
    let words = ["update", "Crane", "--file", "-"];
    run_with(world, &words, &file.to_string())
}

#[track_caller]
fn import(world: &World, file: &Value) -> Run {
    run_with(world, &["import", "--file", "-"], &file.to_string())
}

const NEW: [&str; 7] = [
    "create",
    "--name",
    "Crane",
    "--slug",
    "crane",
    "--integration",
    "pier",
];

fn new_body() -> Value {
    json!({
        "name": "Crane", "slug": "crane", "integration_id": PIER, "ai_provider_id": LUMEN, "workspace_id": DOCK,
    })
}

// Lists.

#[test]
fn a_list_shows_every_provider_whatever_its_status() {
    let world = world(1);
    let expired = with(listed(2, "Winch", "winch"), "status", "expired".into());
    let exhausted = with(listed(3, "Hoist", "hoist"), "status", "exhausted".into());
    list(
        &world,
        &[listed(1, "Crane", "crane"), expired, exhausted],
        3,
    );
    let shown = data(&run(&world, &["list"]));
    let of = |field: &str| -> Vec<Value> {
        let items = shown.as_array().into_iter().flatten();
        items.map(|item| item[field].clone()).collect()
    };
    assert_eq!(of("name"), ["Crane", "Winch", "Hoist"]);
    assert_eq!(of("status"), ["active", "expired", "exhausted"]);
    world.done();
}

/// The call has no pages, so nothing can ask for the others.
#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    for words in [&["list"][..], &["get", "Crane"], &["export"]] {
        let world = world(1);
        list(&world, &[listed(1, "Crane", "crane")], 3);
        let error = failure(&run(&world, words), 1);
        assert!(error.contains("(1 of 3)"), "{error}");
        assert!(error.contains("with the ID"), "{error}");
        world.done();
    }
    // The service says it without a number.
    let world = world(1);
    let answer = json!({
        "object": "list", "total": 1, "has_more": true, "data": [listed(1, "Crane", "crane")],
    });
    world.expect(in_dock(Expect::get(PATH)), 200, answer);
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("more items than it sent"), "{error}");
    world.done();
}

/// The vendor promises the total, and other lists of the gateway come without theirs. The SDK cannot read that.
#[test]
fn a_list_without_its_total_leaves_the_id() {
    let world = world(1);
    let answer = json!({"object": "list", "data": [listed(1, "Crane", "crane")]});
    world.expect(in_dock(Expect::get(PATH)), 200, answer);
    let error = failure(&run(&world, &["get", "Crane"]), 1);
    assert!(error.contains("does not understand"), "{error}");
    assert!(error.contains("with the ID"), "{error}");
    world.done();
}

/// Otherwise a workspace with a cut list could not be used at all.
#[test]
fn an_id_needs_no_list() {
    let world = world(4);
    let id = uuid(1);
    get(&world, &crane());
    assert_eq!(data(&run(&world, &["get", &id]))["name"], "Crane");

    get(&world, &crane());
    put(&world, json!({"name": "Crane", "note": "Tall"}));
    get(&world, &with(crane(), "note", "Tall".into()));
    data(&run(&world, &["update", &id, "--note", "Tall"]));

    get(&world, &crane());
    world.expect(in_dock(Expect::delete(path(1))), 200, json!({}));
    let deleted = run(&world, &["delete", &id, "--force"]);
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    world.done();
}

#[test]
fn a_slug_that_two_providers_have_is_an_error_with_both() {
    let world = world(1);
    let other = with(
        listed(2, "Old crane", "crane"),
        "integration_id",
        MOLE.into(),
    );
    list(&world, &[listed(1, "Crane", "crane"), other], 2);
    let error = failure(&run(&world, &["delete", "crane", "--force"]), 1);
    for candidate in ["Crane (ID ", "Old crane (ID ", &uuid(1), &uuid(2)] {
        assert!(error.contains(candidate), "{error}");
    }
    world.done();
}

/// The service may find an item by its ID wherever it is.
#[test]
fn a_provider_of_another_workspace_is_refused() {
    let world = world(1);
    get(&world, &with(crane(), "workspace_id", YARD.into()));
    let error = failure(&run(&world, &["delete", &uuid(1), "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    world.done();
}

/// A deletion by name has only what the list says.
#[test]
fn a_list_with_a_provider_of_another_workspace_is_refused() {
    for words in [&["list"][..], &["delete", "Crane", "--force"]] {
        let world = world(1);
        let foreign = with(listed(1, "Crane", "crane"), "workspace_id", YARD.into());
        list(&world, &[foreign], 1);
        let error = failure(&run(&world, words), 1);
        assert!(error.contains("another workspace"), "{error}");
        world.done();
    }
}

#[test]
fn an_id_that_nobody_has_is_said_although_the_list_is_cut() {
    let world = world(1);
    let expect = in_dock(Expect::get(path(9)));
    world.expect(expect, 404, json!({}));
    list(&world, &[listed(1, "Crane", "crane")], 3);
    let error = failure(&run(&world, &["get", &uuid(9)]), 1);
    assert!(error.contains("no provider with that ID"), "{error}");
    assert!(error.contains("(1 of 3)"), "{error}");
    assert!(!error.contains("works without the list"), "{error}");
    world.done();
}

#[test]
fn every_command_needs_a_workspace() {
    let world = world(0);
    for words in [&["list"][..], &["get", "Crane"], &["export"]] {
        let args = [&["airs", "gateway", "providers"], words].concat();
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("--workspace"), "{error}");
    }
    world.done();
}

// What is shown.

#[test]
fn no_credential_and_no_unknown_field_is_shown() {
    let mut item = crane();
    item["model_config"] = json!({"berth": "s3cret-model-2", "deep": [{"x": "s3cret-model-3"}]});
    item["credentials"] = json!({"user": "s3cret-user-4"});
    item["configurations"] = json!({"custom_headers": {"X-Quay": "s3cret-header-5"}});
    item["harbour"] = "s3cret-new-6".into();
    let mappings =
        json!([{"target_field": "key", "secret_reference_id": "v1", "secret_key": "quay/crane"}]);
    item["secret_mappings"] = mappings.clone();
    let world = world(3);
    let in_list = with(
        listed(1, "Crane", "crane"),
        "harbour",
        "s3cret-new-6".into(),
    );
    list(&world, &[in_list], 1);
    let list = run(&world, &["list"]);
    assert_eq!(data(&list)[0]["harbour"], NOT_SHOWN);
    found(&world, &item);
    let get = run(&world, &["get", "crane"]);
    let shown = data(&get);
    for field in [
        "key",
        "model_config",
        "credentials",
        "configurations",
        "harbour",
    ] {
        assert_eq!(shown[field], NOT_SHOWN, "{field}");
    }
    // These are none.
    assert_eq!(shown["masked_api_key"], "zq*****7f");
    assert_eq!(shown["secret_mappings"], mappings);
    assert_eq!(shown["ai_provider_name"], "lumen");
    found(&world, &item);
    let export = run(&world, &["export"]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    for run in [&list, &get, &export] {
        assert!(!run.stdout_text().contains("s3cret"));
        assert!(!run.stderr_text().contains("s3cret"));
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// Nobody knows what is in it, and one of a mapping could be the credential itself.
#[test]
fn no_unknown_part_of_a_limit_or_mapping_is_shown() {
    let rate = |unit: &str| json!({"type": "requests", "unit": unit, "value": 60, "id": "r1", "scope": "s3cret-rate-1"});
    let mut item = crane();
    item["usage_limits"] = json!({
        "type": "cost", "credit_limit": 20, "current_usage": 3, "group": {"by": "s3cret-usage-2"},
    });
    item["secret_mappings"] = json!([{
        "target_field": "key", "secret_reference_id": "v1", "secret_key": "quay/crane", "resolved": "s3cret-map-3",
    }]);
    for limits in [json!([rate("rpm")]), json!([rate("rpm"), rate("rpd")])] {
        let is_one = limits.as_array().is_some_and(|limits| limits.len() == 1);
        let item = with(item.clone(), "rate_limits", limits);
        let world = world(2);
        found(&world, &item);
        let get = run(&world, &["get", "Crane"]);
        let shown = data(&get);
        let limits = &shown["rate_limits"];
        let limit = if is_one { limits } else { &limits[1] };
        assert_eq!(limit["scope"], NOT_SHOWN);
        assert_eq!(limit["value"], 60);
        assert_eq!(limit["id"], "r1");
        assert_eq!(shown["usage_limits"]["group"], NOT_SHOWN);
        assert_eq!(shown["usage_limits"]["current_usage"], 3);
        assert_eq!(shown["secret_mappings"][0]["resolved"], NOT_SHOWN);
        assert_eq!(shown["secret_mappings"][0]["secret_key"], "quay/crane");
        found(&world, &item);
        let export = run(&world, &["export"]);
        assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
        assert!(!export.stdout_text().contains("scope"));
        assert!(!export.stdout_text().contains("group"));
        assert!(!export.stdout_text().contains(NOT_SHOWN));
        assert!(export.stderr_text().contains("does not know"));
        for run in [&get, &export] {
            assert!(!run.stdout_text().contains("s3cret"));
            assert!(!run.stderr_text().contains("s3cret"));
        }
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

/// It is a list when it is read, and one object when it is written.
#[test]
fn one_limit_is_shown_as_a_change_takes_it() {
    let limit = json!({"type": "requests", "unit": "rpm", "value": 60});
    let usage = json!({"type": "cost", "credit_limit": 20, "current_usage": 3.5});
    for (rate_limits, usage_limits, rate, budget) in [
        (json!([]), Value::Null, Value::Null, Value::Null),
        (Value::Null, json!([]), Value::Null, Value::Null),
        (json!([limit]), json!([usage]), limit.clone(), usage.clone()),
        (
            json!([limit, limit]),
            usage.clone(),
            json!([limit, limit]),
            usage.clone(),
        ),
    ] {
        let world = world(1);
        let item = with(listed(1, "Crane", "crane"), "rate_limits", rate_limits);
        list(&world, &[with(item, "usage_limits", usage_limits)], 1);
        let shown = data(&run(&world, &["list"]));
        assert_eq!(shown[0]["rate_limits"], rate);
        assert_eq!(shown[0]["usage_limits"], budget);
        world.done();
    }
}

// Create.

#[test]
fn a_provider_is_created_for_an_integration_by_its_slug_name_or_id() {
    for word in ["pier", "Pier", PIER] {
        let world = world(1);
        if word == PIER {
            let whole = integration(PIER, "Pier", "pier");
            world.expect(Expect::get(format!("{INTEGRATIONS}/{PIER}")), 200, whole);
        }
        both_integrations(&world);
        let mut body = new_body();
        body["note"] = "For the cranes".into();
        body["expires_at"] = "2027-01-31T22:00:00Z".into();
        post(&world, body);
        let made = with(crane(), "expires_at", "2027-01-31T22:00:00.000Z".into());
        get(&world, &made);
        let words = [
            "create",
            "--name",
            "Crane",
            "--slug",
            "crane",
            "--integration",
            word,
            "--note",
            "For the cranes",
            "--expires-at",
            "2027-02-01T00:00:00+02:00",
        ];
        let run = run(&world, &words);
        assert_eq!(data(&run)["id"], uuid(1));
        let message = run.stderr_text().into_owned();
        assert!(message.contains("created the provider Crane"), "{message}");
        assert!(message.contains(DOCK), "{message}");
        world.done();
    }
}

#[test]
fn an_integration_that_is_not_clear_is_refused_before_anything_is_written() {
    let two = [
        integration(PIER, "Pier", "quay"),
        integration(MOLE, "Mole", "quay"),
    ];
    for (word, why) in [
        ("quay", "2 items match"),
        ("slip", "there is no integration"),
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            integrations(&world, &two);
            let words = [&NEW[..6], &[word], more].concat();
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains("`--integration`"), "{error}");
            assert!(error.contains(why), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_dry_run_shows_the_whole_request() {
    let world = world(1);
    both_integrations(&world);
    let run = run(&world, &[&NEW[..], &["--dry-run"]].concat());
    assert_eq!(data(&run), new_body());
    assert!(run.stderr_text().contains("dry run"));
    world.done();
}

#[test]
fn a_file_creates_a_provider_with_limits() {
    let world = world(1);
    both_integrations(&world);
    let rate = json!({"type": "tokens", "unit": "rph", "value": 9000});
    let usage = json!({"type": "tokens", "credit_limit": 500, "periodic_reset": "weekly"});
    let mut body = new_body();
    body["rate_limits"] = rate.clone();
    body["usage_limits"] = usage.clone();
    post(&world, body);
    // The service adds what it counts.
    let mut has = usage.clone();
    has["current_usage"] = 0.into();
    has["next_usage_reset_at"] = "2027-01-04T00:00:00Z".into();
    let made = with(crane(), "rate_limits", json!([rate]));
    get(&world, &with(made, "usage_limits", has));
    let file = json!({
        "name": "Crane", "slug": "crane", "integration_id": PIER, "rate_limits": rate, "usage_limits": usage,
        "note": null, "expires_at": null,
    });
    // An ID is read by itself, and the list says whether another one is called like that.
    let whole = integration(PIER, "Pier", "pier");
    world.expect(Expect::get(format!("{INTEGRATIONS}/{PIER}")), 200, whole);
    let run = run_with(&world, &["create", "--file", "-"], &file.to_string());
    assert_eq!(data(&run)["rate_limits"], rate);
    world.done();
}

/// The integration says which one it is, so nobody has to.
#[test]
fn another_ai_provider_than_that_of_the_integration_is_refused() {
    let world = world(1);
    let whole = integration(PIER, "Pier", "pier");
    world.expect(Expect::get(format!("{INTEGRATIONS}/{PIER}")), 200, whole);
    both_integrations(&world);
    let file = json!({
        "name": "Crane", "slug": "crane", "integration_id": PIER, "ai_provider_id": MOLE,
    });
    let run = run_with(&world, &["create", "--file", "-"], &file.to_string());
    let error = failure(&run, 1);
    assert!(error.contains("`ai_provider_id`"), "{error}");
    world.done();
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    both_integrations(&world);
    world.expect(in_dock(Expect::post(PATH).any_body()), 500, json!({}));
    let error = failure(&run(&world, &NEW), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

// Changes.

/// Nobody says whether the service keeps what a change leaves out.
#[test]
fn a_change_sends_back_what_it_does_not_name() {
    let world = world(1);
    let mut item = crane();
    item["rate_limits"] = json!([{"type": "requests", "unit": "rpm", "value": 60, "id": "r1"}]);
    item["usage_limits"] = json!({
        "type": "cost", "credit_limit": 20.5, "periodic_reset_days": null, "periodic_reset": "monthly",
        "next_usage_reset_at": "2027-01-01T00:00:00Z", "current_usage": 3, "is_exhausted_alerts_sent": false,
    });
    item["expires_at"] = "2027-06-30T00:00:00Z".into();
    item["reset_usage"] = 4.into();
    item["tags"] = json!({"team": "quay"});
    found(&world, &item);
    put(
        &world,
        json!({
            "name": "Crane", "note": "Tall", "expires_at": "2027-06-30T00:00:00Z",
            "rate_limits": {"type": "requests", "unit": "rpm", "value": 60},
            "usage_limits": {
                "type": "cost", "credit_limit": 20.5, "periodic_reset": "monthly",
                "next_usage_reset_at": "2027-01-01T00:00:00Z",
            },
        }),
    );
    // Both go on by themselves.
    let mut after = with(item, "note", "Tall".into());
    after["usage_limits"]["current_usage"] = 4.into();
    after["usage_limits"]["next_usage_reset_at"] = "2027-02-01T00:00:00Z".into();
    get(&world, &after);
    let run = run(&world, &["update", "crane", "--note", "Tall"]);
    assert_eq!(data(&run)["note"], "Tall");
    assert!(run.stderr_text().contains("not proven"));
    world.done();
}

#[test]
fn a_part_of_a_limit_can_be_changed_or_the_limit_taken_away() {
    let rate = json!({"type": "requests", "unit": "rpm", "value": 60});
    let usage =
        json!({"type": "cost", "credit_limit": 20, "alert_threshold": 5, "periodic_reset": null});
    for (file, sent) in [
        (
            json!({"rate_limits": {"value": 90}}),
            json!({
                "rate_limits": {"type": "requests", "unit": "rpm", "value": 90},
                "usage_limits": {"type": "cost", "credit_limit": 20, "alert_threshold": 5},
            }),
        ),
        (
            json!({"rate_limits": null, "usage_limits": {"alert_threshold": null}}),
            json!({
                "rate_limits": null,
                "usage_limits": {"type": "cost", "credit_limit": 20},
            }),
        ),
    ] {
        let world = world(1);
        let item = with(crane(), "rate_limits", json!([rate]));
        found(&world, &with(item, "usage_limits", usage.clone()));
        let mut body = json!({"name": "Crane", "note": "For the cranes"});
        body["rate_limits"] = sent["rate_limits"].clone();
        body["usage_limits"] = sent["usage_limits"].clone();
        put(&world, body);
        let now = match &sent["rate_limits"] {
            Value::Null => json!([]),
            limit => json!([limit]),
        };
        let after = with(crane(), "rate_limits", now);
        get(
            &world,
            &with(after, "usage_limits", sent["usage_limits"].clone()),
        );
        let shown = data(&update(&world, &file));
        assert_eq!(shown["rate_limits"], sent["rate_limits"]);
        world.done();
    }
}

/// A new limit gets the time of its first reset from the service.
#[test]
fn a_reset_that_nobody_asked_for_is_no_difference_but_a_wrong_one_is() {
    for (reset, is_right) in [(None, true), (Some("2027-01-15T00:00:00Z"), false)] {
        let world = world(1);
        found(&world, &crane());
        let mut limits =
            json!({"type": "tokens", "credit_limit": 100, "periodic_reset": "monthly"});
        if let Some(reset) = reset {
            limits["next_usage_reset_at"] = reset.into();
        }
        put(
            &world,
            json!({"name": "Crane", "note": "For the cranes", "usage_limits": limits}),
        );
        let mut has = limits.clone();
        has["next_usage_reset_at"] = "2027-02-01T00:00:00Z".into();
        get(&world, &with(crane(), "usage_limits", has));
        let run = update(&world, &json!({"usage_limits": limits}));
        if is_right {
            data(&run);
        } else {
            let error = failure(&run, 1);
            assert!(
                error.contains("`usage_limits` is not what was asked for"),
                "{error}"
            );
        }
        world.done();
    }
}

/// The service takes only one, so any request could lose the others.
#[test]
fn a_provider_with_several_limits_is_not_changed() {
    let limit = |unit: &str| json!({"type": "requests", "unit": unit, "value": 60});
    let usage = |kind: &str| json!({"type": kind, "credit_limit": 60});
    for (field, limits) in [
        ("rate_limits", json!([limit("rpm"), limit("rpd")])),
        ("usage_limits", json!([usage("cost"), usage("tokens")])),
    ] {
        for file in [
            json!({"note": "Tall"}),
            json!({field: limits[0].clone()}),
            json!({field: null}),
        ] {
            let world = world(1);
            found(&world, &with(crane(), field, limits.clone()));
            let error = failure(&update(&world, &file), 1);
            assert!(error.contains(&format!("`{field}`")), "{error}");
            assert!(error.contains("only one"), "{error}");
            world.done();
        }
        // The same file as before changes nothing, and nobody can create one with both.
        let world = world(2);
        let item = with(crane(), field, limits.clone());
        found(&world, &item);
        let file = json!({"name": "Crane", field: limits.clone()});
        assert_eq!(data(&import(&world, &file))[0]["result"], "unchanged");
        list(&world, &[], 0);
        let file = json!({"name": "Crane", "slug": "crane", "integration_id": PIER, field: limits});
        let run = import(&world, &file);
        assert_eq!(run.code(), Some(1));
        assert!(
            run.stdout_text().contains("only one"),
            "{}",
            run.stdout_text()
        );
        world.done();
    }
}

/// A limit for each user would become one for all of them.
#[test]
fn a_limit_with_an_unknown_part_is_not_changed() {
    let rate = json!([{"type": "requests", "unit": "rpm", "value": 60, "scope": "user"}]);
    let usage = json!({"type": "cost", "credit_limit": 20, "current_usage": 3, "scope": "key"});
    for (field, limit) in [("rate_limits", rate), ("usage_limits", usage)] {
        let item = with(crane(), field, limit);
        for words in [
            &["update", "Crane"][..],
            &["update", "Crane", "--dry-run"],
            &["import"],
        ] {
            let world = world(1);
            found(&world, &item);
            let file = json!({"name": "Crane", "note": "Tall"}).to_string();
            let run = run_with(&world, &[words, &["--file", "-"]].concat(), &file);
            assert_eq!(run.code(), Some(1));
            let said = run.stdout_text().into_owned() + &run.stderr_text();
            assert!(said.contains(&format!("`{field}`")), "{said}");
            assert!(said.contains("`scope`"), "{said}");
            world.done();
        }
        // Who takes the limit away does not want to keep a part of it.
        let world = world(1);
        found(&world, &item);
        put(
            &world,
            json!({"name": "Crane", "note": "For the cranes", field: null}),
        );
        get(&world, &crane());
        assert_eq!(
            data(&update(&world, &json!({field: null})))[field],
            Value::Null
        );
        world.done();
    }
}

#[test]
fn an_empty_text_removes_the_note_and_the_expiry() {
    let world = world(1);
    let item = with(crane(), "expires_at", "2027-06-30T00:00:00Z".into());
    found(&world, &item);
    put(
        &world,
        json!({"name": "Crane", "note": "", "expires_at": null}),
    );
    get(&world, &with(crane(), "note", Value::Null));
    let words = ["update", "Crane", "--note", "", "--expires-at", ""];
    let shown = data(&run(&world, &words));
    assert_eq!(shown["note"], Value::Null);
    assert_eq!(shown["expires_at"], Value::Null);
    world.done();
}

#[test]
fn a_time_without_an_offset_is_refused() {
    let world = world(1);
    found(&world, &crane());
    let words = ["update", "Crane", "--expires-at", "2027-06-30"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`expires_at`"), "{error}");
    world.done();
}

/// It sets the counter to zero, and is no property of a provider.
#[test]
fn an_order_to_reset_the_usage_is_refused_and_never_exported() {
    for words in [&["update", "Crane"][..], &["import"]] {
        let world = world(1);
        found(&world, &crane());
        let file = json!({"name": "Crane", "note": "Tall", "reset_usage": true}).to_string();
        let words = [words, &["--file", "-"]].concat();
        let run = run_with(&world, &words, &file);
        assert_eq!(run.code(), Some(1));
        let said = run.stdout_text().into_owned() + &run.stderr_text();
        assert!(said.contains("`reset_usage`"), "{said}");
        world.done();
    }
    let world = world(1);
    found(&world, &with(crane(), "reset_usage", 4.into()));
    let export = run(&world, &["export"]);
    assert!(!export.stdout_text().contains("reset_usage"));
    world.done();
}

#[test]
fn what_only_create_can_set_is_no_change() {
    for (field, value) in [("slug", "winch"), ("integration_id", MOLE)] {
        let world = world(1);
        found(&world, &crane());
        let error = failure(&update(&world, &json!({field: value, "note": "Tall"})), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
        assert!(error.contains("only `create` can set it"), "{error}");
        world.done();
    }
}

/// No change can send the credentials, and nobody says that the service keeps them.
#[test]
fn a_change_after_which_something_else_is_gone_is_an_error() {
    let mut item = crane();
    item["model_config"] = json!({"berth": "s3cret-model-2"});
    item["credentials"] = json!({"user": "s3cret-user-4"});
    item["tags"] = json!({"team": "quay"});
    item["secret_mappings"] =
        json!([{"target_field": "key", "secret_reference_id": "v1", "secret_key": "quay/crane"}]);
    for (field, value) in [
        ("tags", Value::Null),
        ("tags", json!({"team": "dock"})),
        ("secret_mappings", json!([])),
        (
            "secret_mappings",
            json!([{"target_field": "key", "secret_reference_id": "v2", "secret_key": "quay/crane"}]),
        ),
        ("masked_api_key", "aa*****00".into()),
        ("key", "".into()),
        ("model_config", json!({})),
        ("credentials", Value::Null),
        (
            "rate_limits",
            json!([{"type": "tokens", "unit": "rpm", "value": 1}]),
        ),
        ("name", "Winch".into()),
    ] {
        let world = world(1);
        found(&world, &item);
        world.expect(in_dock(Expect::put(path(1)).any_body()), 200, json!({}));
        let after = with(item.clone(), "note", "Tall".into());
        get(&world, &with(after, field, value));
        let error = failure(&run(&world, &["update", "Crane", "--note", "Tall"]), 1);
        assert!(error.contains("the service changed"), "{error}");
        let lost = format!("`{field}` is not what it was");
        assert!(error.contains(&lost), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}

/// The status follows from the limits and the expiry, and nothing is also an empty list or object.
#[test]
fn a_change_can_come_with_another_status_and_another_form_of_nothing() {
    let world = world(1);
    let item = with(crane(), "status", "expired".into());
    found(&world, &with(item, "tags", json!({})));
    world.expect(in_dock(Expect::put(path(1)).any_body()), 200, json!({}));
    let after = with(crane(), "expires_at", "2027-06-30T00:00:00Z".into());
    get(&world, &with(after, "secret_mappings", json!([])));
    let words = ["update", "Crane", "--expires-at", "2027-06-30T00:00:00Z"];
    assert_eq!(data(&run(&world, &words))["status"], "active");
    world.done();
}

// Export and import.

#[test]
fn an_export_comes_back_unchanged() {
    let world = world(2);
    let mut item = crane();
    item["harbour"] = "s3cret-new-6".into();
    item["tags"] = json!({"team": "quay"});
    item["rate_limits"] = json!([{"type": "requests", "unit": "rpm", "value": 60}]);
    item["usage_limits"] = json!({"type": "cost", "credit_limit": 20, "current_usage": 3});
    found(&world, &item);
    let export = run(&world, &["export"]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let file = export.stdout_text().into_owned();
    assert!(!file.contains(NOT_SHOWN), "{file}");
    assert!(!export.stderr_text().contains("only after you put in"));
    assert!(export.stderr_text().contains("no credentials"));
    found(&world, &item);
    let report = data(&run_with(&world, &["import", "--file", "-"], &file));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// The file is one of another workspace, where the provider has the same name and another ID.
#[test]
fn an_import_creates_the_provider_in_the_workspace_that_is_named() {
    let world = world(2);
    let limit = json!({"type": "requests", "unit": "rpm", "value": 60});
    let mut other = with(whole(8, "Crane", "crane"), "workspace_id", YARD.into());
    other["rate_limits"] = json!([limit]);
    other["usage_limits"] = json!({"type": "cost", "credit_limit": 20, "current_usage": 3});
    let in_yard = |expect: Expect| expect.query("workspace_id", YARD);
    let answer = json!({"object": "list", "total": 1, "data": [other]});
    world.expect(in_yard(Expect::get(PATH)), 200, answer);
    let whole_one = in_yard(Expect::get(path(8)));
    world.expect(whole_one, 200, other);
    let args = [
        "airs",
        "gateway",
        "providers",
        "export",
        "--workspace",
        YARD,
    ];
    let args = [&args[..], &["--output", "json"]].concat();
    let file = done(world.runner(&args).run());
    assert_eq!(file.code(), Some(0), "{}", file.stderr_text());

    list(&world, &[], 0);
    let whole = integration(PIER, "Pier", "pier");
    world.expect(Expect::get(format!("{INTEGRATIONS}/{PIER}")), 200, whole);
    both_integrations(&world);
    let mut body = new_body();
    body["note"] = "For the cranes".into();
    body["rate_limits"] = limit.clone();
    body["usage_limits"] = json!({"type": "cost", "credit_limit": 20});
    post(&world, body);
    let made = with(crane(), "rate_limits", json!([limit]));
    let usage = json!({"type": "cost", "credit_limit": 20, "current_usage": 0});
    get(&world, &with(made, "usage_limits", usage));
    let words = ["import", "--file", "-"];
    let run = run_with(&world, &words, &file.stdout_text());
    assert_eq!(data(&run)[0]["result"], "created");
    assert!(run.stderr_text().contains(DOCK), "{}", run.stderr_text());
    world.done();
}

// Delete.

#[test]
fn a_deletion_names_the_workspace_and_warns() {
    let world = world(1);
    list(&world, &[listed(1, "Crane", "crane")], 1);
    let dry = run(&world, &["delete", "crane", "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    for word in ["configs", "slug", DOCK] {
        assert!(dry.stderr_text().contains(word), "{}", dry.stderr_text());
    }
    world.done();
}

/// The service gives one code for a missing grant and for an integration that the workspace may not use.
#[test]
fn a_refused_provider_names_the_access_to_the_integration() {
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    let access = "integrations set-workspaces";
    let world = world(2);
    both_integrations(&world);
    world.expect(in_dock(Expect::post(PATH).any_body()), 403, answer.clone());
    let error = failure(&run(&world, &NEW), 1);
    for part in [
        "HTTP 403",
        "AB03",
        "a grant",
        "integrations list-workspaces",
        access,
        "--enable",
    ] {
        assert!(error.contains(part), "{part}: {error}");
    }
    assert_eq!(error.matches("AB03").count(), 1, "{error}");

    found(&world, &crane());
    world.expect(in_dock(Expect::put(path(1)).any_body()), 403, answer);
    let error = failure(&run(&world, &["update", "Crane", "--note", "Tall"]), 1);
    assert!(error.contains("AB03") && !error.contains(access), "{error}");
    world.done();
}

/// The service leaves out what nobody set, and the SDK insists on it. So there is a second request.
#[test]
fn a_provider_without_what_nobody_set_is_read_too() {
    let mut item = crane();
    let own = [
        "note",
        "usage_limits",
        "rate_limits",
        "expires_at",
        "last_reset_at",
        "tags",
    ];
    for name in own.into_iter().chain(["key", "model_config"]) {
        item.as_object_mut().unwrap().remove(name);
    }
    let world = world(2);
    both_integrations(&world);
    post(&world, new_body());
    get(&world, &item);
    get(&world, &item);
    assert_eq!(data(&run(&world, &NEW))["name"], "Crane");

    found(&world, &item);
    get(&world, &item);
    put(&world, json!({"name": "Crane", "note": "Tall"}));
    let after = with(item, "note", "Tall".into());
    get(&world, &after);
    get(&world, &after);
    let run = run(&world, &["update", "Crane", "--note", "Tall"]);
    assert_eq!(data(&run)["note"], "Tall");
    world.done();
}
