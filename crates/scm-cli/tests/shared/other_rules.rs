//! `security decryption-rules`, `app-override-rules` and `auth-rules`. What they share with `security rules` is
//! tested there. The answers here are made up, with the fields of the vendor's specification.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const RESOURCES: [&str; 3] = ["decryption-rules", "app-override-rules", "auth-rules"];
const NOT_MOVED: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves one; the \
                         order decides which rule a firewall uses, and `move` changes it\n";

/// The service has authentication rules in another place than the others.
fn path(resource: &str) -> &'static str {
    match resource {
        "decryption-rules" => "/config/security/v1/decryption-rules",
        "app-override-rules" => "/config/security/v1/app-override-rules",
        _ => "/config/identity/v1/authentication-rules",
    }
}

fn called(resource: &str) -> &'static str {
    match resource {
        "decryption-rules" => "decryption rule",
        "app-override-rules" => "application override rule",
        _ => "authentication rule",
    }
}

/// A rule with every field that a flag sets.
fn plain(resource: &str) -> Value {
    let mut rule = match resource {
        "decryption-rules" => json!({
            "action": "decrypt", "source_user": ["cn=staff,dc=shop,dc=example"], "service": ["any"],
            "category": ["any"], "source_hip": ["any"], "destination_hip": ["any"], "profile": "best",
            "log_setting": "all", "log_success": false, "log_fail": true,
        }),
        "app-override-rules" => json!({
            "application": "shop-app", "port": "8000-8080", "protocol": "tcp", "group_tag": "shop",
        }),
        _ => json!({
            "source_user": ["cn=staff,dc=shop,dc=example"], "service": ["any"], "category": ["any"],
            "source_hip": ["any"], "destination_hip": ["any"], "hip_profiles": ["laptops"], "group_tag": "shop",
            "authentication_enforcement": "sign-in", "timeout": 60, "log_setting": "all",
            "log_authentication_timeout": true,
        }),
    };
    let common = json!({
        "id": id(1), "name": "web", "folder": "Texas", "description": "The shop", "disabled": false,
        "from": ["trust"], "to": ["untrust", "dmz"], "source": ["any"], "destination": ["web-01"],
        "negate_source": false, "negate_destination": true, "tag": ["shop"],
    });
    for (name, value) in common.as_object().into_iter().flatten() {
        rule[name] = value.clone();
    }
    rule
}

/// The same with what only a file sets, and at each level a field that `scm` does not know.
fn rule(resource: &str) -> Value {
    let mut rule = plain(resource);
    rule["enabled_devices"] = json!([{"name": "PA-1", "not_known_to_scm": 1}]);
    rule["not_known_to_scm"] = json!({"deep": [1]});
    if resource == "decryption-rules" {
        rule["type"] = json!({"ssl_forward_proxy": {}});
    }
    rule
}

/// A rule for inbound inspection, as the vendor's specification has it. The SDK takes only a text there.
fn inbound() -> Value {
    let mut rule = rule("decryption-rules");
    rule["id"] = id(2).into();
    rule["name"] = "shop".into();
    rule["type"] = json!({"ssl_inbound_inspection": {"certificates": ["shop-cert"]}});
    rule
}

fn in_rulebase(resource: &str) -> Expect {
    texas(path(resource), "200", "0").query("position", "post")
}

fn named(resource: &str, name: &str) -> Expect {
    in_rulebase(resource).query("name", name)
}

fn one(resource: &str, number: usize) -> Expect {
    Expect::get(format!("{}/{}", path(resource), id(number)))
}

fn post(resource: &str) -> Expect {
    Expect::post(path(resource)).query("position", "post")
}

fn put(resource: &str, item: &Value) -> Expect {
    Expect::put(format!("{}/{}", path(resource), id(1)))
        .query("position", "post")
        .json(sent(item))
}

fn all(items: &[&Value]) -> Value {
    let items: Vec<Value> = items.iter().map(|item| (*item).clone()).collect();
    page(0, &items, items.len())
}

fn exported(rule: &Value) -> Value {
    let mut rule = rule.clone();
    rule["rulebase"] = "post".into();
    rule
}

#[test]
fn both_domains_have_every_command_and_keep_every_field() {
    // A deletion signs in twice.
    let world = done(World::new(2 * 3 * 10));
    for domain in DOMAINS {
        for resource in RESOURCES {
            let there = &rule(resource);
            let about = format!("{domain} {resource}");
            let run = |words: &str, stdin: &str| {
                let words = format!("{domain} security {resource} {words} --rulebase post");
                world.run_with(&format!("{words} --output json"), stdin)
            };

            let first = texas(path(resource), "100", "0").query("position", "post");
            world.expect(first, all(&[there]));
            let list = run("list --folder Texas", "");
            assert_eq!(data(&list), json!([there]), "{about}");
            world.expect(one(resource, 1), there.clone());
            world.expect(in_rulebase(resource), all(&[there]));
            let got = run(&format!("get {}", id(1)), "");
            assert_eq!(data(&got), *there, "{about}");

            world.expect(post(resource).json(sent(there)), there.clone());
            let created = run("create --file -", &exported(there).to_string());
            assert_eq!(data(&created), *there, "{about}");
            let says = format!(
                "created the {} web in the rulebase post of the folder Texas\n{NOT_MOVED}{NOT_LIVE}",
                called(resource)
            );
            assert_eq!(created.stderr_text(), says, "{about}");

            let mut changed = there.clone();
            changed["description"] = "All".into();
            world.expect(named(resource, "web"), all(&[there]));
            world.expect(one(resource, 1), there.clone());
            world.expect(put(resource, &changed), changed.clone());
            let updated = run("update web --description All --folder Texas", "");
            assert_eq!(data(&updated), changed, "{about}");

            // What the file leaves out is not sent.
            let mut short = plain(resource);
            short.as_object_mut().map(|fields| fields.remove("tag"));
            world.expect(one(resource, 1), there.clone());
            world.expect(in_rulebase(resource), all(&[there]));
            world.expect(put(resource, &short), short.clone());
            let replaced = run(&format!("replace {} --file -", id(1)), &short.to_string());
            assert_eq!(data(&replaced), short, "{about}");

            world.expect(in_rulebase(resource), all(&[there]));
            let file = data(&run("export --folder Texas", ""));
            assert_eq!(file, json!([exported(there)]), "{about}");
            world.expect(in_rulebase(resource), all(&[there]));
            let same = run("import --file -", &file.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged", "{about}");

            world.expect(named(resource, "web"), all(&[there]));
            let mut other = there.clone();
            other["id"] = id(3).into();
            other["name"] = "db".into();
            world.expect(named(resource, "db"), all(&[&other]));
            let place =
                json!({"destination": "before", "destination_rule": id(3), "rulebase": "post"});
            let to = Expect::post(format!("{}/{}:move", path(resource), id(1)));
            // The specification has this answer for authentication rules, and 200 for the others.
            let status = if resource == "auth-rules" { 201 } else { 200 };
            world.expect_status(to.json(place), status, json!({}));
            let moved = run("move web --before db --folder Texas", "");
            assert_eq!(moved.code(), Some(0), "{about}: {}", moved.stderr_text());
            let says = format!(
                "`move` is done for the {0} web (ID {1}) in the rulebase post of the folder Texas, to the place \
                 before the {0} db (ID {2}) in the rulebase post of the folder Texas\n",
                called(resource),
                id(1),
                id(3)
            );
            assert!(
                moved.stderr_text().contains(&says),
                "{}",
                moved.stderr_text()
            );

            world.expect(one(resource, 1), there.clone());
            world.expect(in_rulebase(resource), all(&[there]));
            let delete = Expect::delete(format!("{}/{}", path(resource), id(1)));
            world.expect_empty(delete.query("position", "post"));
            let deleted = run(&format!("delete {} --force", id(1)), "");
            assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        }
    }
    world.done();
}

#[test]
fn the_flags_set_every_field() {
    let world = done(World::new(3));
    for resource in RESOURCES {
        let made = plain(resource);
        world.expect(post(resource).json(sent(&made)), made.clone());
        let mut words = vec!["sase", "security", resource, "create", "--name", "web"];
        words.extend([
            "--rulebase",
            "post",
            "--folder",
            "Texas",
            "--output",
            "json",
        ]);
        words.extend(["--description", "The shop", "--disabled", "false"]);
        words.extend(["--from", "trust", "--to", "untrust", "--to", "dmz"]);
        words.extend([
            "--source",
            "any",
            "--destination",
            "web-01",
            "--tag",
            "shop",
        ]);
        words.extend(["--negate-source", "false", "--negate-destination", "true"]);
        if resource != "app-override-rules" {
            // A distinguished name has commas.
            words.extend(["--source-user", "cn=staff,dc=shop,dc=example"]);
            words.extend([
                "--service",
                "any",
                "--category",
                "any",
                "--log-setting",
                "all",
            ]);
            words.extend(["--source-hip", "any", "--destination-hip", "any"]);
        }
        if resource != "decryption-rules" {
            words.extend(["--group-tag", "shop"]);
        }
        words.extend(match resource {
            "decryption-rules" => &[
                "--action",
                "decrypt",
                "--profile",
                "best",
                "--log-success",
                "false",
                "--log-fail",
                "true",
            ][..],
            "app-override-rules" => &[
                "--application",
                "shop-app",
                "--port",
                "8000-8080",
                "--protocol",
                "tcp",
            ],
            _ => &[
                "--authentication-enforcement",
                "sign-in",
                "--auth-timeout",
                "60",
                "--hip-profiles",
                "laptops",
                "--log-authentication-timeout",
                "true",
            ],
        });
        assert_eq!(data(&world.run_words(&words)), made, "{resource}");

        for flag in ["from", "source", "destination", "tag"] {
            let update =
                format!("sase security {resource} update web --folder Texas --rulebase post");
            let error = failure(&world.run(&format!("{update} --{flag} a,b")), 2);
            assert!(
                error.contains("without a comma"),
                "{resource} {flag}: {error}"
            );
        }
    }
    world.done();
}

/// One rule for inbound inspection makes the list an error. A list without it would look whole.
#[test]
fn a_rule_for_inbound_inspection_is_never_left_out_without_a_word() {
    let world = done(World::new(9));
    let (web, shop) = (&rule("decryption-rules"), &inbound());
    let both = || all(&[web, shop]);
    let says = |words: &str| {
        let words = format!("firewalls security decryption-rules {words} --rulebase post");
        let error = failure(&world.run_with(&words, &exported(web).to_string()), 1);
        for part in ["inbound inspection", "web interface", "by its name"] {
            assert!(error.contains(part), "{words}: {error}");
        }
        assert!(!error.contains("shop-cert"), "{words}: {error}");
    };
    let first = texas(path("decryption-rules"), "100", "0").query("position", "post");
    world.expect(first, both());
    says("list --folder Texas");
    world.expect(in_rulebase("decryption-rules"), both());
    says("export --folder Texas");
    world.expect(in_rulebase("decryption-rules"), both());
    says("import --file -");
    for command in [
        "get",
        "update --disabled true",
        "delete --force",
        "move --top",
    ] {
        let (verb, flags) = command.split_once(' ').unwrap_or((command, ""));
        world.expect(one("decryption-rules", 2), shop.clone());
        says(&format!("{verb} {} {flags}", id(2)));
    }
    world.expect(named("decryption-rules", "shop"), all(&[shop]));
    says("get shop --folder Texas");

    // Beside it, a rule can still be reached by its name, as the error says.
    world.expect(named("decryption-rules", "web"), all(&[web]));
    world.expect(one("decryption-rules", 1), web.clone());
    let words =
        "firewalls security decryption-rules get web --folder Texas --rulebase post --output json";
    assert_eq!(data(&world.run(words)), *web);
    world.done();
}

#[test]
fn a_file_with_inbound_inspection_is_refused_with_the_reason() {
    let world = done(World::new(2));
    let run = |words: &str, file: &Value| {
        let words = format!("sase security decryption-rules {words} --rulebase post --output json");
        world.run_with(&words, &file.to_string())
    };
    let why = "`type.ssl_inbound_inspection`: the vendor's documents have an object there, which scm cannot send yet; \
               set up inbound inspection in the web interface";
    let mut file = inbound();
    file["id"] = id(1).into();
    file["name"] = "web".into();
    let error = failure(&run("create --file - --dry-run", &file), 1);
    assert!(error.contains(why), "{error}");

    let there = rule("decryption-rules");
    world.expect(one("decryption-rules", 1), there.clone());
    world.expect(in_rulebase("decryption-rules"), all(&[&there]));
    let error = failure(&run(&format!("replace {} --file -", id(1)), &file), 1);
    assert!(error.contains(why), "{error}");

    world.expect(in_rulebase("decryption-rules"), all(&[&there]));
    let import = run("import --file -", &file);
    assert_eq!(import.code(), Some(1), "{}", import.stderr_text());
    assert!(
        import.stdout_text().contains("failed"),
        "{}",
        import.stdout_text()
    );
    assert!(
        format!("{}{}", import.stdout_text(), import.stderr_text()).contains(why),
        "{}{}",
        import.stdout_text(),
        import.stderr_text()
    );
    world.done();
}

/// The SDK has a text for inbound inspection. If the service has it too, it is shown and kept.
#[test]
fn the_other_type_takes_the_place_of_the_old_one() {
    let world = done(World::new(4));
    let mut text = rule("decryption-rules");
    text["type"] = json!({"ssl_inbound_inspection": "shop-cert"});
    let run = |words: &str, file: &Value| {
        let words = format!("sase security decryption-rules {words} --rulebase post");
        world.run_with(&words, &file.to_string())
    };
    world.expect(in_rulebase("decryption-rules"), all(&[&text]));
    let file = data(&run("export --folder Texas --output json", &Value::Null));
    world.expect(in_rulebase("decryption-rules"), all(&[&text]));
    let same = data(&run("import --file - --output json", &file));
    assert_eq!(same[0]["result"], "unchanged");

    let proxy = rule("decryption-rules");
    world.expect(in_rulebase("decryption-rules"), all(&[&text]));
    world.expect(one("decryption-rules", 1), text);
    world.expect(put("decryption-rules", &proxy), proxy.clone());
    let changed = data(&run("import --file - --output json", &proxy));
    assert_eq!(changed[0]["result"], "updated");

    world.expect(one("decryption-rules", 1), proxy.clone());
    world.expect(in_rulebase("decryption-rules"), all(&[&proxy]));
    let shown = run(&format!("get {} --output pretty", id(1)), &Value::Null);
    let shown = shown.stdout_text().into_owned();
    assert!(
        shown.contains("SSL forward proxy") && shown.contains("PA-1"),
        "{shown}"
    );
    assert!(!shown.contains("inbound"), "{shown}");

    let mut two = proxy;
    two["type"]["ssl_inbound_inspection"] = "shop-cert".into();
    let error = failure(&run("create --file -", &two), 1);
    assert!(error.contains("at most one"), "{error}");
    world.done();
}

/// Only the SDK insists on more than the name, and only for a change.
#[test]
fn an_app_override_rule_needs_what_the_sdk_needs() {
    let world = done(World::new(5));
    let run = |words: &str, stdin: &str| {
        let words = format!("sase security app-override-rules {words} --rulebase post");
        world.run_with(&words, stdin)
    };
    let error = failure(&run("create --name web --folder Texas", ""), 2);
    for flag in ["--application", "--port", "--protocol"] {
        assert!(error.contains(flag), "{error}");
    }

    let there = json!({"id": id(1), "name": "web", "folder": "Texas", "application": "shop-app"});
    world.expect(in_rulebase("app-override-rules"), all(&[&there]));
    let export = run("export --folder Texas --output json", "");
    let says =
        "`import` does not take this file as it is, because of the application override rule web";
    let why = "for a new item, `port` is required\n";
    let messages = export.stderr_text().into_owned();
    assert!(
        messages.contains(says) && messages.contains(why),
        "{messages}"
    );
    let file = data(&export).to_string();
    world.expect(in_rulebase("app-override-rules"), all(&[&there]));
    let same = data(&run("import --file - --output json", &file));
    assert_eq!(same[0]["result"], "unchanged");
    // The message is right: where the rule is not there, `import` cannot make it.
    world.expect(in_rulebase("app-override-rules"), all(&[]));
    let import = run("import --file - --output json", &file);
    assert_eq!(import.code(), Some(1), "{}", import.stderr_text());
    assert!(
        import.stdout_text().contains("`port` is required"),
        "{}",
        import.stdout_text()
    );

    let mut null = there.clone();
    null["port"] = "80".into();
    null["protocol"] = Value::Null;
    world.expect(in_rulebase("app-override-rules"), all(&[&null]));
    let export = run("export --folder Texas --output json", "");
    let messages = export.stderr_text().into_owned();
    assert!(
        messages.contains("for a new item, `protocol` is required\n"),
        "{messages}"
    );

    world.expect(named("app-override-rules", "web"), all(&[&there]));
    world.expect(one("app-override-rules", 1), there);
    let error = failure(&run("update web --disabled true --folder Texas", ""), 1);
    assert!(error.contains("`port` is required"), "{error}");
    world.done();
}

/// The SDK takes a `device` that is an object in an answer, and only a text in a change.
#[test]
fn a_device_that_is_no_text_stops_no_change_and_no_file() {
    let world = done(World::new(9));
    for resource in RESOURCES {
        let run = |words: &str, stdin: &str| {
            let words = format!("sase security {resource} {words} --rulebase post --output json");
            data(&world.run_with(&words, stdin))
        };
        let mut there = rule(resource);
        there["device"] = json!({});
        world.expect(named(resource, "web"), all(&[&there]));
        world.expect(one(resource, 1), there.clone());
        let mut changed = rule(resource);
        changed["disabled"] = true.into();
        world.expect(put(resource, &changed), changed.clone());
        let updated = run("update web --disabled true --folder Texas", "");
        assert_eq!(updated, changed, "{resource}");

        world.expect(in_rulebase(resource), all(&[&there]));
        let file = run("export --folder Texas", "");
        assert_eq!(file, json!([exported(&rule(resource))]), "{resource}");
        world.expect(in_rulebase(resource), all(&[&there]));
        let same = run("import --file -", &file.to_string());
        assert_eq!(same[0]["result"], "unchanged", "{resource}");
    }
    world.done();
}

/// A rule without an ID, as the vendor's own items came, stops the list with that cause.
#[test]
fn a_rule_without_an_id_is_an_error_with_the_cause() {
    let world = done(World::new(3));
    for resource in RESOURCES {
        world.expect(in_rulebase(resource), all(&[&sent(&rule(resource))]));
        let words = format!("sase security {resource} export --folder Texas --rulebase post");
        let error = failure(&world.run(&words), 1);
        for part in ["without an ID", "web interface", "by its name"] {
            assert!(error.contains(part), "{resource}: {error}");
        }
    }
    world.done();
}

#[test]
fn the_help_and_the_old_wordings_name_what_works() {
    let world = done(World::new(0));
    for (resource, old) in [
        ("decryption-rules", "decryption-rule"),
        ("app-override-rules", "app-override-rule"),
        ("auth-rules", "authentication-rules"),
    ] {
        let help = |verb: &str| {
            let run = world.run(&format!("sase security {resource} {verb} --help"));
            let words: Vec<String> = run
                .stdout_text()
                .split_whitespace()
                .map(Into::into)
                .collect();
            words.join(" ")
        };
        assert!(help("").contains("every command here worked with one real tenant"));
        assert!(help("").contains("So was one with an enabled rule of this kind on 2026-12-28"));
        assert!(help("create").contains("neither `create` nor `import` moves one"));
        assert!(help("update").contains("The last change wins"));
        assert!(help("export").contains("are not all that apply"));
        assert!(help("move").contains(&format!("Move one {}", called(resource))));

        let error = failure(
            &world.run(&format!(
                "firewalls security {resource} list --folder Texas"
            )),
            2,
        );
        assert!(error.contains("`--rulebase"), "{error}");

        let new = format!("security {resource} move");
        let error = failure(&world.run(&format!("strata security {old} move")), 2);
        assert!(
            error.contains(&format!("`scm firewalls {new}` or `scm sase {new}`")),
            "{error}"
        );
        assert!(!error.contains("still to come"), "{error}");
    }
    let help = world.run("sase security auth-rules create --help");
    let help = help.stdout_text().into_owned();
    assert!(help.contains("nobody has checked"), "{help}");
    let help = world.run("sase security app-override-rules create --help");
    let help = help.stdout_text().into_owned();
    assert!(
        help.contains("needs `--application`, `--port` and `--protocol`"),
        "{help}"
    );
    world.done();
}
