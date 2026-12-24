//! `scm airs gateway usage-limits`: budgets of a workspace. What used them up is in the module beside this one, and
//! `gateway_rate_limits` has only what is different there.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::gateway_mcp_servers::{REEF, in_reef, uuid, world};
use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/v2/policies/usage-limits";
const SHOAL: &str = "5e000000-0000-4000-8000-00000000000f";

pub(crate) fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// With what a real answer has beside the documents: `created_by`, and null for most of what is not set.
pub(crate) fn budget() -> Value {
    json!({
        "id": uuid(1), "name": "Ferry budget", "type": "cost", "status": "active", "credit_limit": 12.5,
        "alert_threshold": 10, "periodic_reset": "monthly", "periodic_reset_days": null,
        "next_usage_reset_at": "2099-01-01T00:00:00.000Z", "last_reset_at": null, "description": null,
        "conditions": [{"key": "metadata.team", "value": ["ferries"]}],
        "group_by": [{"key": "api_key"}], "value_key_usage_map": {"metadata.team:ada@example.com": {"current_usage": 3}},
        "workspace_id": REEF, "organisation_id": uuid(900), "created_by": uuid(901),
        "created_at": "2026-12-01T10:00:00.000Z", "last_updated_at": "2026-12-01T10:00:00.000Z",
    })
}

/// What a change sends of it.
fn sent() -> Value {
    json!({
        "name": "Ferry budget", "credit_limit": 12.5, "alert_threshold": 10, "periodic_reset": "monthly",
        "next_usage_reset_at": "2099-01-01T00:00:00Z",
        "conditions": [{"key": "metadata.team", "value": "ferries"}],
    })
}

/// The file of a new one that is like it.
fn new() -> Value {
    json!({
        "name": "Ferry budget", "type": "cost", "credit_limit": 12.5, "alert_threshold": 10,
        "periodic_reset": "monthly", "conditions": [{"key": "metadata.team", "value": "ferries"}],
        "group_by": [{"key": "api_key"}],
    })
}

fn with(mut item: Value, changes: Value) -> Value {
    for (field, value) in changes.as_object().into_iter().flatten() {
        item[field] = value.clone();
    }
    item
}

fn without(mut item: Value, field: &str) -> Value {
    if let Some(fields) = item.as_object_mut() {
        fields.remove(field);
    }
    item
}

fn page(number: &str) -> Expect {
    let page = Expect::get(PATH).query("current_page", number);
    in_reef(page.query("page_size", "100"))
}

fn list(world: &World, items: &[Value]) {
    world.expect(page("0"), 200, json!({"total": items.len(), "data": items}));
}

/// The search by name that comes before each command on the limit.
pub(crate) fn searched(world: &World) {
    list(world, &[budget()]);
}

fn get(world: &World, item: &Value) {
    let id = item["id"].as_str().unwrap_or_default();
    let expect = in_reef(Expect::get(format!("{PATH}/{id}")));
    world.expect(expect, 200, item.clone());
}

fn found(world: &World, item: &Value) {
    list(world, std::slice::from_ref(item));
    get(world, item);
}

fn put(world: &World, body: Value) {
    world.expect(in_reef(Expect::put(path(1)).json(body)), 200, json!({}));
}

fn post(world: &World, body: Value) {
    let body = with(body, json!({"workspace_id": REEF}));
    let receipt = json!({"id": uuid(1), "object": "usage-limits"});
    world.expect(in_reef(Expect::post(PATH).json(body)), 200, receipt);
}

/// Runs `scm airs gateway usage-limits <words> --workspace <REEF>` with a trace.
#[track_caller]
pub(crate) fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "usage-limits"];
    let end = ["--workspace", REEF, "--output", "json", "--debug"];
    let args = [&start[..], words, &end].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
pub(crate) fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn create(world: &World, file: &Value, more: &[&str]) -> Run {
    let words = [&["create", "--file", "-"], more].concat();
    run_with(world, &words, &file.to_string())
}

#[track_caller]
fn update(world: &World, file: &Value, more: &[&str]) -> Run {
    let words = [&["update", "Ferry budget", "--file", "-"], more].concat();
    run_with(world, &words, &file.to_string())
}

#[track_caller]
fn says(run: &Run, parts: &[&str]) {
    let text = run.stderr_text();
    for part in parts {
        assert!(text.contains(part), "{part}: {text}");
    }
}

// Lists and what is shown.

/// A real tenant left totals out that the vendor documents.
#[test]
fn the_list_has_pages_filters_and_needs_no_total() {
    let world = world(2);
    let query = |number| {
        page(number)
            .query("type", "cost")
            .query("status", "archived")
    };
    world.expect(query("0"), 200, json!({"data": [budget()]}));
    world.expect(query("1"), 200, json!({"data": []}));
    let words = ["list", "--type", "cost", "--status", "archived"];
    let shown = data(&run(&world, &words));
    assert_eq!(shown[0]["credit_limit"], 12.5);
    world.expect(page("0"), 200, json!({"total": 2, "data": [budget()]}));
    world.expect(page("1"), 200, json!({"total": 2, "data": []}));
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("1 of 2"), "{error}");
    world.done();
}

/// The map of usage names whoever used something, and nobody asked for that here.
#[test]
fn neither_who_used_it_nor_an_unknown_field_is_shown() {
    let world = world(1);
    let unknown = json!({
        "harbour": "s3cret-tide-4", "group_by": [{"key": "api_key", "berth": "s3cret-tide-9"}],
    });
    found(&world, &with(budget(), unknown));
    let run = run(&world, &["get", "Ferry budget"]);
    let shown = data(&run);
    assert_eq!(shown["harbour"], "[redacted]");
    assert_eq!(shown["next_usage_reset_at"], "2099-01-01T00:00:00Z");
    let group = json!([{"key": "api_key", "berth": "[redacted]"}]);
    assert_eq!(shown["group_by"], group);
    for text in [run.stdout_text(), run.stderr_text(), traced(&world).into()] {
        assert!(!text.contains("s3cret"), "{text}");
        assert!(!text.contains("ada@example.com"), "{text}");
    }
    world.done();
}

#[test]
fn every_command_needs_a_workspace() {
    let world = world(0);
    for words in [
        &["list"][..],
        &["get", "x"],
        &["create", "--file", "-"],
        &["update", "x", "--credit-limit", "2"],
        &["delete", "x"],
        &["export"],
        &["import", "--file", "-"],
        &["list-entities", "x"],
        &["reset-entity", "x", "--entity", "y"],
    ] {
        let args = [&["airs", "gateway", "usage-limits"], words].concat();
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("--workspace"), "{error}");
    }
    world.done();
}

/// The service needs no name, and nobody says that one is unique.
#[test]
fn a_limit_without_a_name_or_with_a_shared_one_needs_its_id() {
    let world = world(3);
    let other = with(budget(), json!({"id": uuid(2)}));
    list(&world, &[budget(), other]);
    let error = failure(&run(&world, &["delete", "Ferry budget", "--force"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    let nameless = with(budget(), json!({"name": null}));
    get(&world, &nameless);
    list(&world, std::slice::from_ref(&nameless));
    let dry = run(&world, &["delete", &uuid(1), "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    says(&dry, &[&uuid(1)]);
    get(&world, &nameless);
    list(&world, std::slice::from_ref(&nameless));
    put(&world, sent());
    get(&world, &budget());
    data(&run(
        &world,
        &["update", &uuid(1), "--name", "Ferry budget"],
    ));
    world.done();
}

/// The service may find an item by its ID wherever it is.
#[test]
fn a_limit_of_another_workspace_is_never_touched() {
    let foreign = with(budget(), json!({"workspace_id": SHOAL}));
    let world = world(2);
    get(&world, &foreign);
    let error = failure(&run(&world, &["delete", &uuid(1), "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    list(&world, &[foreign]);
    let error = failure(&run(&world, &["delete", "Ferry budget", "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    world.done();
}

// A new one.

#[test]
fn a_new_limit_comes_from_a_file_and_names_its_workspace() {
    let world = world(1);
    let dry = create(&world, &new(), &["--dry-run"]);
    assert_eq!(data(&dry)["credit_limit"], 12.5);
    assert!(!dry.stderr_text().contains("everything"));
    post(&world, new());
    get(&world, &budget());
    assert_eq!(data(&create(&world, &new(), &[]))["id"], uuid(1));
    world.done();
}

/// Nobody may limit a whole workspace without knowing it.
#[test]
fn a_dry_run_says_that_a_limit_is_for_everybody() {
    let world = world(0);
    for (conditions, is_for_all) in [
        (json!([{"key": "api_key", "value": "*"}]), true),
        (json!([{"key": "workspace_id", "value": [REEF]}]), true),
        (
            json!([{"key": "api_key", "value": "*", "excludes": uuid(7)}]),
            false,
        ),
        (
            json!([{"key": "api_key", "value": "*"}, {"key": "model", "value": "m-1"}]),
            false,
        ),
        // Nothing is excluded.
        (
            json!([{"key": "api_key", "value": "*", "excludes": []}]),
            true,
        ),
        (
            json!([{"key": "api_key", "value": "*", "excludes": ""}]),
            true,
        ),
        (
            json!([{"key": "api_key", "value": "*", "excludes": [""]}]),
            true,
        ),
        // Another workspace, and one that nobody can tell.
        (
            json!([{"key": "workspace_id", "value": [SHOAL, "harbour"]}]),
            false,
        ),
    ] {
        let file = with(new(), json!({"conditions": conditions}));
        let dry = create(&world, &file, &["--dry-run"]);
        data(&dry);
        let text = dry.stderr_text();
        assert_eq!(
            text.contains("everything in the workspace"),
            is_for_all,
            "{conditions}: {text}"
        );
    }
    world.done();
}

/// It may be this workspace, another one or none.
#[test]
fn a_dry_run_says_that_a_workspace_without_its_uuid_is_unknown() {
    let world = world(0);
    let conditions = json!([{"key": "workspace_id", "value": "harbour"}]);
    let file = with(new(), json!({"conditions": conditions}));
    let dry = create(&world, &file, &["--dry-run"]);
    data(&dry);
    says(&dry, &["`workspace_id` that is no UUID", "cannot tell"]);
    world.done();
}

#[test]
fn a_threshold_that_warns_of_nothing_and_a_limit_of_zero_are_named() {
    let world = world(0);
    for (changes, part) in [
        (json!({"alert_threshold": 12.5}), "`alert_threshold`"),
        (json!({"alert_threshold": 13}), "`alert_threshold`"),
        (
            json!({"credit_limit": 0, "alert_threshold": null}),
            "`credit_limit` is 0",
        ),
    ] {
        let dry = create(&world, &with(new(), changes), &["--dry-run"]);
        data(&dry);
        says(&dry, &[part]);
    }
    world.done();
}

/// Whatever the service would refuse, or what would limit nothing, is found before anything is sent.
#[test]
fn a_file_that_cannot_work_is_refused_by_name() {
    let world = world(0);
    let of_key = |value: &str| json!({"conditions": [{"key": "api_key", "value": value}]});
    for (changes, parts) in [
        (json!({"credit_limit": -1}), &["`credit_limit`"][..]),
        (json!({"alert_threshold": -0.5}), &["`alert_threshold`"]),
        (
            json!({"credit_limit": 9_007_199_254_740_993_u64}),
            &["`credit_limit`", "15 digits"],
        ),
        (json!({"credit_limit": "12"}), &["credit_limit", "number"]),
        (json!({"conditions": []}), &["conditions"]),
        (json!({"group_by": []}), &["group_by"]),
        (
            json!({"description": "Boats"}),
            &["`description`", "`update`"],
        ),
        (
            json!({"periodic_reset": null, "periodic_reset_days": 9}),
            &["`periodic_reset_days`", "`update`"],
        ),
        (
            json!({"reset_usage_for_value": "x"}),
            &["`reset_usage_for_value`", "`reset-entity`"],
        ),
        (
            json!({"next_usage_reset_at": "2098-01-01T00:00:00Z"}),
            &["`next_usage_reset_at`"],
        ),
        (
            json!({"conditions": [{"key": "workspace_id", "value": SHOAL}]}),
            &["`workspace_id`", "another workspace"],
        ),
        (of_key("s3cret-tide-7"), &["`api_key`", "ID of a key"]),
    ] {
        let error = failure(&create(&world, &with(new(), changes), &[]), 1);
        for part in parts {
            assert!(error.contains(part), "{part}: {error}");
        }
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}

// Changes.

/// Nobody knows whether a PUT keeps what is left out.
#[test]
fn a_change_sends_all_that_the_service_takes() {
    let world = world(1);
    found(&world, &budget());
    put(&world, with(sent(), json!({"credit_limit": 20.25})));
    // The service moves the time on by itself.
    let after = json!({"credit_limit": 20.25, "next_usage_reset_at": "2099-02-01T00:00:00Z"});
    get(&world, &with(budget(), after));
    let words = ["update", "Ferry budget", "--credit-limit", "20.25"];
    assert_eq!(data(&run(&world, &words))["credit_limit"], 20.25);
    world.done();
}

/// What `budget` has as null, and an exclusion.
#[test]
fn a_change_sends_the_description_the_days_and_the_exclusions_too() {
    let conditions =
        |excludes: Value| json!([{"key": "model", "value": "*", "excludes": excludes}]);
    let rest = json!({
        "description": "Boats", "periodic_reset": null, "periodic_reset_days": 9,
        "conditions": conditions(json!(["m-1"])),
    });
    let before = with(budget(), rest.clone());
    let world = world(2);
    found(&world, &before);
    let body = without(with(sent(), rest), "periodic_reset");
    let body = with(body, json!({"conditions": conditions("m-1".into())}));
    put(&world, with(body.clone(), json!({"credit_limit": 20})));
    get(&world, &with(before.clone(), json!({"credit_limit": 20})));
    let words = ["update", "Ferry budget", "--credit-limit", "20"];
    data(&run(&world, &words));
    // Another number of days is another period.
    found(&world, &before);
    let days = json!({"periodic_reset_days": 12});
    put(
        &world,
        without(with(body, days.clone()), "next_usage_reset_at"),
    );
    get(&world, &with(before, days));
    let words = ["update", "Ferry budget", "--periodic-reset-days", "12"];
    data(&run(&world, &words));
    world.done();
}

/// Only conditions that somebody gives are checked.
#[test]
fn a_condition_that_was_there_already_stops_no_other_change() {
    let world = world(1);
    let conditions = json!([{"key": "workspace_id", "value": SHOAL}]);
    let old = json!({ "conditions": conditions });
    let new = json!({"conditions": conditions, "credit_limit": 20});
    found(&world, &with(budget(), old));
    put(&world, with(sent(), new.clone()));
    get(&world, &with(budget(), new));
    let words = ["update", "Ferry budget", "--credit-limit", "20"];
    let run = run(&world, &words);
    data(&run);
    assert!(!run.stderr_text().contains("everything in the workspace"));
    world.done();
}

/// The service has moved on since the file was written.
#[test]
fn a_time_of_the_next_reset_that_has_passed_stops_no_change() {
    let world = world(1);
    found(&world, &budget());
    put(&world, with(sent(), json!({"credit_limit": 20})));
    get(&world, &with(budget(), json!({"credit_limit": 20})));
    let file = json!({"credit_limit": 20, "next_usage_reset_at": "2020-01-01T00:00:00Z"});
    data(&update(&world, &file, &[]));
    world.done();
}

#[test]
fn the_same_number_in_another_form_is_no_change() {
    let world = world(3);
    let whole = with(budget(), json!({"credit_limit": 15.0}));
    for words in [
        ["--credit-limit", "15.0"],
        ["--credit-limit", "15"],
        ["--alert-threshold", "10.00"],
    ] {
        found(&world, &whole);
        let run = run(&world, &[&["update", "Ferry budget"], &words[..]].concat());
        data(&run);
        says(&run, &["nothing"]);
    }
    world.done();
}

#[test]
fn a_flag_takes_only_a_plain_decimal_number() {
    let world = world(0);
    for text in [
        "NaN",
        "inf",
        "1e3",
        "+1",
        ".5",
        "5.",
        "1,5",
        "0x1",
        "",
        " 1",
        "0.1234567890123456",
        "9007199254740993",
    ] {
        let words = ["update", "x", "--credit-limit", text];
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("`--credit-limit <NUMBER>`"), "{error}");
        assert!(error.contains("such as 12.5"), "{error}");
        assert!(text.len() < 4 || !error.contains(text), "{error}");
    }
    world.done();
}

#[test]
fn a_negative_number_is_refused_by_the_name_of_its_field() {
    let world = world(1);
    found(&world, &budget());
    let words = ["update", "Ferry budget", "--credit-limit", "-2"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`credit_limit`"), "{error}");
    world.done();
}

/// The one way to say how often takes the place of the other, and the service finds the next time itself.
#[test]
fn another_period_takes_the_place_of_the_one_before() {
    let world = world(2);
    found(&world, &budget());
    let period = json!({"periodic_reset": null, "periodic_reset_days": 9});
    let body = without(with(sent(), period.clone()), "next_usage_reset_at");
    put(&world, body);
    let after = json!({"next_usage_reset_at": "2098-01-01T00:00:00Z"});
    get(&world, &with(with(budget(), period), after));
    let words = ["update", "Ferry budget", "--periodic-reset-days", "9"];
    let changed = run(&world, &words);
    assert_eq!(data(&changed)["periodic_reset"], Value::Null);
    says(&changed, &["still counts with another period"]);
    let both = ["--periodic-reset", "weekly", "--periodic-reset-days", "9"];
    let words = [&["update", "Ferry budget"], &both[..]].concat();
    failure(&run(&world, &words), 2);
    found(&world, &budget());
    let words = ["update", "Ferry budget", "--periodic-reset-days", "366"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("periodic_reset_days"), "{error}");
    world.done();
}

#[test]
fn null_in_a_file_takes_something_away() {
    let world = world(1);
    found(&world, &budget());
    let none = json!({"alert_threshold": null, "periodic_reset": null});
    put(
        &world,
        without(with(sent(), none.clone()), "next_usage_reset_at"),
    );
    let after = with(none.clone(), json!({"next_usage_reset_at": null}));
    get(&world, &with(budget(), after));
    data(&update(&world, &none, &[]));
    world.done();
}

/// Whoever has used more than the new limit is most likely stopped at once.
#[test]
fn a_change_says_whom_it_stops_and_what_it_ends() {
    let world = world(3);
    found(&world, &budget());
    let words = ["update", "Ferry budget", "--credit-limit", "11"];
    let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
    data(&dry);
    says(&dry, &["used more", "nothing changed"]);
    found(&world, &budget());
    let words = ["update", "Ferry budget", "--credit-limit", "30"];
    let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
    assert!(!dry.stderr_text().contains("used more"));
    found(&world, &budget());
    let file = json!({"conditions": [{"key": "api_key", "value": "*"}]});
    let dry = update(&world, &file, &["--dry-run"]);
    data(&dry);
    says(&dry, &["everything in the workspace"]);
    world.done();
}

/// Left out, the service might keep them or lose them, so what is there afterwards counts.
#[test]
fn a_part_of_a_condition_that_no_request_takes_stops_no_other_change() {
    let conditions = json!([{"key": "metadata.team", "value": "ferries", "berth": "north"}]);
    let before = with(budget(), json!({"conditions": conditions}));
    let after = with(before.clone(), json!({"credit_limit": 20}));
    let body = with(without(sent(), "conditions"), json!({"credit_limit": 20}));
    let words = ["update", "Ferry budget", "--credit-limit", "20"];
    let world = world(2);
    found(&world, &before);
    put(&world, body.clone());
    get(&world, &after);
    let run = run(&world, &words);
    assert_eq!(data(&run)["conditions"][0]["berth"], "[redacted]");
    says(&run, &["`conditions`", "cannot send"]);
    found(&world, &before);
    put(&world, body);
    let lost = json!([{"key": "metadata.team", "value": "ferries"}]);
    get(&world, &with(after, json!({"conditions": lost})));
    let error = failure(&self::run(&world, &words), 1);
    assert!(error.contains("`conditions`"), "{error}");
    world.done();
}

#[test]
fn a_field_that_got_lost_is_an_error() {
    let world = world(1);
    found(&world, &budget());
    put(&world, with(sent(), json!({"credit_limit": 20})));
    let after = json!({"credit_limit": 20, "periodic_reset": null});
    get(&world, &with(budget(), after));
    let words = ["update", "Ferry budget", "--credit-limit", "20"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`periodic_reset`"), "{error}");
    world.done();
}

#[test]
fn what_only_a_new_limit_takes_cannot_change() {
    for (field, value) in [
        ("type", json!("tokens")),
        ("group_by", json!([{"key": "model"}])),
    ] {
        let world = world(1);
        found(&world, &budget());
        let error = failure(&update(&world, &json!({ field: value }), &[]), 1);
        assert!(error.contains(field), "{error}");
        world.done();
    }
}

#[test]
fn a_deletion_says_what_is_no_longer_limited() {
    let world = world(4);
    searched(&world);
    let dry = run(&world, &["delete", "Ferry budget", "--dry-run"]);
    says(&dry, &["no longer", "nothing changed"]);
    searched(&world);
    let error = failure(&run(&world, &["delete", "Ferry budget"]), 1);
    assert!(error.contains("--force"), "{error}");
    searched(&world);
    world.expect(in_reef(Expect::delete(path(1))), 200, json!({}));
    let run = run(&world, &["delete", "Ferry budget", "--force"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

// Files.

#[test]
fn an_export_comes_back_unchanged_and_makes_a_new_one_elsewhere() {
    let world = world(3);
    found(&world, &budget());
    let export = run(&world, &["export"]);
    says(&export, &["no `description` for a new limit"]);
    let file = data(&export);
    for field in ["workspace_id", "next_usage_reset_at", "last_reset_at"] {
        assert!(file[0].get(field).is_none(), "{field}: {file}");
    }
    let words = ["import", "--file", "-"];
    found(&world, &budget());
    let same = data(&run_with(&world, &words, &file.to_string()));
    assert_eq!(same[0]["result"], "unchanged");
    list(&world, &[]);
    post(&world, new());
    get(&world, &budget());
    let new = data(&run_with(&world, &words, &file.to_string()));
    assert_eq!(new[0]["result"], "created");
    world.done();
}

#[test]
fn a_missing_grant_is_explained() {
    let world = world(2);
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    // The SDK signs in again and tries once more.
    world.expect(page("0").times(2), 403, answer);
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("lacks a grant"), "{error}");
    world.done();
}

/// The name of a field that the SDK knows is no secret, and any other name could be one.
#[test]
fn an_answer_that_cannot_be_read_names_the_field() {
    let world = world(2);
    let counts = json!({"metadata.team:ada@example.com": {"current_usage": "s3cret-count"}});
    for (change, place) in [
        (
            json!({"credit_limit": "s3cret-limit"}),
            "`data.0.credit_limit`",
        ),
        (
            json!({"value_key_usage_map": counts}),
            "`data.0.value_key_usage_map.*.current_usage`",
        ),
    ] {
        list(&world, &[with(budget(), change)]);
        let run = run(&world, &["list"]);
        let error = failure(&run, 1);
        assert!(
            error.contains(&format!("{place} is missing or not what scm expects")),
            "{error}"
        );
        assert!(
            !error.contains("ada") && !error.contains("s3cret"),
            "{error}"
        );
        // It only read.
        assert!(!error.contains("may already have acted"), "{error}");
    }
    world.done();
}

/// Only a change can have been made.
#[test]
fn only_a_lost_answer_to_a_change_may_have_acted() {
    let world = world(2);
    world.expect(page("0"), 200, json!("s3cret"));
    let error = failure(&run(&world, &["list"]), 1);
    assert!(!error.contains("may already have acted"), "{error}");

    found(&world, &budget());
    world.expect(
        in_reef(Expect::put(path(1)).any_body()),
        200,
        json!("s3cret"),
    );
    let words = ["update", "Ferry budget", "--name", "Ferry"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}
