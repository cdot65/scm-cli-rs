//! They have no ID, and `delete` names the termination nodes too.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::NOT_LIVE;
use crate::{World, data, done, failure, page, whole};

const PATH: &str = "/config/deployment/v1/bandwidth-allocations";
const COMMAND: &str = "sase deployment bandwidth-allocations";

fn allocation() -> Value {
    json!({
        "name": "us-southwest", "allocated_bandwidth": 500, "spn_name_list": ["us-sw-fig", "us-sw-oak"],
        "qos": {"enabled": true, "customized": false, "profile": "gold", "guaranteed_ratio": 12.5, "not_known": 1},
        "not_known_to_scm": {"deep": [1]},
    })
}

/// Expects `scm` to look for one. The vendor documents no way to ask for a name, so it reads all.
fn find(world: &World, there: &Value) {
    let other = json!({"name": "us-southwest-2", "allocated_bandwidth": 50});
    world.expect(whole(PATH, "200"), page(0, &[other, there.clone()], 2));
}

#[test]
fn an_allocation_has_every_everyday_command() {
    let world = done(World::new(8));
    let there = allocation();
    let all = || page(0, std::slice::from_ref(&there), 1);
    let run = |words: &str, stdin: &str| {
        world.run_with(&format!("{COMMAND} {words} --output json"), stdin)
    };

    world.expect(whole(PATH, "100"), all());
    assert_eq!(data(&run("list", "")), json!([there]));
    find(&world, &there);
    assert_eq!(data(&run("get us-southwest", "")), there);

    let new = json!({
        "name": "europe", "allocated_bandwidth": 100, "spn_name_list": ["eu-elm", "eu-ash"],
        "qos": {"enabled": true, "customized": true, "profile": "gold", "guaranteed_ratio": 7.5},
    });
    world.expect(Expect::post(PATH).json(new.clone()), new.clone());
    let created = run(
        "create --name europe --allocated-bandwidth 100 --spn-name eu-elm --spn-name eu-ash --qos-enabled true \
         --qos-customized true --qos-profile gold --qos-guaranteed-ratio 7.5",
        "",
    );
    assert_eq!(data(&created), new);

    // The path of the change has no name, so the body does.
    let mut other = there.clone();
    other["allocated_bandwidth"] = 800.into();
    find(&world, &there);
    world.expect(Expect::put(PATH).json(other.clone()), other.clone());
    let updated = run("update us-southwest --allocated-bandwidth 800", "");
    assert_eq!(data(&updated), other);

    // A file that says nothing of the nodes keeps them.
    let bare = json!({
        "name": "us-southwest", "allocated_bandwidth": 300, "spn_name_list": ["us-sw-fig", "us-sw-oak"],
    });
    find(&world, &there);
    world.expect(Expect::put(PATH).json(bare.clone()), bare.clone());
    let replaced = run("replace us-southwest --file -", "allocated_bandwidth: 300");
    assert_eq!(data(&replaced), bare);

    world.expect(whole(PATH, "200"), all());
    let file = data(&run("export", ""));
    world.expect(whole(PATH, "200"), all());
    let same = run("import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    for run in [created, updated, replaced] {
        let said = run.stderr_text();
        assert!(said.ends_with(NOT_LIVE), "{said}");
        assert!(!said.contains("termination node"), "{said}");
    }

    let error = failure(&run("update us-southwest --name other", ""), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    // A dry run finds what the SDK would refuse.
    let wrong = "{name: europe, allocated_bandwidth: 100, qos: 7}";
    let error = failure(&run("create --dry-run --file -", wrong), 1);
    assert!(error.contains("does not have the fields"), "{error}");
    find(&world, &there);
    let wrong = "{allocated_bandwidth: 100, qos: 7}";
    let error = failure(&run("replace us-southwest --dry-run --file -", wrong), 1);
    assert!(error.contains("does not have the fields"), "{error}");
    world.done();
}

#[test]
fn a_change_says_which_termination_nodes_go() {
    let world = done(World::new(2));
    find(&world, &allocation());
    let run = world.run(&format!(
        "{COMMAND} update us-southwest --spn-name us-sw-oak --spn-name us-sw-yew --dry-run"
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert!(
        said.contains("takes away the termination node `us-sw-fig`, so that sites that use it can"),
        "{said}"
    );

    find(&world, &allocation());
    let run = world.run(&format!(
        "{COMMAND} update us-southwest --spn-name us-sw-yew --dry-run"
    ));
    let said = run.stderr_text();
    assert!(
        said.contains("nodes `us-sw-fig`, `us-sw-oak`, so that sites that use them can"),
        "{said}"
    );
    world.done();
}

#[test]
fn a_deletion_names_all_termination_nodes() {
    let world = done(World::new(4));
    let there = allocation();
    let delete = format!("{COMMAND} delete us-southwest");

    find(&world, &there);
    let dry = world.run(&format!("{delete} --dry-run"));
    let said = dry.stderr_text().into_owned();
    assert_eq!(dry.code(), Some(0), "{said}");
    for text in [
        "allocation us-southwest,",
        "`us-sw-fig`, `us-sw-oak`",
        "lose their connection",
    ] {
        assert!(said.contains(text), "{text}: {said}");
    }
    // Without a terminal nobody can answer the question.
    find(&world, &there);
    let error = failure(&world.run(&delete), 1);
    assert!(error.contains("--force"), "{error}");

    find(&world, &there);
    let request = Expect::delete(PATH).query("name", "us-southwest");
    world.expect_empty(request.query("spn_name_list", "us-sw-fig,us-sw-oak"));
    let deleted = world.run(&format!("{delete} --force"));
    let said = deleted.stderr_text().into_owned();
    assert_eq!(deleted.code(), Some(0), "{said}");
    assert!(said.contains("only its termination nodes"), "{said}");
    assert!(said.ends_with(NOT_LIVE), "{said}");
    world.done();
}

/// The request needs a list of nodes, divided by commas.
#[test]
fn an_allocation_whose_nodes_cannot_be_named_is_not_deleted() {
    let world = done(World::new(10));
    let long: Vec<String> = (10..70)
        .map(|n| format!("{n}-{}", "a".repeat(40)))
        .collect();
    for (nodes, why) in [
        (json!([]), "web interface"),
        (Value::Null, "web interface"),
        (json!(["one,two"]), "comma"),
        (json!(["one\u{7}"]), "control character"),
        (json!(long), "too long"),
    ] {
        let mut there = allocation();
        there["spn_name_list"] = nodes;
        for flag in ["--dry-run", "--force"] {
            find(&world, &there);
            let error = failure(
                &world.run(&format!("{COMMAND} delete us-southwest {flag}")),
                1,
            );
            assert!(error.contains(why), "{flag}: {error}");
            assert!(error.contains("web interface"), "{flag}: {error}");
        }
    }
    world.done();
}
