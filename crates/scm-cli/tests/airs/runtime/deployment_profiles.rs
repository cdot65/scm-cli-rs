//! `scm airs runtime deployment-profiles`, which only shows them.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const PATH: &str = "/aisec/v1/mgmt/deploymentprofiles";
/// Nothing in its name or its form says that it is a secret.
const CODE: &str = "D1234567";

fn profile(name: &str, code: &str) -> Value {
    json!({
        "dp_name": name, "auth_code": code, "tsg_id": "1234567890", "status": "activated",
        "expiration_date": "2027-12-01", "ave_text_records": 5, "new_field": "kept",
    })
}

fn listed(items: &[Value]) -> Value {
    json!({"deployment_profiles": items, "status": "success"})
}

/// Only `apps`: a request to the endpoint `sase` would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime deployment-profiles <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let args: Vec<&str> = "airs runtime deployment-profiles"
        .split(' ')
        .chain(words.split(' '))
        .collect();
    done(world.runner(&args).run())
}

#[test]
fn they_are_listed_and_found_by_name_in_no_workspace() {
    let world = world(3);
    let all = [profile("prod", CODE), profile("test", "D7654321")];
    world.expect(Expect::get(PATH).times(3), 200, listed(&all));
    let hidden = |name| profile(name, "[redacted]");
    let shown = data(&run(&world, "list --output json"));
    assert_eq!(shown, json!([hidden("prod"), hidden("test")]));
    assert_eq!(data(&run(&world, "get test --output json")), hidden("test"));
    let table = run(&world, "list --output table");
    let table = table.stdout_text();
    for text in ["prod", "test", "activated", "2027-12-01"] {
        assert!(table.contains(text), "{table}");
    }
    let requests = world.fixture.requests();
    let lists: Vec<_> = requests.iter().filter(|r| r.path() == PATH).collect();
    assert_eq!(lists.len(), 3);
    for request in lists {
        let headers = request.header_names();
        assert!(!headers.iter().any(|name| name == "x-workspace-id"));
        assert!(request.query_names().is_empty());
    }
    world.done();
}

#[test]
fn the_service_applies_the_filter() {
    let world = world(1);
    let list = Expect::get(PATH).query("unactivated", "true");
    world.expect(list, 200, listed(&[]));
    assert_eq!(
        data(&run(&world, "list --unactivated --output json")),
        json!([])
    );
    world.done();
}

/// It also stands in other fields here, where only knowing it can hide it.
#[test]
fn an_auth_code_is_never_shown() {
    let world = world(6);
    let named = format!("prod-{CODE}");
    let mut first = profile(&named, CODE);
    first["note"] = json!([format!("made with {CODE}")]);
    let all = [first, profile(&named, "D7654321"), profile("test", CODE)];
    world.expect(Expect::get(PATH).times(5), 200, listed(&all));
    let mut runs = vec![
        run(&world, "list --output json --debug"),
        run(&world, "list --output table --debug"),
        run(&world, "get test --output pretty --debug"),
        run(&world, &format!("get {named} --debug")),
        // Whether it finds something would tell whether the guess was right.
        run(
            &world,
            &format!("list --search {CODE} --output json --debug"),
        ),
    ];
    assert_eq!(data(&runs[4]), json!([]));
    let refused = json!({"error": {"message": format!("{CODE} is not valid")}, "auth_code": CODE});
    world.expect(Expect::get(PATH), 400, refused);
    runs.push(run(&world, "list --debug"));
    let codes: Vec<_> = runs.iter().map(Run::code).collect();
    assert_eq!(codes, [0, 0, 0, 1, 0, 1].map(Some));
    for run in &runs {
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(!text.contains(CODE) && !text.contains("D7654321"), "{text}");
        }
    }
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    let traces: Vec<_> = fs::read_dir(traces).unwrap().collect();
    assert_eq!(traces.len(), runs.len());
    for trace in traces {
        let trace = fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(trace.contains(PATH), "{trace}");
        assert!(
            !trace.contains(CODE) && !trace.contains("D7654321"),
            "{trace}"
        );
    }
    world.done();
}

/// They have no ID, so nobody can say which one is meant.
#[test]
fn two_with_one_name_are_both_listed_and_ambiguous() {
    let world = world(2);
    let mut other = profile("prod", CODE);
    other["status"] = "expired".into();
    let all = [profile("prod", CODE), other, profile("test", CODE)];
    world.expect(Expect::get(PATH).times(2), 200, listed(&all));
    let shown = data(&run(&world, "list --name prod --output json"));
    let states: Vec<_> = shown
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["status"])
        .collect();
    assert_eq!(states, ["activated", "expired"]);
    let error = failure(&run(&world, "get prod"), 1);
    assert!(
        error.contains("2 deployment profiles have that name"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_answer_without_a_list_is_an_error() {
    for answer in [
        json!({}),
        json!({"status": "success"}),
        json!({"status": "success", "deployment_profiles": null}),
    ] {
        let world = world(2);
        world.expect(Expect::get(PATH).times(2), 200, answer);
        for words in ["list --output json", "get prod"] {
            let error = failure(&run(&world, words), 1);
            assert!(error.contains("does not understand"), "{error}");
        }
        world.done();
    }
}
