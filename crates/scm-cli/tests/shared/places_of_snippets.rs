//! Entries in the lists of rules that are no rules but probably the places of attached snippets, for all seven kinds
//! of rule. On 2026-12-26 a real tenant had them at the start of the rulebase `pre` of its folders, with nothing but `id`, `name`,
//! `folder` and, for security rules, `policy_type`. The fixture refuses every request that a test does not name, so a
//! refused command changed nothing.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::{DOMAINS, World, data, done, failure, id, page, texas};

const PROBABLY: &str = "no rule but probably the place of a snippet";
const SEVERAL: &str = "no rules but probably the places of snippets";

struct Kind {
    words: &'static str,
    path: &'static str,
    has_rulebase: bool,
    has_move: bool,
    in_both_domains: bool,
}

const fn kind(words: &'static str, path: &'static str) -> Kind {
    Kind {
        words,
        path,
        has_rulebase: true,
        has_move: true,
        in_both_domains: true,
    }
}

const SECURITY: Kind = kind("security rules", "/config/security/v1/security-rules");

const KINDS: [Kind; 7] = [
    SECURITY,
    kind(
        "security decryption-rules",
        "/config/security/v1/decryption-rules",
    ),
    kind(
        "security app-override-rules",
        "/config/security/v1/app-override-rules",
    ),
    kind(
        "security auth-rules",
        "/config/identity/v1/authentication-rules",
    ),
    kind("network qos-rules", "/config/network/v1/qos-policy-rules"),
    Kind {
        has_move: false,
        in_both_domains: false,
        ..kind("network nat-rules", "/config/network/v1/nat-rules")
    },
    Kind {
        has_rulebase: false,
        has_move: false,
        in_both_domains: false,
        ..kind("network pbf-rules", "/config/network/v1/pbf-rules")
    },
];

impl Kind {
    fn place(&self, number: usize, name: &str) -> Value {
        let mut place = json!({"id": id(number), "name": name, "folder": "Texas"});
        if self.words == SECURITY.words {
            place["policy_type"] = "Security".into();
        }
        place
    }

    /// What makes a new rule in a file.
    fn in_file(&self, name: &str) -> Value {
        let mut new = json!({"name": name, "folder": "Texas", "disabled": true});
        if self.words == "security app-override-rules" {
            new["application"] = "any".into();
            new["port"] = "80".into();
            new["protocol"] = "tcp".into();
        }
        new
    }

    /// The first page, or with `200` the whole list as every command but `list` asks for it.
    fn list(&self, limit: &str) -> Expect {
        let list = texas(self.path, limit, "0");
        if self.has_rulebase {
            list.query("position", "pre")
        } else {
            list
        }
    }

    fn get(&self, number: usize) -> Expect {
        Expect::get(format!("{}/{}", self.path, id(number)))
    }

    fn run(&self, world: &World, domain: &str, words: &str, stdin: &str) -> Run {
        let rulebase = if self.has_rulebase {
            "--rulebase pre"
        } else {
            ""
        };
        let words = format!("{domain} {} {words} {rulebase} --output json", self.words);
        world.run_with(&words, stdin)
    }
}

/// A rule with as little as makes it one.
fn rule(number: usize, name: &str) -> Value {
    json!({"id": id(number), "name": name, "folder": "Texas", "disabled": true})
}

fn all(items: &[Value]) -> Value {
    page(0, items, items.len())
}

#[test]
fn list_and_get_show_them_and_say_what_they_probably_are() {
    for kind in &KINDS {
        for domain in DOMAINS {
            if domain == "sase" && !kind.in_both_domains {
                continue;
            }
            let about = format!("{domain} {}", kind.words);
            let (first, second) = (kind.place(1, "best"), kind.place(2, "vendor"));
            let world = done(World::new(4));
            let items = [first.clone(), second, rule(3, "web")];
            world.expect(kind.list("100"), all(&items));
            let list = kind.run(&world, domain, "list --folder Texas", "");
            assert_eq!(data(&list), json!(items), "{about}");
            let says = format!("the list has 2 entries that are {SEVERAL}");
            let stderr = list.stderr_text();
            assert!(stderr.contains(&says), "{about}: {stderr}");

            world.expect(kind.list("100"), all(&items[1..]));
            let list = kind.run(&world, domain, "list --folder Texas", "");
            assert_eq!(data(&list), json!(items[1..]), "{about}");
            let says = format!("the list has 1 entry that is {PROBABLY}");
            let stderr = list.stderr_text();
            assert!(stderr.contains(&says), "{about}: {stderr}");

            world.expect(kind.list("100"), all(&items[2..]));
            let list = kind.run(&world, domain, "list --folder Texas", "");
            assert!(!list.stderr_text().contains("snippet"), "{about}");

            world.expect(kind.list("200").query("name", "best"), all(&items[..1]));
            world.expect(kind.get(1), first.clone());
            let get = kind.run(&world, domain, "get best --folder Texas", "");
            assert_eq!(data(&get), first, "{about}");
            let stderr = get.stderr_text();
            assert!(stderr.contains(PROBABLY), "{about}: {stderr}");
            world.done();
        }
    }
}

/// By its name and by its ID, for which the service is asked in another way.
#[test]
fn every_change_of_one_is_refused_before_anything_is_sent() {
    for kind in &KINDS {
        let file = kind.in_file("best").to_string();
        let place = kind.place(1, "best");
        let mut commands = vec![
            "update --disabled true",
            "replace --file -",
            "delete --force",
            "export",
        ];
        if kind.has_move {
            commands.push("move --top");
        }
        // The kinds share what these do, and each takes a while.
        if kind.words == SECURITY.words {
            commands.extend(["update --name other", "update --disabled true --dry-run"]);
            commands.extend(["replace --file - --dry-run", "delete --dry-run"]);
            commands.push("move --bottom --dry-run");
        }
        for command in commands {
            let (verb, flags) = command.split_once(' ').unwrap_or((command, ""));
            let refused = |item: &str, expects: Vec<(Expect, Value)>| {
                let world = done(World::new(1));
                for (expect, answer) in expects {
                    world.expect(expect, answer);
                }
                let words = format!("{verb} {item} {flags}");
                let error = failure(&kind.run(&world, "firewalls", &words, &file), 1);
                assert!(error.contains(PROBABLY), "{} {words}: {error}", kind.words);
                world.done();
            };
            let list = all(std::slice::from_ref(&place));
            let mut by_name = vec![(kind.list("200").query("name", "best"), list.clone())];
            if !["delete", "move"].contains(&verb) {
                by_name.push((kind.get(1), place.clone()));
            }
            refused("best --folder Texas", by_name);
            let mut by_id = vec![(kind.get(1), place.clone())];
            if kind.has_rulebase {
                by_id.push((kind.list("200"), list));
            }
            refused(&id(1), by_id);
        }
    }
}

#[test]
fn no_rule_is_moved_next_to_one() {
    for kind in KINDS.iter().filter(|kind| kind.has_move) {
        for (flags, by_name) in [
            ("--before best", true),
            ("--after best --dry-run", true),
            (&*format!("--after {}", id(1)), false),
        ] {
            let world = done(World::new(1));
            let place = kind.place(1, "best");
            let items = [place.clone(), rule(3, "web")];
            world.expect(kind.list("200").query("name", "web"), all(&items[1..]));
            if by_name {
                world.expect(kind.list("200").query("name", "best"), all(&items[..1]));
            } else {
                world.expect(kind.get(1), place);
                world.expect(kind.list("200"), all(&items));
            }
            let words = format!("move web {flags} --folder Texas");
            let error = failure(&kind.run(&world, "firewalls", &words, ""), 1);
            let flag = flags.split_whitespace().next().unwrap_or_default();
            assert!(
                error.contains(PROBABLY) && error.contains(&format!("`{flag}`")),
                "{} {words}: {error}",
                kind.words
            );
            world.done();
        }
    }
}

#[test]
fn an_export_leaves_them_out_and_says_how_many() {
    for kind in &KINDS {
        let world = done(World::new(1));
        let items = [
            kind.place(1, "best"),
            kind.place(2, "vendor"),
            rule(3, "web"),
        ];
        world.expect(kind.list("200"), all(&items));
        let export = kind.run(&world, "firewalls", "export --folder Texas", "");
        let mut web = rule(3, "web");
        if kind.has_rulebase {
            web["rulebase"] = "pre".into();
        }
        assert_eq!(data(&export), json!([web]), "{}", kind.words);
        let says = format!("left out 2 entries that are {SEVERAL}");
        let stderr = export.stderr_text();
        assert!(stderr.contains(&says), "{}: {stderr}", kind.words);
        world.done();
    }
}

/// The other rule in the file is new, and would be created if the import went on.
#[test]
fn an_import_with_one_changes_nothing_at_all() {
    for kind in &KINDS {
        let new = kind.in_file("web");
        let there = [kind.place(1, "best"), rule(3, "db")];
        let onto = json!({"name": "best", "folder": "Texas", "disabled": true});
        let renamed = json!({"id": id(1), "name": "other", "folder": "Texas", "disabled": true});
        for item in [onto, renamed, kind.place(1, "best")] {
            for flags in ["", "--dry-run"] {
                let world = done(World::new(1));
                world.expect(kind.list("200"), all(&there));
                let file = json!([new, item]).to_string();
                let words = format!("import --file - {flags}");
                let error = failure(&kind.run(&world, "firewalls", &words, &file), 1);
                assert!(
                    error.contains("nothing was imported")
                        && error.contains("item 2: ")
                        && error.contains(PROBABLY),
                    "{}: {error}",
                    kind.words
                );
                world.done();
            }
        }

        // One in a file that scm exported before it knew them would become a new rule elsewhere.
        let world = done(World::new(1));
        world.expect(kind.list("200"), all(&there[1..]));
        let mut old = kind.place(1, "best");
        old["folder"] = "Ohio".into();
        if kind.has_rulebase {
            old["rulebase"] = "pre".into();
        }
        let words = "import --file - --folder Texas --retarget";
        let file = json!([new, old]).to_string();
        let error = failure(&kind.run(&world, "firewalls", words, &file), 1);
        assert!(
            error.contains("nothing was imported") && error.contains(PROBABLY),
            "{}: {error}",
            kind.words
        );
        world.done();
    }
}

/// Only what says where an entry is makes no rule of it, and nothing that is null.
#[test]
fn where_an_entry_is_makes_no_rule_of_it_and_any_setting_does() {
    let refused = |more: Value| {
        let mut entry = SECURITY.place(1, "best");
        for (name, value) in more.as_object().into_iter().flatten() {
            entry[name] = value.clone();
        }
        let world = done(World::new(1));
        let list = SECURITY.list("200").query("name", "best");
        world.expect(list, all(&[entry]));
        let run = SECURITY.run(
            &world,
            "firewalls",
            "move best --top --dry-run --folder Texas",
            "",
        );
        world.done();
        let is_refused = run.stderr_text().contains(PROBABLY);
        assert_eq!(run.code(), Some(i32::from(is_refused)), "{more}");
        is_refused
    };
    for more in [
        json!({"snippet": "best"}),
        json!({"device": {}}),
        json!({"rulebase": "pre"}),
        json!({"description": null}),
        json!({"policy_type": null}),
    ] {
        assert!(refused(more.clone()), "{more}");
    }
    for more in [
        json!({"action": "allow"}),
        json!({"disabled": false}),
        json!({"tag": []}),
        json!({"not_known_to_scm": 1}),
    ] {
        assert!(!refused(more.clone()), "{more}");
    }
}

/// The service could answer with one that has the name of a rule.
#[test]
fn a_rule_with_the_name_of_one_is_reached_only_by_its_id() {
    let kind = &SECURITY;
    let items = [kind.place(1, "web"), rule(3, "web")];
    let world = done(World::new(2));
    world.expect(kind.list("200").query("name", "web"), all(&items));
    let error = failure(
        &kind.run(&world, "sase", "delete web --folder Texas --force", ""),
        1,
    );
    assert!(error.contains(&id(1)) && error.contains(&id(3)), "{error}");

    world.expect(kind.get(3), rule(3, "web"));
    world.expect(kind.list("200"), all(&items));
    let run = kind.run(&world, "sase", &format!("delete {} --dry-run", id(3)), "");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// Without the ID of the rule nothing says which is meant, and the new rule before it would be created.
#[test]
fn an_import_takes_a_rule_with_the_name_of_one_only_by_its_id() {
    let kind = &SECURITY;
    let there = [kind.place(1, "web"), rule(3, "web")];
    let with_id = |number: usize| {
        let mut item = kind.in_file("web");
        item["id"] = id(number).into();
        item
    };
    let import = |item: Value, flags: &str| {
        let world = done(World::new(1));
        world.expect(kind.list("200"), all(&there));
        let file = json!([kind.in_file("new"), item]).to_string();
        let words = format!("import --file - {flags}");
        let run = kind.run(&world, "firewalls", &words, &file);
        world.done();
        run
    };
    for item in [
        kind.in_file("web"),
        with_id(1),
        with_id(9),
        kind.place(9, "web"),
        // It has the ID of the rule, and is an entry without settings all the same.
        kind.place(3, "web"),
    ] {
        for flags in ["", "--dry-run"] {
            let error = failure(&import(item.clone(), flags), 1);
            assert!(
                error.contains("nothing was imported")
                    && error.contains("item 2: ")
                    && error.contains(PROBABLY),
                "{item} {flags}: {error}"
            );
        }
    }
    let run = import(with_id(3), "--dry-run");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// To name the folder of an inherited one would lead to the next refusal.
#[test]
fn an_inherited_one_is_refused_for_what_it_is() {
    let world = done(World::new(1));
    let mut inherited = SECURITY.place(1, "best");
    inherited["folder"] = "All".into();
    let list = SECURITY.list("200").query("name", "best");
    world.expect(list, all(&[inherited]));
    let words = "delete best --folder Texas --force";
    let error = failure(&SECURITY.run(&world, "firewalls", words, ""), 1);
    assert!(error.contains(PROBABLY), "{error}");
    world.done();
}
