use super::*;

const PATH: &str = "/v2/api/data-filtering-profiles";

fn path(number: usize) -> String {
    format!("{PATH}/{}", id(number))
}

/// As the service sends it, with its own words for the direction and the severity.
fn profile(number: usize) -> Value {
    json!({
        "id": id(number), "name": "branch uploads", "description": "Uploads", "type": "custom", "version": 4,
        "tenant_id": "1", "is_parent_managed": false, "data_profile_id": 11_000_001, "direction": "c2s",
        "log_severity": "low", "scan_type": "include", "file_based": true, "non_file_based": false,
        "file_type": ["pdf"], "exclusions": null, "criteria_details": null, "exception_rules": null,
        "rule1": {"action": "alert", "response_page": null, "show_rsp_page": null}, "rule2": null,
        "is_end_user_coaching_enabled": null, "euc_template_id": null, "is_granular_profile": false,
        "audit_metadata": {"created_at": 1, "updated_at": 2, "created_by": null, "updated_by": null},
    })
}

/// What a change without any difference would send.
fn sent() -> Value {
    json!({
        "description": "Uploads", "data_profile_id": 11_000_001, "direction": "UPLOAD", "log_severity": "LOW",
        "scan_type": "include", "file_based": true, "non_file_based": false, "file_type": ["pdf"],
        "rule1": {"action": "alert"}, "is_granular_profile": false,
    })
}

#[test]
fn the_words_of_the_service_are_shown_as_a_change_takes_them() {
    let world = World::new(2);
    let mut others = [profile(1), profile(2), profile(3)];
    others[1]["direction"] = "s2c".into();
    others[1]["log_severity"] = "informational".into();
    others[2]["direction"] = "both".into();
    others[2]["log_severity"] = "odd".into();
    others[2]["type"] = "predefined".into();
    world.expect(page(PATH, 0), 200, listed(&others));
    let run = world.run("filtering-profiles list --output json", &[]);
    let shown = data(&run);
    let words = |at: usize| {
        (
            shown[at]["direction"].clone(),
            shown[at]["log_severity"].clone(),
        )
    };
    assert_eq!(words(0), ("UPLOAD".into(), "LOW".into()));
    assert_eq!(words(1), ("DOWNLOAD".into(), "INFORMATIONAL".into()));
    assert_eq!(words(2), ("BOTH".into(), "odd".into()));

    world.expect(Expect::get(path(7)), 200, profile(7));
    let run = world.run("filtering-profiles get --output json", &[&id(7)]);
    assert_eq!(data(&run)["direction"], "UPLOAD");
    world.done();
}

#[test]
fn a_list_can_be_filtered_by_type() {
    let world = World::new(1);
    let mut vendors = profile(2);
    vendors["type"] = "predefined".into();
    world.expect(page(PATH, 0), 200, listed(&[profile(1), vendors]));
    let words = "filtering-profiles list --type custom --output json";
    assert_eq!(
        data(&world.run(words, &[])).as_array().map(Vec::len),
        Some(1)
    );
    world.done();
}

#[test]
fn an_update_sends_the_whole_profile_in_the_words_of_the_service() {
    let world = World::new(1);
    let mut body = sent();
    body["description"] = "All uploads".into();
    body["direction"] = "c2s".into();
    let mut after = profile(7);
    after["description"] = "All uploads".into();
    after["version"] = 5.into();
    world.expect(Expect::get(path(7)), 200, profile(7));
    world.expect(Expect::put(path(7)).json(body), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let words = "filtering-profiles update --force --output json --description";
    let shown = data(&world.run(words, &["All uploads", &id(7)]));
    assert_eq!(shown["direction"], "UPLOAD");
    assert_eq!(shown["description"], "All uploads");
    world.done();
}

#[test]
fn a_replacement_without_exclusions_takes_the_one_of_the_service() {
    let world = World::new(1);
    let mut before = profile(7);
    before["exclusions"] = Value::Null;
    let mut file = before.clone();
    file.as_object_mut().unwrap().remove("exclusions");
    file["description"] = "x".into();
    file["direction"] = "UPLOAD".into();
    file["log_severity"] = "LOW".into();
    let file = world.file("profile.json", &file.to_string());
    let mut after = before.clone();
    after["description"] = "x".into();
    after["exclusions"] = json!({
        "app_exclusion_list": [{"app_id": "DLP App Exclusion", "type": "application-filter"}],
        "exclusion_list": {"application": ["DLP App Exclusion Filter"]},
    });
    world.expect(Expect::get(path(7)), 200, before);
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let run = world.run(
        "filtering-profiles replace --force --file",
        &[&file, &id(7)],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// An exclusion that somebody made is still missed.
#[test]
fn an_exclusion_that_got_lost_is_a_failure() {
    let world = World::new(1);
    let mut before = profile(7);
    before["exclusions"] = json!({"exclusion_list": {"application": ["mine"]}});
    let mut after = before.clone();
    after["description"] = "x".into();
    after["exclusions"] = json!({"exclusion_list": {"application": ["DLP App Exclusion Filter"]}});
    world.expect(Expect::get(path(7)), 200, before);
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let words = "filtering-profiles update --force --description x";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("`exclusions`"), "{error}");
    world.done();
}

#[test]
fn the_exclusion_that_the_service_adds_is_no_failure() {
    let nothing = json!({"app_exclusion_list": [], "exclusion_list": {}, "url_exclusion_list": []});
    let other = json!({"exclusion_list": {"application": ["mine"]}});
    for (had, filters) in [
        (nothing, json!(["DLP App Exclusion Filter"])),
        (Value::Null, json!(["DLP App Exclusion Filter"])),
        (other, json!(["mine", "DLP App Exclusion Filter"])),
    ] {
        let world = World::new(1);
        let mut before = profile(7);
        before["exclusions"] = had;
        before["direction"] = "both".into();
        let mut after = before.clone();
        after["description"] = "x".into();
        after["exclusions"] = json!({
            "app_exclusion_list": [{"app_id": "DLP App Exclusion", "type": "application-filter"}],
            "exclusion_list": {"application": filters},
        });
        world.expect(Expect::get(path(7)), 200, before);
        world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
        world.expect(Expect::get(path(7)), 200, after);
        let words = "filtering-profiles update --force --description x";
        let run = world.run(words, &[&id(7)]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_replacement_can_take_a_field_away_but_not_give_another_name() {
    let world = World::new(2);
    let mut definition = profile(7);
    definition["direction"] = "DOWNLOAD".into();
    definition["log_severity"] = "LOW".into();
    let left_out = definition
        .as_object_mut()
        .and_then(|item| item.remove("file_type"));
    assert!(left_out.is_some());
    let file = world.file("profile.json", &definition.to_string());
    let mut body = sent();
    body["direction"] = "s2c".into();
    body.as_object_mut().map(|body| body.remove("file_type"));
    let mut after = profile(7);
    after["direction"] = "s2c".into();
    after["file_type"] = Value::Null;
    world.expect(Expect::get(path(7)), 200, profile(7));
    world.expect(Expect::put(path(7)).json(body), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let run = world.run(
        "filtering-profiles replace --force --file",
        &[&file, &id(7)],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    definition["name"] = "another".into();
    let file = world.file("profile.json", &definition.to_string());
    world.expect(Expect::get(path(7)), 200, profile(7));
    let words = "filtering-profiles replace --force --file";
    let error = failure(&world.run(words, &[&file, &id(7)]), 1);
    assert!(error.contains("name"), "{error}");
    world.done();
}

#[test]
fn a_direction_that_scm_does_not_know_stops_a_change() {
    let world = World::new(1);
    let mut odd = profile(7);
    odd["direction"] = "sideways".into();
    world.expect(Expect::get(path(7)), 200, odd);
    let words = "filtering-profiles update --force --description x";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("`direction`"), "{error}");
    world.done();
}

#[test]
fn a_field_that_a_change_loses_is_a_failure() {
    let world = World::new(1);
    let mut after = profile(7);
    after["description"] = "x".into();
    after["rule1"] = Value::Null;
    world.expect(Expect::get(path(7)), 200, profile(7));
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(Expect::get(path(7)), 200, after);
    let words = "filtering-profiles update --force --description x";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("`rule1`"), "{error}");
    world.done();
}

#[test]
fn a_change_asks_and_a_dry_run_does_not() {
    let world = World::new(3);
    world.expect(Expect::get(path(7)).times(3), 200, profile(7));
    let words = "filtering-profiles update --description x";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("--force"), "{error}");
    let file = world.file("profile.json", &sent().to_string().replace("Uploads", "x"));
    let words = "filtering-profiles replace --file";
    let error = failure(&world.run(words, &[&file, &id(7)]), 1);
    assert!(error.contains("--force"), "{error}");
    let words = "filtering-profiles update --description x --dry-run";
    let run = world.run(words, &[&id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("dry run: would update"), "{status}");
    world.done();
}

#[test]
fn a_profile_of_somebody_else_is_never_changed() {
    let mut vendors = profile(7);
    vendors["type"] = "predefined".into();
    let mut inherited = profile(7);
    inherited["is_parent_managed"] = true.into();
    let mut unknown = profile(7);
    unknown["type"] = Value::Null;
    for item in [vendors, inherited, unknown] {
        for more in ["--force", "--dry-run"] {
            let world = World::new(1);
            world.expect(Expect::get(path(7)), 200, item.clone());
            let words = "filtering-profiles update --description x";
            let error = failure(&world.run(words, &[more, &id(7)]), 1);
            let said = "one of Palo Alto Networks or of a parent tenant";
            assert!(error.contains(said), "{error}");
            world.done();
        }
    }
}

/// The service can do neither, and without `create` there is nothing to import.
#[test]
fn there_is_no_create_delete_or_export() {
    let world = World::new(0);
    for verb in ["create", "delete", "export", "import"] {
        failure(&world.run("filtering-profiles", &[verb]), 2);
    }
    world.done();
}

/// Only `update` sends back what does not change.
#[test]
fn only_the_help_of_update_promises_to_keep_the_rest() {
    let world = World::new(0);
    for resource in ["filtering-profiles", "peripherals"] {
        for (verb, keeps) in [("update", true), ("replace", false)] {
            let run = world.run(resource, &[verb, "--help"]);
            let help = run.stdout_text();
            let words: Vec<&str> = help.split_whitespace().collect();
            let help = words.join(" ");
            let says = help.contains("sends back what does not change");
            assert_eq!(says, keeps, "{help}");
            let said = "`replace` takes away what its file leaves out";
            assert!(help.contains(said), "{help}");
        }
    }
    world.done();
}
