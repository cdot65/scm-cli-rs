//! `scm airs gateway rate-limits`: how much a workspace may use in a minute, an hour, a day or a week. The code is
//! that of `usage-limits`, so this has only what is different.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::gateway_mcp_servers::{REEF, in_reef, uuid, world};
use super::{World, data, done, failure};

const PATH: &str = "/ai_gw/v2/policies/rate-limits";

fn pace() -> Value {
    json!({
        "id": uuid(1), "name": "Harbour pace", "type": "requests", "unit": "rpm", "value": 60, "status": "active",
        "target": "llm", "conditions": [{"key": "model", "value": ["m-1", "m-2"]}],
        "group_by": [{"key": "metadata.crew"}], "description": null, "created_by": uuid(901),
        "workspace_id": REEF, "organisation_id": uuid(900), "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z",
    })
}

fn new() -> Value {
    json!({
        "name": "Harbour pace", "type": "requests", "unit": "rpm", "value": 60, "target": "llm",
        "conditions": [{"key": "model", "value": ["m-1", "m-2"]}], "group_by": [{"key": "metadata.crew"}],
    })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn list(world: &World, items: &[Value]) {
    let page = Expect::get(PATH).query("current_page", "0");
    let page = in_reef(page.query("page_size", "100"));
    world.expect(page, 200, json!({"total": items.len(), "data": items}));
}

fn get(world: &World, item: &Value) {
    let expect = in_reef(Expect::get(format!("{PATH}/{}", uuid(1))));
    world.expect(expect, 200, item.clone());
}

fn found(world: &World, item: &Value) {
    list(world, std::slice::from_ref(item));
    get(world, item);
}

#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "rate-limits"];
    let end = ["--workspace", REEF, "--output", "json", "--debug"];
    let args = [&start[..], words, &end].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[test]
fn each_filter_goes_to_the_service() {
    let world = world(1);
    let page = Expect::get(PATH).query("current_page", "0");
    let page = in_reef(page.query("page_size", "100"));
    let page = page.query("type", "tokens").query("status", "archived");
    let page = page.query("unit", "rph").query("target", "mcp_tools");
    world.expect(page, 200, json!({"total": 1, "data": [pace()]}));
    let words = [
        "list",
        "--type",
        "tokens",
        "--status",
        "archived",
        "--unit",
        "rph",
        "--target",
        "mcp_tools",
    ];
    assert_eq!(data(&run_with(&world, &words, ""))[0]["value"], 60);
    world.done();
}

#[test]
fn a_new_limit_comes_from_a_file() {
    let world = world(1);
    let file = with(new(), "value", 60.5.into());
    let body = with(file.clone(), "workspace_id", REEF.into());
    let receipt = json!({"id": uuid(1), "object": "rate-limits"});
    world.expect(in_reef(Expect::post(PATH).json(body)), 200, receipt);
    get(&world, &with(pace(), "value", 60.5.into()));
    let words = ["create", "--file", "-"];
    let run = run_with(&world, &words, &file.to_string());
    assert_eq!(data(&run)["value"], 60.5);
    world.done();
}

/// A new rate limit takes no description, and neither does a change.
#[test]
fn a_file_that_cannot_work_is_refused_by_name() {
    let world = world(0);
    for (field, value) in [
        ("value", json!(-1)),
        ("unit", json!("rps")),
        ("type", json!("cost")),
        ("target", json!("agents")),
        ("description", json!("Boats")),
    ] {
        let file = with(new(), field, value).to_string();
        let error = failure(&run_with(&world, &["create", "--file", "-"], &file), 1);
        assert!(error.contains(field), "{field}: {error}");
    }
    world.done();
}

#[test]
fn a_change_sends_all_that_the_service_takes() {
    let world = world(1);
    found(&world, &pace());
    let body = json!({
        "name": "Harbour pace", "unit": "rph", "value": 90.5, "conditions": new()["conditions"],
    });
    let put = Expect::put(format!("{PATH}/{}", uuid(1))).json(body);
    world.expect(in_reef(put), 200, json!({}));
    get(
        &world,
        &with(with(pace(), "unit", "rph".into()), "value", 90.5.into()),
    );
    let words = ["update", "Harbour pace", "--unit", "rph", "--value", "90.5"];
    assert_eq!(data(&run_with(&world, &words, ""))["unit"], "rph");
    world.done();
}

/// No request takes one, so nothing but a look afterwards shows that it is gone.
#[test]
fn a_description_that_a_change_loses_is_an_error() {
    let world = world(1);
    let before = with(pace(), "description", "Quiet at night".into());
    found(&world, &before);
    let put = Expect::put(format!("{PATH}/{}", uuid(1))).any_body();
    world.expect(in_reef(put), 200, json!({}));
    get(&world, &with(pace(), "value", 9.into()));
    let words = ["update", "Harbour pace", "--value", "9"];
    let error = failure(&run_with(&world, &words, ""), 1);
    assert!(error.contains("`description`"), "{error}");
    world.done();
}

#[test]
fn the_target_cannot_change() {
    let world = world(1);
    found(&world, &pace());
    let file = json!({"target": "mcp_tools"}).to_string();
    let words = ["update", "Harbour pace", "--file", "-"];
    let error = failure(&run_with(&world, &words, &file), 1);
    assert!(error.contains("target"), "{error}");
    world.done();
}

/// A limit that is for a tool server may do without a target in an answer.
#[test]
fn an_answer_without_a_target_stops_nothing() {
    let world = world(1);
    let mut before = pace();
    if let Some(fields) = before.as_object_mut() {
        fields.remove("target");
    }
    found(&world, &before);
    let words = ["update", "Harbour pace", "--value", "9", "--dry-run"];
    data(&run_with(&world, &words, ""));
    world.done();
}
