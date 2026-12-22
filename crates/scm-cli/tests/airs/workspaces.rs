//! `scm airs workspaces`, through the Workspace Service.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const PATH: &str = "/airs/workspace/v1/workspaces";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

fn workspace(number: usize, name: &str, description: Value) -> Value {
    json!({
        "id": uuid(number), "name": name, "description": description, "scope_name": "billing",
        "is_default": false, "status": "active", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z",
        "updated_at": null, "created_by": "ops@example.test",
    })
}

/// A request for a page.
fn page(offset: usize, limit: usize) -> Expect {
    let query = |name: &str, value: usize| (name.to_owned(), value.to_string());
    let (offset, limit) = (query("offset", offset), query("limit", limit));
    Expect::get(PATH)
        .query(offset.0, offset.1)
        .query(limit.0, limit.1)
}

/// The request that looks for a name.
fn named(name: &str) -> Expect {
    page(0, 100).query("exact_name", name)
}

fn listed(items: &[Value], total: usize) -> Value {
    json!({"workspaces": items, "total_count": total, "limit": 100, "offset": 0})
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["sase"], sign_ins))
}

/// Expects what it takes to find a workspace by its name.
fn expect_found(world: &World, item: &Value) {
    let name = item["name"].as_str().unwrap_or_default();
    let id = item["id"].as_str().unwrap_or_default();
    world.expect(named(name), 200, listed(std::slice::from_ref(item), 1));
    world.expect(Expect::get(format!("{PATH}/{id}")), 200, item.clone());
}

/// Runs `scm airs workspaces <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    run_with(world, words, &Value::Null)
}

#[track_caller]
fn run_with(world: &World, words: &str, file: &Value) -> Run {
    let args: Vec<&str> = ["airs", "workspaces", "--output", "json"]
        .into_iter()
        .chain(words.split(' '))
        .collect();
    done(world.runner(&args).stdin(file.to_string()).run())
}

#[test]
fn list_reads_every_page() {
    let world = world(1);
    let all: Vec<Value> = (0..101)
        .map(|number| workspace(number, &format!("w-{number}"), "d".into()))
        .collect();
    world.expect(page(0, 100), 200, listed(&all[..100], 101));
    world.expect(page(100, 100), 200, listed(&all[100..], 101));
    assert_eq!(data(&run(&world, "list --all")), Value::from(all));
    world.done();
}

#[test]
fn people_see_the_scope_and_the_status_in_a_list() {
    let world = world(1);
    let item = workspace(1, "web", "The shop".into());
    world.expect(page(0, 100), 200, listed(&[item], 1));
    let list = ["airs", "workspaces", "list", "--output", "table"];
    let run = done(world.runner(&list).run());
    let shown = run.stdout_text();
    for text in ["web", &uuid(1), "The shop", "billing", "active"] {
        assert!(shown.contains(text), "{shown}");
    }
    assert!(!shown.contains("ops@example.test"), "{shown}");
    world.done();
}

#[test]
fn a_total_with_too_few_workspaces_is_an_error() {
    let world = world(1);
    let one = [workspace(1, "web", Value::Null)];
    world.expect(page(0, 100), 200, listed(&one, 2));
    world.expect(page(1, 99), 200, listed(&[], 2));
    let error = failure(&run(&world, "list"), 1);
    assert!(error.contains("before its own count"), "{error}");
    world.done();
}

/// `name` of the service finds parts of a name, so a name is only ever asked for as `exact_name`.
#[test]
fn a_workspace_is_found_by_its_name_or_uuid() {
    let web = workspace(1, "web", Value::Null);

    let world = world(3);
    expect_found(&world, &web);
    assert_eq!(data(&run(&world, "get web")), web);
    world.expect(named("web"), 200, listed(std::slice::from_ref(&web), 1));
    assert_eq!(data(&run(&world, "list --name web")), json!([web]));
    // A UUID could also be the name of another workspace.
    world.expect(Expect::get(path(1)), 200, web.clone());
    world.expect(named(&uuid(1)), 200, listed(&[], 0));
    assert_eq!(data(&run(&world, &format!("get {}", uuid(1)))), web);
    world.done();
}

/// The SDK refuses a control character in `exact_name`, so such a name is looked for in the whole list.
#[test]
fn a_name_that_is_not_plain_is_not_sent() {
    // `run` splits at a space, but not at this one.
    for name in ["a\tb", "web\u{a0}"] {
        let world = world(3);
        let odd = workspace(1, name, Value::Null);
        let all = [odd.clone(), workspace(2, "web", Value::Null)];
        world.expect(page(0, 100).times(2), 200, listed(&all, 2));
        world.expect(Expect::get(path(1)), 200, odd.clone());
        assert_eq!(data(&run(&world, &format!("get {name}"))), odd);
        assert_eq!(
            data(&run(&world, &format!("list --name {name}"))),
            json!([odd])
        );
        world.expect(page(0, 100), 200, listed(&all[1..], 1));
        let error = failure(&run(&world, &format!("get {name}")), 1);
        assert!(
            error.contains("there is no workspace with that name or ID"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn create_is_one_request() {
    let world = world(2);
    let mut made = workspace(1, "web", Value::Null);
    made["status"] = "pending".into();
    for (more, sent) in [
        ("", json!({"name": "web", "scope_name": "billing"})),
        (
            " --description shop",
            json!({"name": "web", "scope_name": "billing", "description": "shop"}),
        ),
    ] {
        world.expect(Expect::post(PATH).json(sent), 201, made.clone());
        let create = format!("create --name web --scope-name billing{more}");
        assert_eq!(data(&run(&world, &create)), made);
    }
    let error = failure(&run(&world, "create --name web"), 2);
    assert!(error.contains("--scope-name"), "{error}");
    world.done();
}

#[test]
fn the_help_of_create_says_what_it_does_not_do() {
    let world = world(0);
    let help = ["airs", "workspaces", "create", "--help"];
    let run = done(world.runner(&help).run());
    let words: Vec<&str> = std::str::from_utf8(run.stdout())
        .unwrap()
        .split_whitespace()
        .collect();
    let help = words.join(" ");
    for text in [
        "cannot be deleted",
        "not bound to its scope yet",
        "`scm iam scopes bind <scope> --workspace-id <uuid>`",
    ] {
        assert!(help.contains(text), "{help}");
    }
    world.done();
}

/// The service takes a whole workspace, without its scope.
#[test]
fn update_keeps_what_is_not_given() {
    let update = |there: Value, words: &str, sent: Value| {
        let world = world(1);
        expect_found(&world, &there);
        world.expect(Expect::put(path(1)).json(sent), 200, there);
        data(&run(&world, &format!("update web {words}")));
        world.done();
    };
    let described = || workspace(1, "web", "The shop".into());
    update(
        described(),
        "--name shop",
        json!({"name": "shop", "description": "The shop"}),
    );
    update(
        described(),
        "--description new",
        json!({"name": "web", "description": "new"}),
    );
    update(
        workspace(1, "web", Value::Null),
        "--name shop",
        json!({"name": "shop", "description": null}),
    );
}

#[test]
fn replace_forgets_a_description_that_is_left_out() {
    let there = workspace(1, "web", "The shop".into());
    for (file, sent) in [
        (json!({"name": "shop"}), Value::Null),
        (json!({"name": "shop", "description": null}), Value::Null),
        // As in an export.
        (
            json!({"id": uuid(1), "name": "shop", "description": "new", "scope_name": "billing"}),
            "new".into(),
        ),
    ] {
        let world = world(1);
        expect_found(&world, &there);
        let sent = json!({"name": "shop", "description": sent});
        world.expect(Expect::put(path(1)).json(sent), 200, there.clone());
        data(&run_with(&world, "replace web --file -", &file));
        world.done();
    }

    let world = world(1);
    expect_found(&world, &there);
    let other = json!({"name": "web", "scope_name": "other"});
    let error = failure(&run_with(&world, "replace web --file -", &other), 1);
    assert!(
        error.contains("`scope_name` is not what the item has"),
        "{error}"
    );
    world.done();
}

/// An export has null for a description that is not there. The service refuses that for a new
/// workspace, and needs it for a change.
#[test]
fn an_export_without_a_description_can_be_imported() {
    let world = world(4);
    let web = workspace(1, "web", Value::Null);
    world.expect(page(0, 100), 200, listed(std::slice::from_ref(&web), 1));
    let file = world.sandbox.home().join("workspaces.yaml");
    let file = file.to_string_lossy();
    let exported = run(&world, &format!("export --to-file {file}"));
    assert_eq!(exported.code(), Some(0), "{}", exported.stderr_text());
    let text = fs::read_to_string(&*file).unwrap();
    assert!(text.contains("\"description\": null"), "{text}");

    // As if into another tenant.
    let import = |more: &str| {
        let report = data(&run(&world, &format!("import --file {file}{more}")));
        report[0]["result"].clone()
    };
    world.expect(page(0, 100).times(2), 200, listed(&[], 0));
    assert_eq!(import(" --dry-run"), "would create");
    let sent = json!({"name": "web", "scope_name": "billing"});
    world.expect(Expect::post(PATH).json(sent), 201, web.clone());
    assert_eq!(import(""), "created");

    let there = workspace(1, "web", "The shop".into());
    world.expect(page(0, 100), 200, listed(std::slice::from_ref(&there), 1));
    world.expect(Expect::get(path(1)), 200, there);
    let sent = json!({"name": "web", "description": null});
    world.expect(Expect::put(path(1)).json(sent), 200, web);
    assert_eq!(import(""), "updated");
    world.done();
}

/// The service counts characters, not bytes.
#[test]
fn a_text_that_is_too_long_is_refused_before_it_is_sent() {
    let long = |count: usize| "é".repeat(count);
    let file = |field: &str, count: usize| {
        let mut file = json!({"name": "web", "scope_name": "billing"});
        file[field] = long(count).into();
        file
    };
    let limits = [("name", 128), ("description", 500), ("scope_name", 64)];
    let offline = world(0);
    for (field, most) in limits {
        for words in ["create --file -", "create --file - --dry-run"] {
            let error = failure(&run_with(&offline, words, &file(field, most + 1)), 1);
            let problem = format!("`{field}` must have at most {most} characters");
            assert!(error.contains(&problem), "{error}");
        }
        data(&run_with(
            &offline,
            "create --file - --dry-run",
            &file(field, most),
        ));
    }
    offline.done();

    let world = world(2);
    let web = workspace(1, "web", Value::Null);
    for words in ["update web --name", "update web --dry-run --description"] {
        expect_found(&world, &web);
        let error = failure(&run(&world, &format!("{words} {}", long(501))), 1);
        assert!(error.contains("` must have at most "), "{error}");
    }
    world.done();
}

#[test]
fn airs_workspaces_is_scm_airs_workspaces() {
    let world = world(6);
    let web = workspace(1, "web", "The shop".into());
    let sent = json!({"name": "web", "description": "new"});
    let changed = workspace(1, "web", "new".into());
    for (words, requests) in [
        (
            "list",
            vec![(page(0, 100), listed(std::slice::from_ref(&web), 1))],
        ),
        (
            "update web --description new",
            vec![
                (named("web"), listed(std::slice::from_ref(&web), 1)),
                (Expect::get(path(1)), web.clone()),
                (Expect::put(path(1)).json(sent), changed),
            ],
        ),
        ("get nothing", vec![(named("nothing"), listed(&[], 0))]),
    ] {
        for (request, answer) in requests {
            world.expect(request.times(2), 200, answer);
        }
        let words: Vec<&str> = ["workspaces"].into_iter().chain(words.split(' ')).collect();
        let airs = done(world.runner(&words).through_airs_link().run());
        let scm = done(world.runner(&[&["airs"], &words[..]].concat()).run());
        assert_eq!(airs.code(), scm.code(), "{words:?}");
        assert_eq!(airs.stdout_text(), scm.stdout_text(), "{words:?}");
        assert_eq!(airs.stderr_text(), scm.stderr_text(), "{words:?}");
    }
    world.done();
}
