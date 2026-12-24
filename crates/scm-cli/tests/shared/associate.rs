//! `setup snippets associate` and `disassociate`: they change the list of snippets of a folder. The question of
//! `disassociate` is tested in `crates/scm-cli-probe/tests/snippets.rs`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::folders::{PATH as FOLDERS, tree};
use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, whole};

const SNIPPETS: &str = "/config/setup/v1/snippets";
const REACH: &str = "the folder Texas, with 1 folder (Austin) and 1 firewall below it";

/// The folder Texas as the service sends it, with these snippets.
fn texas(snippets: &Value) -> Value {
    let mut folder = tree()[1].clone();
    folder["snippets"] = snippets.clone();
    folder["description"] = "South".into();
    folder["labels"] = json!(["b", "a"]);
    folder["not_known_to_scm"] = json!([1, {"deep": true}]);
    folder["children"] = json!([{"id": id(3), "name": "Austin"}]);
    folder
}

/// The same as a change sends it.
fn texas_sent(snippets: &Value) -> Value {
    json!({
        "name": "Texas", "parent": "All", "type": "container", "description": "South", "labels": ["b", "a"],
        "not_known_to_scm": [1, {"deep": true}], "snippets": snippets,
    })
}

fn snippet(name: &str, kind: &str) -> Value {
    json!({"id": id(7), "name": name, "type": kind})
}

fn one() -> Expect {
    Expect::get(format!("{FOLDERS}/{}", id(2)))
}

fn put(snippets: &Value) -> Expect {
    Expect::put(format!("{FOLDERS}/{}", id(2))).json(texas_sent(snippets))
}

impl World {
    /// Expects that the snippet and Texas are looked up by their names, and that Texas is read.
    fn look(&self, snippet: &Value, texas: &Value) {
        let name = snippet["name"].as_str().unwrap_or_default();
        self.expect(whole(SNIPPETS, "200").query("name", name), snippet.clone());
        self.look_at_folder(texas);
    }

    fn look_at_folder(&self, texas: &Value) {
        self.expect(whole(FOLDERS, "200").query("name", "Texas"), texas.clone());
        self.expect(one(), texas.clone());
    }

    fn all_folders(&self) {
        self.expect(whole(FOLDERS, "200"), page(0, &tree(), 5));
    }
}

#[test]
fn both_domains_attach_and_detach_a_snippet_and_lose_nothing() {
    let world = done(World::new(2 * 4 * 2));
    let cases = [
        // The new one goes to the end.
        (
            "associate",
            "custom",
            json!(["z", "a"]),
            json!(["z", "a", "branch"]),
        ),
        // The snippet itself does not change, so one of the vendor is as good.
        ("associate", "predefined", Value::Null, json!(["branch"])),
        (
            "disassociate",
            "readonly",
            json!(["z", "branch", "a", "branch"]),
            json!(["z", "a"]),
        ),
        ("disassociate", "custom", json!(["branch"]), json!([])),
    ];
    for domain in DOMAINS {
        for (verb, kind, before, after) in &cases {
            world.look(&snippet("branch", kind), &texas(before));
            world.all_folders();
            world.expect(put(after), texas(after));
            world.expect(one(), texas(after));
            let force = if *verb == "disassociate" {
                " --force"
            } else {
                ""
            };
            let run = world.run(&format!(
                "{domain} setup snippets {verb} branch --folder Texas --output json{force}"
            ));
            assert_eq!(data(&run), texas(after), "{domain} {verb}");
            let (will, has) = if *verb == "associate" {
                (
                    "attaches the snippet branch to",
                    "attached the snippet branch to",
                )
            } else {
                (
                    "detaches the snippet branch from",
                    "detached the snippet branch from",
                )
            };
            let expected = format!("this {will} {REACH}\n{has} {REACH}\n{NOT_LIVE}");
            assert_eq!(run.stderr_text(), expected, "{domain} {verb}");
        }
    }
    world.done();
}

#[test]
fn a_dry_run_says_what_it_reaches_and_sends_nothing() {
    let world = done(World::new(2));
    for (verb, does, before, after) in [
        (
            "associate",
            "attach the snippet branch to",
            json!(["a"]),
            json!(["a", "branch"]),
        ),
        (
            "disassociate",
            "detach the snippet branch from",
            json!(["branch", "a"]),
            json!(["a"]),
        ),
    ] {
        world.look(&snippet("branch", "custom"), &texas(&before));
        world.all_folders();
        let run = world.run(&format!(
            "sase setup snippets {verb} branch --folder Texas --dry-run --output json"
        ));
        assert_eq!(data(&run), texas(&after), "{verb}");
        let expected = format!("dry run: would {does} {REACH}; nothing changed\n{NOT_LIVE}");
        assert_eq!(run.stderr_text(), expected, "{verb}");
    }
    world.done();
}

/// The list of folders may say less than the folder itself.
#[test]
fn what_only_the_folder_itself_has_below_it_counts_too() {
    let world = done(World::new(1));
    let mut there = texas(&json!([]));
    there["children"] =
        json!([{"id": id(3), "name": "Austin"}, {"name": "fw-9", "type": "on-prem"}]);
    world.look(&snippet("branch", "custom"), &there);
    world.expect(whole(FOLDERS, "200"), page(0, &tree()[..2], 2));
    let run = world.run("sase setup snippets associate branch --folder Texas --dry-run");
    let said = run.stderr_text();
    assert!(said.contains(REACH), "{said}");
    world.done();
}

/// It needs no `--force` either, because there is nothing to agree to.
#[test]
fn nothing_to_do_is_no_change_and_no_request() {
    let world = done(World::new(4));
    for (verb, list, is) in [
        (
            "associate",
            json!(["branch", "a"]),
            "already has the snippet branch",
        ),
        (
            "disassociate",
            json!(["a", "Branch"]),
            "does not have the snippet branch",
        ),
        (
            "disassociate",
            json!([]),
            "does not have the snippet branch",
        ),
        (
            "disassociate",
            Value::Null,
            "does not have the snippet branch",
        ),
    ] {
        world.look(&snippet("branch", "custom"), &texas(&list));
        let run = world.run(&format!(
            "sase setup snippets {verb} branch --folder Texas --output json"
        ));
        assert_eq!(data(&run), texas(&list), "{verb}");
        let expected = format!("no change needed: the folder Texas {is}; nothing changed\n");
        assert_eq!(run.stderr_text(), expected);
    }
    world.done();
}

/// `scm` would not know what it leaves in the list, or whether the snippet is in it already.
#[test]
fn a_list_with_something_that_is_no_name_is_not_changed() {
    let lists = [
        json!(["a", id(7)]),
        json!(["a", ""]),
        json!(["a", null]),
        json!([{"name": "a"}]),
        json!("a"),
    ];
    let world = done(World::new(lists.len() * 2));
    for list in &lists {
        for verb in ["associate", "disassociate"] {
            let there = texas(list);
            world.expect(
                whole(SNIPPETS, "200").query("name", "branch"),
                snippet("branch", "custom"),
            );
            world.expect(whole(FOLDERS, "200").query("name", "Texas"), there.clone());
            // The SDK reads only a list of texts, so with another one the first answer is an error.
            let is_texts = list
                .as_array()
                .is_some_and(|list| list.iter().all(Value::is_string));
            if is_texts {
                world.expect(one(), there);
            }
            let words = format!("sase setup snippets {verb} branch --folder Texas");
            let error = failure(&world.run(&words), 1);
            if is_texts {
                assert!(error.contains("is no name of a snippet"), "{list}: {error}");
            }
        }
    }
    world.done();
}

#[test]
fn a_firewall_is_refused_also_if_nothing_is_to_do() {
    let world = done(World::new(4));
    for (verb, list) in [
        ("associate", json!([])),
        ("associate", json!(["branch"])),
        ("disassociate", json!([])),
        ("disassociate", json!(["branch"])),
    ] {
        let mut firewall = tree()[4].clone();
        firewall["snippets"] = list;
        world.expect(
            whole(SNIPPETS, "200").query("name", "branch"),
            snippet("branch", "custom"),
        );
        world.expect(
            whole(FOLDERS, "200").query("name", "fw-1"),
            firewall.clone(),
        );
        world.expect(Expect::get(format!("{FOLDERS}/{}", id(5))), firewall);
        let words = format!("firewalls setup snippets {verb} branch --folder fw-1");
        let error = failure(&world.run(&words), 1);
        assert!(error.contains("is a firewall"), "{error}");
    }
    world.done();
}

#[test]
fn an_id_works_unless_another_snippet_has_the_name_too() {
    let world = done(World::new(2 + 1 + 1));
    let there = snippet("branch", "custom");
    let by_id = || {
        world.expect(Expect::get(format!("{SNIPPETS}/{}", id(7))), there.clone());
        let list = whole(SNIPPETS, "200").query("name", id(7));
        world.expect_status(list, 404, json!({}));
    };
    let by_name = || whole(SNIPPETS, "200").query("name", "branch");
    let words = format!("sase setup snippets associate {} --folder Texas", id(7));

    by_id();
    world.expect(by_name(), there.clone());
    world.look_at_folder(&texas(&json!([])));
    world.all_folders();
    world.expect(put(&json!(["branch"])), texas(&json!(["branch"])));
    world.expect(one(), texas(&json!(["branch"])));
    let run = world.run(&words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

    // The folder has only names, so nobody could say which of the two it gets.
    by_id();
    let mut other = there.clone();
    other["id"] = id(8).into();
    world.expect(by_name(), page(0, &[there.clone(), other.clone()], 2));
    let error = failure(&world.run(&words), 1);
    assert!(error.contains(&id(8)), "{error}");

    // Asked for a name, the service answers with one item alone, and that can be the other one.
    by_id();
    world.expect(by_name(), other);
    let error = failure(&world.run(&words), 1);
    assert!(
        error.contains("another snippet has the same name"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_snippet_or_folder_that_is_not_there_changes_nothing() {
    let world = done(World::new(2));
    let by_name = || whole(SNIPPETS, "200").query("name", "branch");
    let words = "sase setup snippets associate branch --folder Texas";
    world.expect_status(by_name(), 404, json!({}));
    let error = failure(&world.run(words), 1);
    assert!(error.contains("there is no snippet"), "{error}");

    world.expect(by_name(), snippet("branch", "custom"));
    let folder = whole(FOLDERS, "200").query("name", "Texas");
    world.expect_status(folder, 404, json!({}));
    let error = failure(&world.run(words), 1);
    assert!(error.contains("there is no folder"), "{error}");
    world.done();
}

/// Nobody has seen what the service answers to such a change, so `scm` looks at the folder.
#[test]
fn afterwards_the_folder_is_read_again_and_compared() {
    let start = |world: &World| {
        world.look(&snippet("branch", "custom"), &texas(&json!(["a", "b"])));
        world.all_folders();
        let after = json!(["a", "b", "branch"]);
        world.expect(put(&after), texas(&after));
    };
    let words = "sase setup snippets associate branch --folder Texas";
    let world = done(World::new(2 * 5));
    for now in [
        json!(["a", "b"]),
        json!(["a", "branch"]),
        json!(["a", "b", "branch", "c"]),
    ] {
        start(&world);
        world.expect(one(), texas(&now));
        let error = failure(&world.run(words), 1);
        assert!(error.contains("the service took the change"), "{error}");
        assert!(error.contains("other snippets than"), "{error}");
        assert!(error.contains(NOT_LIVE), "{error}");
    }

    start(&world);
    world.expect_status(one(), 404, json!({}));
    let error = failure(&world.run(words), 1);
    assert!(error.contains("the service took the change"), "{error}");
    assert!(error.contains(NOT_LIVE), "{error}");

    start(&world);
    world.expect(one(), texas(&json!(["b", "a", "branch"])));
    let run = world.run(words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    assert!(said.contains("in another order: b, a, branch"), "{said}");
    world.done();
}

/// The service may forget a field that it was sent, or set one itself.
#[test]
fn afterwards_the_other_fields_of_the_folder_are_compared_too() {
    let words = "sase setup snippets associate branch --folder Texas";
    let world = done(World::new(2 * 3));
    let run = |change: &dyn Fn(&mut Value)| {
        let mut before = texas(&json!([]));
        // Nothing is lost if the service leaves out what was empty.
        before["display_name"] = "".into();
        world.look(&snippet("branch", "custom"), &before);
        world.all_folders();
        let mut body = texas_sent(&json!(["branch"]));
        body["display_name"] = "".into();
        let mut now = texas(&json!(["branch"]));
        world.expect(put(&json!(["branch"])).json(body), now.clone());
        change(&mut now);
        world.expect(one(), now);
        world.run(words)
    };

    let lost = run(&|now| {
        now["labels"] = json!([]);
        now.as_object_mut().unwrap().remove("not_known_to_scm");
    });
    let error = failure(&lost, 1);
    assert!(
        error.contains("the service took the change, but the folder has lost what was in `labels`, `not_known_to_scm`"),
        "{error}"
    );
    assert!(error.contains(NOT_LIVE), "{error}");

    let other = run(&|now| now["description"] = "North".into());
    assert_eq!(other.code(), Some(0), "{}", other.stderr_text());
    let said = other.stderr_text();
    assert!(said.contains("something else in `description`"), "{said}");
    assert!(!said.contains("labels"), "{said}");

    // What is below can change without the folder.
    let same = run(&|now| now["children"] = json!([]));
    assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
    let said = same.stderr_text();
    assert!(!said.contains("something else"), "{said}");
    world.done();
}

#[test]
fn a_refused_change_says_so() {
    let world = done(World::new(2));
    world.look(&snippet("branch", "custom"), &texas(&json!([])));
    world.all_folders();
    world.expect_status(put(&json!(["branch"])), 400, json!({}));
    let run = world.run("sase setup snippets associate branch --folder Texas");
    let error = failure(&run, 1);
    assert!(error.contains("HTTP 400"), "{error}");
    assert!(!error.contains("took the change"), "{error}");
    assert!(!error.contains(NOT_LIVE), "{error}");
    world.done();
}

#[test]
fn without_a_terminal_only_a_detachment_needs_force() {
    let world = done(World::new(1));
    world.look(&snippet("branch", "custom"), &texas(&json!(["branch"])));
    world.all_folders();
    let run = world.run_with(
        "sase setup snippets disassociate branch --folder Texas",
        "y\n",
    );
    assert!(failure(&run, 1).contains("`--force`"));

    let run = world.run("sase setup snippets associate branch --folder Texas --force");
    failure(&run, 2);
    for verb in ["associate", "disassociate"] {
        let run = world.run(&format!("sase setup snippets {verb} branch"));
        assert!(failure(&run, 2).contains("--folder"), "{verb}");
    }
    world.done();
}

#[test]
fn help_says_what_changes_and_what_nobody_knows() {
    let world = done(World::new(0));
    for (verb, parts) in [
        (
            "associate",
            [
                "end of the list",
                "order means is not known",
                "every folder and firewall below",
            ],
        ),
        (
            "disassociate",
            ["asks first", "next push", "every folder and firewall below"],
        ),
    ] {
        let help = world.run(&format!("sase setup snippets {verb} --help"));
        let help = help
            .stdout_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for part in parts {
            assert!(help.contains(part), "{verb}, {part}: {help}");
        }
    }
    world.done();
}

#[test]
fn the_old_commands_name_the_new_ones() {
    let world = done(World::new(0));
    for verb in ["associate", "disassociate"] {
        let old = format!("airs strata setup snippets {verb} branch --folder Texas");
        let error = failure(&world.run(&old), 2);
        for domain in DOMAINS {
            assert!(
                error.contains(&format!("scm {domain} setup snippets {verb}`")),
                "{error}"
            );
        }
        assert!(!error.contains("still to come"), "{error}");
    }
    for flag in ["--add-snippet", "--remove-snippet"] {
        let old = format!("airs strata setup folders update Texas {flag} branch");
        let error = failure(&world.run(&old), 2);
        let says = format!(
            "; `{flag}` is gone; for a folder, use `setup snippets associate` or `disassociate`, and a file has the \
             whole list\n"
        );
        assert!(error.contains(&says), "{error}");
    }
    world.done();
}
