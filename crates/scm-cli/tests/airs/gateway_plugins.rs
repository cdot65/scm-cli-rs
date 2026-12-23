//! `scm airs gateway plugins`: plugins with credentials, which nothing can change or delete.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/plugins";
const PIER: &str = "5e000000-0000-4000-8000-00000000000a";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000b";
const MASK: &str = "s3cr****";
const NO_WAY_BACK: &str = "nothing can delete";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn plugin(number: usize, integration: &str) -> Value {
    json!({
        "id": uuid(number), "integration_id": integration, "credentials": {"api_key": "s3cr*****x9"},
        "owner_id": uuid(99), "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z", "status": "active", "integration_slug": "pier-scan",
        "plugin_provider_id": uuid(98), "plugin_provider_slug": "crane-check", "object": "plugin",
    })
}

fn shown(mut plugin: Value) -> Value {
    plugin["credentials"]["api_key"] = "[redacted]".into();
    plugin
}

fn new(world: &World) -> Value {
    json!({
        "organisation_id": world.tenant.tsg_id, "integration_id": QUAY,
        "credentials": {"api_key": "s3cret-key-1"},
    })
}

fn file() -> String {
    json!({"integration_id": QUAY, "credentials": {"api_key": "s3cret-key-1"}}).to_string()
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn listed(world: &World, plugins: &[Value]) {
    let answer = json!({"object": "list", "total": plugins.len(), "data": plugins});
    world.expect(Expect::get(PATH), 200, answer);
}

#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "plugins", "--debug"];
    let args = [&args, words, &["--output", "json"]].concat();
    let run = done(world.runner(&args).stdin(stdin).run());
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cr"), "{text}");
    }
    assert!(!traced(world).contains("s3cr"));
    run
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[test]
fn it_lists_and_finds_them_without_their_credentials() {
    let there = [plugin(1, PIER), plugin(2, QUAY)];
    let world = world(3);
    listed(&world, &there);
    assert_eq!(
        data(&run(&world, &["list"])),
        json!(there.clone().map(shown))
    );
    listed(&world, &there);
    assert_eq!(
        data(&run(&world, &["get", &uuid(2)])),
        shown(there[1].clone())
    );
    listed(&world, &there);
    let error = failure(&run(&world, &["get", &uuid(3)]), 1);
    assert!(error.contains("no plugin"), "{error}");
    world.done();
}

/// A real tenant leaves out what the documents promise, and has more than they say.
#[test]
fn it_shows_what_the_sdk_cannot_read() {
    let mut odd = plugin(1, PIER);
    odd["credentials"] = json!("s3cret-text");
    odd["berth"] = json!({"note": "s3cret-note"});
    if let Some(fields) = odd.as_object_mut() {
        fields.remove("plugin_provider_slug");
    }
    let mut shown = odd.clone();
    shown["credentials"] = "[redacted]".into();
    shown["berth"] = "[redacted]".into();
    let world = world(1);
    // The SDK insists on a total, so it is read once more.
    let answer = json!({"data": [odd]});
    world.expect(Expect::get(PATH).times(2), 200, answer);
    assert_eq!(data(&run(&world, &["list"])), json!([shown]));
    world.done();
}

#[test]
fn a_part_of_the_list_is_an_error() {
    for words in [vec!["list"], vec!["get", QUAY]] {
        let world = world(1);
        let answer = json!({"object": "list", "total": 3, "data": [plugin(1, PIER)]});
        world.expect(Expect::get(PATH), 200, answer);
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains('3') && error.contains('1'), "{error}");
        world.done();
    }
}

#[test]
fn a_new_one_comes_from_a_file_and_is_read_again() {
    let words = ["create", "--file", "-"];
    let world = world(2);
    listed(&world, &[plugin(1, PIER)]);
    let dry = run_with(&world, &[&words[..], &["--dry-run"]].concat(), &file());
    let mut planned = new(&world);
    planned["credentials"]["api_key"] = "[redacted]".into();
    assert_eq!(data(&dry), planned);
    assert!(dry.stderr_text().contains(NO_WAY_BACK));

    listed(&world, &[plugin(1, PIER)]);
    let answer =
        json!({"id": uuid(2), "success": true, "data": {"credentials": {"api_key": "s3cr**x"}}});
    world.expect(Expect::post(PATH).json(new(&world)), 200, answer);
    listed(&world, &[plugin(1, PIER), plugin(2, QUAY)]);
    let run = run_with(&world, &words, &file());
    assert_eq!(data(&run), shown(plugin(2, QUAY)));
    assert!(run.stderr_text().contains(NO_WAY_BACK));
    world.done();
}

/// Nobody could take one of the two away.
#[test]
fn a_second_one_for_the_same_integration_is_refused() {
    let world = world(2);
    for more in [&[][..], &["--dry-run"]] {
        listed(&world, &[plugin(1, &QUAY.to_uppercase())]);
        let words = [&["create", "--file", "-"], more].concat();
        let error = failure(&run_with(&world, &words, &file()), 1);
        for part in [&uuid(1), "already", NO_WAY_BACK] {
            assert!(error.contains(part), "{error}");
        }
    }
    world.done();
}

#[test]
fn a_plugin_that_does_not_say_its_integration_could_be_the_same() {
    let world = world(2);
    let mut odd = plugin(1, PIER);
    odd["integration_id"] = Value::Null;
    for more in [&[][..], &["--dry-run"]] {
        // The SDK cannot read that, so it is read once more.
        let answer = json!({"object": "list", "total": 1, "data": [odd]});
        world.expect(Expect::get(PATH).times(2), 200, answer);
        let words = [&["create", "--file", "-"], more].concat();
        let error = failure(&run_with(&world, &words, &file()), 1);
        for part in [&uuid(1), "cannot tell", NO_WAY_BACK] {
            assert!(error.contains(part), "{error}");
        }
    }
    world.done();
}

#[test]
fn a_list_that_failed_is_not_an_empty_one() {
    for (words, stdin) in [
        (&["list"][..], String::new()),
        (&["create", "--file", "-"], file()),
    ] {
        let world = world(1);
        let answer = json!({"success": false, "object": "list", "total": 0, "data": []});
        world.expect(Expect::get(PATH), 200, answer);
        let error = failure(&run_with(&world, words, &stdin), 1);
        assert!(error.contains("says that the request failed"), "{error}");
        world.done();
    }
}

#[test]
fn a_file_that_is_not_a_plugin_sends_nothing() {
    for (file, part) in [
        (json!({"integration_id": QUAY}), "`credentials`"),
        (
            json!({"integration_id": QUAY, "credentials": {}}),
            "`credentials`",
        ),
        (
            json!({"integration_id": QUAY, "credentials": {"api_key": MASK}}),
            "mask",
        ),
        (
            json!({"credentials": {"a": "s3cret-key-1"}}),
            "`integration_id`",
        ),
        (
            json!({"integration_id": "pier", "credentials": {"a": "s3cret-key-1"}}),
            "`integration_id`",
        ),
        (
            json!({"integration_id": QUAY, "credentials": {"a": "s3cret-key-1"}, "berth": 1}),
            "takes only",
        ),
    ] {
        let world = done(World::new(&["apps"], 0));
        // The client is made before the body is complete, but asks for nothing.
        let words = ["create", "--dry-run", "--file", "-"];
        let error = failure(&run_with(&world, &words, &file.to_string()), 1);
        assert!(error.contains(part), "{error}");
        world.done();
    }
}

#[test]
fn an_unknown_end_says_to_look_first() {
    let words = ["create", "--file", "-"];
    for (status, answer, part) in [
        (504, json!({}), "may already have acted"),
        (
            200,
            json!({"success": false, "data": {"message": "s3cret-key-1"}}),
            "may already have acted",
        ),
        (200, json!({"success": true}), "sent no ID"),
    ] {
        let world = world(1);
        listed(&world, &[]);
        world.expect(Expect::post(PATH).json(new(&world)), status, answer);
        let error = failure(&run_with(&world, &words, &file()), 1);
        assert!(error.contains(part) && error.contains("`list`"), "{error}");
        world.done();
    }
    // A refusal, whatever it repeats.
    let world = world(1);
    listed(&world, &[]);
    let answer = json!({"message": "s3cret-key-1 is wrong"});
    world.expect(Expect::post(PATH).json(new(&world)), 400, answer);
    let error = failure(&run_with(&world, &words, &file()), 1);
    assert!(error.contains("HTTP 400"), "{error}");
    world.done();
}

#[test]
fn an_id_in_the_data_of_the_answer_counts() {
    let world = world(1);
    listed(&world, &[]);
    let answer = json!({"success": true, "data": {"id": uuid(2)}});
    world.expect(Expect::post(PATH).json(new(&world)), 200, answer);
    listed(&world, &[plugin(2, QUAY)]);
    let run = run_with(&world, &["create", "--file", "-"], &file());
    assert_eq!(data(&run), shown(plugin(2, QUAY)));
    world.done();
}

#[test]
fn the_help_says_that_nothing_deletes_one() {
    let world = done(World::new(&[], 0));
    let args = ["airs", "gateway", "plugins", "create", "--help"];
    let run = done(world.runner(&args).run());
    assert_eq!(run.code(), Some(0));
    let help = run
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(help.contains(NO_WAY_BACK), "{help}");
    assert!(!help.contains("--credential"), "{help}");
    world.done();
}
