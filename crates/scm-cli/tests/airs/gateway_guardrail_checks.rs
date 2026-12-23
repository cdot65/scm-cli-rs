//! `scm airs gateway guardrail-checks`: what a guardrail can check.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const PATH: &str = "/ai_gw/admin/v2/utils/static-resources/schema";

fn check(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "type": "guardrail", "guardrailCategory": "basic",
        "targets": ["llm"], "supportedHooks": ["beforeRequestHook"],
        "description": [{"type": "subHeading", "text": "Looks at the tide"}],
        "parameters": {"type": "object", "required": ["pier"], "properties": {
            "pier": {"type": "string", "label": "Pier"},
        }},
    })
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn catalog(world: &World, status: u16, answer: Value) {
    let get = Expect::get(PATH).query("resource", "guardrails");
    world.expect(get, status, answer);
}

fn whole(items: &[Value]) -> Value {
    json!({"object": "list", "evals": items})
}

#[track_caller]
fn run(world: &World, words: &[&str], format: &str) -> Run {
    let args = ["airs", "gateway", "guardrail-checks"];
    let args = [&args, words, &["--output", format]].concat();
    done(world.runner(&args).run())
}

/// The names of parameters can look like secrets. What the catalog says about them is none.
#[test]
fn the_catalog_is_listed_whole() {
    let mut scan = check("harbour.scan", "Harbour scan");
    scan["parameters"]["properties"] = json!({
        "credentials": {"type": "object", "properties": {"apiKey": {"type": "string", "encrypted": true}}},
        "token": {"type": "string", "description": [{"type": "subHeading", "text": "Of the scanner"}]},
        "client_secret": {"type": "string", "default": "", "label": "Client secret"},
    });
    scan["source"] = json!({"id": "harbour", "name": "Harbour", "description": "Scans"});
    let all = [check("tide.level", "Tide level"), scan];
    let world = world(2);
    catalog(&world, 200, whole(&all));
    let list = data(&run(&world, &["list"], "json"));
    assert_eq!(list, Value::from(all.to_vec()));
    catalog(&world, 200, whole(&all));
    let table = run(&world, &["list"], "table");
    let text = table.stdout_text();
    for part in ["tide.level", "Harbour scan", "basic", "beforeRequestHook"] {
        assert!(text.contains(part), "{text}");
    }
    world.done();
}

#[test]
fn one_is_found_by_its_id_or_name() {
    let all = [
        check("tide.level", "Tide level"),
        check("harbour.scan", "Scan"),
        check("quay.scan", "Scan"),
    ];
    let world = world(4);
    for word in ["tide.level", "Tide level"] {
        catalog(&world, 200, whole(&all));
        assert_eq!(data(&run(&world, &["get", word], "json")), all[0], "{word}");
    }
    for (word, why) in [("Scan", "quay.scan"), ("slate", "there is no")] {
        catalog(&world, 200, whole(&all));
        let error = failure(&run(&world, &["get", word], "json"), 1);
        assert!(error.contains(why), "{error}");
    }
    world.done();
}

/// Nothing says that there is more, so an answer that says so is not the whole.
#[test]
fn a_catalog_that_is_cut_is_an_error() {
    for (more, why) in [
        (json!({"total": 5}), "5"),
        (json!({"has_more": true}), "more"),
    ] {
        let mut answer = whole(&[check("tide.level", "Tide level")]);
        answer
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let world = world(1);
        catalog(&world, 200, answer);
        let error = failure(&run(&world, &["list"], "json"), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

/// The catalog is on the admin plane, where many who manage guardrails have no grant.
#[test]
fn a_missing_grant_is_named() {
    // The SDK signs in again and tries once more.
    let world = world(2);
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    let get = Expect::get(PATH).query("resource", "guardrails");
    world.expect(get.times(2), 403, answer);
    let error = failure(&run(&world, &["list"], "json"), 1);
    for part in ["AB03", "tenant's root"] {
        assert!(error.contains(part), "{error}");
    }
    world.done();
}
