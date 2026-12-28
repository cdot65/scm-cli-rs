use super::*;

const TIMES: [&str; 4] = [
    "--start",
    "2026-02-01T00:00:00Z",
    "--end",
    "2026-02-02T01:00:00+01:00",
];
const PREVIEW: &str = "x-prisma-browser-preview";

fn user(external: Value) -> Value {
    json!({"id": id("US", 1), "email": "anna@harbour.example", "externalId": external})
}

/// The request for a page of what `ext-1` has.
fn evidence(path: &str) -> Expect {
    one(path)
        .header(PREVIEW, "evidences")
        .query("userId", "ext-1")
        .query("startTime", "2026-02-01T00:00:00Z")
        .query("endTime", "2026-02-02T00:00:00Z")
        .query("limit", "100")
}

/// The service wants the ID that the user has somewhere else.
#[test]
fn a_list_names_the_user_by_the_external_id() {
    for (kind, path) in [
        ("screenshots", "/evidences/screenshots"),
        ("recordings", "/evidences/recordings"),
    ] {
        let world = World::new(1);
        let people = one("/users").query("limit", "1000");
        world.expect(people, 200, listed(&[user("ext-1".into())]));
        world.expect(
            one(&format!("/users/{}", id("US", 1))),
            200,
            user("ext-1".into()),
        );
        let item = json!({
            "evidenceId": "ev-1", "type": "screenshot", "deviceId": id("DV", 1), "durationMs": null,
            "timestamp": "2026-02-01T10:00:00Z", "userId": "ext-1",
        });
        world.expect(evidence(path), 200, listed(std::slice::from_ref(&item)));
        let words = format!("{kind} list --user anna@harbour.example --output json");
        assert_eq!(data(&world.run(&words, &TIMES)), json!([item]));
        world.done();
    }
}

/// Each request needs all of it, so nothing is left out with a cursor.
#[test]
fn a_cursor_goes_with_the_user_and_the_times() {
    let world = World::new(1);
    world.expect(
        one(&format!("/users/{}", id("US", 1))).times(2),
        200,
        user("ext-1".into()),
    );
    let next = evidence("/evidences/screenshots").query("cursor", "c1");
    world.expect(next, 200, listed(&[]));
    let words = format!(
        "screenshots list --cursor c1 --output json --user {}",
        id("US", 1)
    );
    assert_eq!(data(&world.run(&words, &TIMES)), json!([]));
    world.done();
}

#[test]
fn a_user_without_an_external_id_has_no_evidence_to_ask_for() {
    let world = World::new(1);
    world.expect(
        one(&format!("/users/{}", id("US", 1))).times(2),
        200,
        user("".into()),
    );
    let words = format!("recordings list --user {}", id("US", 1));
    let error = failure(&world.run(&words, &TIMES), 1);
    assert!(error.contains("no external ID"), "{error}");
    assert!(!error.contains("anna"), "{error}");
    world.done();
}

#[test]
fn both_times_and_the_user_are_required() {
    let world = World::new(0);
    for (more, missing) in [
        (&["--user", "x", "--start", TIMES[1]][..], "--end"),
        (&["--user", "x", "--end", TIMES[1]], "--start"),
        (&["--start", TIMES[1], "--end", TIMES[3]], "--user"),
    ] {
        let error = failure(&world.run("screenshots list", more), 2);
        assert!(error.contains(missing), "{error}");
    }
    world.done();
}

#[test]
fn the_user_is_read_once_for_all_pages() {
    let world = World::new(1);
    // Once to find the user, and once for the external ID.
    let user_request = one(&format!("/users/{}", id("US", 1))).times(2);
    world.expect(user_request, 200, user("ext-1".into()));
    let whole = || {
        one("/evidences/screenshots")
            .query("userId", "ext-1")
            .query("startTime", "2026-02-01T00:00:00Z")
            .query("endTime", "2026-02-02T00:00:00Z")
            .query("limit", "1000")
    };
    let item = |name: &str| json!({"evidenceId": name});
    let info = json!({"hasNextPage": true, "cursor": "c1"});
    world.expect(
        whole(),
        200,
        json!({"data": [item("ev-1")], "pageInfo": info}),
    );
    world.expect(whole().query("cursor", "c1"), 200, listed(&[item("ev-2")]));
    let words = format!(
        "screenshots list --all --output json --user {}",
        id("US", 1)
    );
    assert_eq!(
        data(&world.run(&words, &TIMES)).as_array().map(Vec::len),
        Some(2)
    );
    world.done();
}
