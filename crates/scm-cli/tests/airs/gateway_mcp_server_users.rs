//! Who uses an MCP server: `list-users`, `set-users`, `list-connections` and `disconnect` of `scm airs gateway
//! mcp-servers`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::gateway_mcp_servers::{in_reef, path, run, run_with, searched, uuid, world};
use super::{World, data, failure, traced};

// Who may use it.

fn access() -> String {
    format!("{}/user-access", path(1))
}

fn person(number: usize, enabled: bool, own: bool) -> Value {
    json!({
        "user_id": uuid(number), "first_name": "Wilhelmina", "last_name": format!("Quill{number}"),
        "enabled": enabled, "has_override": own, "connection_status": "not_connected",
    })
}

/// As the service sends it.
fn shown(world: &World, default: &str, people: &[Value]) {
    let page = Expect::get(access()).query("page", "1");
    let answer = json!({
        "data": people, "default_user_access": default, "total": people.len(), "has_more": false,
    });
    world.expect(in_reef(page.query("page_size", "500")), 200, answer);
}

fn put(world: &World, body: Value) {
    let put = Expect::put(access()).json(body);
    world.expect(in_reef(put), 200, json!({"success": true}));
}

fn row(number: usize, enabled: bool) -> Value {
    json!({"user_id": uuid(number), "enabled": enabled})
}

const SET: [&str; 5] = ["set-users", "Tiller", "--file", "-", "--force"];
const DRY: [&str; 5] = ["set-users", "Tiller", "--file", "-", "--dry-run"];

#[test]
fn the_users_come_with_the_default_and_go_back_as_a_file() {
    let people = [person(31, true, false), person(32, false, true)];
    let world = world(2);
    searched(&world);
    shown(&world, "allow", &people);
    let file = data(&run(&world, &["list-users", "Tiller"]));
    assert_eq!(file["default_user_access"], "allow");
    assert_eq!(file["user_access"], json!(people));
    searched(&world);
    shown(&world, "allow", &people);
    let same = run_with(&world, &SET, &file.to_string());
    assert_eq!(data(&same), file);
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

/// Pages are numbered from one here.
#[test]
fn the_users_of_all_pages_are_one_list() {
    let people = [person(31, true, false), person(32, false, true)];
    let world = world(1);
    searched(&world);
    for (number, item) in ["1", "2"].into_iter().zip(&people) {
        let page = Expect::get(access()).query("page", number);
        let answer = json!({
            "data": [item], "default_user_access": "allow", "total": 2, "has_more": number == "1",
        });
        world.expect(in_reef(page.query("page_size", "500")), 200, answer);
    }
    let list = data(&run(&world, &["list-users", "Tiller"]));
    assert_eq!(list["user_access"], json!(people));
    world.done();
}

/// If the request is the whole list, the settings of the others would be gone without this.
#[test]
fn a_change_also_sends_the_settings_that_others_have_of_their_own() {
    let before = [
        person(31, true, false),
        person(32, false, true),
        person(33, true, false),
    ];
    let after = [
        person(31, false, true),
        before[1].clone(),
        before[2].clone(),
    ];
    let world = world(3);
    let file = json!({"user_access": [row(31, false)]}).to_string();
    searched(&world);
    shown(&world, "allow", &before);
    let error = failure(&run_with(&world, &SET[..4], &file), 1);
    assert!(error.contains("--force"), "{error}");
    searched(&world);
    shown(&world, "allow", &before);
    shown(&world, "allow", &before);
    let rows = json!([row(31, false), row(32, false)]);
    put(
        &world,
        json!({"default_user_access": "allow", "user_access": rows}),
    );
    shown(&world, "allow", &after);
    let run = run_with(&world, &SET, &file);
    assert_eq!(data(&run)["user_access"], json!(after));
    let status = run.stderr_text();
    assert!(status.contains(&uuid(31)), "{status}");
    // Who people are is private.
    assert!(
        !status.contains("Quill") && !status.contains("Wilhelmina"),
        "{status}"
    );
    world.done();
}

#[test]
fn whoever_loses_access_through_the_default_is_named() {
    let before = [
        person(31, true, false),
        person(32, true, true),
        person(33, true, false),
    ];
    let world = world(1);
    searched(&world);
    shown(&world, "allow", &before);
    // The file says that 33 keeps the access.
    let file = json!({"default_user_access": "deny", "user_access": [before[2]]});
    let dry = run_with(&world, &DRY, &file.to_string());
    let shown = data(&dry);
    let enabled: Vec<&Value> = (0..3)
        .map(|n| &shown["user_access"][n]["enabled"])
        .collect();
    assert_eq!(enabled, [false, true, true]);
    let status = dry.stderr_text();
    assert!(status.contains("from `allow` to `deny`"), "{status}");
    assert!(
        status.contains(&format!("disable the user {}", uuid(31))),
        "{status}"
    );
    assert!(!status.contains(&uuid(32)), "{status}");
    assert!(status.contains(&uuid(33)), "{status}");
    world.done();
}

#[test]
fn another_default_is_sent_with_whoever_does_not_follow_it() {
    let before = [
        person(31, true, false),
        person(32, false, true),
        person(33, true, false),
    ];
    let after = [
        person(31, false, false),
        before[1].clone(),
        person(33, true, true),
    ];
    let world = world(2);
    searched(&world);
    shown(&world, "allow", &before);
    shown(&world, "allow", &before);
    let rows = json!([row(32, false), row(33, true)]);
    put(
        &world,
        json!({"default_user_access": "deny", "user_access": rows}),
    );
    shown(&world, "deny", &after);
    let file = json!({"default_user_access": "deny", "user_access": [row(33, true)]});
    let run = run_with(&world, &SET, &file.to_string());
    let now = data(&run);
    assert_eq!(now["default_user_access"], "deny");
    assert_eq!(now["user_access"], json!(after));
    world.done();
}

/// The list need not have everybody.
#[test]
fn the_default_deny_asks_even_if_nobody_in_the_list_loses_access() {
    let world = world(1);
    searched(&world);
    shown(&world, "allow", &[person(32, true, true)]);
    let file = json!({"default_user_access": "deny"}).to_string();
    let error = failure(&run_with(&world, &SET[..4], &file), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

/// Whoever has the same access without it would lose that with the next default.
#[test]
fn a_setting_that_somebody_else_loses_is_an_error() {
    let before = [person(31, true, false), person(33, true, true)];
    let world = world(2);
    searched(&world);
    shown(&world, "allow", &before);
    shown(&world, "allow", &before);
    let rows = json!([row(31, false), row(33, true)]);
    put(
        &world,
        json!({"default_user_access": "allow", "user_access": rows}),
    );
    shown(
        &world,
        "allow",
        &[person(31, false, true), person(33, true, false)],
    );
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    let part = format!("`has_override` of the user {}", uuid(33));
    assert!(error.contains(&part), "{error}");
    world.done();
}

/// The request was made without it.
#[test]
fn a_setting_that_somebody_gets_in_the_meantime_stops_the_change() {
    let world = world(2);
    searched(&world);
    shown(
        &world,
        "allow",
        &[person(31, true, false), person(33, true, false)],
    );
    shown(
        &world,
        "allow",
        &[person(31, true, false), person(33, true, true)],
    );
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains("somebody else"), "{error}");
    assert!(error.contains(&uuid(33)), "{error}");
    world.done();
}

/// The vendor's documents do not promise the field.
#[test]
fn a_service_that_does_not_say_who_has_a_setting_gets_a_message() {
    let without = |number, enabled| {
        let mut person = person(number, enabled, false);
        person.as_object_mut().unwrap().remove("has_override");
        person
    };
    for is_shown in [false, true] {
        let world = world(2);
        searched(&world);
        let before = [without(31, true), without(33, true)];
        shown(&world, "allow", &before);
        shown(&world, "allow", &before);
        put(
            &world,
            json!({"default_user_access": "allow", "user_access": [row(31, false)]}),
        );
        let mut changed = without(31, false);
        if is_shown {
            changed["has_override"] = true.into();
        }
        shown(&world, "allow", &[changed, before[1].clone()]);
        let file = json!({"user_access": [row(31, false)]}).to_string();
        let run = run_with(&world, &SET, &file);
        data(&run);
        let status = run.stderr_text();
        assert!(status.contains("2 of 2 users"), "{status}");
        world.done();
    }
}

#[test]
fn a_setting_that_the_service_does_not_show_stops_the_change() {
    let mut unclear = person(33, true, true);
    unclear.as_object_mut().unwrap().remove("enabled");
    let before = [person(31, true, false), unclear];
    let world = world(2);
    searched(&world);
    shown(&world, "allow", &before);
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains(&uuid(33)), "{error}");
    assert!(error.contains("nothing changed"), "{error}");
    // The file can say it.
    searched(&world);
    shown(&world, "allow", &before);
    let file = json!({"user_access": [row(33, true)]}).to_string();
    data(&run_with(&world, &DRY, &file));
    world.done();
}

#[test]
fn somebody_else_who_loses_access_is_an_error() {
    let before = [person(31, true, false), person(32, true, true)];
    let world = world(2);
    searched(&world);
    shown(&world, "allow", &before);
    shown(&world, "allow", &before);
    let rows = json!([row(31, false), row(32, true)]);
    put(
        &world,
        json!({"default_user_access": "allow", "user_access": rows}),
    );
    shown(
        &world,
        "allow",
        &[person(31, false, true), person(32, false, true)],
    );
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains(&uuid(32)), "{error}");
    world.done();
}

/// The list need not have everybody, and a request takes nothing but an ID.
#[test]
fn a_user_who_is_not_in_the_list_needs_a_uuid() {
    let world = world(2);
    searched(&world);
    shown(&world, "deny", &[]);
    let file = json!({"user_access": [row(34, true)]}).to_string();
    let dry = run_with(&world, &DRY, &file);
    data(&dry);
    assert!(
        dry.stderr_text().contains("not in the list"),
        "{}",
        dry.stderr_text()
    );
    searched(&world);
    shown(&world, "deny", &[]);
    let file = json!({"user_access": [{"user_id": "quill@ferry.example", "enabled": true}]});
    let error = failure(&run_with(&world, &DRY, &file.to_string()), 1);
    assert!(error.contains("entry 1"), "{error}");
    assert!(!error.contains("quill"), "{error}");
    world.done();
}

/// Only the vendor's documents say that the ID of a user is a UUID.
#[test]
fn an_id_that_can_be_an_address_is_in_no_message() {
    let mut quill = person(31, true, true);
    quill["user_id"] = "quill@ferry.example".into();
    let world = world(1);
    searched(&world);
    shown(&world, "allow", &[person(32, true, true), quill]);
    let file = json!({"user_access": [{"user_id": "quill@ferry.example", "enabled": false}]});
    let dry = run_with(&world, &DRY, &file.to_string());
    assert_eq!(data(&dry)["user_access"][1]["enabled"], false);
    let status = dry.stderr_text();
    assert!(status.contains("disable user 2 of the list"), "{status}");
    assert!(!status.contains("quill"), "{status}");
    world.done();
}

/// Without it, nobody knows what was meant.
#[test]
fn a_new_user_needs_a_setting() {
    let world = world(1);
    searched(&world);
    shown(&world, "deny", &[]);
    let file = json!({"user_access": [{"user_id": uuid(34)}]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains("nothing changed"), "{error}");
    assert!(error.contains("enabled"), "{error}");
    world.done();
}

#[test]
fn a_default_that_the_service_does_not_know_is_refused() {
    let world = world(1);
    searched(&world);
    shown(&world, "allow", &[]);
    let file = json!({"default_user_access": "maybe"}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains("`allow` or `deny`"), "{error}");
    world.done();
}

/// The vendor documents it, and a real tenant left other fields out.
#[test]
fn a_default_that_the_service_does_not_say_is_not_made_up() {
    let before = [person(31, true, true)];
    let world = world(2);
    let answer = |people: &[Value]| json!({"data": people, "total": 1, "has_more": false});
    let page = |people: &[Value]| {
        let page = Expect::get(access()).query("page", "1");
        world.expect(in_reef(page.query("page_size", "500")), 200, answer(people));
    };
    searched(&world);
    page(&before);
    page(&before);
    put(&world, json!({"user_access": [row(31, false)]}));
    page(&[person(31, false, true)]);
    let file = json!({"user_access": [row(31, false)], "default_user_access": null});
    let run = run_with(&world, &SET, &file.to_string());
    data(&run);
    assert!(
        run.stderr_text().contains("does not say"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// The answer with a null that the SDK does not take. It is read once more then.
fn shown_with_null(world: &World, people: &[Value]) {
    let page = Expect::get(access()).query("page", "1").times(2);
    let answer = json!({
        "data": people, "default_user_access": "allow", "total": people.len(), "has_more": null,
    });
    world.expect(in_reef(page.query("page_size", "500")), 200, answer);
}

/// Somebody who never connected can have null there.
#[test]
fn a_null_does_not_make_the_users_unreadable() {
    let mut never = person(31, true, false);
    never["connection_status"] = Value::Null;
    let world = world(3);
    searched(&world);
    shown_with_null(&world, std::slice::from_ref(&never));
    let list = data(&run(&world, &["list-users", "Tiller"]));
    assert_eq!(list["user_access"], json!([never]));
    // It can also come only after the change.
    searched(&world);
    let before = [person(31, true, false), person(33, true, false)];
    shown(&world, "allow", &before);
    shown(&world, "allow", &before);
    put(
        &world,
        json!({"default_user_access": "allow", "user_access": [row(31, false)]}),
    );
    let mut after = [person(31, false, true), before[1].clone()];
    after[1]["connection_status"] = Value::Null;
    shown_with_null(&world, &after);
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let run = run_with(&world, &SET, &file);
    assert_eq!(data(&run)["user_access"], json!(after));
    world.done();
}

/// A null means as little as a field that is not there.
#[test]
fn a_null_for_a_setting_is_no_setting() {
    let mut unclear = person(33, true, true);
    unclear["enabled"] = Value::Null;
    let mut silent = person(34, true, true);
    silent["has_override"] = Value::Null;
    let world = world(1);
    searched(&world);
    shown_with_null(&world, &[person(31, true, false), unclear, silent]);
    let file = json!({"user_access": [row(31, false)]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains(&uuid(33)), "{error}");
    assert!(error.contains("nothing changed"), "{error}");
    world.done();
}

/// Only a null is forgiven.
#[test]
fn users_that_nobody_can_read_are_an_error() {
    let mut odd = person(31, true, false);
    odd["enabled"] = "perhaps".into();
    let world = world(1);
    searched(&world);
    shown_with_null(&world, &[odd]);
    let error = failure(&run(&world, &["list-users", "Tiller"]), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

/// The list can be older than what is there now, or that of another server.
#[test]
fn what_else_a_list_says_of_somebody_does_not_count() {
    let with_more = |number, enabled, own, seen: &str| {
        let mut person = person(number, enabled, own);
        person["last_seen"] = seen.into();
        person["email"] = format!("quill{number}@ferry.example").into();
        person
    };
    let world = world(1);
    searched(&world);
    shown(
        &world,
        "allow",
        &[with_more(31, true, false, "today"), person(32, true, false)],
    );
    // One that did not change, one of another server, and one who is only there now.
    let file = json!({"user_access": [
        with_more(31, true, false, "yesterday"), with_more(32, false, true, "never"),
        with_more(34, true, true, "never"),
    ]});
    let dry = run_with(&world, &DRY, &file.to_string());
    let after = data(&dry);
    let of = |field: &str| -> Vec<Value> {
        let users = after["user_access"].as_array().unwrap().iter();
        users.map(|user| user[field].clone()).collect()
    };
    assert_eq!(of("enabled"), [true, false, true]);
    // Nothing of the file is taken for a fact.
    assert_eq!(of("last_seen"), [json!("today"), Value::Null, Value::Null]);
    assert!(!dry.stderr_text().contains("quill"));
    world.done();
}

/// An older list can have a null, which says as little as no field.
#[test]
fn a_null_for_a_setting_in_the_file_changes_nothing() {
    let world = world(2);
    let mut old = person(31, true, false);
    old["enabled"] = Value::Null;
    old["last_seen"] = "yesterday".into();
    let file = json!({"user_access": [old, row(32, false)]}).to_string();
    searched(&world);
    let now = [person(31, true, false), person(32, true, false)];
    shown(&world, "allow", &now);
    let after = data(&run_with(&world, &DRY, &file));
    assert_eq!(after["user_access"][0], now[0]);
    assert_eq!(after["user_access"][1]["enabled"], false);
    // Somebody new has no setting that could stay.
    searched(&world);
    shown(&world, "allow", &now[1..]);
    let error = failure(&run_with(&world, &DRY, &file), 1);
    assert!(error.contains("`enabled`"), "{error}");
    world.done();
}

/// It would change nothing without a word.
#[test]
fn a_typing_error_in_the_place_of_the_setting_is_an_error() {
    let world = world(1);
    searched(&world);
    shown(&world, "allow", &[person(31, true, false)]);
    let file = json!({"user_access": [{"user_id": uuid(31), "enable": false}]}).to_string();
    let error = failure(&run_with(&world, &SET, &file), 1);
    assert!(error.contains("`enable`"), "{error}");
    world.done();
}

// Who is connected.

fn connections() -> String {
    format!("{}/connections", path(1))
}

fn connection(number: usize, since: &str) -> Value {
    json!({
        "user_id": uuid(number), "connected": true, "created_at": since, "last_updated_at": since,
        "access_token": "s3cret-pass-1", "refresh_token": "s3cret-pass-2", "berth": {"x": "s3cret-pass-3"},
    })
}

const MORNING: &str = "2026-12-01T08:00:00Z";
const EVENING: &str = "2026-12-01T20:00:00Z";

/// Pages are numbered from zero here.
fn connected(world: &World, items: &[Value]) {
    let page = Expect::get(connections()).query("current_page", "0");
    let answer = json!({"data": items, "total": items.len(), "has_more": false});
    world.expect(in_reef(page.query("page_size", "500")), 200, answer);
}

fn ids(list: &Value) -> Vec<&str> {
    let items = list.as_array().into_iter().flatten();
    items.filter_map(|item| item["user_id"].as_str()).collect()
}

#[test]
fn a_connection_is_shown_without_its_tokens() {
    let world = world(1);
    searched(&world);
    connected(&world, &[connection(31, MORNING), connection(31, EVENING)]);
    let run = run(&world, &["list-connections", "Tiller"]);
    let list = data(&run);
    assert_eq!(ids(&list), [uuid(31), uuid(31)]);
    assert_eq!(list[0]["created_at"], MORNING);
    assert_eq!(list[0]["access_token"], "[redacted]");
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cret"), "{text}");
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// The answer is read once more, and what is no plain value in it could still be a token.
#[test]
fn a_null_does_not_make_the_connections_unreadable() {
    for name in ["connected", "created_at", "last_updated_at"] {
        let mut item = connection(31, MORNING);
        item[name] = Value::Null;
        let world = world(1);
        searched(&world);
        let page = Expect::get(connections()).query("current_page", "0");
        let page = page.query("page_size", "500").times(2);
        let answer = json!({"data": [item, connection(32, MORNING)], "total": 2, "has_more": null});
        world.expect(in_reef(page), 200, answer);
        let run = run(&world, &["list-connections", "Tiller"]);
        let list = data(&run);
        assert_eq!(ids(&list), [uuid(31), uuid(32)]);
        assert_eq!(list[0][name], Value::Null);
        assert_eq!(list[0]["access_token"], "[redacted]");
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

/// Pages are numbered from zero here.
#[test]
fn the_connections_of_all_pages_are_one_list() {
    let world = world(1);
    searched(&world);
    for (number, user) in [("0", 31), ("1", 32)] {
        let page = Expect::get(connections()).query("current_page", number);
        let answer = json!({
            "data": [connection(user, MORNING)], "total": 2, "has_more": number == "0",
        });
        world.expect(in_reef(page.query("page_size", "500")), 200, answer);
    }
    let list = data(&run(&world, &["list-connections", "Tiller"]));
    assert_eq!(ids(&list), [uuid(31), uuid(32)]);
    world.done();
}

/// Nobody says what the service does without a user.
#[test]
fn a_disconnect_without_a_user_sends_nothing() {
    let world = world(0);
    let own = uuid(31);
    for (words, part) in [
        (&["--force"][..], "--all-users"),
        (&["--force", "--user", ""], "--user"),
        (&["--force", "--user", "quill@ferry.example"], "--user"),
        (&["--force", "--user", &own, "--all-users"], "--all-users"),
    ] {
        let words = [&["disconnect", "Tiller"], words].concat();
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains(part), "{error}");
        assert!(!error.contains("quill"), "{error}");
    }
    world.done();
}

#[test]
fn only_the_connections_of_the_user_end() {
    let there = [
        connection(31, MORNING),
        connection(32, MORNING),
        connection(31, EVENING),
    ];
    let own = uuid(31);
    let words = ["disconnect", "Tiller", "--user", &own];
    let world = world(2);
    searched(&world);
    connected(&world, &there);
    let dry = run(&world, &[&words[..], &["--dry-run"]].concat());
    assert_eq!(ids(&data(&dry)), [uuid(32)]);
    assert!(
        dry.stderr_text()
            .contains("dry run: would end 2 connections")
            && dry.stderr_text().contains("; nothing changed"),
        "{}",
        dry.stderr_text()
    );
    searched(&world);
    connected(&world, &there);
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();

    let world = self::world(2);
    searched(&world);
    connected(&world, &there);
    let delete = Expect::delete(connections()).query("user_id", &own);
    world.expect(in_reef(delete), 200, json!({"success": true}));
    // A program that connects again at once is no failure.
    let again = connection(31, "2026-12-02T08:00:00Z");
    connected(&world, &[there[1].clone(), again]);
    let run = run(&world, &[&words[..], &["--force"]].concat());
    assert_eq!(ids(&data(&run)), [uuid(32), own.clone()]);
    assert!(
        run.stderr_text().contains("2 connections"),
        "{}",
        run.stderr_text()
    );
    assert!(!run.stderr_text().contains("s3cret"));
    world.done();
}

fn delete(number: usize) -> Expect {
    in_reef(Expect::delete(connections()).query("user_id", uuid(number)))
}

const ALL: [&str; 4] = ["disconnect", "Tiller", "--all-users", "--force"];

#[test]
fn all_connections_end_only_if_that_was_asked_for() {
    // One request for each user, however many connections they have.
    let there = [
        connection(31, MORNING),
        connection(32, MORNING),
        connection(31, EVENING),
    ];
    let world = world(3);
    searched(&world);
    connected(&world, &there);
    world.expect(delete(31), 200, json!({}));
    world.expect(delete(32), 200, json!({}));
    let mut over = there[0].clone();
    over["connected"] = false.into();
    connected(&world, &[over]);
    data(&run(&world, &ALL));
    searched(&world);
    connected(&world, &[]);
    let none = run(&world, &ALL);
    assert_eq!(data(&none), json!([]));
    assert!(none.stderr_text().contains("nothing changed"));
    world.done();
}

/// A wrong ID must not look like a success.
#[test]
fn a_user_without_a_connection_is_an_error() {
    let world = world(1);
    searched(&world);
    connected(&world, &[connection(32, MORNING)]);
    let own = uuid(31);
    let words = ["disconnect", "Tiller", "--force", "--user", &own];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("no connection"), "{error}");
    assert!(error.contains("nothing changed"), "{error}");
    world.done();
}

#[test]
fn a_connection_that_stays_or_a_lost_answer_is_an_error() {
    let there = [connection(31, MORNING), connection(32, MORNING)];
    let world = world(2);
    searched(&world);
    connected(&world, &there);
    world.expect(delete(31), 200, json!({"success": true}));
    world.expect(delete(32), 200, json!({"success": true}));
    connected(&world, &there[1..]);
    let error = failure(&run(&world, &ALL), 1);
    assert!(error.contains("1 of 2"), "{error}");
    world.done();

    let world = self::world(2);
    searched(&world);
    connected(&world, &there);
    world.expect(delete(31), 500, json!({}));
    let error = failure(&run(&world, &ALL), 1);
    assert!(error.contains("may already have acted"), "{error}");
    assert!(error.contains("list-connections"), "{error}");
    world.done();
}

/// Some are signed out then, and some are not.
#[test]
fn a_request_that_fails_after_others_says_how_far_it_came() {
    let there = [connection(31, MORNING), connection(32, MORNING)];
    let world = world(2);
    searched(&world);
    connected(&world, &there);
    world.expect(delete(31), 200, json!({"success": true}));
    world.expect(delete(32), 400, json!({}));
    let error = failure(&run(&world, &ALL), 1);
    let user = format!("for the user {}", uuid(32));
    for part in ["1 of 2 users", &user, "list-connections"] {
        assert!(error.contains(part), "{part}: {error}");
    }
    assert!(!error.contains("may already have acted"), "{error}");
    world.done();
}

/// No request can name them, and one without a user could mean somebody else.
#[test]
fn a_connection_of_nobody_stops_all_before_the_first_request() {
    for id in [Value::Null, "quill@ferry.example".into()] {
        let mut unclear = connection(32, MORNING);
        unclear["user_id"] = id;
        let world = world(1);
        searched(&world);
        // A null is read once more.
        let times = if unclear["user_id"].is_null() { 2 } else { 1 };
        let page = Expect::get(connections()).query("current_page", "0");
        let page = page.query("page_size", "500").times(times);
        let answer = json!({"data": [connection(31, MORNING), unclear], "total": 2});
        world.expect(in_reef(page), 200, answer);
        let error = failure(&run(&world, &ALL), 1);
        assert!(error.contains("nothing changed"), "{error}");
        assert!(!error.contains("quill"), "{error}");
        world.done();
    }
}

#[test]
fn a_connection_that_is_over_is_left_alone() {
    let mut over = connection(31, MORNING);
    over["connected"] = false.into();
    let world = world(2);
    searched(&world);
    connected(&world, std::slice::from_ref(&over));
    let own = uuid(31);
    let words = ["disconnect", "Tiller", "--force", "--user", &own];
    let error = failure(&run(&world, &words), 1);
    assert!(
        error.contains("in the list, but is not connected"),
        "{error}"
    );
    searched(&world);
    connected(&world, &[over]);
    let all = run(&world, &ALL);
    assert_eq!(ids(&data(&all)), [own]);
    assert!(all.stderr_text().contains("nothing changed"));
    world.done();
}
