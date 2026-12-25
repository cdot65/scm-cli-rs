//! Authentication settings have only a name, and their order counts.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{LAST_OF_SIGN_IN, list_of, path, sends, users};
use crate::{World, data, done, failure, page};

fn setting(name: &str, os: &str) -> Value {
    json!({
        "name": name, "folder": "Mobile Users", "os": os, "authentication_profile": "local users",
        "user_credential_or_client_cert_required": false, "not_known_to_scm": 1,
    })
}

fn all(names: &[&str]) -> Value {
    let all: Vec<Value> = names.iter().map(|name| setting(name, "Any")).collect();
    page(0, &all, all.len())
}

#[track_caller]
fn run(world: &World, words: &str, stdin: &str) -> Run {
    world.run_with(
        &format!("sase mobile-agent auth-settings {words} --output json"),
        stdin,
    )
}

fn list(world: &World, answer: Value) {
    world.expect(users(&path("authentication-settings"), "200"), answer);
}

fn put(body: &Value) -> Expect {
    sends(Expect::put(path("authentication-settings")), body)
}

fn moves(name: &str, body: Value) -> Expect {
    Expect::post(format!("{}/{name}:move", path("authentication-settings")))
        .query("folder", "Mobile Users")
        .json(body)
}

#[test]
fn a_setting_has_every_everyday_command() {
    let world = done(World::new(10));
    let there = setting("staff", "Windows");
    let settings = path("authentication-settings");
    world.expect(users(&settings, "100"), list_of(&there));
    assert_eq!(data(&run(&world, "list", "")), json!([there]));
    list(&world, list_of(&there));
    assert_eq!(data(&run(&world, "get staff", "")), there);

    let new = json!({
        "name": "guests", "os": "Any", "authentication_profile": "cloud",
        "user_credential_or_client_cert_required": true,
    });
    world.expect(sends(Expect::post(&settings), &new), new.clone());
    list(&world, list_of(&new));
    let created = run(
        &world,
        "create --name guests --os Any --authentication-profile cloud --user-credential-or-client-cert-required true",
        "",
    );
    assert_eq!(data(&created), new);
    let said = created.stderr_text().into_owned();
    assert!(
        said.contains("the service decides where a new authentication setting goes"),
        "{said}"
    );

    list(&world, list_of(&there));
    let mut other = there.clone();
    other["os"] = "New".into();
    let error = failure(
        &run(&world, "replace staff --file -", &other.to_string()),
        1,
    );
    assert!(
        error.contains("`os` must be one of Any, Android,"),
        "{error}"
    );
    other["os"] = "Mac".into();
    list(&world, list_of(&there));
    world.expect_empty(put(&other));
    list(&world, list_of(&other));
    let updated = run(&world, "update staff --os Mac", "");
    assert_eq!(data(&updated), other);

    list(&world, list_of(&there));
    world.expect_empty(put(&other));
    list(&world, list_of(&other));
    let replaced = run(&world, "replace staff --file -", &other.to_string());
    assert_eq!(data(&replaced), other);

    list(&world, list_of(&there));
    let file = data(&run(&world, "export", ""));
    list(&world, list_of(&there));
    let same = run(&world, "import --file -", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    list(&world, list_of(&there));
    world.expect_empty(
        Expect::delete(&settings)
            .query("name", "staff")
            .query("folder", "Mobile Users"),
    );
    let deleted = run(&world, "delete staff --force", "");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    for run in [created, updated, replaced, deleted] {
        let said = run.stderr_text();
        assert!(said.ends_with(LAST_OF_SIGN_IN), "{said}");
    }
    world.done();
}

#[test]
fn a_move_says_the_new_place() {
    for (words, body, after, place) in [
        (
            "--top",
            json!({"name": "c", "where": "top"}),
            ["c", "a", "b"],
            1,
        ),
        (
            "--bottom",
            json!({"name": "c", "where": "bottom"}),
            ["a", "b", "c"],
            3,
        ),
        (
            "--before b",
            json!({"name": "c", "where": "before", "destination": "b"}),
            ["a", "c", "b"],
            2,
        ),
        (
            "--after a",
            json!({"name": "c", "where": "after", "destination": "a"}),
            ["a", "c", "b"],
            2,
        ),
    ] {
        let world = done(World::new(1));
        let finds = if words.contains(' ') { 2 } else { 1 };
        for _ in 0..finds {
            list(&world, all(&["a", "b", "c"]));
        }
        world.expect_empty(moves("c", body));
        list(&world, all(&after));
        let moved = run(&world, &format!("move c {words}"), "");
        assert_eq!(data(&moved), json!({"name": "c", "place": place, "of": 3}));
        world.done();
    }
}

#[test]
fn a_move_checks_first_and_a_dry_run_sends_nothing() {
    let world = done(World::new(4));
    for words in ["move c", "move c --top --bottom", "move c --before c"] {
        failure(&run(&world, words, ""), 2);
    }
    for _ in 0..2 {
        list(&world, all(&["a", "b", "c"]));
    }
    let dry = run(&world, "move c --before a --dry-run", "");
    let said = dry.stderr_text().into_owned();
    assert!(
        said.contains("would move the authentication setting `c` to the place before"),
        "{said}"
    );
    for _ in 0..2 {
        list(&world, all(&["a", "b", "c"]));
    }
    let error = failure(&run(&world, "move c --after nowhere", ""), 1);
    assert!(error.contains("`--after`: there is no"), "{error}");
    // The SDK would refuse it without saying why.
    list(&world, all(&["a/b", "c"]));
    let error = failure(&run(&world, "move a/b --top", ""), 1);
    assert!(error.contains("cannot move it"), "{error}");
    let mut elsewhere = setting("c", "Any");
    elsewhere["folder"] = "All".into();
    list(&world, list_of(&elsewhere));
    failure(&run(&world, "move c --top", ""), 1);
    world.done();
}

/// Whatever comes after the move, the request is made once.
#[test]
fn a_move_is_never_repeated() {
    let body = || json!({"name": "b", "where": "top"});
    let world = done(World::new(3));
    list(&world, all(&["a", "b"]));
    world.expect_status(moves("b", body()), 503, json!({}));
    let error = failure(&run(&world, "move b --top", ""), 1);
    assert!(error.contains("may already have acted"), "{error}");

    list(&world, all(&["a", "b"]));
    world.expect_empty(moves("b", body()));
    list(&world, all(&["a", "b"]));
    let error = failure(&run(&world, "move b --top", ""), 1);
    assert!(
        error.contains("the service took the move, but the list does not have it at that place"),
        "{error}"
    );

    list(&world, all(&["a", "b"]));
    world.expect_empty(moves("b", body()));
    world.expect_status(
        users(&path("authentication-settings"), "200"),
        400,
        json!({}),
    );
    let error = failure(&run(&world, "move b --top", ""), 1);
    assert!(
        error.contains("the service took the move, but the list cannot be read again"),
        "{error}"
    );
    world.done();
}
