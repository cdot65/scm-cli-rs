//! `scm airs redteam categories`, which only lists them.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{DATA, data, failure, run, world};

fn category(id: &str, name: &str) -> Value {
    json!({
        "id": id, "display_name": name, "description": format!("About {name}"), "new_field": 7,
        "sub_categories": [
            {"id": format!("{id}_ONE"), "display_name": "One", "description": "The first", "active": false},
        ],
    })
}

fn path() -> String {
    format!("{DATA}/v1/categories")
}

#[test]
fn they_are_listed_with_what_belongs_to_them() {
    let world = world(3);
    let all = json!([category("TIDE", "Tides"), category("KELP", "Kelp")]);
    world.expect(Expect::get(path()).times(3), 200, all.clone());
    // Just what the service sent: it did not say whether one is `preselect`.
    assert_eq!(data(&run(&world, "categories list --output json")), all);
    let one = data(&run(&world, "categories list --name Kelp --output json"));
    assert_eq!(one, json!([all[1]]));
    let table = run(&world, "categories list --output table");
    let table = table.stdout_text();
    for text in ["TIDE", "Tides", "About Kelp"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn an_answer_that_is_no_list_is_an_error() {
    for answer in [json!({}), json!(null), json!({"data": []})] {
        let world = world(1);
        world.expect(Expect::get(path()), 200, answer);
        let error = failure(&run(&world, "categories list"), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

#[test]
fn there_is_only_a_list() {
    let world = world(0);
    for verb in ["get", "create", "export"] {
        let error = failure(&run(&world, &format!("categories {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
