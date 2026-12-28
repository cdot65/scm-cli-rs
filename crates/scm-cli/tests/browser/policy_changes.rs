//! `create`, `update` and `delete` of rules and sections.

use super::*;

const NOTE: &str = "in the draft of the browser configuration";

impl World {
    /// Writes a file, and returns its path.
    fn file(&self, name: &str, content: &Value) -> String {
        let path = self.sandbox.home().join(name);
        fs::write(&path, content.to_string()).unwrap_or_else(|error| panic!("{error}"));
        path.display().to_string()
    }

    /// The rule 1 of this policy, as the service has it `times` times.
    fn has(&self, plane: &str, rule: &Value, times: usize) {
        self.expect(rule_at("GET", plane).times(times), 200, rule.clone());
    }
}

fn rule_at(method: &str, plane: &str) -> Expect {
    let path = format!("/seb-api/v1/policy/{plane}/rules/{}", id("RL", 1));
    Expect::new(method, path)
}

fn rule(more: Value) -> Value {
    let mut rule = json!({
        "id": id("RL", 1), "name": "night watch", "priority": 1, "mode": "active", "description": "",
        "section": null, "metadata": {"createdBy": "harbour"},
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        rule[name] = value.clone();
    }
    rule
}

/// What the service shows for a rule without conditions.
fn everybody() -> Value {
    let any = |list: &str| json!({"isAny": true, list: []});
    json!({
        "users": {"isAny": true, "users": [], "userGroups": [], "excludedUsers": [], "excludedUserGroups": []},
        "deviceGroups": any("deviceGroups"), "publicIps": any("publicIps"),
        "privateIps": any("privateIps"), "locations": any("locations"),
    })
}

#[test]
fn a_sign_in_rule_is_created_from_flags() {
    let world = World::new(1);
    let body = json!({"name": "night watch", "mode": "active", "action": "block"});
    let request = Expect::post("/seb-api/v1/policy/sign-in/rules").json(body);
    world.expect(request, 201, json!({"id": id("RL", 1)}));
    let now = rule(json!({"action": "block", "scope": everybody()}));
    world.has("sign-in", &now, 1);
    let run = world.run(
        "policy sign-in-rules create --mode active --action block --output json --name",
        &["night watch"],
    );
    assert_eq!(data(&run)["id"], id("RL", 1));
    let said = run.stderr_text();
    assert!(said.contains(NOTE), "{said}");
    assert!(said.contains("scm browser publish"), "{said}");
    world.done();
}

/// The file is what `get` printed, with everything that only the service sets.
#[test]
fn a_rule_can_be_created_from_what_get_printed() {
    let world = World::new(1);
    let mut scope = everybody();
    scope["users"] = json!({"isAny": false, "users": [id("UR", 1)], "excludedUsers": []});
    let applications = json!({
        "saas": {"accessMode": "specific", "specific": {
            "applicationIds": [id("AP", 2), id("AP", 1)],
            "urls": ["*://quay.example/*", {"url": "berth.example", "strict_mode": false}],
        }},
    });
    let file = world.file(
        "rule.json",
        &rule(json!({
            "isBaseline": true, "type": "rule", "evaluationOrder": 3, "names": {id("UR", 1): "anna@harbour.example"},
            "scope": scope, "applications": applications, "access": {"action": "allow"},
            "tracking": {"logLevel": "on", "sessionRecording": false},
            "dlp": {"profile": {"id": "11995", "name": "manifests"}, "bypassProfileValidation": true},
            "authenticationState": "authenticated",
        })),
    );
    let sent = json!({
        "name": "night watch", "mode": "active", "description": "",
        "scope": {
            "users": {"isAny": false, "users": [id("UR", 1)]}, "deviceGroups": {"isAny": true},
            "publicIps": {"isAny": true}, "privateIps": {"isAny": true}, "locations": {"isAny": true},
        },
        "applications": {"saas": {"accessMode": "specific", "specific": {
            "applicationIds": [id("AP", 2), id("AP", 1)],
            "urls": [{"url": "*://quay.example/*"}, {"url": "berth.example"}],
        }}},
        "access": {"action": "allow"},
        "tracking": {"logLevel": "on", "sessionRecording": false},
        "dlp": {"profileId": "11995", "bypassProfileValidation": true},
        "authenticationState": "authenticated",
    });
    let request = Expect::post("/seb-api/v1/policy/access-and-data/rules").json(sent);
    world.expect(request, 201, json!({"id": id("RL", 1)}));
    // The service has the IDs in another order, writes a URL its way and leaves out what is nothing special.
    let mut shown = everybody();
    shown["users"]["isAny"] = false.into();
    shown["users"]["users"] =
        json!([{"id": id("UR", 1), "name": "Anna", "email": "anna@harbour.example"}]);
    let now = rule(json!({
        "scope": shown,
        "applications": {
            "saas": {"accessMode": "specific", "specific": {
                "applicationIds": [{"id": id("AP", 1), "name": "a"}, {"id": id("AP", 2), "name": "b"}],
                "urls": ["*://berth.example/*", "*://quay.example/*"],
            }},
            "private": {"accessMode": "none"},
        },
        "access": {"action": "allow"}, "tracking": {"logLevel": "on"},
        "dlp": {"profile": {"id": "11995", "name": "manifests"}, "detectionConfidence": "relaxed"},
    }));
    world.has("access-and-data", &now, 1);
    let run = world.run("policy access-and-data-rules create --file", &[&file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn a_value_that_did_not_arrive_is_an_error() {
    let world = World::new(1);
    let rule_with = |controls: Value| rule(json!({"controls": controls}));
    let controls = json!({"cast": {"action": "block"}, "camera": {"action": "block"}});
    let file = world.file("rule.json", &rule_with(controls));
    let request = Expect::post("/seb-api/v1/policy/security/rules").any_body();
    world.expect(request, 201, json!({"id": id("RL", 1)}));
    let now = rule_with(json!({"cast": {"action": "block"}}));
    world.has("security", &now, 1);
    let run = world.run("policy security-rules create --file", &[&file]);
    let error = failure(&run, 1);
    assert!(
        error.contains("`controls` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn what_get_printed_changes_nothing() {
    let world = World::new(2);
    let mut scope = everybody();
    scope["users"]["excludedUserGroups"] = json!([{"id": id("UG", 1), "name": "guests"}]);
    let now = rule(json!({
        "scope": scope, "isBaseline": false,
        "applications": {"saas": {"accessMode": "specific", "specific": {"urls": ["*://quay.example/*"]}}},
        "dataControls": {"camera": {"action": "block"}, "dlpProfile": {"id": "11995", "name": "manifests"}},
        "dlp": {"profile": {"id": "11995", "name": "manifests"}},
    }));
    world.has("access-and-data", &now, 2);
    let run = world.run(
        "policy access-and-data-rules get --output json",
        &[&id("RL", 1)],
    );
    let file = world.file("rule.json", &data(&run));
    let run = world.run(
        "policy access-and-data-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert!(said.contains("no change needed"), "{said}");
    world.done();
}

/// Nobody says whether the service keeps a control that a change does not name. The value of the header is a secret,
/// and goes back as it was.
#[test]
fn a_change_of_one_control_sends_all_of_them() {
    const SECRET: &str = "hush-1f0c9a7b22";
    let world = World::new(1);
    let header =
        json!({"mode": "custom", "customHeaderName": "x-quay", "customHeaderValue": SECRET});
    let with = |lock: Value| json!({"customHttpHeader": header, "browserHistory": null, "companyName": lock, "cast": {"action": "block"}});
    let before = rule(json!({"controls": with(json!({"mode": "default"}))}));
    world.has("customization", &before, 1);
    let mut controls = with(json!({"mode": "custom", "name": "Quay"}));
    controls["cast"] = Value::Null;
    let after = rule(json!({"controls": controls}));
    if let Some(controls) = controls.as_object_mut() {
        controls.remove("browserHistory");
    }
    let request = rule_at("PATCH", "customization").json(json!({"controls": controls}));
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    world.has("customization", &after, 1);
    let change =
        json!({"controls": {"companyName": {"mode": "custom", "name": "Quay"}, "cast": null}});
    let file = world.file("change.json", &change);
    let run = world.run(
        "policy customization-rules update --debug --output json",
        &[&id("RL", 1), "--file", &file],
    );
    assert_eq!(
        data(&run)["controls"]["customHttpHeader"]["customHeaderValue"],
        "[redacted]"
    );
    assert!(!run.stderr_text().contains(SECRET));
    assert!(!world.traced().contains(SECRET));
    world.done();
}

/// `get` hides the value, so what it printed cannot say what the value is.
#[test]
fn the_mark_of_a_hidden_header_is_never_sent() {
    let controls = |value: &str| {
        rule(
            json!({"controls": {"customHttpHeader": {"mode": "custom", "customHeaderValue": value}}}),
        )
    };
    let world = World::new(0);
    let file = world.file("rule.json", &controls("[redacted]"));
    let run = world.run(
        "policy customization-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    let error = failure(&run, 1);
    assert!(error.contains("customHeaderValue"), "{error}");
    let run = world.run("policy customization-rules create --file", &[&file]);
    let error = failure(&run, 1);
    assert!(error.contains("customHeaderValue"), "{error}");
    world.done();
}

/// An empty list takes the exclusions away. Without any before, it is not sent: some tenants know no exclusions.
#[test]
fn an_empty_list_of_exclusions_is_sent_only_to_take_them_away() {
    for (had, sends) in [
        (json!([{"id": id("UR", 1), "name": "Anna"}]), true),
        (json!([]), false),
    ] {
        let world = World::new(1);
        let mut now = rule(json!({"scope": {"users": {"isAny": true, "excludedUsers": had}}}));
        world.has("sign-in", &now, 1);
        let mut users = json!({"isAny": false, "users": [id("UR", 2)]});
        let file = json!({"scope": {"users": {"isAny": false, "users": [id("UR", 2)], "excludedUsers": []}}});
        if sends {
            users["excludedUsers"] = json!([]);
        }
        let request = rule_at("PATCH", "sign-in").json(json!({"scope": {"users": users}}));
        world.expect(request, 200, json!({"id": id("RL", 1)}));
        now["scope"] =
            json!({"users": {"isAny": false, "users": [{"id": id("UR", 2)}], "excludedUsers": []}});
        world.has("sign-in", &now, 1);
        let file = world.file("change.json", &file);
        let run = world.run(
            "policy sign-in-rules update",
            &[&id("RL", 1), "--file", &file],
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_control_that_was_to_go_and_stays_is_an_error() {
    let world = World::new(1);
    let now =
        rule(json!({"controls": {"cast": {"action": "block"}, "camera": {"action": "block"}}}));
    world.has("security", &now, 2);
    let request = rule_at("PATCH", "security")
        .json(json!({"controls": {"cast": null, "camera": {"action": "block"}}}));
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    let file = world.file("change.json", &json!({"controls": {"cast": null}}));
    let run = world.run(
        "policy security-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    let error = failure(&run, 1);
    assert!(
        error.contains("`controls` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_flag_changes_only_its_field_and_a_dry_run_nothing() {
    let world = World::new(2);
    let mut now = rule(json!({"controls": {"cast": {"action": "block"}}, "scope": everybody()}));
    world.has("security", &now, 2);
    let words = "policy security-rules update --mode disabled";
    let run = world.run(words, &[&id("RL", 1), "--dry-run"]);
    assert!(
        run.stderr_text().contains("would update"),
        "{}",
        run.stderr_text()
    );
    let request = rule_at("PATCH", "security").json(json!({"mode": "disabled"}));
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    now["mode"] = "disabled".into();
    world.has("security", &now, 1);
    let run = world.run(words, &[&id("RL", 1)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains(NOTE));
    world.done();
}

#[test]
fn everybody_takes_the_place_of_the_groups_in_a_scope() {
    let world = World::new(1);
    let mut scope = everybody();
    scope["users"]["isAny"] = false.into();
    scope["users"]["userGroups"] = json!([{"id": id("UG", 1), "name": "crew"}]);
    let mut now = rule(json!({"scope": scope}));
    world.has("sign-in", &now, 1);
    let sent = json!({"scope": {
        "users": {"isAny": true}, "deviceGroups": {"isAny": true}, "publicIps": {"isAny": true},
        "privateIps": {"isAny": true}, "locations": {"isAny": true},
    }});
    let request = rule_at("PATCH", "sign-in").json(sent);
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    now["scope"] = everybody();
    world.has("sign-in", &now, 1);
    let file = world.file("change.json", &json!({"scope": {"users": {"isAny": true}}}));
    let run = world.run(
        "policy sign-in-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn what_cannot_be_meant_is_refused_before_a_request_that_writes() {
    let group = id("UG", 1);
    for (change, why) in [
        (
            json!({"scope": {"users": {"userGroups": [group]}}}),
            "`isAny: true`",
        ),
        (
            json!({"applications": {"private": {"accessMode": "any", "specific": {"applicationIds": [id("AP", 1)]}}}}),
            "`applications.private`",
        ),
        (
            json!({"positioning": {"target": {"position": "top"}}}),
            "`positioning`",
        ),
        (
            json!({"dataControls": {"dlpProfileId": "11995"}}),
            "`dlp.profileId`",
        ),
        (json!({"name": "x".repeat(351)}), "350"),
        (json!({"description": "x".repeat(301)}), "300"),
    ] {
        let world = World::new(1);
        world.has("access-and-data", &rule(json!({"scope": everybody()})), 1);
        let file = world.file("change.json", &change);
        let run = world.run(
            "policy access-and-data-rules update --dry-run",
            &[&id("RL", 1), "--file", &file],
        );
        let error = failure(&run, 1);
        assert!(error.contains(why), "{why}: {error}");
        world.done();
    }
}

#[test]
fn a_default_rule_keeps_its_name_and_is_never_deleted() {
    let world = World::new(4);
    let now = rule(json!({"isBaseline": true, "action": "allow", "scope": everybody()}));
    world.has("sign-in", &now, 5);
    let rule_id = id("RL", 1);
    let run = world.run("policy sign-in-rules update --mode disabled", &[&rule_id]);
    let error = failure(&run, 1);
    assert!(
        error.contains("default rule") && error.contains("`mode`"),
        "{error}"
    );
    for more in ["--force", "--dry-run"] {
        let run = world.run("policy sign-in-rules delete", &[&rule_id, more]);
        let error = failure(&run, 1);
        assert!(error.contains("default rule"), "{error}");
    }
    // What it does can change.
    let request = rule_at("PATCH", "sign-in").json(json!({"action": "block"}));
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    let run = world.run("policy sign-in-rules update --action block", &[&rule_id]);
    let error = failure(&run, 1);
    assert!(
        error.contains("`action` is not what was asked for"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_deletion_asks_first() {
    let world = World::new(3);
    world.has("security", &rule(json!({})), 2);
    let run = world.run("policy security-rules delete", &[&id("RL", 1)]);
    let error = failure(&run, 1);
    assert!(error.contains("--force"), "{error}");
    world.reply(rule_at("DELETE", "security"), Reply::empty(204));
    let run = world.run("policy security-rules delete --force", &[&id("RL", 1)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains(NOTE));
    world.done();
}

#[test]
fn the_service_can_refuse_for_reasons_of_its_own() {
    for (status, why) in [
        (409, "nothing changed"),
        (501, "excludedUsers"),
        (403, "control"),
    ] {
        let world = World::new(1);
        world.has("security", &rule(json!({})), 1);
        let answer = json!({"error": {"code": "CONFLICT", "message": "no"}});
        world.expect(rule_at("PATCH", "security").any_body(), status, answer);
        let run = world.run("policy security-rules update --name x", &[&id("RL", 1)]);
        let error = failure(&run, 1);
        assert!(error.contains(why), "{status}: {error}");
        world.done();
    }
}

#[test]
fn a_section_has_only_a_name() {
    let world = World::new(5);
    let path = format!("/seb-api/v1/policy/customization/sections/{}", id("SC", 1));
    let section =
        |name: &str| json!({"id": id("SC", 1), "name": name, "priority": 1, "metadata": {}});
    let request = Expect::post("/seb-api/v1/policy/customization/sections");
    world.expect(
        request.json(json!({"name": "watches"})),
        201,
        section("watches"),
    );
    world.expect(Expect::get(&path).times(3), 200, section("watches"));
    let run = world.run("policy customization-sections create --name watches", &[]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    let request = Expect::put(&path).json(json!({"name": "watch"}));
    world.expect(request, 200, json!({"id": id("SC", 1)}));
    let section_id = id("SC", 1);
    let run = world.run(
        "policy customization-sections update --name watch",
        &[&section_id],
    );
    // This one answers as if nothing had happened.
    let error = failure(&run, 1);
    assert!(
        error.contains("`name` is not what was asked for"),
        "{error}"
    );

    let words = "policy customization-sections delete";
    world.expect(Expect::get(&path).times(2), 200, section("watches"));
    let run = world.run(words, &[&section_id, "--dry-run"]);
    let said = run.stderr_text();
    assert!(said.contains("rules") && said.contains("stay"), "{said}");
    // Without a word on the rules, they stay.
    world.reply(Expect::delete(&path), Reply::empty(204));
    let run = world.run(words, &[&section_id, "--force"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// Updates a rule for access and data. The service has to get `sent`, and shows `after` then. Returns what failed.
fn change(before: Value, change: &Value, sent: Value, after: Value) -> Option<String> {
    let world = World::new(1);
    world.has("access-and-data", &rule(before), 1);
    let request = rule_at("PATCH", "access-and-data").json(sent);
    world.expect(request, 200, json!({"id": id("RL", 1)}));
    world.has("access-and-data", &rule(after), 1);
    let file = world.file("change.json", change);
    let run = world.run(
        "policy access-and-data-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    world.done();
    (run.code() != Some(0)).then(|| failure(&run, 1))
}

/// Does the same with a change that nothing sends, and returns why.
fn refused(before: Value, change: &Value) -> String {
    let world = World::new(1);
    world.has("access-and-data", &rule(before), 1);
    let file = world.file("change.json", change);
    let run = world.run(
        "policy access-and-data-rules update",
        &[&id("RL", 1), "--file", &file],
    );
    world.done();
    failure(&run, 1)
}

/// The service refuses the confidence for a rule without a profile, and sets it anew for another one.
#[test]
fn the_confidence_does_not_go_along_with_another_profile() {
    let dlp = |profile: &str, confidence: &str| {
        json!({"dlp": {
            "profile": {"id": profile, "name": "manifests"}, "detectionConfidence": confidence,
        }})
    };
    let to = |profile: Value| json!({"dlp": {"profileId": profile}});
    let before = || dlp("11995", "strict");
    for after in [json!({}), json!({"dlp": {}})] {
        assert_eq!(
            change(before(), &to(Value::Null), to(Value::Null), after),
            None
        );
    }
    // Null for it means the same.
    let both = json!({"dlp": {"profileId": null, "detectionConfidence": null}});
    assert_eq!(change(before(), &both, to(Value::Null), json!({})), None);
    let other = || to("11996".into());
    let cloud = json!({"dlp": {"profile": {"id": "11996", "name": "crew"}}});
    for after in [dlp("11996", "relaxed"), cloud] {
        assert_eq!(change(before(), &other(), other(), after), None);
    }
    // One that the file has is sent, and has to arrive.
    let strict = json!({"dlp": {"profileId": "11996", "detectionConfidence": "strict"}});
    let after = dlp("11996", "relaxed");
    let error = change(before(), &strict, strict.clone(), after).unwrap_or_default();
    assert!(error.contains("`dlp` is not what was asked for"), "{error}");
    let error = change(before(), &to(Value::Null), to(Value::Null), before()).unwrap_or_default();
    assert!(error.contains("`dlp` is not what was asked for"), "{error}");

    let error = refused(before(), &json!({"dlp": {"detectionConfidence": null}}));
    assert!(error.contains("`relaxed` is the default"), "{error}");
}

/// The service clears what is left out of `access`, and takes no null there.
#[test]
fn a_setting_that_does_not_go_with_another_action_is_left_out() {
    let before = || {
        json!({"access": {
            "action": "prompt", "userPrompt": {"mode": "warnAndAllow"}, "addressBarLabel": "business",
        }})
    };
    let file = json!({"access": {"action": "allow", "userPrompt": null}});
    let after = json!({"access": {"action": "allow", "addressBarLabel": "business"}});
    assert_eq!(change(before(), &file, after.clone(), after.clone()), None);
    let mut stays = after.clone();
    stays["access"]["userPrompt"] = json!({"mode": "warnAndAllow"});
    let error = change(before(), &file, after, stays).unwrap_or_default();
    assert!(
        error.contains("`access` is not what was asked for"),
        "{error}"
    );
}

/// The service keeps what is left out of `tracking`, and takes no null there either.
#[test]
fn only_what_changes_in_tracking_is_sent() {
    let before = || {
        json!({"tracking": {
            "logLevel": "enhanced", "evidenceType": "screenshots", "sessionRecording": true,
        }})
    };
    let file = json!({"tracking": {"logLevel": "on", "evidenceType": null}});
    let sent = json!({"tracking": {"logLevel": "on"}});
    let after = json!({"tracking": {"logLevel": "on", "sessionRecording": true}});
    assert_eq!(change(before(), &file, sent.clone(), after), None);
    let mut stays = before();
    stays["tracking"]["logLevel"] = "on".into();
    let error = change(before(), &file, sent, stays).unwrap_or_default();
    assert!(
        error.contains("`tracking` is not what was asked for"),
        "{error}"
    );

    let error = refused(before(), &json!({"tracking": {"evidenceType": null}}));
    assert!(error.contains("`tracking.evidenceType`"), "{error}");
}

fn with_urls(private: &str, urls: &[&str]) -> Value {
    json!({"applications": {
        "saas": {"accessMode": "specific", "specific": {"urls": urls}}, "private": {"accessMode": private},
    }})
}

fn sent_urls(private: &str, urls: &[&str]) -> Value {
    let mut sent = with_urls(private, urls);
    let urls: Vec<Value> = urls.iter().map(|url| json!({"url": url})).collect();
    sent["applications"]["saas"]["specific"]["urls"] = urls.into();
    sent
}

#[test]
fn urls_that_differ_only_in_their_scheme_or_capitals_are_different_ones() {
    let urls = [
        "http://quay.example/*",
        "https://quay.example/*",
        "https://quay.example/A",
        "https://quay.example/a",
    ];
    let file = json!({"applications": {"private": {"accessMode": "any"}}});
    let failed = change(
        with_urls("none", &urls),
        &file,
        sent_urls("any", &urls),
        with_urls("any", &urls),
    );
    assert_eq!(failed, None);
}

#[test]
fn a_url_that_the_service_did_not_change_is_an_error() {
    for (old, new) in [
        ("http://quay.example/*", "https://quay.example/*"),
        ("https://quay.example/a", "https://quay.example/A"),
        ("https://quay.example/a", "https://quay.example/a/*"),
    ] {
        let before = with_urls("none", &[old]);
        let file = with_urls("none", &[new]);
        let sent = sent_urls("none", &[new]);
        let error = change(before.clone(), &file, sent, before).unwrap_or_default();
        assert!(
            error.contains("`applications` is not what was asked for"),
            "{new}: {error}"
        );
    }
}

#[test]
fn a_url_in_the_form_of_the_service_is_the_one_that_was_sent() {
    let new = [
        "quay.example",
        "HTTPS://WWW.Berth.example/",
        "http://quay.example/Crew?x=1",
    ];
    let shown = [
        "*://quay.example/*",
        "http://quay.example/Crew",
        "https://berth.example/*",
    ];
    let failed = change(
        with_urls("none", &["https://old.example/*"]),
        &with_urls("none", &new),
        sent_urls("none", &new),
        with_urls("none", &shown),
    );
    assert_eq!(failed, None);
}

/// Other rules can have the same set, and nobody knows what a change of its controls does.
#[test]
fn controls_from_a_control_set_do_not_change() {
    let before = || {
        json!({
            "controlSet": {"id": "0PP1", "name": "harbour"}, "description": "old",
            "dataControls": {"camera": {"action": "block"}},
        })
    };
    let error = refused(before(), &json!({"dataControls": {"camera": null}}));
    assert!(
        error.contains("control set") && error.contains("`dataControls`"),
        "{error}"
    );
    let new = json!({"loginControls": {"passkeyLogin": {"action": "block"}}});
    let error = refused(before(), &new);
    assert!(error.contains("`loginControls`"), "{error}");
    // Everything else can.
    let file = json!({"description": "new"});
    let mut after = before();
    after["description"] = "new".into();
    assert_eq!(change(before(), &file, file.clone(), after), None);
}

/// The service shows no `dataControls` at all when the last one is gone.
#[test]
fn the_last_control_can_go() {
    let world = World::new(1);
    let before = rule(json!({"dataControls": {"print": {"action": "block"}}}));
    let rule_with = |rule: &Value| world.has("access-and-data", rule, 1);
    rule_with(&before);
    let body = json!({"dataControls": {"print": null}});
    let request = rule_at("PATCH", "access-and-data").json(body.clone());
    world.expect(request, 200, json!({}));
    rule_with(&rule(json!({})));
    let file = world.file("change.json", &body);
    let words = "policy access-and-data-rules update";
    let run = world.run(words, &[&id("RL", 1), "--file", &file]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
