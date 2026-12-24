//! `setup snippets`: they belong to the tenant, and the vendor's own are in the list too.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, whole};

const PATH: &str = "/config/setup/v1/snippets";

fn one(number: usize) -> Expect {
    Expect::get(format!("{PATH}/{}", id(number)))
}

fn snippet(number: usize, name: &str, kind: &str) -> Value {
    json!({"id": id(number), "name": name, "type": kind})
}

/// The customer's own, as the service sends it.
fn own() -> Value {
    json!({
        "id": id(1), "name": "branch", "type": "custom", "description": "Branches", "display_name": "Branch",
        "enable_prefix": false, "labels": ["a", "b"], "folders": [{"id": id(7), "name": "Texas"}],
        "shared_in": "local", "created_in": "2026-01-02", "last_update": "2026-01-03",
        "not_known_to_scm": [1, {"deep": true}],
    })
}

/// The same as a change sends it, without what only the service sets.
fn own_sent() -> Value {
    json!({
        "name": "branch", "description": "Branches", "enable_prefix": false, "labels": ["a", "b"],
        "not_known_to_scm": [1, {"deep": true}],
    })
}

impl World {
    /// Expects the search for a snippet by its name, which the service answers with the item alone.
    fn find_snippet(&self, there: &Value) {
        let name = there["name"].as_str().unwrap_or_default();
        self.expect(whole(PATH, "200").query("name", name), there.clone());
    }
}

#[test]
fn both_domains_have_every_everyday_command_for_snippets() {
    let put = |body: Value| Expect::put(format!("{PATH}/{}", id(1))).json(body);
    let world = done(World::new(2 * 10));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            world.run_with(
                &format!("{domain} setup snippets {words} --output json"),
                stdin,
            )
        };
        let all = || page(0, &[own()], 1);
        let read = || {
            world.find_snippet(&own());
            world.expect(one(1), own());
        };

        world.expect(whole(PATH, "100"), all());
        assert_eq!(data(&run("list", "")), json!([own()]), "{domain}");
        read();
        assert_eq!(data(&run("get branch", "")), own(), "{domain}");

        let new = json!({
            "id": id(2), "name": "hub", "description": "Hubs", "labels": ["a", "c"], "enable_prefix": true,
        });
        world.expect(Expect::post(PATH).json(sent(&new)), new.clone());
        let created = run(
            "create --name hub --description Hubs --label a --label c --enable-prefix true",
            "",
        );
        assert_eq!(data(&created), new, "{domain}");

        let mut body = own_sent();
        body["description"] = "Offices".into();
        let mut there = own();
        there["description"] = "Offices".into();
        read();
        world.expect(put(body), there.clone());
        let updated = run("update branch --description Offices", "");
        assert_eq!(data(&updated), there, "{domain}");

        read();
        world.expect(
            put(json!({"name": "branch"})),
            snippet(1, "branch", "custom"),
        );
        let replaced = run("replace branch --file -", "{name: branch, type: readonly}");
        assert_eq!(data(&replaced)["name"], "branch", "{domain}");

        world.expect(whole(PATH, "200"), all());
        let file = data(&run("export", ""));
        world.expect(whole(PATH, "200"), all());
        let same = run("import --file -", &file.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{domain}");

        world.expect(whole(PATH, "200"), page(0, &[], 0));
        world.expect(Expect::post(PATH).json(own_sent()), own());
        let imported = run("import --file -", &file.to_string());
        assert_eq!(data(&imported)[0]["result"], "created", "{domain}");

        world.find_snippet(&own());
        world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
        let deleted = run("delete branch --force", "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());

        for run in [created, updated, replaced, imported, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{domain}: {said}");
        }
    }
    world.done();
}

/// A word that `scm` does not know could be a new one for a snippet of the vendor.
#[test]
fn a_snippet_that_is_not_surely_the_customers_is_shown_and_never_changed() {
    let kinds = ["predefined", "readonly", "Custom", "made-up", ""];
    let world = done(World::new(kinds.len() * (1 + 2 * 4)));
    for kind in kinds {
        let there = snippet(1, "best", kind);
        let find = |is_read: bool| {
            world.find_snippet(&there);
            if is_read {
                world.expect(one(1), there.clone());
            }
        };
        find(true);
        let get = world.run("sase setup snippets get best --output json");
        assert_eq!(data(&get), there);

        for more in ["", " --dry-run"] {
            for (words, stdin) in [
                ("update best --description x", ""),
                ("replace best --file -", "{name: best, type: custom}"),
                ("delete best --force", ""),
            ] {
                find(!words.starts_with("delete"));
                let run = world.run_with(&format!("sase setup snippets {words}{more}"), stdin);
                let error = failure(&run, 1);
                assert!(error.contains("is the vendor's"), "{kind} {words}: {error}");
            }
            world.expect(whole(PATH, "200"), page(0, std::slice::from_ref(&there), 1));
            let import = format!("sase setup snippets import --file - --output json{more}");
            let run = world.run_with(&import, "{name: best, description: x, type: custom}");
            assert_eq!(run.code(), Some(1), "{kind}: {}", run.stderr_text());
            let report = run.stdout_text();
            assert!(report.contains("\"failed\""), "{kind}: {report}");
            assert!(report.contains("is the vendor's"), "{kind}: {report}");
        }
    }
    world.done();
}

/// One with no `type` was seen with a real tenant.
#[test]
fn an_export_has_only_the_customers_own_snippets() {
    let world = done(World::new(4));
    let mut null = snippet(3, "third", "");
    null["type"].take();
    let all = [
        json!({"id": id(1), "name": "first"}),
        snippet(2, "second", "custom"),
        null,
        snippet(4, "of-vendor-1", "predefined"),
        snippet(5, "of-vendor-2", "readonly"),
        snippet(6, "of-vendor-3", "made-up"),
    ];
    world.expect(whole(PATH, "200"), page(0, &all, 6));
    let run = world.run("firewalls setup snippets export --output json");
    let exported = data(&run);
    let names = exported.as_array().into_iter().flatten();
    let names: Vec<_> = names.map(|item| item["name"].clone()).collect();
    assert_eq!(names, ["first", "second", "third"]);
    let expected = "left out 3 snippets of configuration that are the vendor's, or of a `type` that scm does not know: scm only shows \
                    them here";
    let said = run.stderr_text();
    assert!(said.contains(expected), "{said}");

    world.find_snippet(&all[3]);
    world.expect(one(4), all[3].clone());
    let error = failure(&world.run("firewalls setup snippets export of-vendor-1"), 1);
    assert!(error.contains("is the vendor's"), "{error}");

    // Without a `type` it can be changed.
    world.find_snippet(&all[0]);
    world.expect_empty(Expect::delete(format!("{PATH}/{}", id(1))));
    let run = world.run("firewalls setup snippets delete first --force");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The service would make one of the customer's own from such a definition, without its `type`.
#[test]
fn a_definition_of_a_snippet_of_the_vendor_makes_no_new_one() {
    let kinds = ["predefined", "readonly", "made-up"];
    let world = done(World::new(kinds.len() * 2 + 2));
    let says_why = |said: &str| {
        for part in ["the vendor's", "does not know", "remove `type`"] {
            assert!(said.contains(part), "{part}: {said}");
        }
    };
    for kind in kinds {
        let file = snippet(9, "best", kind).to_string();
        for more in ["", " --dry-run"] {
            let create = format!("sase setup snippets create --file -{more}");
            says_why(&failure(&world.run_with(&create, &file), 1));

            world.expect(whole(PATH, "200"), page(0, &[], 0));
            let import = format!("sase setup snippets import --file - --output json{more}");
            let run = world.run_with(&import, &sent(&snippet(9, "best", kind)).to_string());
            assert_eq!(run.code(), Some(1), "{kind}: {}", run.stderr_text());
            let report = run.stdout_text();
            assert!(report.contains("\"failed\""), "{kind}: {report}");
            says_why(&report);
        }
    }

    // Without the `type`, or as `custom`, it is a new one of the customer.
    for file in ["{name: best}", "{name: best, type: custom}"] {
        world.expect(
            Expect::post(PATH).json(json!({"name": "best"})),
            snippet(9, "best", "custom"),
        );
        let run = world.run_with("sase setup snippets create --file -", file);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    world.done();
}

#[test]
fn a_deletion_says_which_folders_it_reaches() {
    let folders = |count: usize| -> Vec<Value> {
        let folders = 1..=count;
        folders
            .map(|number| json!({"id": id(number), "name": format!("Folder-{number}")}))
            .collect()
    };
    let twenty: Vec<_> = (1..=20).map(|number| format!("Folder-{number}")).collect();
    let twenty = twenty.join(", ");
    let reaches = "which reaches every folder that has it";
    let world = done(World::new(5));
    for (folders, end) in [
        (None, String::new()),
        // Nobody has seen what an empty list means.
        (Some(folders(0)), String::new()),
        (Some(folders(2)), " (Folder-1, Folder-2)".into()),
        (Some(folders(20)), format!(" ({twenty})")),
        (Some(folders(22)), format!(" ({twenty} and 2 more)")),
    ] {
        let mut there = snippet(1, "branch", "custom");
        if let Some(folders) = folders {
            there["folders"] = folders.into();
        }
        world.find_snippet(&there);
        let run = world.run("firewalls setup snippets delete branch --dry-run");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(
            said.contains(&format!("{reaches}{end}; nothing changed")),
            "{said}"
        );
    }
    world.done();
}

#[test]
fn help_says_whom_a_snippet_reaches() {
    let world = done(World::new(0));
    for verb in ["update", "replace", "import", "delete"] {
        let help = world.run(&format!("sase setup snippets {verb} --help"));
        let help = help.stdout_text();
        assert!(help.contains("every folder that has"), "{verb}: {help}");
        for flag in ["--type", "--folder", "--display-name"] {
            assert!(!help.contains(flag), "{verb}: {help}");
        }
    }
    world.done();
}

#[test]
fn headings_are_words_and_not_names_of_fields() {
    let world = done(World::new(1));
    world.find_snippet(&own());
    world.expect(one(1), own());
    let get = world.run("firewalls setup snippets get branch --output pretty");
    for heading in ["Display name:", "Shared in:", "Created in:", "Last update:"] {
        assert!(get.stdout_text().contains(heading), "{heading}: {get:?}");
    }
    world.done();
}
