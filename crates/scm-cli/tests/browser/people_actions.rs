//! What acts on a user, a device or a user request at once.

use super::*;

fn expect_action(world: &World, path: &str, body: Value, answer: Value) {
    let request = Expect::post(format!("/seb-api/v1{path}"));
    world.expect(request.json(body), 200, answer);
}

fn user() -> Value {
    json!({
        "id": id("UR", 1), "email": "anna@harbour.example", "name": "Anna Boat", "externalId": "external-1",
        "status": "active",
    })
}

fn device(status: &str) -> Value {
    json!({"id": id("DV", 1), "hostname": "tug-7", "status": status, "serialNumber": "SER1AL", "ip": "192.0.2.7"})
}

fn request(status: &str, more: Value) -> Value {
    let mut request = json!({
        "id": id("RQ", 1), "type": "WebAccess", "status": status, "userId": "external-1",
        "url": "https://quay.example/plans", "reason": "I need the plans",
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        request[name] = value.clone();
    }
    request
}

#[test]
fn an_action_on_a_user_names_the_id_and_not_the_address() {
    for (verb, flags) in [
        ("suspend", &["--force"][..]),
        ("resume", &[]),
        ("force-reauth", &["--force"]),
    ] {
        let world = World::new(1 + flags.len());
        world.expect(whole_page("/users"), 200, listed(&[user()]));
        let path = format!("/users/{verb}");
        let body = json!({"userIds": [id("UR", 1)]});
        expect_action(&world, &path, body, json!({"message": "done"}));
        let words = format!("users {verb} anna@harbour.example --debug");
        let run = world.run(&words, flags);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{said}");
        assert!(said.contains("asked the service to"), "{said}");
        assert!(said.contains(&id("UR", 1)), "{said}");
        for text in [&*said, &run.stdout_text(), &world.traced()] {
            assert!(!text.contains("anna@") && !text.contains("Anna"), "{text}");
        }
        world.done();
    }
}

/// What takes something away needs a terminal to ask on, or `--force`. Nothing was sent then.
#[test]
fn what_takes_something_away_asks_first() {
    let user = (format!("/users/{}", id("UR", 1)), user());
    let device = (format!("/devices/{}", id("DV", 1)), device("active"));
    let request = (
        format!("/user-requests/{}", id("RQ", 1)),
        request("Approved", json!({})),
    );
    for (words, (path, item)) in [
        ("users suspend", &user),
        ("users force-reauth", &user),
        ("devices suspend", &device),
        ("devices force-reauth", &device),
        ("devices archive", &device),
        ("devices delete", &device),
        ("user-requests decline", &request),
        ("user-requests revoke", &request),
    ] {
        let world = World::new(2);
        world.expect(one(path).times(2), 200, item.clone());
        let item = item["id"].as_str().unwrap();
        let error = failure(&world.run(words, &[item]), 1);
        assert!(error.contains("--force"), "{words}: {error}");
        let run = world.run(words, &[item, "--dry-run"]);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{said}");
        assert!(said.contains("dry run: would"), "{said}");
        assert!(said.contains(item), "{words}: {said}");
        for private in ["anna@", "SER1AL", "192.0.2.7", "quay.example"] {
            assert!(!said.contains(private), "{words}: {said}");
        }
        world.done();
    }
}

#[test]
fn what_gives_something_back_does_not_ask_and_has_a_dry_run() {
    let world = World::new(1);
    let path = format!("/devices/{}", id("DV", 1));
    world.expect(one(&path), 200, device("archived"));
    let run = world.run("devices unarchive --dry-run", &[&id("DV", 1)]);
    let said = run.stderr_text();
    assert!(
        said.contains("would unarchive") && said.contains("tug-7"),
        "{said}"
    );
    world.done();
}

#[test]
fn an_action_on_a_device_is_done_if_the_answer_names_the_device() {
    for (verb, path, answered, flags) in [
        ("suspend", "suspend", "suspendedDeviceIds", &["--force"][..]),
        ("resume", "resume", "resumedDeviceIds", &[]),
        (
            "force-reauth",
            "force-reauth",
            "forcedReauthDeviceIds",
            &["--force"],
        ),
        ("archive", "archive", "archivedDeviceIds", &["--force"]),
        ("unarchive", "restore", "restoredDeviceIds", &[]),
        ("delete", "delete", "deletedDeviceIds", &["--force"]),
    ] {
        let device_path = format!("/devices/{}", id("DV", 1));
        let path = format!("/devices/{path}");
        let body = json!({"deviceIds": [id("DV", 1)]});
        let words = format!("devices {verb} {}", id("DV", 1));

        let world = World::new(1 + flags.len());
        world.expect(one(&device_path), 200, device("active"));
        expect_action(
            &world,
            &path,
            body.clone(),
            json!({answered: [id("DV", 1)], "message": "1 device"}),
        );
        let run = world.run(&words, flags);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        world.done();

        for other in [
            json!({}),
            json!({answered: []}),
            json!({answered: [id("DV", 2)]}),
        ] {
            let world = World::new(1 + flags.len());
            world.expect(one(&device_path), 200, device("active"));
            expect_action(&world, &path, body.clone(), other);
            let error = failure(&world.run(&words, flags), 1);
            assert!(error.contains("did not say that it did"), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_suspended_device_is_never_deleted() {
    for flag in ["--force", "--dry-run"] {
        let world = World::new(1);
        let path = format!("/devices/{}", id("DV", 1));
        world.expect(one(&path), 200, device("Suspended"));
        let error = failure(&world.run("devices delete", &[&id("DV", 1), flag]), 1);
        assert!(error.contains("devices resume"), "{error}");
        world.done();
    }
}

/// It may have been suspended in the meantime, and only the service knows.
#[test]
fn a_refused_deletion_says_what_it_can_mean() {
    let world = World::new(2);
    world.expect(
        one(&format!("/devices/{}", id("DV", 1))),
        200,
        device("active"),
    );
    let request = Expect::post("/seb-api/v1/devices/delete").any_body();
    let answer =
        json!({"error": {"code": "CANNOT_DELETE_SUSPENDED_DEVICE", "message": "tug-7 of Anna"}});
    world.expect(request, 400, answer);
    let error = failure(&world.run("devices delete --force", &[&id("DV", 1)]), 1);
    assert!(
        error.contains("HTTP 400") && error.contains("suspended"),
        "{error}"
    );
    assert!(!error.contains("Anna"), "{error}");
    world.done();
}

#[test]
fn a_request_is_approved_for_a_time() {
    let world = World::new(1);
    let path = format!("/user-requests/{}", id("RQ", 1));
    world.expect(one(&path), 200, request("Pending", json!({})));
    expect_action(
        &world,
        &format!("{path}/action"),
        json!({"action": "approve", "adminBypassTimeframe": "4h", "adminComment": "Until noon"}),
        json!({}),
    );
    let now = request(
        "Approved",
        json!({"adminComment": "Until noon", "adminBypassTimeframe": 240}),
    );
    world.expect(one(&path), 200, now.clone());
    let words = "user-requests approve --duration 4h --output json --comment";
    let run = world.run(words, &["Until noon", &id("RQ", 1)]);
    assert_eq!(data(&run), now);
    world.done();

    let world = World::new(0);
    let error = failure(&world.run("user-requests approve", &[&id("RQ", 1)]), 2);
    assert!(error.contains("--duration"), "{error}");
    world.done();
}

#[test]
fn a_request_is_declined_and_revoked() {
    for (words, path, body, now) in [
        (
            "decline",
            "action",
            json!({"action": "decline"}),
            request("Declined", json!({})),
        ),
        (
            "decline --comment No",
            "action",
            json!({"action": "decline", "adminComment": "No"}),
            request("declined", json!({"adminComment": "No"})),
        ),
        ("revoke", "revoke", json!({}), request("Revoked", json!({}))),
        (
            "revoke --comment Over",
            "revoke",
            json!({"revokerComment": "Over"}),
            request("Revoked", json!({"revokerComment": "Over"})),
        ),
    ] {
        let world = World::new(2);
        let at = format!("/user-requests/{}", id("RQ", 1));
        world.expect(one(&at), 200, request("Pending", json!({})));
        expect_action(&world, &format!("{at}/{path}"), body, now.clone());
        world.expect(one(&at), 200, now.clone());
        let words = format!("user-requests {words} --force --output json");
        assert_eq!(data(&world.run(&words, &[&id("RQ", 1)])), now);
        world.done();
    }
}

/// The service took the request, but the item does not have what was asked for.
#[test]
fn a_request_that_is_not_what_was_asked_for_is_a_failure() {
    for (now, what) in [
        (
            request("Pending", json!({"adminComment": "Tide"})),
            "status",
        ),
        (request("Approved", json!({})), "adminComment"),
    ] {
        let world = World::new(1);
        let path = format!("/user-requests/{}", id("RQ", 1));
        world.expect(one(&path), 200, request("Pending", json!({})));
        let action = Expect::post(format!("/seb-api/v1{path}/action")).any_body();
        world.expect(action, 200, json!({}));
        world.expect(one(&path), 200, now);
        let words = "user-requests approve --duration Once --comment Tide";
        let error = failure(&world.run(words, &[&id("RQ", 1)]), 1);
        assert!(
            error.contains("took the request") && error.contains(what),
            "{error}"
        );
        assert!(!error.contains("Tide"), "{error}");
        world.done();
    }
}

/// The status alone says nothing about a second approval, and the time has no unit.
#[test]
fn a_second_approval_that_changes_nothing_is_a_failure() {
    let old = json!({"adminBypassTimeframe": 60, "responseTime": "2026-12-01T08:00:00Z"});
    let longer = json!({"adminBypassTimeframe": 43200, "responseTime": "2026-12-01T08:00:00Z"});
    let later = json!({"adminBypassTimeframe": 60, "responseTime": "2026-12-02T08:00:00Z"});
    for (now, is_done) in [(old.clone(), false), (longer, true), (later, true)] {
        let world = World::new(1);
        let path = format!("/user-requests/{}", id("RQ", 1));
        world.expect(one(&path), 200, request("Approved", old.clone()));
        let body = json!({"action": "approve", "adminBypassTimeframe": "30d"});
        expect_action(&world, &format!("{path}/action"), body, json!({}));
        let now = request("Approved", now);
        world.expect(one(&path), 200, now.clone());
        let words = "user-requests approve --duration 30d --output json";
        let run = world.run(words, &[&id("RQ", 1)]);
        if is_done {
            assert_eq!(data(&run), now);
        } else {
            let error = failure(&run, 1);
            assert!(error.contains("approved before"), "{error}");
        }
        world.done();
    }
}
