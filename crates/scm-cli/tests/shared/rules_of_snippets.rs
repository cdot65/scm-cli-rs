//! Rules in a snippet. A real tenant (2026-12-26) gave one list of both rulebases there, whatever `position` asked for, and
//! no field said which rule was in which. In a folder the two lists were right.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{NOT_LIVE, World, data, done, failure, id, page, sent};

const RULES: &str = "/config/security/v1/security-rules";
const FOUND: &str = "the service does not say in which rulebase a rule of a snippet is, so this one may be in another \
                     than pre\n";

fn rule(number: usize, name: &str) -> Value {
    json!({"id": id(number), "name": name, "snippet": "branch", "action": "allow", "disabled": true})
}

fn list(path: &str, limit: &str) -> Expect {
    let list = Expect::get(path).query("snippet", "branch");
    let list = list.query("limit", limit).query("offset", "0");
    list.query("position", "pre")
}

fn called(name: &str) -> Expect {
    list(RULES, "200").query("name", name)
}

fn one(number: usize) -> Expect {
    Expect::get(format!("{RULES}/{}", id(number)))
}

fn all(items: &[Value]) -> Value {
    page(0, items, items.len())
}

/// The rule in a message, without a rulebase.
fn label(number: usize, name: &str) -> String {
    let id = id(number);
    format!("the security rule {name} (ID {id}) in the snippet branch")
}

#[test]
fn a_list_says_that_it_has_both_rulebases() {
    let kinds = [
        ("security rules", RULES),
        (
            "security decryption-rules",
            "/config/security/v1/decryption-rules",
        ),
        (
            "security app-override-rules",
            "/config/security/v1/app-override-rules",
        ),
        (
            "security auth-rules",
            "/config/identity/v1/authentication-rules",
        ),
        ("network qos-rules", "/config/network/v1/qos-policy-rules"),
        ("network nat-rules", "/config/network/v1/nat-rules"),
    ];
    let world = done(World::new(kinds.len()));
    for (words, path) in kinds {
        world.expect(list(path, "100"), all(&[]));
        let run = world.run(&format!(
            "firewalls {words} list --snippet branch --rulebase pre"
        ));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        assert_eq!(
            run.stderr_text(),
            "the list has the rules of both rulebases, because the service does not separate them in a snippet, in \
             the order in which the service sent it\n",
            "{words}"
        );
    }
    world.done();
}

#[test]
fn no_message_names_the_rulebase_of_a_rule_that_was_found() {
    let there = rule(1, "web");
    let mut changed = there.clone();
    changed["disabled"] = false.into();
    let web = label(1, "web");
    let path = format!("{RULES}/{}", id(1));
    // By its name in the snippet, and by its ID alone, where only the rule says that it is in one.
    for by_id in [false, true] {
        let world = done(World::new(6));
        let run = |verb: &str, flags: &str, stdin: &str| {
            let item = if by_id {
                world.expect(one(1), there.clone());
                world.expect(list(RULES, "200"), all(std::slice::from_ref(&there)));
                id(1)
            } else {
                world.expect(called("web"), all(std::slice::from_ref(&there)));
                if verb != "delete" {
                    world.expect(one(1), there.clone());
                }
                "web --snippet branch".into()
            };
            let words = format!("sase security rules {verb} {item} {flags} --rulebase pre");
            let run = world.run_with(&words, stdin);
            assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
            run.stderr_text().into_owned()
        };
        assert_eq!(run("get", "", ""), FOUND);

        let put = || {
            Expect::put(&path)
                .query("position", "pre")
                .json(sent(&changed))
        };
        world.expect(put(), changed.clone());
        let says = run("update", "--disabled false", "");
        assert_eq!(says, format!("{FOUND}updated {web}\n{NOT_LIVE}"));
        world.expect(put(), changed.clone());
        let says = run("replace", "--file -", &changed.to_string());
        assert_eq!(says, format!("{FOUND}replaced {web}\n{NOT_LIVE}"));

        let says = run("delete", "--dry-run", "");
        assert!(
            says.starts_with(&format!("{FOUND}dry run: would delete {web};")),
            "{says}"
        );
        world.expect_empty(Expect::delete(&path).query("position", "pre"));
        let says = run("delete", "--force", "");
        assert_eq!(says, format!("{FOUND}deleted {web}\n{NOT_LIVE}"));
        world.done();
    }
}

#[test]
fn an_error_does_not_name_the_rulebase_either() {
    let world = done(World::new(3));
    world.expect_status(called("web"), 404, json!({}));
    let words = "sase security rules delete web --snippet branch --rulebase pre --force";
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("there is no security rule with that name or ID;"),
        "{error}"
    );

    // Without `--snippet`, only the rule says it.
    let there = rule(1, "web");
    world.expect(one(1), there.clone());
    world.expect(list(RULES, "200"), all(std::slice::from_ref(&there)));
    let put = Expect::put(format!("{RULES}/{}", id(1))).query("position", "pre");
    world.expect_status(put.any_body(), 503, json!({}));
    let words = format!(
        "sase security rules update {} --disabled false --rulebase pre",
        id(1)
    );
    let error = failure(&world.run(&words), 1);
    assert!(error.contains("may already have acted on it"), "{error}");
    assert!(!error.contains("in the rulebase"), "{error}");

    // A new rule goes where the request says.
    let post = Expect::post(RULES).query("position", "pre").any_body();
    world.expect_status(post, 503, json!({}));
    let words = "sase security rules create --name web --snippet branch --rulebase pre";
    let error = failure(&world.run(words), 1);
    assert!(
        error.contains("may already have acted on it in the rulebase pre"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_new_rule_is_in_the_rulebase_that_was_typed() {
    let world = done(World::new(1));
    let there = rule(1, "web");
    let post = Expect::post(RULES).query("position", "post");
    world.expect(post.any_body(), there);
    let create = "sase security rules create --name web --snippet branch --rulebase post";
    for (flags, says) in [(" --dry-run", "dry run: would create"), ("", "created")] {
        let run = world.run(&format!("{create}{flags}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let says =
            format!("{says} the security rule web in the rulebase post of the snippet branch");
        assert!(
            run.stderr_text().starts_with(&says),
            "{}",
            run.stderr_text()
        );
    }
    world.done();
}

#[test]
fn an_export_writes_no_rulebase_and_an_import_goes_by_the_flag() {
    let world = done(World::new(4));
    let both = [rule(1, "web"), rule(2, "db")];
    world.expect(list(RULES, "200"), all(&both));
    let export = "firewalls security rules export";
    let run = world.run(&format!(
        "{export} --snippet branch --rulebase pre --output json"
    ));
    let file = data(&run);
    assert_eq!(file, json!(both));
    let note = "The rules of one container and rulebase are not the whole policy: those that the container inherits \
                apply as well, and in a folder or on a device those of the other rulebase.\n";
    assert_eq!(
        run.stderr_text(),
        format!(
            "the export has the rules of both rulebases and does not say which is in which, because the service does not \
             separate them in a snippet; sort them before an import elsewhere, because `import` puts every new one into \
             that of `--rulebase`\n{note}"
        )
    );

    // The same for one that only says itself that it is in a snippet.
    world.expect(one(1), both[0].clone());
    world.expect(list(RULES, "200"), all(&both));
    let to = world.sandbox.root().join("rule.json");
    let run = world.run(&format!(
        "{export} {} --rulebase pre --to-file {}",
        id(1),
        to.display()
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert_eq!(
        said,
        format!(
            "{FOUND}exported 1 security rule\nthe export names no rulebase, because the service does not say it for a \
             rule of a snippet; `import` puts a new one into that of `--rulebase`\n{note}"
        )
    );
    assert!(!std::fs::read_to_string(&to).unwrap().contains("rulebase"));

    let note = "in a snippet, the service does not say in which rulebase a rule is, so one that was there already may \
                be in another than post\n";
    let position = || {
        let list = Expect::get(RULES).query("snippet", "branch");
        let list = list.query("limit", "200").query("offset", "0");
        list.query("position", "post")
    };
    for flags in ["", " --snippet branch"] {
        world.expect(position(), all(&both[..1]));
        let post = Expect::post(RULES).query("position", "post");
        world.expect(post.json(sent(&both[1])), both[1].clone());
        let words = format!(
            "firewalls security rules import --file - --rulebase post{flags} --output json"
        );
        let run = world.run_with(&words, &file.to_string());
        let report = data(&run);
        assert_eq!(report[0]["result"], "unchanged");
        assert_eq!(report[1]["result"], "created");
        assert!(run.stderr_text().contains(note), "{}", run.stderr_text());
    }
    world.done();
}

/// It says so before anything is sent, and for a dry run too.
#[test]
fn a_move_beside_another_rule_says_that_they_may_be_apart() {
    let world = done(World::new(6));
    let (web, db) = (rule(1, "web"), rule(2, "db"));
    let (this, other) = (label(1, "web"), label(2, "db"));
    let apart = "scm cannot see whether both rules are in one rulebase, and nobody knows what the service does if they \
                 are not\n";
    for by_id in [false, true] {
        for (flags, place, is_beside) in [
            ("--before db", format!("to the place before {other}"), true),
            (
                "--after db --dry-run",
                format!("to the place after {other}"),
                true,
            ),
            ("--top", "to the top".to_owned(), false),
        ] {
            let item = if by_id {
                world.expect(one(1), web.clone());
                world.expect(list(RULES, "200"), all(&[web.clone(), db.clone()]));
                id(1)
            } else {
                world.expect(called("web"), all(std::slice::from_ref(&web)));
                "web --snippet branch".into()
            };
            if is_beside {
                world.expect(called("db"), all(std::slice::from_ref(&db)));
            }
            let is_dry = flags.contains("dry-run");
            if !is_dry {
                let path = format!("{RULES}/{}:move", id(1));
                world.expect(Expect::post(path).any_body(), json!({}));
            }
            let run = world.run(&format!(
                "sase security rules move {item} {flags} --rulebase pre"
            ));
            assert_eq!(run.code(), Some(0), "{flags}: {}", run.stderr_text());
            let apart = if is_beside { apart } else { "" };
            let then = if is_dry {
                format!("dry run: would move {this} {place}; nothing changed")
            } else {
                format!("about to move {this} {place}\n`move` is done for {this}, {place}")
            };
            let says = format!("{FOUND}{apart}{then}\n{NOT_LIVE}");
            assert_eq!(run.stderr_text(), says, "{flags}");
        }
    }
    world.done();
}

#[test]
fn the_help_of_every_command_says_it() {
    let world = done(World::new(0));
    for (words, has_it) in [
        ("security rules list", true),
        ("security rules create", true),
        ("security auth-rules move", true),
        ("network nat-rules export", true),
        ("network pbf-rules list", false),
        ("objects tags list", false),
    ] {
        let help = world.run(&format!("firewalls {words} --help"));
        let help = help.stdout_text().replace('\n', " ");
        let says = "In a snippet, `--rulebase` only decides where a new rule goes";
        assert_eq!(help.contains(says), has_it, "{words}: {help}");
    }
    world.done();
}
