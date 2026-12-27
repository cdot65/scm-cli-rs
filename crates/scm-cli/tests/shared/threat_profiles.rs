//! What is special about the profiles of `security` that decide which threats a firewall blocks, and about those for
//! decryption. What they share with the other profiles is in `security.rs`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::security::{all, item, one, path, put};
use crate::{World, data, done, failure, id, page, sent, texas};

const THREATS: [&str; 2] = ["anti-spyware", "vulnerability-protection"];

const ACTIONS: &str = "exactly one of `default`, `allow`, `alert`, `drop`, `reset_client`, `reset_server`, `reset_both` \
                       or `block_ip`, such as `drop: {}`";

/// A profile with one entry in one list, in the form of a file.
fn with(list: &str, entry: &Value) -> Value {
    let mut file = json!({"name": "staff", "folder": "Texas", "rules": []});
    file[list] = json!([entry]);
    file
}

/// An entry with all that the SDK needs in any of these lists.
fn entry(action: &Value) -> Value {
    json!({
        "name": "one", "severity": ["any"], "category": "any", "host": "any", "packet_capture": "disable",
        "action": action,
    })
}

#[test]
fn flags_change_a_profile_and_leave_the_rest() {
    let world = done(World::new(3));
    for (resource, flags, changes) in [
        (
            "anti-spyware",
            "--cloud-inline-analysis false --inline-exception-edl-url a --inline-exception-edl-url b \
             --inline-exception-ip-address 192.0.2.2",
            json!({
                "cloud_inline_analysis": false, "inline_exception_edl_url": ["a", "b"],
                "inline_exception_ip_address": ["192.0.2.2"],
            }),
        ),
        (
            "wildfire-antivirus",
            "--packet-capture false",
            json!({"packet_capture": false}),
        ),
        (
            "decryption-profiles",
            "--min-version tls1-1 --max-version tls1-2",
            json!({"ssl_protocol_settings": {"min_version": "tls1-1", "max_version": "tls1-2"}}),
        ),
    ] {
        let there = item(resource);
        let mut changed = there.clone();
        for (name, value) in changes.as_object().unwrap() {
            if let Some(inner) = value.as_object() {
                for (key, value) in inner {
                    changed[name][key] = value.clone();
                }
            } else {
                changed[name] = value.clone();
            }
        }
        world.expect(one(resource), there);
        world.expect(put(resource, &changed), changed.clone());
        let run = world.run(&format!(
            "sase security {resource} update {} {flags} --output json",
            id(1)
        ));
        assert_eq!(data(&run), changed, "{resource}");
    }
    for flag in ["inline-exception-edl-url", "inline-exception-ip-address"] {
        let update = format!("firewalls security anti-spyware update {}", id(1));
        let error = failure(&world.run(&format!("{update} --{flag} a,b")), 2);
        assert!(error.contains(&format!("`--{flag}` takes one")), "{error}");
    }
    world.done();
}

/// Without a rule, such a profile does nothing, and the SDK does not send it.
#[test]
fn a_profile_that_needs_rules_comes_from_a_file() {
    let world = done(World::new(0));
    for resource in ["vulnerability-protection", "wildfire-antivirus"] {
        let create = format!("firewalls security {resource} create --folder Texas");
        let error = failure(&world.run(&format!("{create} --name staff")), 2);
        assert!(error.contains("--file"), "{resource}: {error}");
        let error = failure(
            &world.run_with(&format!("{create} --file -"), "name: staff"),
            1,
        );
        assert!(error.contains("`rules` is required"), "{resource}: {error}");
    }
    world.done();
}

#[test]
fn flags_alone_make_the_other_profiles() {
    let world = done(World::new(2));
    for (resource, flags, made) in [
        (
            "anti-spyware",
            "--cloud-inline-analysis true",
            json!({"cloud_inline_analysis": true}),
        ),
        (
            "decryption-profiles",
            "--min-version tls1-2 --max-version max",
            json!({"ssl_protocol_settings": {"min_version": "tls1-2", "max_version": "max"}}),
        ),
    ] {
        let mut made = made;
        (made["name"], made["folder"]) = ("staff".into(), "Texas".into());
        let mut answer = made.clone();
        answer["id"] = id(1).into();
        world.expect(Expect::post(path(resource)).json(made), answer.clone());
        let create = format!("firewalls security {resource} create --name staff --folder Texas");
        let run = world.run(&format!("{create} {flags} --output json"));
        assert_eq!(data(&run), answer, "{resource}");
    }
    world.done();
}

/// The SDK refuses these too, but does not say why.
#[test]
fn an_entry_that_lacks_something_is_an_error_that_names_it() {
    let world = done(World::new(0));
    let named = json!({"name": "one"});
    let exception = |field: &str, value: Value| {
        let mut exception = json!({"name": "one", "packet_capture": "disable"});
        exception[field] = value;
        exception
    };
    for (resource, list, entry, needed) in [
        (
            "anti-spyware",
            "rules",
            named.clone(),
            "each entry in `rules` needs `name`, `severity` and `category`",
        ),
        (
            "anti-spyware",
            "threat_exception",
            named.clone(),
            "each entry in `threat_exception` needs `name` and `packet_capture`",
        ),
        (
            "anti-spyware",
            "threat_exception",
            exception("exempt_ip", json!(["192.0.2.1"])),
            "each entry in `exempt_ip` needs `name`",
        ),
        (
            "anti-spyware",
            "mica_engine_spyware_enabled",
            json!({"inline_policy_action": "drop"}),
            "each entry in `mica_engine_spyware_enabled` needs `name`",
        ),
        (
            "vulnerability-protection",
            "rules",
            named.clone(),
            "each entry in `rules` needs `name`, `severity` and `host`",
        ),
        (
            "vulnerability-protection",
            "threat_exception",
            json!({"notes": "Ours"}),
            "each entry in `threat_exception` needs `name`",
        ),
        (
            "vulnerability-protection",
            "threat_exception",
            exception("exempt_ip", json!(["192.0.2.1"])),
            "each entry in `exempt_ip` needs `name`",
        ),
        (
            "vulnerability-protection",
            "threat_exception",
            exception("time_attribute", json!({"interval": 60})),
            "`time_attribute` needs `interval`, `threshold` and `track_by`",
        ),
        (
            "wildfire-antivirus",
            "rules",
            named.clone(),
            "each entry in `rules` needs `name` and `direction`",
        ),
        (
            "wildfire-antivirus",
            "mlav_exception",
            named,
            "each entry in `mlav_exception` needs `name` and `filename`",
        ),
        (
            "wildfire-antivirus",
            "threat_exception",
            json!({"notes": "Ours"}),
            "each entry in `threat_exception` needs `name`",
        ),
    ] {
        let create = format!("firewalls security {resource} create --dry-run --file -");
        let run = world.run_with(&create, &with(list, &entry).to_string());
        let error = failure(&run, 1);
        assert!(error.contains(needed), "{resource} {list}: {error}");
    }
    world.done();
}

/// A misspelled action could leave a threat alone that somebody wanted to block.
#[test]
fn an_action_that_is_not_clear_is_an_error() {
    let world = done(World::new(0));
    for resource in THREATS {
        let create = format!("firewalls security {resource} create --dry-run --file -");
        for list in ["rules", "threat_exception"] {
            for action in [
                json!({"reset-both": {}}),
                json!({"alert": {}, "drop": {}}),
                json!({"drop": null}),
                json!({}),
                json!("drop"),
            ] {
                let file = with(list, &entry(&action)).to_string();
                let error = failure(&world.run_with(&create, &file), 1);
                let needed = format!("each `action` in `{list}` needs {ACTIONS}");
                assert!(error.contains(&needed), "{resource} {action}: {error}");
            }
            for action in [
                json!({"reset_both": {}}),
                json!({"block_ip": {"track_by": "source", "duration": 60}}),
                json!(null),
            ] {
                let file = with(list, &entry(&action)).to_string();
                let run = world.run_with(&create, &file);
                assert_eq!(run.code(), Some(0), "{action}: {}", run.stderr_text());
            }
        }
    }
    world.done();
}

/// A list in a file takes the place of the old one, with nothing of the old action in the new. An action that only the
/// service knows stays where it is.
#[test]
fn an_import_of_another_action_leaves_nothing_of_the_old_one() {
    let world = done(World::new(4));
    for resource in THREATS {
        let mut there = item(resource);
        there["rules"][1]["action"] = json!({"new_action": {}});
        let mut changed = there.clone();
        changed["rules"][0]["action"] = json!({"alert": {}});
        world.expect(texas(path(resource), "200", "0"), all(&there));
        world.expect(one(resource), there.clone());
        world.expect(put(resource, &changed), changed.clone());
        let file = json!({"name": "staff", "folder": "Texas", "rules": changed["rules"]});
        let import = format!("firewalls security {resource} import --file - --output json");
        let run = world.run_with(&import, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{resource}");

        // Elsewhere, nobody knows what it does.
        world.expect(texas(path(resource), "200", "0"), page(0, &[], 0));
        let run = world.run_with(&import, &sent(&there).to_string());
        let said = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{resource}: {said}");
        assert!(said.contains(ACTIONS), "{resource}: {said}");
    }
    world.done();
}

/// An address of a list could have a password in it.
#[test]
fn an_address_of_an_exception_hides_its_password_and_keeps_it() {
    let world = done(World::new(2));
    let mut there = item("anti-spyware");
    there["inline_exception_edl_url"] = json!([
        "https://reader:hunter2-hunter2@lists.example/urls",
        "partners"
    ]);
    world.expect(one("anti-spyware"), there.clone());
    let profiles = "firewalls security anti-spyware";
    let shown = world.run(&format!("{profiles} get {} --output json", id(1)));
    let text = shown.stdout_text();
    assert!(
        !text.contains("hunter2") && !text.contains("reader"),
        "{text}"
    );
    assert!(
        text.contains("lists.example") && text.contains("partners"),
        "{text}"
    );

    let mut changed = there.clone();
    changed["description"] = "All".into();
    world.expect(one("anti-spyware"), there);
    world.expect(put("anti-spyware", &changed), changed);
    let run = world.run(&format!("{profiles} update {} --description All", id(1)));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(!run.stdout_text().contains("hunter2"));

    let flag = "--inline-exception-edl-url https://reader:hunter2-hunter2@lists.example/urls";
    let error = failure(
        &world.run(&format!("{profiles} update {} {flag}", id(1))),
        2,
    );
    assert!(!error.contains("hunter2"), "{error}");
    world.done();
}

/// A name in the list is no address, whatever is beside it.
#[test]
fn a_list_can_have_names_and_addresses() {
    let world = done(World::new(0));
    let create = "firewalls security anti-spyware create --name staff --folder Texas --dry-run --output json";
    let flag = "--inline-exception-edl-url";
    let run = world.run(&format!(
        "{create} {flag} https://lists.example/urls {flag} cutter@2"
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains("cutter@2"));

    let secret = "https://reader:hunter2-hunter2@lists.example/urls";
    for before in ["cutter@2", "https://lists.example/urls"] {
        let run = world.run(&format!("{create} {flag} {before} {flag} {secret}"));
        let error = failure(&run, 2);
        assert!(error.contains("takes no address with"), "{error}");
        assert!(!error.contains("hunter2"), "{error}");
    }
    world.done();
}

/// The service sets them, so no change sends them.
#[test]
fn what_a_wildfire_profile_overrides_is_shown_and_never_sent() {
    let world = done(World::new(3));
    let there = item("wildfire-antivirus");
    let mut shown = there.clone();
    for name in ["override_id", "override_loc", "override_type"] {
        shown[name] = "something".into();
    }
    let profiles = "firewalls security wildfire-antivirus";
    let mut changed = there.clone();
    changed["description"] = "All".into();
    world.expect(one("wildfire-antivirus"), shown.clone());
    world.expect(put("wildfire-antivirus", &changed), shown.clone());
    let update = format!(
        "{profiles} update {} --description All --output json",
        id(1)
    );
    assert_eq!(data(&world.run(&update)), shown);

    world.expect(texas(path("wildfire-antivirus"), "200", "0"), all(&shown));
    let export = format!("{profiles} export --folder Texas --output json");
    let file = data(&world.run(&export));
    world.expect(texas(path("wildfire-antivirus"), "200", "0"), all(&shown));
    let import = format!("{profiles} import --file - --output json");
    let run = world.run_with(&import, &file.to_string());
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

/// `get` shows every setting for people too, and says nothing of one that the service did not send: the vendor's
/// default can allow what a `-` would seem to deny.
#[test]
fn the_settings_of_a_decryption_profile_are_shown_as_far_as_they_are_known() {
    let world = done(World::new(1));
    let mut there = item("decryption-profiles");
    let settings = there["ssl_protocol_settings"].as_object_mut().unwrap();
    settings.remove("enc_algo_rc4");
    settings.remove("max_version");
    settings.insert("not_known_to_scm".into(), "shown".into());
    world.expect(one("decryption-profiles"), there);
    let got = world.run(&format!(
        "firewalls security decryption-profiles get {}",
        id(1)
    ));
    let text = got.stdout_text();
    for heading in [
        "SSL forward proxy",
        "SSL inbound proxy",
        "SSL no proxy",
        "Minimum version",
        "SSL protocol settings",
        "auth_algo_md5",
        "not_known_to_scm\":\"shown\"",
    ] {
        assert!(text.contains(heading), "{heading}: {text}");
    }
    for heading in ["rc4", "Maximum version", "max_version"] {
        assert!(!text.contains(heading), "{heading}: {text}");
    }

    // A misspelled one can be seen before it is sent.
    let create = "firewalls security decryption-profiles create --dry-run --file -";
    let file = "{name: staff, folder: Texas, ssl_protocol_settings: {enc_algo_rc5: false}}";
    let run = world.run_with(create, file);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = run.stdout_text();
    assert!(text.contains("enc_algo_rc5"), "{text}");
    world.done();
}

/// The SDK does not say which item or which field it was, in a list or by the ID.
#[test]
fn a_profile_that_the_sdk_cannot_read_is_an_error_with_the_causes() {
    let mut unreadable = Vec::new();
    for (resource, pointer, field, cause) in [
        (
            "anti-spyware",
            "/threat_exception/0",
            "packet_capture",
            "a threat exception without a `name` or a `packet_capture`",
        ),
        (
            "anti-spyware",
            "/threat_exception/0",
            "name",
            "a threat exception without a `name`",
        ),
        (
            "anti-spyware",
            "/threat_exception/0/exempt_ip/0",
            "name",
            "an entry in `exempt_ip` or `mica_engine_spyware_enabled` without a `name`",
        ),
        (
            "anti-spyware",
            "/mica_engine_spyware_enabled/0",
            "name",
            "an entry in `exempt_ip` or `mica_engine_spyware_enabled` without a `name`",
        ),
        (
            "vulnerability-protection",
            "/threat_exception/0",
            "name",
            "an entry in `threat_exception` or `exempt_ip` without a `name`",
        ),
        (
            "vulnerability-protection",
            "/threat_exception/0/exempt_ip/0",
            "name",
            "an entry in `threat_exception` or `exempt_ip` without a `name`",
        ),
        (
            "vulnerability-protection",
            "/threat_exception/0/time_attribute",
            "threshold",
            "a `time_attribute` without `interval`, `threshold` or `track_by`",
        ),
        (
            "wildfire-antivirus",
            "/mlav_exception/0",
            "name",
            "`mlav_exception` without a `name` or a `filename`",
        ),
        (
            "wildfire-antivirus",
            "/threat_exception/0",
            "name",
            "one in `threat_exception` without a `name`",
        ),
        (
            "anti-spyware",
            "/rules/0",
            "severity",
            "a rule without a `name`, a `severity` or a `category`",
        ),
        ("vulnerability-protection", "", "rules", "without `rules`"),
        (
            "vulnerability-protection",
            "/rules/0",
            "host",
            "a rule without a `name`, a `severity` or a `host`",
        ),
        ("wildfire-antivirus", "", "rules", "without `rules`"),
        (
            "wildfire-antivirus",
            "/rules/0",
            "direction",
            "a rule without a `name` or a `direction`",
        ),
    ] {
        let mut bad = item(resource);
        let place = bad.pointer_mut(pointer).and_then(Value::as_object_mut);
        place.unwrap().remove(field);
        unreadable.push((resource, bad, cause));
    }
    let mut no_word = item("decryption-profiles");
    no_word["ssl_protocol_settings"]["enc_algo_rc4"] = Value::Null;
    unreadable.push(("decryption-profiles", no_word, "a setting that is null"));
    let mut no_action = item("anti-spyware");
    no_action["mica_engine_spyware_enabled"][0]["inline_policy_action"] = Value::Null;
    unreadable.push((
        "anti-spyware",
        no_action,
        "an `inline_policy_action` that is null",
    ));

    let world = done(World::new(unreadable.len() * 2));
    for (resource, bad, cause) in unreadable {
        let profiles = format!("firewalls security {resource}");
        world.expect(texas(path(resource), "100", "0"), all(&bad));
        let error = failure(&world.run(&format!("{profiles} list --folder Texas")), 1);
        assert!(error.contains(cause), "{resource}: {error}");
        world.expect(one(resource), bad);
        let delete = format!("{profiles} delete {} --force", id(1));
        let error = failure(&world.run(&delete), 1);
        assert!(error.contains(cause), "{resource}: {error}");
    }
    world.done();
}

#[test]
fn an_import_keeps_the_decryption_settings_that_the_file_does_not_name() {
    let world = done(World::new(1));
    let there = item("decryption-profiles");
    let mut changed = there.clone();
    changed["ssl_protocol_settings"]["enc_algo_rc4"] = true.into();
    world.expect(texas(path("decryption-profiles"), "200", "0"), all(&there));
    world.expect(one("decryption-profiles"), there);
    world.expect(put("decryption-profiles", &changed), changed);
    let file = "{name: staff, folder: Texas, ssl_protocol_settings: {enc_algo_rc4: true}}";
    let import = "firewalls security decryption-profiles import --file - --output json";
    let run = world.run_with(import, file);
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

/// With a real tenant, the service answered HTTP 400 to every change that named one.
#[test]
fn a_change_of_a_threat_profile_never_names_the_container_in_its_body() {
    let world = done(World::new(18));
    for resource in THREATS {
        for (kind, name) in [
            ("folder", "Texas"),
            ("snippet", "branch"),
            ("device", "fw-01"),
        ] {
            let about = format!("{resource} {kind}");
            let mut there = item(resource);
            there.as_object_mut().unwrap().remove("folder");
            there[kind] = name.into();
            let mut changed = there.clone();
            changed["description"] = "All".into();
            let run = |words: &str, stdin: &str| {
                let words = format!("firewalls security {resource} {words} --output json");
                world.run_with(&words, stdin)
            };
            let expect_change = || {
                world.expect(one(resource), there.clone());
                world.expect(put(resource, &changed), changed.clone());
            };

            expect_change();
            let run_update = run(&format!("update {} --description All", id(1)), "");
            assert_eq!(data(&run_update), changed, "{about}");

            expect_change();
            let replace = format!("replace {} --file -", id(1));
            assert_eq!(
                data(&run(&replace, &changed.to_string())),
                changed,
                "{about}"
            );

            let list = Expect::get(path(resource))
                .query(kind, name)
                .query("limit", "200")
                .query("offset", "0");
            world.expect(list, all(&there));
            expect_change();
            let imported = data(&run("import --file -", &changed.to_string()));
            assert_eq!(imported[0]["result"], "updated", "{about}");
        }
    }
    world.done();
}

/// Without a container in the query, the service answers with the new values and keeps the old profile.
#[test]
fn a_change_of_a_vulnerability_profile_is_really_made() {
    const RESOURCE: &str = "vulnerability-protection";
    for (kind, name) in [
        ("folder", "Texas"),
        ("snippet", "branch"),
        ("device", "fw-01"),
    ] {
        let world = done(World::new(2));
        let mut there = item(RESOURCE);
        there.as_object_mut().unwrap().remove("folder");
        there[kind] = name.into();
        let mut changed = there.clone();
        changed["description"] = "All".into();
        world.expect(one(RESOURCE), there.clone());
        world.expect(put(RESOURCE, &changed).optional(), changed.clone());
        let mut no_query = sent(&changed);
        no_query.as_object_mut().unwrap().remove(kind);
        let put = Expect::put(format!("{}/{}", path(RESOURCE), id(1)));
        world.expect(put.json(no_query).optional(), changed.clone());
        let words = format!("firewalls security {RESOURCE}");
        let update = format!("{words} update {} --description All --output json", id(1));
        assert_eq!(data(&world.run(&update)), changed, "{kind}");

        let sent = world.fixture.requests();
        let is_made = |request: &scm_cli_test_harness::Recorded| {
            request.method() == "PUT" && request.query_names() == [kind]
        };
        let now = if sent.iter().any(is_made) {
            &changed
        } else {
            &there
        };
        world.expect(one(RESOURCE), now.clone());
        let get = format!("{words} get {} --output json", id(1));
        assert_eq!(data(&world.run(&get)), changed, "{kind}");
        world.done();
    }
}

#[test]
fn a_vulnerability_profile_in_a_snippet_names_no_folder_and_one_without_a_container_stays() {
    let world = done(World::new(2));
    let resource = "vulnerability-protection";
    let update = format!(
        "firewalls security {resource} update {} --description All --output json",
        id(1)
    );
    let mut there = item(resource);
    there["snippet"] = "branch".into();
    let mut changed = there.clone();
    changed["description"] = "All".into();
    changed.as_object_mut().unwrap().remove("folder");
    world.expect(one(resource), there.clone());
    world.expect(put(resource, &changed), changed.clone());
    assert_eq!(data(&world.run(&update)), changed);

    for kind in ["folder", "snippet"] {
        there.as_object_mut().unwrap().remove(kind);
    }
    world.expect(one(resource), there);
    let error = failure(&world.run(&update), 1);
    assert!(error.contains("only shows it"), "{error}");
    world.done();
}

#[test]
fn the_help_says_what_the_service_refuses() {
    let world = done(World::new(0));
    for (resource, says) in [
        (
            "anti-spyware",
            &[
                "another name",
                "an empty list of `rules` in a change",
                "a threat exception with the action `default`",
            ][..],
        ),
        (
            "vulnerability-protection",
            &[
                "another name",
                "an empty list of `rules` in a change",
                "a rule or a threat exception with the action `default`",
                "a rule without `category`, `cve` or `vendor_id`",
                "`notes` of a threat exception do not come back",
            ][..],
        ),
    ] {
        let help = world.run(&format!("firewalls security {resource} --help"));
        let help = help.stdout_text().replace('\n', " ");
        for part in says {
            assert!(help.contains(part), "{resource}: {part}: {help}");
        }
    }
    world.done();
}
