use super::*;

const PATH: &str = "/v2/api/data-patterns";

fn path(number: usize) -> String {
    format!("{PATH}/{}", id(number))
}

fn pattern(number: usize) -> Value {
    json!({
        "id": id(number), "name": "badge number", "description": "Badges", "type": "custom", "status": "active",
        "version": 3, "tenant_id": "1", "is_parent_managed": false, "license_type": null, "tags": null,
        "detection_config": {"technique": "regex", "supported_confidence_levels": ["high", "low"]},
        "matching_rules": {
            "regexes": [{"regex": "B-[0-9]{6}", "weight": 1}], "delimiter": null, "proximity_distance": 200,
            "proximity_keywords": ["badge"], "metadata_criteria": null,
        },
        "audit_metadata": {"created_at": 1, "updated_at": 2, "created_by": null, "updated_by": null},
    })
}

fn predefined(number: usize) -> Value {
    let mut item = pattern(number);
    item["type"] = "predefined".into();
    item["name"] = "card number".into();
    item
}

#[test]
fn an_id_is_one_request_and_no_list() {
    let world = World::new(1);
    world.expect(Expect::get(path(7)), 200, pattern(7));
    let run = world.run("data-patterns get --output json", &[&id(7)]);
    assert_eq!(data(&run)["name"], "badge number");
    world.done();
}

#[test]
fn a_list_can_leave_out_the_ones_of_the_vendor() {
    let world = World::new(2);
    let all = listed(&[pattern(1), predefined(2)]);
    world.expect(page(PATH, 0).times(2), 200, all);
    let run = world.run("data-patterns list --type custom --output json", &[]);
    assert_eq!(data(&run).as_array().map(Vec::len), Some(1));
    let run = world.run("data-patterns list --output table", &[]);
    let table = run.stdout_text();
    assert!(table.contains("card number") && table.contains("regex"));
    world.done();
}

#[test]
fn a_new_pattern_needs_no_definition_file() {
    let world = World::new(1);
    let regexes = world.file("regexes.txt", "\u{feff}B-[0-9]{6}\n\nC, [a-z]+\n");
    let body = json!({
        "name": "badge number", "type": "custom",
        "detection_config": {"technique": "regex", "supported_confidence_levels": ["high"]},
        "matching_rules": {
            "regexes": [{"regex": "B-[0-9]{6}", "weight": 1}, {"regex": "C, [a-z]+", "weight": 1}],
        },
    });
    // The service adds a level, which is no failure.
    let mut made = pattern(7);
    made["matching_rules"] = body["matching_rules"].clone();
    world.expect(
        Expect::post(PATH).json(body),
        200,
        json!({"id": id(7), "name": "badge number"}),
    );
    world.expect(Expect::get(path(7)), 200, made);
    let words = "data-patterns create --confidence-level high --output json --regexes-file";
    let run = world.run(words, &[&regexes, "--name", "badge number"]);
    assert_eq!(data(&run)["status"], "active");
    world.done();
}

#[test]
fn a_level_that_the_service_drops_is_a_failure() {
    let world = World::new(1);
    let mut made = pattern(7);
    made["detection_config"]["supported_confidence_levels"] = json!(["low"]);
    made["matching_rules"] = Value::Null;
    made["description"] = Value::Null;
    world.expect(Expect::post(PATH).any_body(), 200, made.clone());
    world.expect(Expect::get(path(7)), 200, made);
    let words = "data-patterns create --confidence-level high --name";
    let error = failure(&world.run(words, &["badge number"]), 1);
    assert!(error.contains("`detection_config`"), "{error}");
    world.done();
}

/// The service adds levels by itself, and `scm` the technique, so nobody has to name them.
#[test]
fn a_replacement_needs_neither_levels_nor_a_technique() {
    let world = World::new(1);
    let mut definition = pattern(7);
    definition["detection_config"] = Value::Null;
    definition["matching_rules"] = json!({"regexes": [{"regex": "C-[0-9]{6}", "weight": 1}]});
    let file = world.file("pattern.json", &definition.to_string());
    let mut after = pattern(7);
    after["matching_rules"] = definition["matching_rules"].clone();
    after["matching_rules"]["proximity_distance"] = 200.into();
    after["tags"] = json!({"classification": ["pab", "endpoint"]});
    world.expect(Expect::get(path(7)), 200, pattern(7));
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let run = world.run("data-patterns replace --file", &[&file, &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The service always has both levels.
#[test]
fn a_level_that_the_service_keeps_is_no_failure() {
    let world = World::new(1);
    world.expect(Expect::get(path(7)).times(2), 200, pattern(7));
    world.expect(Expect::put(path(7)).any_body(), 200, pattern(7));
    let words = "data-patterns update --confidence-level high";
    let run = world.run(words, &[&id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The service adds only `high` and `low`.
#[test]
fn another_level_that_stays_is_a_failure() {
    let world = World::new(1);
    let mut item = pattern(7);
    item["detection_config"]["supported_confidence_levels"] = json!(["high", "low", "medium"]);
    world.expect(Expect::get(path(7)).times(2), 200, item.clone());
    world.expect(Expect::put(path(7)).any_body(), 200, item);
    let words = "data-patterns update --confidence-level high";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("`detection_config`"), "{error}");
    world.done();
}

/// The PATCH of the service ignores a change of the rules and still answers with success.
#[test]
fn an_update_sends_the_whole_pattern() {
    let world = World::new(1);
    let mut after = pattern(7);
    after["matching_rules"]["proximity_distance"] = 50.into();
    world.expect(Expect::get(path(7)), 200, pattern(7));
    let body = json!({
        "description": "Badges", "name": "badge number", "type": "custom",
        "detection_config": {"technique": "regex", "supported_confidence_levels": ["high", "low"]},
        "matching_rules": {
            "regexes": [{"regex": "B-[0-9]{6}", "weight": 1}], "proximity_distance": 50,
            "proximity_keywords": ["badge"],
        },
    });
    world.expect(Expect::put(path(7)).json(body), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let words = "data-patterns update --output json --proximity-distance";
    let run = world.run(words, &["50", &id(7)]);
    assert_eq!(data(&run)["matching_rules"]["proximity_distance"], 50);
    world.done();
}

#[test]
fn a_field_that_a_change_loses_is_a_failure() {
    let world = World::new(1);
    let mut after = pattern(7);
    after["description"] = "All badges".into();
    after["matching_rules"]["proximity_keywords"] = Value::Null;
    world.expect(Expect::get(path(7)), 200, pattern(7));
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let words = "data-patterns update --description";
    let error = failure(&world.run(words, &["All badges", &id(7)]), 1);
    assert!(error.contains("`matching_rules`"), "{error}");
    world.done();
}

/// The service writes null for what is not set, and refuses it in a whole pattern.
#[test]
fn a_replacement_sends_no_null_and_keeps_what_scm_does_not_know() {
    let world = World::new(1);
    let mut item = pattern(7);
    item["hint"] = "left".into();
    let file = world.file("pattern.json", &item.to_string());
    world.expect(Expect::get(path(7)), 200, item.clone());
    let body = json!({
        "name": "badge number", "description": "Badges", "type": "custom", "hint": "left",
        "detection_config": {"technique": "regex", "supported_confidence_levels": ["high", "low"]},
        "matching_rules": {
            "regexes": [{"regex": "B-[0-9]{6}", "weight": 1}], "proximity_distance": 200,
            "proximity_keywords": ["badge"],
        },
    });
    world.expect(Expect::put(path(7)).json(body), 200, item.clone());
    world.expect(Expect::get(path(7)), 200, item);
    let run = world.run("data-patterns replace --file", &[&file, &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn what_the_service_would_refuse_is_never_sent() {
    let long = "x".repeat(65);
    for (more, said) in [
        (
            ["--name", "badge", "--proximity-distance", "1"],
            "from 2 to 1000",
        ),
        (
            ["--name", &long, "--description", "x"],
            "1 to 64 characters",
        ),
        (
            ["--name", "badge", "--confidence-level", "sure"],
            "supported_confidence_levels",
        ),
    ] {
        let world = World::new(0);
        let error = failure(&world.run("data-patterns create --dry-run", &more), 1);
        assert!(error.contains(said), "{error}");
        world.done();
    }
}

/// Neither a dry run nor `--force` gets around it.
#[test]
fn a_pattern_of_somebody_else_is_never_changed() {
    let mut inherited = pattern(7);
    inherited["is_parent_managed"] = true.into();
    let mut unknown = pattern(7);
    unknown["type"] = "shared".into();
    let mut missing = pattern(7);
    missing["type"] = Value::Null;
    for item in [predefined(7), inherited, unknown, missing] {
        for words in [
            "data-patterns update --description x",
            "data-patterns update --description x --dry-run",
            "data-patterns delete --force",
            "data-patterns delete --dry-run",
        ] {
            let world = World::new(1);
            world.expect(Expect::get(path(7)), 200, item.clone());
            let error = failure(&world.run(words, &[&id(7)]), 1);
            assert!(
                error.contains("one of Palo Alto Networks or of a parent tenant"),
                "{error}"
            );
            world.done();
        }
    }
}

#[test]
fn an_export_has_only_the_patterns_of_the_tenant() {
    let world = World::new(1);
    world.expect(
        page(PATH, 0),
        200,
        listed(&[pattern(1), predefined(2), predefined(3)]),
    );
    let run = world.run("data-patterns export --output json", &[]);
    assert_eq!(data(&run)[0]["name"], "badge number");
    let status = run.stderr_text();
    assert!(status.contains("left out 2 data patterns"), "{status}");
    assert!(status.contains("a classifier of one tenant"), "{status}");
    world.done();
}

#[test]
fn a_deletion_asks_and_says_what_scm_cannot_know() {
    let world = World::new(2);
    world.expect(Expect::get(path(7)).times(2), 200, pattern(7));
    let error = failure(&world.run("data-patterns delete", &[&id(7)]), 1);
    assert!(error.contains("--force"), "{error}");
    let run = world.run("data-patterns delete --dry-run", &[&id(7)]);
    let status = run.stderr_text();
    assert!(
        status.contains("would archive the data pattern"),
        "{status}"
    );
    assert!(
        status.contains("which a data profile may still use"),
        "{status}"
    );
    world.done();
}

#[test]
fn an_archived_pattern_is_not_touched_and_a_new_one_can_have_its_name() {
    let mut old = pattern(7);
    old["status"] = "deleted".into();
    for words in [
        "data-patterns delete --force",
        "data-patterns update --description x",
    ] {
        let world = World::new(1);
        world.expect(Expect::get(path(7)), 200, old.clone());
        let error = failure(&world.run(words, &[&id(7)]), 1);
        assert!(error.contains("is marked as deleted"), "{error}");
        world.done();
    }

    let world = World::new(2);
    world.expect(page(PATH, 0), 200, listed(&[old, pattern(8)]));
    world.reply(Expect::delete(path(8)), Reply::empty(204));
    let run = world.run("data-patterns delete --force", &["badge number"]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("archived the data pattern"), "{status}");
    world.done();
}

#[test]
fn a_refusal_says_what_it_can_mean() {
    // The SDK signs in once more, in case the token was too old.
    let world = World::new(2);
    world.expect(page(PATH, 0).times(2), 403, json!({}));
    let error = failure(&world.run("data-patterns list", &[]), 1);
    assert!(
        error.contains("Enterprise DLP may not be licensed"),
        "{error}"
    );
    world.done();
}
