//! `security rules`: a rule is only ever changed in the rulebase that was typed, and `move`. The answers here are
//! made up, with the fields of the vendor's specification.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const RULES: &str = "/config/security/v1/security-rules";
/// What a list says of itself.
const ORDER: &str = "the list has the rulebase pre, in the order in which the service sent it\n";
/// What `create` and `import` say of the order.
const NOT_MOVED: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves one; the \
                         order decides which rule a firewall uses, and `move` changes it\n";

/// A rule with every field that a flag sets, and at each level one that `scm` does not know.
fn rule(number: usize, name: &str) -> Value {
    json!({
        "id": id(number), "name": name, "folder": "Texas", "action": "allow",
        "from": ["trust"], "to": ["untrust"], "source": ["any"], "negate_source": false,
        "source_user": ["cn=staff,dc=shop,dc=example"], "source_hip": ["any"], "destination": ["web-01"],
        "negate_destination": false, "destination_hip": ["any"], "application": ["ssl"], "category": ["any"],
        "service": ["application-default"], "description": "The shop", "disabled": false, "tag": ["shop"],
        "schedule": "work", "log_setting": "all", "log_start": false, "log_end": true,
        "profile_setting": {"group": ["best"], "not_known_to_scm": 1},
        "policy_type": "Security", "enabled_devices": [{"name": "PA-1"}], "not_known_to_scm": {"deep": [1]},
    })
}

/// An internet rule, whose fields the SDK does not know.
fn internet_rule() -> Value {
    json!({
        "id": id(2), "name": "surf", "folder": "Texas", "action": "allow", "policy_type": "Internet",
        "from": ["trust"], "source": ["any"], "enabled_devices": [{"name": "PA-1"}],
        "allow_url_category": [{"name": "news", "credential_enforcement": "enabled"}],
        "block_url_category": ["games"],
        "security_settings": {"anti_spyware": "yes", "virus_and_wildfire_analysis": "yes"},
        "log_settings": {"log_sessions": true},
    })
}

fn in_rulebase(rulebase: &str) -> Expect {
    texas(RULES, "200", "0").query("position", rulebase)
}

fn called(name: &str, rulebase: &str) -> Expect {
    in_rulebase(rulebase).query("name", name)
}

fn one(number: usize) -> Expect {
    Expect::get(format!("{RULES}/{}", id(number)))
}

fn put(number: usize, rulebase: &str, item: &Value) -> Expect {
    let path = format!("{RULES}/{}", id(number));
    Expect::put(path)
        .query("position", rulebase)
        .json(sent(item))
}

fn moved(number: usize, body: Value) -> Expect {
    Expect::post(format!("{RULES}/{}:move", id(number))).json(body)
}

fn all(items: &[Value]) -> Value {
    page(0, items, items.len())
}

/// The same rule as an export writes it.
fn exported(rule: &Value, rulebase: &str) -> Value {
    let mut rule = rule.clone();
    rule["rulebase"] = rulebase.into();
    rule
}

#[test]
fn both_domains_have_every_everyday_command_and_keep_every_field() {
    for domain in DOMAINS {
        for (there, name) in [(rule(1, "web"), "web"), (internet_rule(), "surf")] {
            let there = &there;
            let number = if name == "web" { 1 } else { 2 };
            // A deletion signs in twice.
            let world = done(World::new(9));
            let run = |words: &str, stdin: &str| {
                let words =
                    format!("{domain} security rules {words} --rulebase post --output json");
                world.run_with(&words, stdin)
            };
            let about = format!("{domain} {name}");
            let list = std::slice::from_ref(there);

            let first = texas(RULES, "100", "0").query("position", "post");
            world.expect(first, all(list));
            assert_eq!(
                data(&run("list --folder Texas", "")),
                json!([there]),
                "{about}"
            );
            world.expect(one(number), there.clone());
            world.expect(in_rulebase("post"), all(list));
            assert_eq!(
                data(&run(&format!("get {}", id(number)), "")),
                *there,
                "{about}"
            );

            let post = Expect::post(RULES).query("position", "post");
            world.expect(post.json(sent(there)), there.clone());
            let created = run("create --file -", &exported(there, "post").to_string());
            assert_eq!(data(&created), *there, "{about}");
            assert!(created.stderr_text().contains(NOT_MOVED), "{about}");
            assert!(created.stderr_text().ends_with(NOT_LIVE), "{about}");

            let mut changed = there.clone();
            changed["description"] = "All".into();
            world.expect(called(name, "post"), all(list));
            world.expect(one(number), there.clone());
            world.expect(put(number, "post", &changed), changed.clone());
            let updated = run(
                &format!("update {name} --description All --folder Texas"),
                "",
            );
            assert_eq!(data(&updated), changed, "{about}");

            // What the file leaves out is not sent.
            let short = json!({"id": id(number), "name": name, "folder": "Texas"});
            world.expect(one(number), there.clone());
            world.expect(in_rulebase("post"), all(list));
            world.expect(put(number, "post", &short), short.clone());
            let replaced = run(
                &format!("replace {} --file -", id(number)),
                &short.to_string(),
            );
            assert_eq!(data(&replaced), short, "{about}");

            world.expect(in_rulebase("post"), all(list));
            let export = run("export --folder Texas", "");
            let file = data(&export);
            assert_eq!(file, json!([exported(there, "post")]), "{about}");
            world.expect(in_rulebase("post"), all(list));
            let same = run("import --file -", &file.to_string());
            assert_eq!(data(&same)[0]["result"], "unchanged", "{about}");
            assert!(same.stderr_text().contains(NOT_MOVED), "{about}");

            world.expect(one(number), there.clone());
            world.expect(in_rulebase("post"), all(list));
            let delete = Expect::delete(format!("{RULES}/{}", id(number)));
            world.expect_empty(delete.query("position", "post"));
            let deleted = run(&format!("delete {} --force", id(number)), "");
            let label = format!(
                "deleted the security rule {name} (ID {}) in the rulebase post of the folder Texas\n",
                id(number)
            );
            assert_eq!(deleted.stderr_text(), label + NOT_LIVE, "{about}");
            world.done();
        }
    }
}

#[test]
fn the_flags_set_every_field_of_an_ordinary_rule() {
    let world = done(World::new(1));
    let mut made = rule(1, "web");
    for name in ["policy_type", "enabled_devices", "not_known_to_scm"] {
        made.as_object_mut().map(|fields| fields.remove(name));
    }
    made["profile_setting"] = json!({"group": ["best"]});
    made["to"] = json!(["untrust", "dmz"]);
    let post = Expect::post(RULES).query("position", "pre");
    world.expect(post.json(sent(&made)), made.clone());
    let mut words = vec!["firewalls", "security", "rules", "create"];
    words.extend(["--rulebase", "pre", "--folder", "Texas", "--name", "web"]);
    words.extend(["--action", "allow", "--from", "trust", "--to", "untrust"]);
    words.extend(["--to", "dmz", "--source", "any", "--negate-source", "false"]);
    // A distinguished name has commas.
    words.extend(["--source-user", "cn=staff,dc=shop,dc=example"]);
    words.extend(["--source-hip", "any", "--destination", "web-01"]);
    words.extend(["--negate-destination", "false", "--destination-hip", "any"]);
    words.extend(["--application", "ssl", "--category", "any"]);
    words.extend(["--service", "application-default", "--tag", "shop"]);
    words.extend(["--description", "The shop", "--disabled", "false"]);
    words.extend(["--schedule", "work", "--log-setting", "all"]);
    words.extend(["--log-start", "false", "--log-end", "true"]);
    words.extend(["--profile-group", "best", "--output", "json"]);
    let created = world.run_words(&words);
    assert_eq!(data(&created), made);
    let says = "created the security rule web in the rulebase pre of the folder Texas\n";
    let stderr = created.stderr_text();
    assert_eq!(stderr, format!("{says}{NOT_MOVED}{NOT_LIVE}"));

    for flag in ["from", "source", "application", "service", "tag"] {
        let words =
            format!("sase security rules update web --folder Texas --rulebase pre --{flag} a,b");
        let error = failure(&world.run(&words), 2);
        assert!(error.contains("without a comma"), "{flag}: {error}");
    }
    world.done();
}

/// Not even an ID says which rulebase is meant.
#[test]
fn no_command_goes_without_a_rulebase() {
    let world = done(World::new(0));
    for words in [
        "list --folder Texas".to_owned(),
        format!("get {}", id(1)),
        "create --name web --folder Texas".into(),
        format!("update {} --disabled true", id(1)),
        format!("replace {} --file -", id(1)),
        format!("delete {} --force", id(1)),
        format!("move {} --top", id(1)),
        "export --folder Texas".into(),
        "import --file -".into(),
    ] {
        let error = failure(&world.run(&format!("firewalls security rules {words}")), 2);
        assert!(error.contains("`--rulebase"), "{words}: {error}");
    }
    world.done();
}

/// The service finds a rule by its ID whatever the rulebase, so its list has to tell.
#[test]
fn a_rule_of_the_other_rulebase_is_not_found_by_its_id() {
    let world = done(World::new(9));
    let there = rule(1, "web");
    let file = json!({"name": "web", "folder": "Texas"}).to_string();
    let other = rule(2, "db");
    for (words, container) in [
        ("get", ""),
        ("update --disabled true", ""),
        ("update --disabled true", " --folder Texas"),
        ("replace --file -", ""),
        ("delete --force", ""),
        ("delete --dry-run", ""),
        ("export", ""),
        ("move --top", ""),
        ("move --bottom --dry-run", " --folder Texas"),
    ] {
        world.expect(one(1), there.clone());
        world.expect(in_rulebase("pre"), all(std::slice::from_ref(&other)));
        let (verb, flags) = words.split_once(' ').unwrap_or((words, ""));
        let words = format!(
            "sase security rules {verb} {} {flags} --rulebase pre{container}",
            id(1)
        );
        let error = failure(&world.run_with(&words, &file), 1);
        let says = format!(
            "the security rule web (ID {}) in the folder Texas is not in the list of the rulebase pre",
            id(1)
        );
        assert!(error.contains(&says), "{words}: {error}");
        assert!(!error.contains("not live"), "{words}: {error}");
    }
    world.done();
}

/// Without a container there is no list to look in, so the rule itself is all that can tell.
#[test]
fn get_says_if_the_rulebase_of_a_rule_is_not_known() {
    let world = done(World::new(3));
    let words = format!(
        "sase security rules get {} --rulebase pre --output json",
        id(1)
    );
    let mut there = rule(1, "web");
    there.as_object_mut().map(|fields| fields.remove("folder"));

    world.expect(one(1), exported(&there, "post"));
    let error = failure(&world.run(&words), 1);
    assert!(
        error.contains("says that it is in another rulebase than pre"),
        "{error}"
    );

    world.expect(one(1), there.clone());
    let run = world.run(&words);
    assert_eq!(data(&run), there);
    let says = format!(
        "the security rule web (ID {}) names no folder, snippet or device, so scm could not check that it is in \
         the rulebase pre\n",
        id(1)
    );
    assert_eq!(run.stderr_text(), says);

    let there = exported(&there, "pre");
    world.expect(one(1), there.clone());
    let run = world.run(&words);
    assert_eq!(data(&run), there);
    assert_eq!(run.stderr_text(), "");
    world.done();
}

#[test]
fn a_name_is_looked_for_in_one_rulebase_only() {
    let world = done(World::new(1));
    world.expect_status(called("web", "pre"), 404, json!({}));
    let words = "sase security rules delete web --folder Texas --rulebase pre --force";
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("there is no security rule with that name or ID in the rulebase pre"),
        "{error}"
    );
    world.done();
}

/// If the service says the rulebase of a rule, that counts as well.
#[test]
fn a_list_with_a_rule_of_another_rulebase_is_an_error() {
    let world = done(World::new(1));
    let list = [rule(1, "web"), exported(&rule(2, "db"), "post")];
    world.expect(in_rulebase("pre"), all(&list));
    let words = "sase security rules export --folder Texas --rulebase pre";
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("the list of the rulebase pre has a rule that says that it is in another"),
        "{error}"
    );
    world.done();
}

/// `--retarget` does not change that either.
#[test]
fn a_file_of_the_other_rulebase_is_refused() {
    let world = done(World::new(0));
    let file = exported(&rule(1, "web"), "post").to_string();
    for words in [
        "create --file -".to_owned(),
        format!("replace {} --file -", id(1)),
        "import --file -".into(),
        "import --file - --dry-run".into(),
        "import --file - --folder Ohio --retarget".into(),
    ] {
        let words = format!("firewalls security rules {words} --rulebase pre");
        let error = failure(&world.run_with(&words, &file), 1);
        assert!(
            error.contains("it names another rulebase than `--rulebase pre`"),
            "{words}: {error}"
        );
    }
    world.done();
}

#[test]
fn every_message_names_the_rulebase() {
    let world = done(World::new(6));
    let there = rule(1, "web");
    let list = std::slice::from_ref(&there);
    let run = |words: &str, stdin: &str| {
        let words = format!("firewalls security rules {words} --folder Texas --rulebase pre");
        let run = world.run_with(&words, stdin);
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        run.stderr_text().into_owned()
    };
    let label = format!(
        "the security rule web (ID {}) in the rulebase pre of the folder Texas",
        id(1)
    );

    world.expect(texas(RULES, "100", "0").query("position", "pre"), all(&[]));
    assert_eq!(run("list", ""), ORDER);

    let says = run("create --name web --dry-run", "");
    let would = "dry run: would create the security rule web in the rulebase pre of the folder Texas; nothing \
                 changed\n";
    assert_eq!(says, format!("{would}{NOT_MOVED}{NOT_LIVE}"));

    world.expect(called("web", "pre"), all(list));
    world.expect(one(1), there.clone());
    let says = run("update web --disabled true --dry-run", "");
    assert!(says.starts_with(&format!("dry run: would update {label};")));

    world.expect(called("web", "pre"), all(list));
    let says = run("delete web --dry-run", "");
    assert!(says.starts_with(&format!("dry run: would delete {label};")));

    world.expect(in_rulebase("pre"), all(list));
    let file = world.sandbox.root().join("rules.yaml");
    let says = run(&format!("export --to-file {}", file.display()), "");
    assert!(
        says.starts_with("exported 1 security rule from the rulebase pre\n"),
        "{says}"
    );
    assert!(says.contains("not the whole policy"), "{says}");

    world.expect(in_rulebase("pre"), all(list));
    let says = run(&format!("import --file {} --dry-run", file.display()), "");
    let end = "dry run: nothing changed in the rulebase pre\n";
    assert_eq!(says, format!("{end}{NOT_MOVED}"));

    world.expect(in_rulebase("pre"), all(list));
    let says = run(&format!("import --file {}", file.display()), "");
    assert_eq!(
        says,
        format!("this import was for the rulebase pre\n{NOT_MOVED}")
    );
    world.done();
}

/// Nobody knows then what is in the rulebase, so the error says which one it was.
#[test]
fn a_failed_change_names_the_rulebase_and_is_not_sent_again() {
    let world = done(World::new(2));
    let post = Expect::post(RULES).query("position", "post").any_body();
    world.expect_status(post, 503, json!({}));
    let words = "sase security rules create --name web --folder Texas --rulebase post";
    let error = failure(&world.run(words), 1);
    let says = "the service may already have acted on it in the rulebase post";
    assert!(error.contains(says), "{error}");

    world.expect(called("web", "post"), all(&[rule(1, "web")]));
    let body = json!({"destination": "top", "rulebase": "post"});
    world.expect_status(moved(1, body), 503, json!({}));
    let words = "sase security rules move web --top --folder Texas --rulebase post";
    let error = failure(&world.run(words), 1);
    assert!(error.contains(says), "{error}");
    world.done();
}

#[test]
fn a_rule_moves_to_an_end_or_beside_another() {
    let world = done(World::new(8));
    let (web, db) = (&rule(1, "web"), &rule(2, "db"));
    let label = |number: usize, name: &str| {
        let id = id(number);
        format!("the security rule {name} (ID {id}) in the rulebase pre of the folder Texas")
    };
    let (this, other) = (label(1, "web"), label(2, "db"));
    let both = [web.clone(), db.clone()];
    for (flags, body, place) in [
        (
            "--top",
            json!({"destination": "top"}),
            "to the top".to_owned(),
        ),
        (
            "--bottom",
            json!({"destination": "bottom"}),
            "to the bottom".into(),
        ),
        (
            "--before db",
            json!({"destination": "before", "destination_rule": id(2)}),
            format!("to the place before {other}"),
        ),
        (
            "--after db",
            json!({"destination": "after", "destination_rule": id(2)}),
            format!("to the place after {other}"),
        ),
    ] {
        for dry in [false, true] {
            world.expect(called("web", "pre"), all(std::slice::from_ref(web)));
            if flags.ends_with("db") {
                world.expect(called("db", "pre"), all(std::slice::from_ref(db)));
            }
            let mut words =
                format!("firewalls security rules move web {flags} --folder Texas --rulebase pre");
            let says = if dry {
                words.push_str(" --dry-run");
                format!("dry run: would move {this} {place}; nothing changed\n{NOT_LIVE}")
            } else {
                let mut body = body.clone();
                body["rulebase"] = "pre".into();
                world.expect(moved(1, body), json!({}));
                format!(
                    "about to move {this} {place}\n`move` is done for {this}, {place}\n{NOT_LIVE}"
                )
            };
            let run = world.run(&words);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert_eq!(run.stderr_text(), says, "{words}");
            assert_eq!(run.stdout_text(), "");
        }
    }
    world.done();

    // With only an ID, the other rule is looked for where the first one lives, also if it is an ID.
    let world = done(World::new(2));
    for other in ["db".to_owned(), id(2)] {
        world.expect(one(1), web.clone());
        world.expect(in_rulebase("pre"), all(&both));
        if other == "db" {
            world.expect(called("db", "pre"), all(std::slice::from_ref(db)));
        } else {
            world.expect(one(2), db.clone());
            world.expect(in_rulebase("pre"), all(&both));
        }
        let body = json!({"destination": "after", "destination_rule": id(2), "rulebase": "pre"});
        world.expect(moved(1, body), json!({}));
        let run = world.run(&format!(
            "sase security rules move {} --after {other} --rulebase pre",
            id(1)
        ));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    world.done();
}

#[test]
fn a_rule_moves_beside_no_rule_that_is_not_there() {
    let world = done(World::new(5));
    let web = rule(1, "web");
    let words = |other: &str| {
        format!(
            "sase security rules move web --before {other} --folder Texas --rulebase pre --dry-run"
        )
    };
    let find = || world.expect(called("web", "pre"), all(std::slice::from_ref(&web)));

    find();
    world.expect_status(called("db", "pre"), 404, json!({}));
    let error = failure(&world.run(&words("db")), 1);
    assert!(
        error.contains(
            "`--before`: there is no security rule with that name or ID in the rulebase pre"
        ),
        "{error}"
    );

    // One of the other rulebase.
    find();
    world.expect(one(2), rule(2, "db"));
    world.expect(in_rulebase("pre"), all(std::slice::from_ref(&web)));
    let error = failure(&world.run(&words(&id(2))), 1);
    assert!(
        error.contains("is not in the list of the rulebase pre"),
        "{error}"
    );

    // An inherited one.
    let mut inherited = rule(2, "db");
    inherited["folder"] = "All".into();
    find();
    world.expect(called("db", "pre"), all(&[inherited]));
    let error = failure(&world.run(&words("db")), 1);
    assert!(
        error.contains("in the folder All") && error.contains("same container"),
        "{error}"
    );

    // One that the service made.
    let mut of_service = rule(2, "db");
    of_service
        .as_object_mut()
        .map(|fields| fields.remove("folder"));
    find();
    world.expect(called("db", "pre"), all(&[of_service]));
    let error = failure(&world.run(&words("db")), 1);
    assert!(error.contains("names no folder"), "{error}");

    // The rule itself, by another word for it.
    find();
    world.expect(one(1), web.clone());
    world.expect(in_rulebase("pre"), all(std::slice::from_ref(&web)));
    let error = failure(&world.run(&words(&id(1))), 2);
    assert!(error.contains("`--before` names the same"), "{error}");
    world.done();

    let world = done(World::new(0));
    let error = failure(&world.run(&words("web")), 2);
    assert!(error.contains("`--before` names the same"), "{error}");
    for flags in ["", "--top --bottom", "--top --after db"] {
        let run = world.run(&format!(
            "sase security rules move web {flags} --folder Texas --rulebase pre"
        ));
        failure(&run, 2);
    }
    world.done();
}

#[test]
fn a_rule_that_the_service_made_is_not_moved() {
    let world = done(World::new(1));
    let mut of_service = rule(1, "web");
    of_service
        .as_object_mut()
        .map(|fields| fields.remove("folder"));
    world.expect(one(1), of_service);
    let words = format!("sase security rules move {} --top --rulebase pre", id(1));
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("names no folder"), "{error}");
    world.done();
}

/// A rule of a snippet is listed with the folder that the snippet is attached to, and lives in the snippet.
#[test]
fn a_rule_of_a_snippet_is_looked_for_in_the_snippet() {
    let world = done(World::new(1));
    let mut there = rule(1, "web");
    there["snippet"] = "branch".into();
    let list = Expect::get(RULES).query("snippet", "branch");
    let list = list.query("limit", "200").query("offset", "0");
    world.expect(one(1), there.clone());
    world.expect(list.query("position", "post"), all(&[there.clone()]));
    let mut changed = there.clone();
    changed["disabled"] = true.into();
    let mut body = changed.clone();
    body.as_object_mut().map(|fields| fields.remove("folder"));
    world.expect(put(1, "post", &body), changed);
    let run = world.run(&format!(
        "sase security rules update {} --disabled true --rulebase post",
        id(1)
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(
        run.stderr_text().ends_with(&format!(
            "updated the security rule web (ID {}) in the snippet branch\n{NOT_LIVE}",
            id(1)
        )),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// The SDK takes a `device` that is an object in an answer, and only a text in a change.
#[test]
fn a_device_that_is_no_text_stops_no_change() {
    let world = done(World::new(1));
    let mut there = rule(1, "web");
    there["device"] = json!({});
    world.expect(called("web", "pre"), all(std::slice::from_ref(&there)));
    world.expect(one(1), there);
    let mut changed = rule(1, "web");
    changed["disabled"] = true.into();
    world.expect(put(1, "pre", &changed), changed);
    let words = "sase security rules update web --disabled true --folder Texas --rulebase pre";
    let run = world.run(words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// So an export can always be imported again, and so can the rule as the service sent it.
#[test]
fn a_device_that_is_no_text_stops_no_file() {
    let world = done(World::new(4));
    let mut there = rule(1, "web");
    there["device"] = json!({});
    let list = std::slice::from_ref(&there);

    world.expect(in_rulebase("pre"), all(list));
    let export =
        world.run("sase security rules export --folder Texas --rulebase pre --output json");
    let file = data(&export);
    assert_eq!(file, json!([exported(&rule(1, "web"), "pre")]));

    for file in [&file, &json!([there])] {
        world.expect(in_rulebase("pre"), all(list));
        let words = "sase security rules import --file - --rulebase pre --output json";
        let run = world.run_with(words, &file.to_string());
        assert_eq!(data(&run)[0]["result"], "unchanged");
    }

    world.expect(one(1), there.clone());
    world.expect(in_rulebase("pre"), all(list));
    world.expect(put(1, "pre", &rule(1, "web")), rule(1, "web"));
    let words = format!(
        "sase security rules replace {} --file - --rulebase pre",
        id(1)
    );
    let run = world.run_with(&words, &there.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    let words = "sase security rules create --file - --rulebase pre --dry-run --output json";
    let run = world.run_with(words, &there.to_string());
    assert_eq!(data(&run).get("device"), None);

    // A number is a name without its quotes.
    there["device"] = 7.into();
    let words = "sase security rules import --file - --rulebase pre";
    let error = failure(&world.run_with(words, &there.to_string()), 1);
    assert!(error.contains("`device` must be text"), "{error}");
    world.done();
}

/// What only a file can set is shown too, or a dry run would hide what an internet rule lets pass.
#[test]
fn the_default_output_shows_what_only_a_file_sets() {
    let world = done(World::new(3));
    let mut there = internet_rule();
    let more = json!({
        "negate_user": true, "devices": ["laptop"], "block_web_application": ["chat"],
        "allow_web_application": [{"name": "mail"}], "default_profile_settings": {"dlp": "strict"},
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        there[name] = value.clone();
    }
    let everything = [
        "Internet",
        "PA-1",
        "laptop",
        "news",
        "games",
        "chat",
        "mail",
        "strict",
        "log_sessions",
        "anti_spyware",
    ];
    world.expect(one(2), there.clone());
    world.expect(in_rulebase("pre"), all(std::slice::from_ref(&there)));
    let get = world.run(&format!(
        "sase security rules get {} --rulebase pre --output pretty",
        id(2)
    ));
    assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
    for text in everything {
        assert!(
            get.stdout_text().contains(text),
            "{text}: {}",
            get.stdout_text()
        );
    }

    let mut changed = there.clone();
    changed["block_url_category"] = json!(["gambling"]);
    world.expect(one(2), there.clone());
    world.expect(in_rulebase("pre"), all(std::slice::from_ref(&there)));
    let words = format!(
        "sase security rules replace {} --file - --rulebase pre --dry-run --output pretty",
        id(2)
    );
    let run = world.run_with(&words, &changed.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let shown = run.stdout_text();
    assert!(
        shown.contains("gambling") && !shown.contains("games"),
        "{shown}"
    );

    let mut ordinary = rule(1, "web");
    ordinary["tenant_restrictions"] = json!(["shop-only"]);
    world.expect(called("web", "pre"), all(std::slice::from_ref(&ordinary)));
    world.expect(one(1), ordinary);
    let words = "sase security rules get web --folder Texas --rulebase pre --output pretty";
    let get = world.run(words);
    assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
    let shown = get.stdout_text();
    assert!(
        shown.contains("PA-1") && shown.contains("shop-only"),
        "{shown}"
    );
    assert!(!shown.contains("URL categories"), "{shown}");
    world.done();
}

#[test]
fn the_list_shows_the_rules_in_the_order_of_the_service() {
    let world = done(World::new(1));
    let list = [rule(2, "web"), rule(1, "db")];
    world.expect(
        texas(RULES, "100", "0").query("position", "pre"),
        all(&list),
    );
    let run = world.run("sase security rules list --folder Texas --rulebase pre --output table");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let table = run.stdout_text();
    assert!(table.find("web") < table.find("db"), "{table}");
    assert!(
        table.contains("Action") && table.contains("Disabled"),
        "{table}"
    );
    world.done();
}

#[test]
fn an_import_creates_changes_and_moves_nothing() {
    let world = done(World::new(1));
    let web = rule(1, "web");
    let mut changed = web.clone();
    changed["action"] = "deny".into();
    let file =
        json!([{"name": "first", "folder": "Texas", "action": "drop"}, exported(&changed, "pre")]);
    world.expect(in_rulebase("pre"), all(std::slice::from_ref(&web)));
    let body = json!({"name": "first", "folder": "Texas", "action": "drop"});
    let mut made = body.clone();
    made["id"] = id(3).into();
    let post = Expect::post(RULES).query("position", "pre");
    world.expect(post.json(body), made);
    world.expect(one(1), web);
    world.expect(put(1, "pre", &changed), changed);
    let words = "sase security rules import --file - --rulebase pre --output json";
    let run = world.run_with(words, &file.to_string());
    let report = data(&run);
    assert_eq!(report[0]["result"], "created");
    assert_eq!(report[1]["result"], "updated");
    assert!(
        run.stderr_text().contains(NOT_MOVED),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn the_help_says_what_nobody_knows() {
    let world = done(World::new(0));
    let help = |verb: &str| {
        let run = world.run(&format!("sase security rules {verb} --help"));
        run.stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    for verb in ["", "list"] {
        assert!(help(verb).contains("Rules of both rulebases reached a firewall"));
        assert!(help(verb).contains("A rule that matches traffic was not tried"));
        assert!(!help(verb).contains("only lists were read"));
    }
    assert!(help("create").contains("internet rule"));
    assert!(help("update").contains("The last change wins"));
    assert!(help("import").contains("neither `create` nor `import` moves one"));
    assert!(help("export").contains("not the whole policy"));
    assert!(help("move").contains("Move one security rule"));
    assert!(help("move").contains("put a rule only before the last of four places"));
    world.done();
}
