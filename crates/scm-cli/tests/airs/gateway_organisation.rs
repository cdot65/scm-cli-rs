//! `scm airs gateway organisation`: the tenant as the AI Gateway knows it.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const SELF: &str = "/ai_gw/admin/v2/organisations/self";
const ID: &str = "5e000000-0000-4000-8000-0000000000aa";

fn own() -> Value {
    json!({
        "id": ID, "name": "Harbour", "object": "organisation", "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-02T10:00:00Z",
    })
}

/// Never seen. The SDK documents these, and lets the first one through.
fn settings() -> Value {
    json!({
        "signing": "s3cret-settings", "dashboard_gateway_url": "https://s3cret.example",
        "dashboard_mcp_gateway_url": "https://mcp.s3cret.example", "debug_log": 0, "user_api_key_count": 4,
        "user_api_key_ttl": 30, "user_api_key_max_ttl": 90, "user_key_metadata": 1,
        "user_key_metadata_override": 0, "user_api_key_auto_create": false,
        "default_workspace_user_api_key_auto_create": false,
    })
}

fn with_setting(name: &str, value: Value) -> Value {
    let mut settings = settings();
    settings[name] = value;
    settings
}

/// It knows more, and has what must never be seen.
fn info() -> Value {
    json!({
        "id": ID, "name": "Harbour (old)", "object": "organisation", "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-02T10:00:00Z", "is_first_generation_done": 1,
        "disable_portkey_gateway": 1,
        "settings": settings(),
        "benefits": {"limits": {"cranes": 3}, "featureFlags": {}},
        "subscription": {"type": "yearly", "name": "Pier"},
    })
}

fn renamed(mut item: Value, name: &str) -> Value {
    item["name"] = name.into();
    // Of a time nobody asked for anything.
    item["last_updated_at"] = "2026-12-23T10:00:00Z".into();
    item
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn info_path(world: &World) -> String {
    format!("/ai_gw/admin/v2/organisations/{}/info", world.tenant.tsg_id)
}

fn read(world: &World, own: Value, info: Value) {
    world.expect(
        Expect::get(SELF),
        200,
        json!({"success": true, "data": own}),
    );
    world.expect(Expect::get(info_path(world)), 200, info);
}

#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = ["airs", "gateway", "organisation", "--debug"];
    let run = done(world.runner(&[&args, words].concat()).stdin(stdin).run());
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cr"), "{text}");
    }
    assert!(!traced(world).contains("s3cr"));
    run
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, &[words, &["--output", "json"]].concat(), "")
}

fn update(name: &str) -> Expect {
    Expect::put(SELF).json(json!({"name": name}))
}

#[test]
fn it_shows_both_answers_and_never_the_settings() {
    let world = world(4);
    let mut shown = info();
    shown["name"] = "Harbour".into();
    shown["settings"] = "[redacted]".into();
    read(&world, own(), info());
    assert_eq!(data(&run(&world, &["get"])), shown);

    for format in ["table", "pretty"] {
        read(&world, own(), info());
        let run = run_with(&world, &["get", "--output", format], "");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(run.stdout_text().contains("Harbour"));
        assert!(!run.stdout_text().contains("debug_log"));
    }

    read(&world, own(), info());
    let exported = data(&run(&world, &["export"]));
    assert_eq!(exported.get("settings"), None);
    assert_eq!(exported["name"], "Harbour");
    world.done();
}

#[test]
fn it_is_shown_without_what_the_service_refuses_to_tell() {
    for (status, answer, sign_ins, times) in [
        // The client signs in again and asks once more.
        (403, json!({"errorCode": "AB03"}), 2, 2),
        (404, json!({}), 1, 1),
        // Not what the SDK expects, so `scm` looks itself.
        (200, json!([]), 1, 2),
        (
            200,
            json!({"success": false, "data": {"message": "no"}}),
            1,
            2,
        ),
    ] {
        let world = world(sign_ins);
        let mut own = own();
        own["berth"] = "s3cret-berth".into();
        // Without `success`, on which the SDK insists.
        world.expect(Expect::get(SELF).times(2), 200, json!({"data": own}));
        world.expect(Expect::get(info_path(&world)).times(times), status, answer);
        let mut shown = own;
        shown["berth"] = "[redacted]".into();
        assert_eq!(data(&run(&world, &["get"])), shown);
        world.done();
    }
    let world = world(1);
    let failed = json!({"success": false, "data": own()});
    world.expect(Expect::get(SELF), 200, failed);
    let error = failure(&run(&world, &["get"]), 1);
    assert!(error.contains("says that the request failed"), "{error}");
    world.done();
}

/// Only a refusal says that these fields are not for this service account.
#[test]
fn a_second_request_that_fails_is_an_error() {
    let world = world(1);
    world.expect(
        Expect::get(SELF),
        200,
        json!({"success": true, "data": own()}),
    );
    world.expect(Expect::get(info_path(&world)), 501, json!({}));
    let error = failure(&run(&world, &["get"]), 1);
    assert!(error.contains("HTTP 501"), "{error}");
    world.done();
}

/// As the first answer is.
#[test]
fn a_second_answer_can_be_in_data_too() {
    let world = world(2);
    let wrapped = |info: Value| json!({"success": true, "data": info});
    let read = |own: Value, info: Value| {
        world.expect(Expect::get(SELF), 200, wrapped(own));
        // The SDK cannot read that, so it is read once more.
        world.expect(Expect::get(info_path(&world)).times(2), 200, wrapped(info));
    };
    read(own(), info());
    let mut shown = info();
    shown["name"] = "Harbour".into();
    shown["settings"] = "[redacted]".into();
    assert_eq!(data(&run(&world, &["get"])), shown);

    read(own(), info());
    world.expect(update("Marina"), 200, json!({"success": true}));
    read(renamed(own(), "Marina"), renamed(info(), "Marina"));
    data(&run(&world, &["update", "--name", "Marina"]));
    world.done();
}

#[test]
fn a_change_that_the_service_says_has_failed_is_an_error() {
    let world = world(1);
    read(&world, own(), info());
    world.expect(update("Marina"), 200, json!({"success": false}));
    let error = failure(&run(&world, &["update", "--name", "Marina"]), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn only_the_name_changes_and_everything_else_is_looked_at_afterwards() {
    let world = world(3);
    let words = ["update", "--name", "Marina"];
    read(&world, own(), info());
    let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
    assert_eq!(data(&dry)["name"], "Marina");

    read(&world, own(), info());
    world.expect(update("Marina"), 200, json!({"success": true}));
    // Somebody has made a key of an API in the meantime.
    let mut now = renamed(info(), "Marina");
    now["settings"] = with_setting("user_api_key_count", json!(5));
    read(&world, renamed(own(), "Marina"), now);
    assert_eq!(data(&run(&world, &words))["name"], "Marina");

    // Nothing is sent for a name that it has.
    read(&world, own(), info());
    let same = run(&world, &["update", "--name", "Harbour"]);
    assert!(same.stderr_text().contains("nothing changed"));
    data(&same);
    world.done();
}

/// The SDK insists on everything that it documents. A real tenant may have less.
#[test]
fn an_answer_that_the_sdk_cannot_read_is_read_all_the_same() {
    let world = world(1);
    let mut less = info();
    if let Some(settings) = less["settings"].as_object_mut() {
        settings.remove("debug_log");
    }
    world.expect(
        Expect::get(SELF),
        200,
        json!({"success": true, "data": own()}),
    );
    world.expect(Expect::get(info_path(&world)).times(2), 200, less);
    let shown = data(&run(&world, &["get"]));
    assert_eq!(shown["subscription"]["type"], "yearly");
    assert_eq!(shown["settings"], "[redacted]");
    world.done();
}

#[test]
fn what_got_lost_with_the_name_is_an_error() {
    for (field, now) in [
        ("disable_portkey_gateway", json!(0)),
        ("settings", with_setting("debug_log", json!(1))),
        ("settings", Value::Null),
        ("is_first_generation_done", json!(0)),
        ("benefits", json!({"limits": {}, "featureFlags": {}})),
        ("subscription", json!({"type": "free", "name": "None"})),
    ] {
        let world = world(1);
        read(&world, own(), info());
        world.expect(update("Marina"), 200, json!({}));
        let mut other = renamed(info(), "Marina");
        if now.is_null() {
            // The SDK cannot read that, so it is read once more.
            other[field] = Value::Null;
            world.expect(Expect::get(info_path(&world)), 200, other.clone());
        }
        other[field] = now;
        read(&world, renamed(own(), "Marina"), other);
        let error = failure(&run(&world, &["update", "--name", "Marina"]), 1);
        let said = format!("`{field}` is not what it was, although nothing was to change it");
        assert!(error.contains(&said), "{error}");
        world.done();
    }
    // All of it at once is no refusal.
    let world = world(1);
    read(&world, own(), info());
    world.expect(update("Marina"), 200, json!({}));
    let mut empty = renamed(info(), "Marina");
    for field in ["settings", "benefits", "subscription"] {
        empty[field] = Value::Null;
    }
    world.expect(Expect::get(info_path(&world)), 200, empty.clone());
    read(&world, renamed(own(), "Marina"), empty);
    let error = failure(&run(&world, &["update", "--name", "Marina"]), 1);
    for field in ["`settings`", "`benefits`", "`subscription`"] {
        assert!(error.contains(field), "{error}");
    }
    world.done();

    // Nobody can tell what an answer that is refused would have had.
    let world = self::world(1);
    read(&world, own(), info());
    world.expect(update("Marina"), 200, json!({}));
    let now = renamed(own(), "Marina");
    world.expect(
        Expect::get(SELF),
        200,
        json!({"success": true, "data": now}),
    );
    world.expect(Expect::get(info_path(&world)), 404, json!({}));
    data(&run(&world, &["update", "--name", "Marina"]));
    world.done();

    // Nor whether this was so before.
    let world = self::world(1);
    let refused = Expect::get(info_path(&world));
    world.expect(refused, 404, json!({}));
    world.expect(
        Expect::get(SELF),
        200,
        json!({"success": true, "data": own()}),
    );
    world.expect(update("Marina"), 200, json!({}));
    read(&world, renamed(own(), "Marina"), renamed(info(), "Marina"));
    data(&run(&world, &["update", "--name", "Marina"]));
    world.done();
}

#[test]
fn a_file_cannot_change_anything_else() {
    for (field, value) in [
        ("disable_portkey_gateway", json!(0)),
        ("settings", json!({"debug_log": 1})),
        ("berth", json!(7)),
    ] {
        for command in ["update", "import"] {
            let world = world(1);
            read(&world, own(), info());
            let file = json!({"name": "Marina", field: value}).to_string();
            let words = [command, "--file", "-", "--output", "json"];
            let error = failure(&run_with(&world, &words, &file), 1);
            assert!(error.contains("scm can change only `name`"), "{error}");
            world.done();
        }
    }
    let world = world(1);
    read(&world, own(), info());
    let file = json!({"id": "5e000000-0000-4000-8000-0000000000bb", "name": "Marina"});
    let words = ["import", "--file", "-", "--output", "json"];
    let error = failure(&run_with(&world, &words, &file.to_string()), 1);
    assert!(error.contains("another organisation"), "{error}");
    world.done();
}

#[test]
fn an_export_can_be_imported() {
    let world = world(3);
    read(&world, own(), info());
    let mut exported = data(&run(&world, &["export"]));
    let words = ["import", "--file", "-", "--output", "json"];
    // What the service counts by itself may be another number by now.
    let mut later = info();
    later["benefits"]["limits"]["cranes"] = 4.into();
    read(&world, own(), later);
    let same = run_with(&world, &words, &exported.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");

    exported["name"] = "Marina".into();
    read(&world, own(), info());
    world.expect(update("Marina"), 200, json!({}));
    read(&world, renamed(own(), "Marina"), renamed(info(), "Marina"));
    let run = run_with(&world, &words, &exported.to_string());
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn a_blank_name_is_refused() {
    let world = world(1);
    read(&world, own(), info());
    let words = ["update", "--file", "-"];
    let error = failure(&run_with(&world, &words, r#"{"name": " "}"#), 1);
    assert!(error.contains("`name` must not be empty"), "{error}");
    world.done();
}
