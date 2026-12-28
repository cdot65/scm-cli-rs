use super::*;

const PATH: &str = "/v2/api/data-profiles";
const ID: &str = "10000007";

fn path() -> String {
    format!("{PATH}/{ID}")
}

fn rules() -> Value {
    json!([{
        "rule_type": "expression_tree",
        "expression_tree": {
            "operator_type": "or",
            "rule_item": {
                "id": id(1), "name": "badge number", "version": 3, "detection_technique": "regex",
                "match_type": "include", "occurrence_operator_type": "any", "confidence_level": "high",
            },
        },
    }])
}

fn profile() -> Value {
    json!({
        "id": ID, "name": "badges", "description": "Badges", "type": "custom", "profile_type": "advanced",
        "profile_status": "active", "version": 2, "tenant_id": "1", "is_parent_managed": false,
        "is_granular_data_profile": false, "detection_rules": rules(),
        "advance_data_patterns_rule_request": null, "tags": null, "ai_onboarding": null,
        "audit_metadata": {"created_at": 1, "updated_at": 2, "created_by": null, "updated_by": null},
    })
}

/// What a change sends of [`profile`].
fn sent() -> Value {
    json!({
        "name": "badges", "description": "Badges", "is_granular_data_profile": false, "detection_rules": rules(),
    })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// One change by the ID, which reads the list and the item, and then the item again.
#[track_caller]
fn change(before: &Value, body: Value, after: &Value, words: &str, more: &[&str]) -> Run {
    let world = World::new(1);
    world.expect(page(PATH, 0), 200, listed(std::slice::from_ref(before)));
    world.expect(Expect::get(path()), 200, before.clone());
    world.expect(Expect::put(path()).json(body), 200, after.clone());
    world.expect(Expect::get(path()), 200, after.clone());
    let run = world.run(words, more);
    world.done();
    run
}

#[test]
fn a_list_can_leave_out_the_ones_of_the_vendor() {
    let world = World::new(1);
    let mut predefined = with(profile(), "type", "predefined".into());
    predefined["id"] = "10000008".into();
    world.expect(page(PATH, 0), 200, listed(&[profile(), predefined]));
    let run = world.run("data-profiles list --type custom --output json", &[]);
    let list = data(&run);
    assert_eq!(list.as_array().map(Vec::len), Some(1));
    assert_eq!(list[0]["profile_status"], "active");
    world.done();
}

#[test]
fn a_new_profile_comes_from_a_file() {
    let world = World::new(1);
    // What the service writes is no part of the request, and nor is null.
    let mut definition = profile();
    definition["hint"] = "left".into();
    let file = world.file("profile.json", &definition.to_string());
    let body = with(sent(), "hint", "left".into());
    world.expect(Expect::post(PATH).json(body), 200, json!({"id": ID}));
    world.expect(Expect::get(path()), 200, definition);
    let run = world.run(
        "data-profiles create --output json --file",
        &[file.as_str()],
    );
    assert_eq!(data(&run)["id"], ID);
    world.done();
}

#[test]
fn an_update_sends_the_whole_profile() {
    let after = with(profile(), "description", "All badges".into());
    let body = with(sent(), "description", "All badges".into());
    let words = "data-profiles update --output json --description";
    let run = change(&profile(), body, &after, words, &["All badges", ID]);
    assert_eq!(data(&run)["description"], "All badges");
}

/// The SDK would refuse to send it.
#[test]
fn a_rule_that_nobody_knows_is_sent_as_it_came() {
    let mut before = profile();
    let mut unknown_word = rules()[0].clone();
    unknown_word["expression_tree"]["rule_item"]["detection_technique"] = "smell".into();
    let odd = json!([{"rule_type": "smell", "smell": {"strength": 4}}, unknown_word]);
    before["detection_rules"] = odd.clone();
    let after = with(before.clone(), "description", "x".into());
    let body = with(
        with(sent(), "detection_rules", odd),
        "description",
        "x".into(),
    );
    let run = change(
        &before,
        body,
        &after,
        "data-profiles update --description x",
        &[ID],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// The SDK does not know these two. They go back without what is null, and must be there after that.
#[test]
fn tags_and_onboarding_must_stay() {
    let mut before = profile();
    before["tags"] = json!({"classification": ["pab"], "geography": null});
    before["ai_onboarding"] = json!({"step": 2});
    let mut body = with(sent(), "description", "x".into());
    body["tags"] = json!({"classification": ["pab"]});
    body["ai_onboarding"] = before["ai_onboarding"].clone();
    let after = with(before.clone(), "description", "x".into());
    let words = "data-profiles update --description x";
    let run = change(&before, body.clone(), &after, words, &[ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    let lost = with(after, "ai_onboarding", Value::Null);
    let error = failure(&change(&before, body, &lost, words, &[ID]), 1);
    assert!(error.contains("`ai_onboarding`"), "{error}");
}

/// No request has it, so only the answer shows a change of it.
#[test]
fn the_profile_type_must_stay() {
    let before = profile();
    let after = with(before.clone(), "description", "x".into());
    let body = with(sent(), "description", "x".into());
    let words = "data-profiles update --description x";
    let run = change(&before, body.clone(), &after, words, &[ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    let lost = with(after, "profile_type", json!("basic"));
    let error = failure(&change(&before, body, &lost, words, &[ID]), 1);
    assert!(error.contains("`profile_type`"), "{error}");
}

/// The service writes it from the rules.
#[test]
fn the_rules_as_text_follow_the_rules() {
    let mut before = profile();
    before["advance_data_patterns_rule_request"] = json!(["(badge high any)"]);
    let mut after = with(before.clone(), "description", "x".into());
    after["advance_data_patterns_rule_request"] = json!(["(badge low any)"]);
    let body = with(sent(), "description", "x".into());
    let words = "data-profiles update --description x";
    let run = change(&before, body, &after, words, &[ID]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// The service answers it with HTTP 500.
#[test]
fn another_name_is_refused_before_anything_is_sent() {
    let world = World::new(1);
    let file = with(profile(), "name", "other".into()).to_string();
    let file = world.file("profile.json", &file);
    world.expect(Expect::get(path()), 200, profile());
    world.expect(page(PATH, 0), 200, listed(&[profile()]));
    let words = "data-profiles replace --file";
    let error = failure(&world.run(words, &[&file, "badges"]), 1);
    assert!(error.contains("name"), "{error}");
    failure(
        &world.run("data-profiles update --name other", &["badges"]),
        2,
    );
    world.done();
}

#[test]
fn a_replacement_of_a_basic_profile_is_refused() {
    let world = World::new(1);
    let basic = with(profile(), "profile_type", "basic".into());
    let file = world.file("profile.json", &sent().to_string());
    world.expect(page(PATH, 0), 200, listed(std::slice::from_ref(&basic)));
    world.expect(Expect::get(path()), 200, basic);
    let run = world.run("data-profiles replace badges --file", &[&file]);
    let error = failure(&run, 1);
    assert!(error.contains("profile type `basic`"), "{error}");
    world.done();
}

#[test]
fn a_replacement_that_does_not_say_granular_is_no_failure() {
    let world = World::new(1);
    let definition = json!({"name": "badges", "detection_rules": rules()});
    let file = world.file("profile.json", &definition.to_string());
    let after = with(profile(), "description", Value::Null);
    world.expect(page(PATH, 0), 200, listed(&[profile()]));
    world.expect(Expect::get(path()), 200, profile());
    world.expect(Expect::put(path()).json(definition), 200, after.clone());
    world.expect(Expect::get(path()), 200, after);
    let run = world.run("data-profiles replace badges --file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn what_the_service_would_refuse_is_never_sent() {
    let mut wrong_word = rules();
    wrong_word[0]["expression_tree"]["rule_item"]["detection_technique"] = "smell".into();
    let rules_and_errors = [
        (json!([]), "`detection_rules`"),
        (json!({}), "`detection_rules`"),
        (json!(["x"]), "`detection_rules.0`"),
        (json!([{"rule_type": 4}]), "`detection_rules.0"),
        (
            json!([{"rule_type": "expression_tree"}]),
            "`detection_rules.0.expression_tree`",
        ),
        (
            json!([{"rule_type": "smell"}, {"rule_type": "multi_profile", "multi_profile": {"data_profile_ids": ["x"]}}]),
            "`detection_rules.1.",
        ),
        (wrong_word, "`detection_rules.0."),
    ];
    let mut definitions: Vec<(Value, &str)> = rules_and_errors
        .into_iter()
        .map(|(rules, error)| (json!({"name": "badges", "detection_rules": rules}), error))
        .collect();
    let long = json!({"name": "x".repeat(65), "detection_rules": rules()});
    definitions.push((long, "1 to 64 characters"));
    for (definition, said) in definitions {
        let world = World::new(0);
        let file = world.file("profile.json", &definition.to_string());
        let error = failure(
            &world.run("data-profiles create --dry-run --file", &[&file]),
            1,
        );
        assert!(error.contains(said), "{said}: {error}");
        world.done();
    }
}

#[test]
fn a_profile_that_scm_cannot_change_whole_is_left_alone() {
    let others = "one of Palo Alto Networks or of a parent tenant, or deleted";
    for (item, said) in [
        (with(profile(), "type", "predefined".into()), others),
        (with(profile(), "is_parent_managed", true.into()), others),
        (with(profile(), "profile_status", "deleted".into()), others),
        // The service was seen to show a basic profile like this.
        (
            with(profile(), "detection_rules", Value::Null),
            "shows no `detection_rules`",
        ),
        (
            with(profile(), "profile_type", "basic".into()),
            "profile type `basic`",
        ),
    ] {
        let world = World::new(1);
        world.expect(page(PATH, 0), 200, listed(std::slice::from_ref(&item)));
        world.expect(Expect::get(path()), 200, item);
        let words = "data-profiles update --description x --dry-run";
        let error = failure(&world.run(words, &[ID]), 1);
        assert!(error.contains(said), "{error}");
        world.done();
    }
}

#[test]
fn an_export_can_be_imported_and_changes_nothing() {
    let world = World::new(2);
    let mut deleted = with(profile(), "profile_status", "deleted".into());
    deleted["id"] = "10000009".into();
    deleted["name"] = "old".into();
    world.expect(page(PATH, 0), 200, listed(&[profile(), deleted]));
    world.expect(Expect::get(path()).times(2), 200, profile());
    let run = world.run("data-profiles export --output json", &[]);
    let exported = data(&run);
    assert_eq!(exported.as_array().map(Vec::len), Some(1));
    let status = run.stderr_text();
    assert!(status.contains("IDs and versions"), "{status}");
    assert!(status.contains("nothing can delete"), "{status}");
    let file = world.file("profiles.json", &exported.to_string());
    world.expect(page(PATH, 0), 200, listed(&[profile()]));
    let run = world.run("data-profiles import --file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains("unchanged"));
    world.done();
}

#[test]
fn an_export_without_the_rules_stops() {
    let world = World::new(1);
    let item = with(profile(), "detection_rules", Value::Null);
    world.expect(page(PATH, 0), 200, listed(std::slice::from_ref(&item)));
    world.expect(Expect::get(path()), 200, item);
    let error = failure(&world.run("data-profiles export", &[]), 1);
    assert!(error.contains("shows no `detection_rules`"), "{error}");
    world.done();
}

#[test]
fn a_refusal_says_what_it_can_mean() {
    let world = World::new(1);
    let file = world.file("profile.json", &sent().to_string());
    world.expect(Expect::post(PATH).any_body(), 409, json!({}));
    let error = failure(&world.run("data-profiles create --file", &[&file]), 1);
    assert!(error.contains("keeps its name"), "{error}");
    world.done();

    let world = World::new(1);
    world.expect(page(PATH, 0), 200, listed(&[profile()]));
    world.expect(Expect::get(path()), 200, profile());
    world.expect(Expect::put(path()).any_body(), 500, json!({}));
    let words = "data-profiles update --description x";
    let error = failure(&world.run(words, &[ID]), 1);
    assert!(error.contains("`get` shows"), "{error}");
    world.done();
}

#[test]
fn nothing_deletes_a_profile_and_help_says_so() {
    let world = World::new(0);
    failure(&world.run("data-profiles delete", &[ID]), 2);
    for command in ["create", "import"] {
        let help = world.run(&format!("data-profiles {command} --help"), &[]);
        let text = help.stdout_text();
        let help = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(help.contains("nothing can delete"), "{help}");
        assert!(help.contains("`tags` and `ai_onboarding`"), "{help}");
    }
    world.done();
}
