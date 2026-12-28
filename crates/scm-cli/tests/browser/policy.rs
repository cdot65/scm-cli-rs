use super::*;

const PLANES: [&str; 4] = ["access-and-data", "customization", "security", "sign-in"];

fn listed_rule(kind: &str) -> Value {
    json!({
        "id": id("RL", 1), "name": "night watch", "type": kind, "position": 1, "mode": "active",
        "section": {"id": id("SC", 1), "name": "watches"}, "isBaseline": false,
    })
}

fn listed_section(kind: &str) -> Value {
    json!({"id": id("SC", 1), "name": "watches", "type": kind, "position": 2})
}

/// A name as the service sends it in the place of an ID.
fn named(kind: &str, number: usize, name: &str) -> Value {
    json!({"id": id(kind, number), "name": name})
}

#[test]
fn rules_and_sections_of_each_policy_come_from_one_list() {
    for plane in PLANES {
        let world = World::new(2);
        // A real tenant wrote these words in small letters, the document of the vendor has capitals.
        let both = listed(&[listed_rule("rule"), listed_section("Section")]);
        world.expect(whole_page(&format!("/policy/{plane}")).times(2), 200, both);
        for (kind, name) in [("rules", "night watch"), ("sections", "watches")] {
            let run = world.run(&format!("policy {plane}-{kind} list --output json"), &[]);
            let shown = data(&run);
            assert_eq!(shown.as_array().map(Vec::len), Some(1), "{plane} {kind}");
            assert_eq!(shown[0]["name"], name, "{plane} {kind}");
        }
        world.done();
    }
}

/// The limit counts sections only, and each page of rules has none.
#[test]
fn a_small_limit_finds_a_section_behind_many_rules() {
    let world = World::new(1);
    let mut entries = vec![listed_rule("rule"); 150];
    for (number, rule) in entries.iter_mut().enumerate() {
        rule["id"] = id("RL", number).into();
    }
    entries.push(listed_section("section"));
    world.expect(whole_page("/policy/security"), 200, listed(&entries));
    let run = world.run("policy security-sections list --limit 1 --output json", &[]);
    assert_eq!(data(&run)[0]["name"], "watches");
    world.done();
}

#[test]
fn an_entry_that_is_neither_is_an_error() {
    for kind in [json!("Divider"), Value::Null] {
        let world = World::new(1);
        let mut entry = listed_rule("Rule");
        entry["type"] = kind;
        world.expect(whole_page("/policy/security"), 200, listed(&[entry]));
        let error = failure(&world.run("policy security-rules list", &[]), 1);
        assert!(error.contains("neither a rule nor a section"), "{error}");
        world.done();
    }
}

#[test]
fn each_policy_passes_its_filters_on() {
    let world = World::new(2);
    let request = whole_page("/policy/access-and-data").query("mode", "monitor");
    world.expect(request, 200, listed(&[listed_rule("Rule")]));
    let run = world.run(
        "policy access-and-data-rules list --mode monitor --output table",
        &[],
    );
    let table = run.stdout_text();
    assert!(
        table.contains("night watch") && table.contains("watches"),
        "{table}"
    );
    let request = whole_page("/policy/sign-in")
        .query("mode", "active")
        .query("action", "block");
    world.expect(request, 200, listed(&[]));
    data(&world.run(
        "policy sign-in-rules list --mode active --action block --output json",
        &[],
    ));
    // Only one of them has that mode.
    let error = failure(
        &world.run("policy security-rules list --mode monitor", &[]),
        2,
    );
    assert!(error.contains("--mode"), "{error}");
    world.done();
}

#[test]
fn each_policy_reads_a_rule_and_a_section_from_its_own_place() {
    for plane in PLANES {
        let world = World::new(2);
        let rule =
            json!({"id": id("RL", 1), "name": "night watch", "priority": 4, "mode": "active"});
        let path = format!("/policy/{plane}/rules/{}", id("RL", 1));
        world.expect(one(&path), 200, rule);
        let run = world.run(&format!("policy {plane}-rules get"), &[&id("RL", 1)]);
        assert!(
            run.stdout_text().contains("Position"),
            "{}",
            run.stderr_text()
        );
        assert!(run.stdout_text().contains('4'), "{}", run.stdout_text());
        let path = format!("/policy/{plane}/sections/{}", id("SC", 1));
        let mut section = named("SC", 1, "watches");
        section["priority"] = 7.into();
        world.expect(one(&path), 200, section);
        let run = world.run(&format!("policy {plane}-sections get"), &[&id("SC", 1)]);
        let shown = run.stdout_text();
        assert!(shown.contains("watches") && shown.contains('7'), "{shown}");
        world.done();
    }
}

#[test]
fn a_rule_is_shown_in_the_form_that_a_change_takes() {
    let world = World::new(1);
    let mut anna = named("US", 1, "Anna Boat");
    anna["email"] = "anna@harbour.example".into();
    let specific =
        |entries: Value| json!({"accessMode": "specific", "specific": {"applicationIds": entries}});
    let rule = json!({
        "id": id("RL", 1), "name": "night watch", "priority": 1, "mode": "active",
        "scope": {
            "users": {
                "isAny": false, "users": [anna], "userGroups": [named("UG", 1, "crew")],
                "excludedUsers": [], "excludedUserGroups": [named("UG", 2, "guests")],
            },
            "deviceGroups": {"isAny": true, "deviceGroups": []},
            "publicIps": {"isAny": false, "publicIps": ["192.0.2.0/24"]},
        },
        "applications": {
            "saas": specific(json!([named("AP", 1, "manifest")])),
            "private": {"accessMode": "any"},
            "applicationGroups": {
                "accessMode": "specific", "specific": {"applicationGroupIds": [named("AG", 1, "loading")]},
            },
        },
        "dlp": {"profile": {"id": "11995", "name": "manifests"}, "detectionConfidence": "strict"},
    });
    world.expect(
        one(&format!("/policy/access-and-data/rules/{}", id("RL", 1))),
        200,
        rule,
    );
    let words = "policy access-and-data-rules get --output json";
    let shown = data(&world.run(words, &[&id("RL", 1)]));
    assert_eq!(
        shown["scope"],
        json!({
            "users": {
                "isAny": false, "users": [id("US", 1)], "userGroups": [id("UG", 1)],
                "excludedUsers": [], "excludedUserGroups": [id("UG", 2)],
            },
            "deviceGroups": {"isAny": true},
            "publicIps": {"isAny": false, "publicIps": ["192.0.2.0/24"]},
        })
    );
    let applications = &shown["applications"];
    assert_eq!(applications["saas"], specific(json!([id("AP", 1)])));
    let groups = &applications["applicationGroups"]["specific"]["applicationGroupIds"];
    assert_eq!(*groups, json!([id("AG", 1)]));
    assert_eq!(
        shown["dlp"],
        json!({"profileId": "11995", "detectionConfidence": "strict"})
    );
    assert_eq!(
        shown["names"],
        json!({
            id("US", 1): "anna@harbour.example", id("UG", 1): "crew", id("UG", 2): "guests",
            id("AP", 1): "manifest", id("AG", 1): "loading", "11995": "manifests",
        })
    );
    world.done();
}

/// Nothing in its name says that it can be a secret.
#[test]
fn the_value_of_a_custom_header_is_hidden() {
    const SECRET: &str = "hush-1f0c9a7b22";
    for (plane, place) in [
        ("access-and-data", "dataControls"),
        ("customization", "controls"),
    ] {
        let world = World::new(1);
        let mut rule = json!({"id": id("RL", 1), "name": "night watch", "mode": "active"});
        rule[place] = json!({
            "customHttpHeader": {"mode": "custom", "customHeaderName": "x-quay", "customHeaderValue": SECRET},
        });
        world.expect(
            one(&format!("/policy/{plane}/rules/{}", id("RL", 1))),
            200,
            rule,
        );
        let words = format!("policy {plane}-rules get --debug --output json");
        let run = world.run(&words, &[&id("RL", 1)]);
        let header = &data(&run)[place]["customHttpHeader"];
        assert_eq!(header["customHeaderValue"], "[redacted]");
        assert_eq!(header["customHeaderName"], "x-quay");
        assert!(!run.stderr_text().contains(SECRET));
        assert!(!world.traced().contains(SECRET));
        world.done();
    }
}

#[test]
fn a_setting_named_after_a_password_is_no_secret() {
    let world = World::new(1);
    let rule = json!({
        "id": id("RL", 1), "name": "night watch", "mode": "active",
        "controls": {"legacyPasswordManager": {"action": "enforceDisabled"}, "mobilePasswordSaving": {"mode": "blocked"}},
    });
    world.expect(
        one(&format!("/policy/security/rules/{}", id("RL", 1))),
        200,
        rule.clone(),
    );
    let run = world.run("policy security-rules get --output json", &[&id("RL", 1)]);
    // Nothing is added either, such as a scope that the service did not send.
    assert_eq!(data(&run), rule);
    world.done();
}
