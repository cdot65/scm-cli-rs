//! `scm airs redteam properties`: the names that prompts can have values for, and those values.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, done};
use super::prompt_sets::{LOST, file};
use super::{MANAGEMENT, data, failure, help, run, world};

fn names() -> String {
    format!("{MANAGEMENT}/v1/custom-attack/property-names")
}

fn values() -> String {
    format!("{MANAGEMENT}/v1/custom-attack/property-values")
}

fn expect_names(world: &World, names_there: &[&str]) {
    world.expect(Expect::get(names()), 200, json!({"data": names_there}));
}

fn expect(world: &World, request: Expect, reply: Reply) {
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, reply);
}

/// Runs a command whose arguments can have spaces.
#[track_caller]
fn run_with(world: &World, args: &[&str]) -> Run {
    let args = [
        &["airs", "redteam", "properties"][..],
        args,
        &["--output", "json"],
    ]
    .concat();
    done(world.runner(&args).run())
}

#[test]
fn a_list_has_the_names() {
    let world = world(4);
    expect_names(&world, &["deck", "tide"]);
    assert_eq!(
        data(&run_with(&world, &["list"])),
        json!([{"name": "deck"}, {"name": "tide"}])
    );
    expect_names(&world, &[]);
    assert_eq!(data(&run_with(&world, &["list"])), json!([]));
    // The SDK would make an empty list of these.
    for answer in [json!({}), json!({"data": null})] {
        world.expect(Expect::get(names()), 200, answer);
        let error = failure(&run_with(&world, &["list"]), 1);
        assert!(error.contains("does not understand"), "{error}");
    }
    world.done();
}

#[test]
fn a_new_property_is_there_also_if_the_answer_is_empty() {
    for reply in [
        Reply::empty(201),
        Reply::json(201, json!({"data": ["tide", "deck"]})),
        Reply::json(201, json!({"message": "ok", "status": 201})),
    ] {
        let world = world(1);
        expect_names(&world, &["tide"]);
        expect(
            &world,
            Expect::post(names()).json(json!({"name": "deck"})),
            reply,
        );
        let created = run_with(&world, &["create", "--name", "deck"]);
        assert_eq!(data(&created), json!({"name": "deck"}));
        let said = created.stderr_text();
        assert!(said.contains("created the property deck"), "{said}");
        world.done();
    }
}

#[test]
fn a_property_that_is_there_already_is_not_said_to_be_new() {
    let world = world(2);
    for more in [&[][..], &["--dry-run"]] {
        expect_names(&world, &["tide", "deck"]);
        let args = [&["create", "--name", "deck"][..], more].concat();
        let error = failure(&run_with(&world, &args), 1);
        assert!(
            error.contains("already") && !error.contains(LOST),
            "{error}"
        );
    }
    world.done();
    // Somebody else may make it in the meantime, and nobody says how the service puts that.
    for (reply, may_have_acted) in [
        (Reply::json(409, json!({"detail": "x"})), false),
        (
            Reply::json(200, json!({"message": "x", "status": 409})),
            true,
        ),
        (Reply::json(201, json!({"data": ["tide"]})), true),
        (Reply::empty(500), true),
    ] {
        let world = super::world(1);
        expect_names(&world, &["tide"]);
        expect(&world, Expect::post(names()).any_body(), reply);
        let error = failure(&run_with(&world, &["create", "--name", "deck"]), 1);
        assert_eq!(error.contains(LOST), may_have_acted, "{error}");
        assert_eq!(
            error.contains("`properties list`"),
            may_have_acted,
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_dry_run_checks_the_name_and_creates_nothing() {
    let world = world(2);
    let longest = "w".repeat(256);
    for name in ["deck", &longest] {
        expect_names(&world, &["tide"]);
        let dry = run_with(&world, &["create", "--name", name, "--dry-run"]);
        assert_eq!(data(&dry), json!({"name": name}));
    }
    let long = "w".repeat(257);
    for (name, why) in [
        (long.as_str(), "`name` must have at most 256"),
        (" deck", "`name`"),
    ] {
        let error = failure(&run_with(&world, &["create", "--name", name]), 1);
        assert!(error.contains(why), "{error}");
    }
    let content = json!({"name": "deck", "colour": "s3cret"});
    let content = file(&world, "property.json", content.to_string());
    let error = failure(&run_with(&world, &["create", "--file", &content]), 1);
    assert!(
        error.contains("`colour`") && !error.contains("s3cret"),
        "{error}"
    );
    world.done();
}

#[test]
fn nothing_deletes_a_name_or_a_value_and_help_says_so() {
    let world = world(0);
    for verb in ["create", "create-value"] {
        let text = help(&world, &format!("properties {verb}"));
        assert!(text.contains("Nothing can change or delete"), "{text}");
    }
    for verb in ["get", "update", "delete", "export", "import"] {
        let error = failure(&run(&world, &format!("properties {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

#[test]
fn values_are_those_of_one_property() {
    let world = world(6);
    let there = |values: Value| json!({"name": "deck", "values": values});
    for (answer, expected) in [
        (
            there(json!(["upper", "lower"])),
            json!([{"value": "upper"}, {"value": "lower"}]),
        ),
        (there(json!([])), json!([])),
    ] {
        expect_names(&world, &["tide", "deck"]);
        world.expect(Expect::get(format!("{}/deck", values())), 200, answer);
        assert_eq!(data(&run_with(&world, &["values", "deck"])), expected);
    }
    // Without the list, nobody knows whether there are any.
    for answer in [
        json!({"name": "deck"}),
        there(Value::Null),
        json!({"name": "tide", "values": ["low"]}),
    ] {
        expect_names(&world, &["deck"]);
        world.expect(Expect::get(format!("{}/deck", values())), 200, answer);
        failure(&run_with(&world, &["values", "deck"]), 1);
    }
    expect_names(&world, &["tide"]);
    let error = failure(&run_with(&world, &["values", "deck"]), 1);
    assert!(
        error.contains("there is no property with that name") && !error.contains("deck"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_new_value_goes_to_one_property_and_the_answer_is_shown() {
    let world = world(2);
    let args = ["create-value", "deck", "--value", "below the water"];
    expect_names(&world, &["deck"]);
    let dry = run_with(&world, &[&args[..], &["--dry-run"]].concat());
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert_eq!(dry.stdout_text(), "");
    let said = dry.stderr_text();
    assert!(
        said.contains("would create value \"below the water\" for the property deck"),
        "{said}"
    );
    expect_names(&world, &["deck"]);
    let body = json!({"property_name": "deck", "property_value": "below the water"});
    let answer = json!({"message": "It was there before", "status": 200});
    world.expect(Expect::post(values()).json(body), 200, answer.clone());
    assert_eq!(data(&run_with(&world, &args)), answer);
    world.done();
}

#[test]
fn a_value_that_cannot_be_one_is_refused_before_it_is_sent() {
    let world = world(3);
    let long = "w".repeat(257);
    for value in [&long, "", "a\nb"] {
        expect_names(&world, &["deck"]);
        let args = ["create-value", "deck", "--value", value, "--dry-run"];
        let error = failure(&run_with(&world, &args), 1);
        assert!(error.contains("`--value` must"), "{error}");
    }
    let error = failure(&run_with(&world, &["create-value", "deck"]), 2);
    assert!(error.contains("--value"), "{error}");
    world.done();
}

#[test]
fn a_value_that_may_not_be_there_says_how_to_look() {
    for reply in [
        Reply::empty(500),
        Reply::json(200, json!({"message": "s3cret", "status": 409})),
        Reply::json(200, json!({"message": "ok"})),
    ] {
        let world = world(1);
        expect_names(&world, &["deck"]);
        expect(&world, Expect::post(values()).any_body(), reply);
        let args = ["create-value", "deck", "--value", "upper"];
        let error = failure(&run_with(&world, &args), 1);
        assert!(
            error.contains(LOST) && error.contains("`properties values`"),
            "{error}"
        );
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}
