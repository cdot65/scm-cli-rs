use super::*;

const PATH: &str = "/v2/api/endpoint-policies";
const ID: &str = "000000000000000000000007";

fn path() -> String {
    format!("{PATH}/{ID}")
}

fn definition() -> Value {
    json!({
        "name": "no sticks", "type": "endpoint_peripheral_control", "severity": "high", "enabled": false,
        "scope": {"users": {"any": true}, "peripherals": {"usbs": {"any": true}}},
        "response": {"action": "block"}, "priority": 3,
    })
}

/// As the service would send it, with null for what is not set.
fn policy() -> Value {
    let mut item = definition();
    item["id"] = ID.into();
    item["description"] = Value::Null;
    item["classifiers"] = Value::Null;
    item["scope"]["users"]["in"] = Value::Null;
    item["audit_metadata"] = json!({"created_at": 1, "updated_at": 2});
    item
}

#[test]
fn a_list_can_show_only_the_enabled_ones() {
    let world = World::new(2);
    let request = page(PATH, 0).query("enabled", "false");
    world.expect(request, 200, listed(&[policy()]));
    let run = world.run("endpoint-policies list --enabled false --output table", &[]);
    let table = run.stdout_text();
    for shown in [
        "no sticks",
        "endpoint_peripheral_control",
        "high",
        "block",
        ID,
    ] {
        assert!(table.contains(shown), "{table}");
    }
    world.expect(page(PATH, 0), 200, listed(&[]));
    let run = world.run("endpoint-policies list --output json", &[]);
    assert_eq!(data(&run), json!([]));
    world.done();
}

#[test]
fn a_new_policy_comes_from_a_file_and_does_not_ask() {
    let world = World::new(1);
    let file = world.file("policy.json", &definition().to_string());
    world.expect(Expect::post(PATH).json(definition()), 200, policy());
    world.expect(Expect::get(path()), 200, policy());
    let run = world.run("endpoint-policies create --output json --file", &[&file]);
    assert_eq!(data(&run)["id"], ID);
    let run = world.run("endpoint-policies create", &["--name", "x"]);
    failure(&run, 2);
    world.done();
}

/// The service would take a policy that does not say for whom it is or what it does.
#[test]
fn what_nobody_can_mean_is_never_sent() {
    let long = "x".repeat(65);
    for (field, value) in [
        ("scope", json!({})),
        ("scope", json!({"users": null})),
        (
            "scope",
            json!({"users": {"in": {"ids": [], "groups": []}}, "peripherals": {}}),
        ),
        ("response", json!({"notification": []})),
        ("response", json!({"action": null})),
        ("scope", Value::Null),
        ("enabled", Value::Null),
        ("severity", json!("worst")),
        ("type", json!("odd")),
        ("name", json!(long)),
    ] {
        let world = World::new(0);
        let mut definition = definition();
        definition[field] = value;
        let file = world.file("policy.json", &definition.to_string());
        let words = "endpoint-policies create --dry-run --file";
        let error = failure(&world.run(words, &[&file]), 1);
        assert!(error.contains(&format!("`{field}`")), "{error}");
        world.done();
    }
}

#[test]
fn an_update_is_a_patch_and_leaves_the_place_in_the_order() {
    let world = World::new(1);
    let mut body = definition();
    body["enabled"] = true.into();
    body.as_object_mut().unwrap().remove("priority");
    let mut after = policy();
    after["enabled"] = true.into();
    world.expect(page(PATH, 0), 200, listed(&[policy()]));
    world.expect(Expect::get(path()), 200, policy());
    let request = Expect::patch(path()).header("content-type", "application/merge-patch+json");
    world.expect(request.json(body), 200, after.clone());
    world.expect(Expect::get(path()), 200, after);
    let words = "endpoint-policies update --enabled true --force --output json";
    let run = world.run(words, &["no sticks"]);
    assert_eq!(data(&run)["enabled"], true);
    let status = run.stderr_text();
    assert!(status.contains("goes from disabled to enabled"), "{status}");
    world.done();
}

/// A merge patch keeps what it does not name.
#[test]
fn a_replacement_takes_away_what_its_file_lacks() {
    let world = World::new(1);
    let mut before = policy();
    before["description"] = "Old".into();
    before["response"]["notification"] = json!(["a"]);
    let mut body = definition();
    body.as_object_mut().unwrap().remove("priority");
    let file = world.file("policy.json", &body.to_string());
    body["description"] = Value::Null;
    body["response"]["notification"] = Value::Null;
    world.expect(Expect::get(path()), 200, before);
    world.expect(Expect::patch(path()).json(body), 200, policy());
    world.expect(Expect::get(path()), 200, policy());
    let words = "endpoint-policies replace --force --file";
    let run = world.run(words, &[&file, ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn another_place_in_the_order_is_refused() {
    let world = World::new(1);
    let mut definition = definition();
    definition["priority"] = 1.into();
    let file = world.file("policy.json", &definition.to_string());
    world.expect(Expect::get(path()), 200, policy());
    let words = "endpoint-policies replace --force --file";
    let error = failure(&world.run(words, &[&file, ID]), 1);
    assert!(error.contains("`priority`"), "{error}");
    world.done();
}

#[test]
fn changes_and_deletions_ask() {
    let world = World::new(3);
    let file = world.file(
        "policy.json",
        &definition().to_string().replace("high", "low"),
    );
    world.expect(Expect::get(path()).times(3), 200, policy());
    for words in [
        vec!["update", "--severity", "low", ID],
        vec!["replace", "--file", &file, ID],
        vec!["delete", ID],
    ] {
        let error = failure(&world.run("endpoint-policies", &words), 1);
        assert!(error.contains("--force"), "{error}");
    }
    world.done();
}

/// Without its items or its total, a page may hide something.
#[test]
fn a_page_that_lacks_something_is_an_error() {
    for (answer, said) in [
        (
            json!({"content": [policy()]}),
            "whether the list is complete",
        ),
        (json!({"total_elements": 0}), "does not understand"),
    ] {
        let world = World::new(1);
        world.expect(page(PATH, 0), 200, answer);
        let error = failure(&world.run("endpoint-policies list", &[]), 1);
        assert!(error.contains(said), "{error}");
        world.done();
    }
}

#[test]
fn a_deletion_can_be_forced_and_there_is_no_export() {
    let world = World::new(2);
    world.expect(page(PATH, 0), 200, listed(&[policy()]));
    world.reply(Expect::delete(path()), Reply::empty(204));
    let run = world.run("endpoint-policies delete --force", &["no sticks"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    for verb in ["export", "import"] {
        failure(&world.run("endpoint-policies", &[verb]), 2);
    }
    world.done();
}
