//! `import`.

use super::*;
use scm_cli_test_harness::Signal;

const IMPORT: &str = "firewalls objects addresses import --output json --file -";

fn results(report: &Value) -> Vec<(&str, &str)> {
    let rows = report.as_array().into_iter().flatten();
    rows.map(|row| {
        (
            row["item"].as_str().unwrap_or("?"),
            row["result"].as_str().unwrap_or("?"),
        )
    })
    .collect()
}

/// The report of an import that failed.
fn failed(run: &Run) -> Value {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

const THREE: &str = "
- {name: new, fqdn: a.example}
- {name: old, fqdn: b.example}
- {name: same, ip_netmask: 192.0.2.1/32}
";

fn there(world: &World) {
    let items = [address(1, "old"), address(2, "same")];
    world.expect(page_of_texas(0, 3), 200, page(items, 2));
}

fn get(world: &World, number: u32, name: &str) {
    let request = Expect::get(format!("/addresses/{}", uuid(number)));
    world.expect(request, 200, address(number, name));
}

#[test]
fn items_are_created_updated_or_left_alone() {
    let world = World::new(1);
    there(&world);
    let created = json!({
        "name": "new", "folder": "Texas", "fqdn": "a.example", "ip_netmask": null, "tag": null,
        "owner": null,
    });
    world.expect(
        Expect::post("/addresses").json(created),
        201,
        address(3, "new"),
    );
    get(&world, 1, "old");
    let updated = json!({
        "name": "old", "folder": "Texas", "fqdn": "b.example", "ip_netmask": null, "tag": null,
        "owner": null, "revision": 1,
    });
    let request = Expect::put(format!("/addresses/{}", uuid(1))).json(updated);
    world.expect(request, 200, address(4, "old"));
    let run = world.run_with(&args(IMPORT, &TEXAS), THREE);
    let expected = [
        ("new", "created"),
        ("old", "updated"),
        ("same", "unchanged"),
    ];
    assert_eq!(results(&data(&run)), expected);
    world.done();
}

#[test]
fn a_dry_run_says_the_same_and_changes_nothing() {
    let world = World::new(1);
    there(&world);
    get(&world, 1, "old");
    let mut words = args(IMPORT, &TEXAS);
    words.push("--dry-run");
    let run = world.run_with(&words, THREE);
    let expected = [
        ("new", "would create"),
        ("old", "would update"),
        ("same", "unchanged"),
    ];
    assert_eq!(results(&data(&run)), expected);
    assert!(run.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn one_failure_does_not_stop_the_others_but_the_command_fails() {
    let world = World::new(1);
    there(&world);
    world.expect(Expect::post("/addresses").any_body(), 400, json!({}));
    get(&world, 1, "old");
    let request = Expect::put(format!("/addresses/{}", uuid(1))).any_body();
    world.expect(request, 200, address(4, "old"));
    let run = world.run_with(&args(IMPORT, &TEXAS), THREE);
    let report = failed(&run);
    let expected = [("new", "failed"), ("old", "updated"), ("same", "unchanged")];
    assert_eq!(results(&report), expected);
    assert!(report[0]["detail"].is_string());
    assert!(
        run.stderr_text().contains("1 of 3 items failed"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn nothing_more_is_tried_when_the_next_would_fail_too() {
    // No sign-in, too many requests, not available.
    for status in [401, 429, 503] {
        let world = World::new(1);
        there(&world);
        let request = Expect::post("/addresses").any_body();
        world.expect(request, status, json!({}));
        let run = world.run_with(&args(IMPORT, &TEXAS), THREE);
        let expected = [
            ("new", "failed"),
            ("old", "not tried"),
            ("same", "not tried"),
        ];
        assert_eq!(results(&failed(&run)), expected, "{status}");
        let error = run.stderr_text();
        assert!(error.contains("2 were not tried"), "{error}");
        world.done();
    }
}

#[test]
fn an_interrupted_import_says_what_it_did() {
    let world = World::new(1);
    there(&world);
    world.expect(
        Expect::post("/addresses").any_body(),
        201,
        address(3, "new"),
    );
    let request = Expect::get(format!("/addresses/{}", uuid(1)));
    world
        .fixture
        .expect(request.bearer(&world.tenant.access_token), Reply::stall());
    let running = Runner::new(&world.sandbox, PROBE)
        .args(args(IMPORT, &TEXAS))
        .stdin(THREE)
        .start()
        .unwrap();
    let limit = std::time::Duration::from_secs(20);
    world.fixture.wait_for_requests(4, limit).unwrap();
    running.signal(Signal::Interrupt).unwrap();
    let run = running.finish().unwrap();
    assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
    let report: Value = serde_json::from_slice(run.stdout()).unwrap();
    let expected = [("new", "created"), ("old", "failed"), ("same", "not tried")];
    assert_eq!(results(&report), expected);
    world.done();
}

#[test]
fn nothing_is_sent_if_anything_in_the_file_is_wrong() {
    let world = World::new(0);
    for (text, problems) in [
        (
            "[{name: a}, {fqdn: b}, {name: c, fqdn: [1]}]",
            &["item 2: it has no name", "item 3: `fqdn` must be text"][..],
        ),
        (
            "[{name: a}, {name: a, id: x}, {name: b, id: x}, {name: b, id: x}]",
            &[
                "item 2: another item in the file has the same name",
                "item 4: it is in the file twice",
            ],
        ),
        (
            "[{name: a, folder: Other}]",
            &["item 1: it names another container"],
        ),
        ("[{name: a}, text]", &["item 2 of the definition file"]),
        (
            "[{name: a, fqdn: '[redacted]'}]",
            &["item 1: a value is `[redacted]`"],
        ),
        (
            "[{name: a, fqdn: b, ip_netmask: c}]",
            &["item 1: it needs exactly one of"],
        ),
        ("", &["is empty"]),
        ("# only a comment\n", &["is empty"]),
        ("[{name: a, name: b}]", &["same field twice at line 1"]),
    ] {
        let error = failure(&world.run_with(&args(IMPORT, &TEXAS), text), 1);
        for problem in problems {
            assert!(error.contains(problem), "{text}: {error}");
        }
    }
    world.done();
}

#[test]
fn a_file_can_have_documents_anchors_and_containers_of_its_own() {
    let world = World::new(1);
    let text = "
base: &base {fqdn: a.example, folder: Texas}
<<: *base
name: one
---
name: two
fqdn: a.example
snippet: web
---
- {name: three, fqdn: a.example, folder: Texas}
";
    let list = |key: &str, name: &str| {
        Expect::get("/addresses")
            .query(key, name)
            .query("offset", "0")
            .query("limit", "3")
    };
    world.expect(list("folder", "Texas"), 200, page([], 0));
    world.expect(list("snippet", "web"), 200, page([], 0));
    let run = world.run_with(&args(IMPORT, &["--dry-run"]), text);
    let expected = [
        ("one", "would create"),
        ("two", "would create"),
        ("three", "would create"),
    ];
    assert_eq!(results(&data(&run)), expected);
    world.done();
}

#[test]
fn an_item_that_cannot_be_matched_fails_by_itself() {
    let world = World::new(1);
    let twice = [address(1, "old"), address(2, "twice"), address(3, "twice")];
    world.expect(page_of_texas(0, 3), 200, page(twice, 3));
    let text = format!(
        "- {{name: twice, fqdn: a.example}}\n\
         - {{name: renamed, id: {}, fqdn: a.example}}\n\
         - {{name: old, revision: 0, fqdn: a.example}}\n\
         - {{name: incomplete}}\n\
         - {{name: both, fqdn: a.example, folder: Texas, snippet: web}}\n",
        uuid(1)
    );
    get(&world, 1, "old");
    let run = world.run_with(&args(IMPORT, &TEXAS), &text);
    let report = failed(&run);
    for (row, detail) in [
        (0, "several items have this name"),
        (1, "belongs to an item of another name"),
        (2, "somebody else changed it"),
        (3, "exactly one of"),
        (4, "more than one container"),
    ] {
        assert_eq!(report[row]["result"], "failed");
        let found = report[row]["detail"].as_str().unwrap();
        assert!(found.contains(detail), "{found}");
    }
    world.done();
}

/// Nothing says which of the two the file means.
#[test]
fn an_import_changes_no_item_that_shares_its_only_name() {
    let world = World::new(1);
    let scope = |text: &str| json!({"name": "s", "description": text});
    world.expect(
        Expect::get("/scopes"),
        200,
        json!([scope("one"), scope("two")]),
    );
    let text = "{name: s, description: new, token: new-s3cret}";
    let run = world.run_with(&args("iam scopes import --output json --file -", &[]), text);
    let report = failed(&run);
    assert_eq!(results(&report), [("s", "failed")]);
    let detail = report[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("several items have this name, and they have no ID"),
        "{detail}"
    );
    world.done();
}

#[test]
fn an_export_can_be_imported_as_it_is() {
    let world = World::new(3);
    // Two of the same name, and one that the service says is in two containers.
    let mut both = address(3, "both");
    both["snippet"] = "default".into();
    let items = [address(1, "twice"), address(2, "twice"), both];
    world.expect(page_of_texas(0, 3).times(3), 200, page(items, 3));
    let mut words = args("firewalls objects addresses export", &TEXAS);
    let exported = world.run(&words).stdout_text().into_owned();
    words = args(IMPORT, &TEXAS);
    let run = world.run_with(&words, &exported);
    let unchanged = [
        ("twice", "unchanged"),
        ("twice", "unchanged"),
        ("both", "unchanged"),
    ];
    assert_eq!(results(&data(&run)), unchanged);

    // The ID says which of them changes, and the name alone is not enough.
    get(&world, 2, "twice");
    let request = Expect::put(format!("/addresses/{}", uuid(2))).any_body();
    world.expect(request, 200, address(4, "twice"));
    let text = format!(
        "[{{name: twice, id: {}, fqdn: a.example}}, {{name: twice, id: {}, fqdn: b.example}}]",
        uuid(2),
        uuid(9)
    );
    let report = failed(&world.run_with(&words, &text));
    assert_eq!(
        results(&report),
        [("twice", "updated"), ("twice", "failed")]
    );
    world.done();
}

/// What the service has already is not for the user to repair.
#[test]
fn a_required_text_can_stay_blank_but_not_become_it() {
    let mut there = address(1, "a");
    there["ip_netmask"] = "".into();
    let file = "- {name: a, ip_netmask: '', team: x}\n- {name: b, ip_netmask: ' '}\n\
                - {name: ' c', ip_netmask: 192.0.2.1}\n";
    let world = World::new(2);
    world.expect(page_of_texas(0, 3).times(2), 200, page([there.clone()], 1));
    let get = Expect::get(format!("/addresses/{}", uuid(1)));
    world.expect(get, 200, there);
    let import = args(
        "firewalls objects addresses import --folder Texas --dry-run --output json --file -",
        &[],
    );
    let report = failed(&world.run_with(&import, file));
    let expected = [("a", "would update"), ("b", "failed"), (" c", "failed")];
    assert_eq!(results(&report), expected);
    for (row, field) in [(1, "`ip_netmask`"), (2, "`name`")] {
        let detail = report[row]["detail"].as_str().unwrap_or_default();
        assert!(detail.contains(field), "{detail}");
    }
    let report = failed(&world.run_with(&import, "{name: a, ip_netmask: ' '}"));
    assert_eq!(results(&report), [("a", "failed")]);
    world.done();
}

#[test]
fn two_items_of_one_name_in_the_file_do_not_change_the_same_item() {
    let world = World::new(1);
    world.expect(page_of_texas(0, 3), 200, page([address(1, "web")], 1));
    get(&world, 1, "web");
    let request = Expect::put(format!("/addresses/{}", uuid(1))).any_body();
    world.expect(request, 200, address(2, "web"));
    let text = format!(
        "[{{name: web, id: {}, fqdn: a.example}}, {{name: web, id: {}, fqdn: b.example}}]",
        uuid(1),
        uuid(2)
    );
    let report = failed(&world.run_with(&args(IMPORT, &TEXAS), &text));
    assert_eq!(results(&report), [("web", "updated"), ("web", "failed")]);
    world.done();
}

#[test]
fn an_inherited_item_is_not_the_one_in_the_file() {
    let world = World::new(1);
    let mut inherited = address(1, "web");
    inherited["folder"] = "All".into();
    world.expect(page_of_texas(0, 3), 200, page([inherited], 1));
    world.expect(
        Expect::post("/addresses").any_body(),
        201,
        address(2, "web"),
    );
    let run = world.run_with(&args(IMPORT, &TEXAS), "[{name: web, fqdn: a.example}]");
    assert_eq!(results(&data(&run)), [("web", "created")]);
    world.done();
}

#[test]
fn an_item_that_was_deleted_in_the_meantime_fails_by_itself() {
    let world = World::new(1);
    there(&world);
    world.expect(
        Expect::post("/addresses").any_body(),
        201,
        address(3, "new"),
    );
    let request = Expect::get(format!("/addresses/{}", uuid(1)));
    world.expect(request, 404, json!({}));
    let report = failed(&world.run_with(&args(IMPORT, &TEXAS), THREE));
    let expected = [("new", "created"), ("old", "failed"), ("same", "unchanged")];
    assert_eq!(results(&report), expected);
    let detail = report[1]["detail"].as_str().unwrap();
    assert!(detail.contains("deleted it in the meantime"), "{detail}");
    world.done();
}

#[test]
fn items_without_names_go_by_their_id() {
    let world = World::new(1);
    let list = Expect::get("/events")
        .query("region", "eu")
        .query("limit", "2");
    world.expect(
        list,
        200,
        json!({"data": [{"key": "e1", "note": "a", "kept": 1}], "next": null}),
    );
    let put = Expect::put("/events/e1")
        .query("region", "eu")
        .json(json!({"note": "b", "kept": 1}));
    world.expect(put, 200, json!({}));
    let post = Expect::post("/events")
        .query("region", "eu")
        .json(json!({"note": "c"}));
    world.expect(post, 201, json!({"key": "e2"}));
    let text = "[{key: e1, note: b}, {note: c}, {key: e9, note: d}]";
    let run = world.run_with(
        &args(
            "browser events import --region eu --output json --file -",
            &[],
        ),
        text,
    );
    let report = failed(&run);
    let found: Vec<&Value> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["result"])
        .collect();
    assert_eq!(found, ["updated", "created", "failed"]);
    world.done();
}

#[test]
fn a_singleton_is_changed_and_not_replaced() {
    let world = World::new(1);
    world.expect(
        Expect::get("/settings"),
        200,
        json!({"timeout": 5, "psk": "hunter2-s3cret"}),
    );
    let sent = json!({"timeout": 6, "psk": "hunter2-s3cret"});
    world.expect_empty(Expect::put("/settings").json(sent));
    let run = world.run_with(
        &args(
            "sase deployment settings import --output json --file -",
            &[],
        ),
        "timeout: 6\n",
    );
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}
