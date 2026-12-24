//! `scm airs gateway service-api-keys` and `user-api-keys`: the keys with which programs and people use the AI
//! Gateway, in one workspace.

use std::fs;
use std::path::Path;

use scm_cli_test_harness::{Expect, Reply, Run, Runner};
use serde_json::{Value, json};

use super::{SCM, World, data, done, failure, traced};

const WEB: &str = "5e000000-0000-4000-8000-00000000000b";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
/// What the service makes and shows once.
const MADE: &str = "s3cret-made-by-the-gateway-1";
const PERSON: &str = "5e000000-0000-4000-8000-0000000000aa";

/// The two kinds differ in nothing else.
struct Kind {
    name: &'static str,
    path: &'static str,
    of: &'static str,
    /// Only a new key of a person has it.
    user: Option<&'static str>,
}

const SERVICE: Kind = Kind {
    name: "service-api-keys",
    path: "/ai_gw/v2/api-keys/service",
    of: "workspace-service",
    user: None,
};
const USER: Kind = Kind {
    name: "user-api-keys",
    path: "/ai_gw/v2/api-keys/user",
    of: "workspace-user",
    user: Some(PERSON),
};
const KINDS: [Kind; 2] = [SERVICE, USER];

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

impl Kind {
    fn one(&self, number: usize) -> String {
        format!("{}/{}", self.path, uuid(number))
    }

    /// As the service has it.
    fn key(&self) -> Value {
        let mut key = json!({
            "id": uuid(1), "name": "harbor", "description": "Nightly jobs", "type": self.of,
            "organisation_id": uuid(900), "workspace_id": WEB, "status": "active", "creation_mode": "api",
            "created_at": "2026-12-01T10:00:00.000Z", "last_updated_at": "2026-12-02T10:00:00.000Z",
            "rate_limits": [{"type": "requests", "unit": "rpm", "value": 60}],
            "usage_limits": {
                "type": "cost", "credit_limit": 500, "alert_threshold": 400, "periodic_reset": "monthly",
                "periodic_reset_days": null, "next_usage_reset_at": "2099-01-01T00:00:00.000Z",
            },
            "reset_usage": 3, "scopes": ["berths.read"],
            "defaults": {"metadata": {"team": "quay"}, "config_id": "tideway-1c"},
            "alert_emails": ["ops@example.test"], "expires_at": "2099-06-30T00:00:00.000Z",
            "masked_key": "hb****9x", "object": "api-key",
        });
        if let Some(user) = self.user {
            key["user_id"] = user.into();
        }
        key
    }

    /// Lists `items` with a right total.
    fn list(&self, world: &World, items: &[Value]) {
        let answer = json!({"object": "list", "total": items.len(), "data": items});
        self.list_as(world, answer);
    }

    fn list_as(&self, world: &World, answer: Value) {
        let list = Expect::get(self.path).query("workspace_id", WEB);
        world.expect(list, 200, answer);
    }

    fn get(&self, world: &World, item: &Value) {
        world.expect(Expect::get(self.one(1)), 200, item.clone());
    }

    /// What an action that sends the key again reads: the same, and the key once more right before.
    fn found_to_send(&self, world: &World, item: &Value) {
        self.found(world, item);
        self.get(world, item);
    }

    /// The list and the key, as a change of it by its name reads them.
    fn found(&self, world: &World, item: &Value) {
        self.list(world, std::slice::from_ref(item));
        self.get(world, item);
    }

    fn put(&self, world: &World, body: Value) {
        let answer = json!({"success": true, "data": {}});
        world.expect(Expect::put(self.one(1)).json(body), 200, answer);
    }

    /// Runs `scm airs gateway <kind> <words> --workspace <web>`, with a trace, which must not have a secret either.
    #[track_caller]
    fn run_with(&self, world: &World, words: &[&str], stdin: &str) -> Run {
        let args = ["airs", "gateway", self.name, "--debug", "--output", "json"];
        let args = [&args, words, &["--workspace", WEB]].concat();
        done(world.runner(&args).stdin(stdin).run())
    }

    #[track_caller]
    fn run(&self, world: &World, words: &[&str]) -> Run {
        self.run_with(world, words, "")
    }

    #[track_caller]
    fn import(&self, world: &World, file: &Value) -> Run {
        self.run_with(world, &["import", "--file", "-"], &file.to_string())
    }

    /// The words of `create`, without the file for the key.
    fn create(&self) -> Vec<&'static str> {
        let mut words = vec!["create", "--name", "harbor", "--scope", "berths.read"];
        if let Some(user) = self.user {
            words.extend(["--user-id", user]);
        }
        words
    }

    fn new_body(&self, world: &World) -> Value {
        let mut body = json!({
            "name": "harbor", "scopes": ["berths.read"], "type": self.of, "workspace_id": WEB,
            "organisation_id": world.tenant.tsg_id,
        });
        if let Some(user) = self.user {
            body["user_id"] = user.into();
        }
        body
    }
}

/// What a change sends of [`Kind::key`], if nothing changes: all that the service takes, and no order.
fn sent() -> Value {
    json!({
        "name": "harbor", "description": "Nightly jobs", "scopes": ["berths.read"],
        "rate_limits": [{"type": "requests", "unit": "rpm", "value": 60}],
        "usage_limits": {
            "type": "cost", "credit_limit": 500, "alert_threshold": 400, "periodic_reset": "monthly",
            "next_usage_reset_at": "2099-01-01T00:00:00Z",
        },
        "defaults": {"metadata": {"team": "quay"}, "config_id": "tideway-1c"},
        "alert_emails": ["ops@example.test"], "expires_at": "2099-06-30T00:00:00Z",
    })
}

fn with(mut item: Value, pointer: &str, value: Value) -> Value {
    let (parent, field) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(parent) = item.pointer_mut(parent) {
        parent[field] = value;
    }
    item
}

fn without(mut item: Value, field: &str) -> Value {
    if let Some(fields) = item.as_object_mut() {
        fields.remove(field);
    }
    item
}

fn plain() -> Value {
    json!({
        "id": uuid(1), "name": "harbor", "type": SERVICE.of, "workspace_id": WEB, "status": "active",
        "scopes": ["berths.read"], "object": "api-key",
    })
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn typed(world: &World, name: &str) -> String {
    let path = world.sandbox.home().join(name);
    path.to_string_lossy().into_owned()
}

#[track_caller]
fn saved(path: &str) {
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(text, MADE);
}

#[track_caller]
fn has_no_key(world: &World, run: &Run) {
    let texts = [
        run.stdout_text().into_owned(),
        run.stderr_text().into_owned(),
        traced(world),
    ];
    for text in texts {
        assert!(!text.contains("s3cret"), "{text}");
    }
}

/// If nobody reads standard error, a message can wait for ever. The key must be in its file by then.
#[track_caller]
fn comes_after_the_key(run: &Run, message: &str) {
    let text = run.stderr_text();
    let is_saved = text.find("the secret `key`");
    assert!(
        is_saved.is_some() && is_saved < text.find(message),
        "{text}"
    );
}

/// The report of an import that failed, and what was said about it.
#[track_caller]
fn refused(run: &Run) -> String {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

#[track_caller]
fn says(text: &str, words: &[&str]) {
    for word in words {
        assert!(text.contains(word), "`{word}` is not in: {text}");
    }
}

// The workspace and the list.

#[test]
fn a_workspace_is_required() {
    for kind in KINDS {
        let world = world(0);
        let run = done(world.runner(&["airs", "gateway", kind.name, "list"]).run());
        says(&failure(&run, 2), &["--workspace"]);
        world.done();
    }
}

/// The vendor documents a total. Other lists of the gateway came without it.
#[test]
fn a_list_is_shown_with_and_without_a_total() {
    for kind in KINDS {
        // The vendor's documents have the key itself here too.
        let item = with(kind.key(), "/key", MADE.into());
        for times in [1, 2] {
            let world = world(1);
            let answer = if times == 1 {
                json!({"object": "list", "total": 1, "data": [item]})
            } else {
                json!({"object": "list", "data": [item]})
            };
            for _ in 0..times {
                kind.list_as(&world, answer.clone());
            }
            let run = kind.run(&world, &["list"]);
            let shown = data(&run);
            assert_eq!(shown[0]["name"], "harbor");
            assert_eq!(shown[0]["masked_key"], "hb****9x");
            assert_eq!(shown[0]["defaults"]["metadata"]["team"], "quay");
            has_no_key(&world, &run);
            world.done();
        }
    }
}

#[test]
fn a_list_that_is_cut_is_an_error() {
    let one = [SERVICE.key()];
    for (answer, words) in [
        (
            json!({"object": "list", "total": 7, "data": one}),
            &["1", "7"][..],
        ),
        (
            json!({"object": "list", "total": 0, "data": one}),
            &["1", "0"],
        ),
        (
            json!({"object": "list", "total": 1, "has_more": true, "data": one}),
            &["more"],
        ),
    ] {
        let world = world(1);
        SERVICE.list_as(&world, answer);
        says(&failure(&SERVICE.run(&world, &["list"]), 1), words);
        world.done();
    }
    // Without a total, the second answer is what counts.
    for answer in [
        json!({"object": "list", "has_more": true, "data": one}),
        json!({"object": "list"}),
        json!({"object": "list", "data": {}}),
    ] {
        let world = world(1);
        SERVICE.list_as(&world, answer.clone());
        SERVICE.list_as(&world, answer);
        failure(&SERVICE.run(&world, &["list"]), 1);
        world.done();
    }
}

#[test]
fn two_keys_with_one_name_are_told_apart_by_their_id() {
    let world = world(1);
    let other = with(SERVICE.key(), "/id", uuid(2).into());
    SERVICE.list(&world, &[SERVICE.key(), other]);
    let error = failure(&SERVICE.run(&world, &["delete", "harbor", "--force"]), 1);
    says(&error, &[&uuid(1), &uuid(2)]);
    world.done();
}

/// The gateway gets no workspace with these requests, so this is the only guard.
#[test]
fn a_key_of_another_workspace_is_never_touched() {
    for kind in KINDS {
        let world = world(5);
        let other = with(kind.key(), "/workspace_id", LAB.into());
        let (id, path) = (uuid(1), typed(&world, "made"));
        for words in [
            &["get", &id][..],
            &["update", &id, "--description", "x"],
            &["delete", &id, "--force"],
            &["rotate", &id, "--force", "--secret-output", &path],
            &["reset-usage", &id, "--force"],
        ] {
            kind.get(&world, &other);
            says(
                &failure(&kind.run(&world, words), 1),
                &["another workspace"],
            );
        }
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

/// If the service does not look at the workspace that the list was asked for.
#[test]
fn a_key_of_another_workspace_is_not_listed() {
    let world = world(2);
    let other = with(SERVICE.key(), "/workspace_id", LAB.into());
    SERVICE.list(&world, std::slice::from_ref(&other));
    assert_eq!(data(&SERVICE.run(&world, &["list"])), json!([]));
    SERVICE.list(&world, &[other]);
    let error = failure(&SERVICE.run(&world, &["delete", "harbor", "--force"]), 1);
    says(&error, &["there is no service API key"]);
    world.done();
}

/// Then the list of the workspace tells whether the key is in it.
#[test]
fn a_key_that_does_not_name_its_workspace_is_looked_for_in_the_list() {
    let id = uuid(1);
    for nameless in [
        without(SERVICE.key(), "workspace_id"),
        // Such as the slug, which cannot be compared with the UUID.
        with(SERVICE.key(), "/workspace_id", "web-1c".into()),
    ] {
        let world = world(3);
        SERVICE.get(&world, &nameless);
        // Once for that, and once to see whether another key has the ID as its name.
        SERVICE.list(&world, std::slice::from_ref(&nameless));
        SERVICE.list(&world, std::slice::from_ref(&nameless));
        world.expect(Expect::delete(SERVICE.one(1)), 200, json!({}));
        let run = SERVICE.run(&world, &["delete", &id, "--force"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());

        SERVICE.get(&world, &nameless);
        SERVICE.list(&world, &[]);
        let error = failure(&SERVICE.run(&world, &["delete", &id, "--force"]), 1);
        says(&error, &["not in the list", "workspace"]);
        world.done();
    }
}

// Create.

#[test]
fn a_new_key_is_only_in_its_file() {
    for kind in KINDS {
        let world = world(1);
        let path = typed(&world, "made");
        let create = Expect::post(kind.path).json(kind.new_body(&world));
        let answer = json!({"id": uuid(1), "key": MADE, "object": "api-key"});
        world.expect(create, 200, answer);
        let mut there = plain();
        there["type"] = kind.of.into();
        there["key"] = MADE.into();
        if let Some(user) = kind.user {
            there["user_id"] = user.into();
        }
        kind.get(&world, &there);
        let run = kind.run(
            &world,
            &[&kind.create()[..], &["--secret-output", &path]].concat(),
        );
        assert_eq!(data(&run)["id"], uuid(1));
        says(&run.stderr_text(), &[&path, "created the"]);
        saved(&path);
        has_no_key(&world, &run);
        world.done();
    }
}

#[test]
fn a_new_key_takes_its_limits_from_a_file() {
    let world = world(1);
    let path = typed(&world, "made");
    let limits = json!({"type": "tokens", "credit_limit": 9000, "periodic_reset_days": 14});
    let file = json!({
        "name": "harbor", "scopes": ["berths.read"], "usage_limits": limits, "expires_at": "2099-06-30T02:00:00+02:00",
        "alert_emails": [], "description": null, "workspace_id": LAB, "reset_usage": false,
    });
    let mut body = SERVICE.new_body(&world);
    body["usage_limits"] = limits;
    body["expires_at"] = "2099-06-30T00:00:00Z".into();
    let there = with(body.clone(), "/id", uuid(1).into());
    // What the service adds is no difference.
    let there = with(
        there,
        "/usage_limits/next_usage_reset_at",
        "2099-01-01T00:00:00Z".into(),
    );
    let there = with(there, "/object", "api-key".into());
    let answer = json!({"id": uuid(1), "key": MADE});
    world.expect(Expect::post(SERVICE.path).json(body), 200, answer);
    SERVICE.get(&world, &there);
    let words = ["create", "--file", "-", "--secret-output", &path];
    let run = SERVICE.run_with(&world, &words, &file.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    saved(&path);
    world.done();
}

#[test]
fn a_key_of_a_person_needs_the_person() {
    let world = world(0);
    let path = typed(&world, "made");
    let words = [&SERVICE.create()[..], &["--secret-output", &path]].concat();
    let error = failure(&USER.run(&world, &words), 2);
    says(&error, &["--user-id"]);
    let error = failure(
        &SERVICE.run(
            &world,
            &[&USER.create()[..], &["--secret-output", &path]].concat(),
        ),
        2,
    );
    says(&error, &["unexpected argument"]);
    world.done();
}

/// Nothing is made if there is no place for the key.
#[test]
fn a_file_that_cannot_take_the_key_stops_everything() {
    for kind in KINDS {
        let world = world(1);
        let there = typed(&world, "there");
        fs::write(&there, "mine").unwrap_or_else(|error| panic!("{error}"));
        let folder = world.sandbox.home().to_string_lossy().into_owned();
        let nowhere = typed(&world, "missing/made");
        for path in [&there, &folder, &nowhere] {
            let words = [&kind.create()[..], &["--secret-output", path]].concat();
            says(&failure(&kind.run(&world, &words), 1), &["--secret-output"]);
            // Only the key is looked for.
            kind.list(&world, &[kind.key()]);
            let words = ["rotate", "harbor", "--force", "--secret-output", path];
            says(&failure(&kind.run(&world, &words), 1), &["--secret-output"]);
            world.fixture.expect_token(&world.tenant);
        }
        assert_eq!(fs::read_to_string(&there).unwrap_or_default(), "mine");
        // The last sign-in is for this one, whose file is not even asked for.
        kind.list(&world, &[kind.key()]);
        failure(&kind.run(&world, &["rotate", "harbor", "--force"]), 2);
        data(&kind.run(&world, &["list"]));
        world.done();
    }
}

#[test]
fn a_key_that_is_lost_is_not_kept_quiet() {
    let answers = [
        (
            Reply::json(200, json!({"id": uuid(1)})),
            "did not send `key`",
        ),
        (
            Reply::json(200, json!({})).body("no JSON"),
            "may already have acted",
        ),
        (Reply::json(502, json!({})), "may already have acted"),
    ];
    for (answer, why) in answers {
        let world = world(1);
        let path = typed(&world, "made");
        let create = Expect::post(SERVICE.path).any_body();
        world
            .fixture
            .expect(create.bearer(&world.tenant.access_token), answer);
        let words = [&SERVICE.create()[..], &["--secret-output", &path]].concat();
        let error = failure(&SERVICE.run(&world, &words), 1);
        says(&error, &[why, "lost", "`rotate`", "`delete`"]);
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

/// The disk can be full when the key comes.
#[test]
fn a_key_that_cannot_be_written_is_lost_and_not_shown() {
    for action in ["create", "rotate"] {
        let world = world(if action == "create" { 1 } else { 2 });
        let path = typed(&world, "made");
        let mut words = vec!["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"", SCM];
        words.extend(["airs", "gateway", SERVICE.name]);
        let answer = json!({"id": uuid(1), "key": MADE, "key_transition_expires_at": "2099-01-01T00:00:00Z"});
        if action == "create" {
            words.extend(SERVICE.create());
            world.expect(Expect::post(SERVICE.path).any_body(), 200, answer);
        } else {
            words.extend(["rotate", "harbor", "--force"]);
            SERVICE.list(&world, &[SERVICE.key()]);
            world.expect(
                Expect::post(SERVICE.one(1) + "/rotate").any_body(),
                200,
                answer,
            );
        }
        words.extend(["--workspace", WEB, "--secret-output", &path]);
        let run = done(Runner::new(&world.sandbox, "/bin/sh").args(words).run());
        let error = failure(&run, 1);
        says(&error, &["lost", "`rotate`"]);
        assert!(!error.contains("s3cret"), "{error}");
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

#[test]
fn a_dry_run_sends_nothing() {
    for kind in KINDS {
        let world = world(3);
        let run = kind.run(&world, &[&kind.create()[..], &["--dry-run"]].concat());
        assert_eq!(data(&run), kind.new_body(&world));
        says(&run.stderr_text(), &["dry run: would create"]);
        for (words, says_what) in [
            (["rotate", "harbor", "--dry-run"], "would rotate"),
            (["reset-usage", "harbor", "--dry-run"], "would reset usage"),
            (["delete", "harbor", "--dry-run"], "would delete"),
        ] {
            kind.list(&world, &[kind.key()]);
            if words[0] == "reset-usage" {
                kind.get(&world, &kind.key());
            }
            let run = kind.run(&world, &words);
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            says(&run.stderr_text(), &[says_what, "harbor"]);
        }
        world.done();
    }
}

// Rotate.

#[test]
fn a_rotation_says_until_when_the_old_value_works() {
    for kind in KINDS {
        let world = world(8);
        for (index, (transition, milliseconds)) in [
            (None, None),
            (Some("30m"), Some(1_800_000)),
            (Some("2h"), Some(7_200_000)),
            (Some("1d"), Some(86_400_000)),
        ]
        .into_iter()
        .enumerate()
        {
            let path = typed(&world, &format!("made-{index}"));
            kind.list(&world, &[kind.key()]);
            let body =
                milliseconds.map_or(json!({}), |time| json!({"key_transition_period_ms": time}));
            let answer = json!({
                "id": uuid(1), "key": MADE, "key_transition_expires_at": "2099-01-01T02:00:00.123+01:00",
            });
            world.expect(
                Expect::post(kind.one(1) + "/rotate").json(body),
                200,
                answer,
            );
            let mut words = vec!["rotate", "harbor", "--force", "--secret-output", &path];
            words.extend(
                transition
                    .into_iter()
                    .flat_map(|time| ["--transition", time]),
            );
            let run = kind.run(&world, &words);
            let shown = data(&run);
            assert_eq!(shown["key"], "[redacted]");
            assert_eq!(shown["key_transition_expires_at"], "2099-01-01T01:00:00Z");
            says(
                &run.stderr_text(),
                &["the old value works until 2099-01-01T01:00:00Z", &path],
            );
            comes_after_the_key(&run, "the old value works until");
            saved(&path);
            has_no_key(&world, &run);
        }
        world.done();
    }
}

/// A number alone could be milliseconds, seconds or minutes.
#[test]
fn a_transition_needs_its_unit() {
    let world = world(0);
    let path = typed(&world, "made");
    for time in [
        "1800000",
        "1800",
        "30",
        "29m",
        "0h",
        "0d",
        "1800s",
        "1w",
        "2 h",
        "-2h",
        "1.5h",
        "+2h",
        "h",
        "",
        "99999d",
        "213503982335d",
        "9999999999999999d",
        "99999999999999999999999d",
    ] {
        let words = ["rotate", "harbor", "--force", "--secret-output", &path];
        let flag = format!("--transition={time}");
        let error = failure(&SERVICE.run(&world, &[&words[..], &[&flag]].concat()), 2);
        says(&error, &["--transition", "30m", "2h", "7d"]);
    }
    assert!(!Path::new(&path).exists());
    world.done();
}

/// The key must not be lost because something else is missing.
#[test]
fn a_rotation_without_a_time_still_saves_the_key() {
    for time in [
        Value::Null,
        "soon".into(),
        "s3cret-in-a-wrong-place".into(),
        7.into(),
    ] {
        let world = world(2);
        let path = typed(&world, "made");
        SERVICE.list(&world, &[SERVICE.key()]);
        let mut answer = json!({"id": uuid(1), "key": MADE});
        if !time.is_null() {
            answer["key_transition_expires_at"] = time;
        }
        world.expect(
            Expect::post(SERVICE.one(1) + "/rotate").any_body(),
            200,
            answer,
        );
        let run = SERVICE.run(
            &world,
            &["rotate", "harbor", "--force", "--secret-output", &path],
        );
        assert_eq!(data(&run)["key_transition_expires_at"], Value::Null);
        says(
            &run.stderr_text(),
            &["did not say until when the old value works"],
        );
        comes_after_the_key(&run, "did not say until when");
        saved(&path);
        has_no_key(&world, &run);
        world.done();
    }
}

#[test]
fn a_lost_rotation_says_what_may_end() {
    for (answer, why) in [
        (Reply::json(502, json!({})), "may already have acted"),
        (
            Reply::json(200, json!({})).body("no JSON"),
            "may already have acted",
        ),
        (Reply::json(200, json!([])), "did not send `key`"),
        (
            Reply::json(200, json!({"id": uuid(1)})),
            "did not send `key`",
        ),
    ] {
        let world = world(2);
        let path = typed(&world, "made");
        SERVICE.list(&world, &[SERVICE.key()]);
        let rotate = Expect::post(SERVICE.one(1) + "/rotate").any_body();
        world
            .fixture
            .expect(rotate.bearer(&world.tenant.access_token), answer);
        let run = SERVICE.run(
            &world,
            &["rotate", "harbor", "--force", "--secret-output", &path],
        );
        let error = failure(&run, 1);
        says(
            &error,
            &[
                why,
                "lost",
                "the old value may stop working soon",
                "`rotate`",
            ],
        );
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

/// `scm` sends this request itself, and what it says of a refusal stays the same.
#[test]
fn a_refused_rotation_says_which_grant_may_be_missing() {
    let world = world(2);
    let path = typed(&world, "made");
    SERVICE.list(&world, &[SERVICE.key()]);
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    world.expect(
        Expect::post(SERVICE.one(1) + "/rotate").any_body(),
        403,
        answer,
    );
    let run = SERVICE.run(
        &world,
        &["rotate", "harbor", "--force", "--secret-output", &path],
    );
    let error = failure(&run, 1);
    says(&error, &["not allowed", "AB03", "grant"]);
    assert!(!error.contains("lost"), "{error}");
    world.done();
}

/// Nobody is there to answer.
#[test]
fn what_cannot_be_undone_asks_first() {
    for kind in KINDS {
        let world = world(3);
        let path = typed(&world, "made");
        for (words, question) in [
            (
                &["rotate", "harbor", "--secret-output", &path][..],
                "--force",
            ),
            (&["reset-usage", "harbor"], "--force"),
            (&["delete", "harbor"], "--force"),
        ] {
            kind.list(&world, &[kind.key()]);
            if words[0] == "reset-usage" {
                kind.get(&world, &kind.key());
            }
            says(&failure(&kind.run(&world, words), 1), &[question]);
        }
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

/// The API has a path for each kind.
#[test]
fn a_deletion_goes_to_the_keys_of_its_kind() {
    for kind in KINDS {
        let world = world(2);
        kind.list(&world, &[kind.key()]);
        world.expect(Expect::delete(kind.one(1)), 200, json!({}));
        let run = kind.run(&world, &["delete", "harbor", "--force"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        says(&run.stderr_text(), &["deleted", "harbor"]);
        world.done();
    }
}

#[test]
fn a_deletion_says_that_it_revokes_the_key() {
    let world = world(1);
    SERVICE.list(&world, &[SERVICE.key()]);
    let run = SERVICE.run(&world, &["delete", "harbor", "--dry-run"]);
    says(
        &run.stderr_text(),
        &["would delete", "revokes", "stops working"],
    );
    world.done();
}

// Update.

/// Nobody knows whether the service keeps what a change leaves out.
#[test]
fn a_change_sends_everything_but_orders_and_masks() {
    for kind in KINDS {
        let world = world(1);
        kind.found(&world, &kind.key());
        kind.put(&world, with(sent(), "/description", "By day".into()));
        kind.get(&world, &with(kind.key(), "/description", "By day".into()));
        let run = kind.run(&world, &["update", "harbor", "--description", "By day"]);
        assert_eq!(data(&run)["description"], "By day");
        world.done();
    }
}

#[test]
fn a_change_that_loses_something_fails() {
    let world = world(1);
    SERVICE.found(&world, &SERVICE.key());
    SERVICE.put(&world, with(sent(), "/scopes", json!(["berths.write"])));
    let after = with(SERVICE.key(), "/scopes", json!(["berths.write"]));
    SERVICE.get(&world, &without(after, "alert_emails"));
    let error = failure(
        &SERVICE.run(&world, &["update", "harbor", "--scope", "berths.write"]),
        1,
    );
    says(&error, &["`alert_emails`", "nothing was to change it"]);
    world.done();
}

#[test]
fn what_is_there_already_sends_nothing() {
    let world = world(2);
    SERVICE.found(&world, &SERVICE.key());
    let words = [
        "update",
        "harbor",
        "--expires-at",
        "2099-06-30T02:00:00+02:00",
    ];
    says(
        &SERVICE.run(&world, &words).stderr_text(),
        &["nothing changed"],
    );

    // What `export` writes is what the service has.
    SERVICE.found(&world, &with(SERVICE.key(), "/key", MADE.into()));
    let run = SERVICE.run(&world, &["export", "harbor"]);
    let exported = data(&run);
    has_no_key(&world, &run);
    world.fixture.expect_token(&world.tenant);
    SERVICE.found(&world, &SERVICE.key());
    let report = data(&SERVICE.import(&world, &exported));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

#[test]
fn a_file_changes_and_removes_settings() {
    let nothing = Value::Null;
    for (file, now) in [
        // An object is merged, and a list takes the place of the whole list.
        (
            json!({"usage_limits": {"credit_limit": 900}}),
            with(sent(), "/usage_limits/credit_limit", 900.into()),
        ),
        (
            json!({"rate_limits": [{"type": "tokens", "unit": "rpd", "value": 5}]}),
            with(
                sent(),
                "/rate_limits",
                json!([{"type": "tokens", "unit": "rpd", "value": 5}]),
            ),
        ),
        (
            json!({"usage_limits": nothing}),
            with(sent(), "/usage_limits", Value::Null),
        ),
        (
            json!({"rate_limits": []}),
            with(sent(), "/rate_limits", Value::Null),
        ),
        (
            json!({"expires_at": nothing}),
            with(sent(), "/expires_at", Value::Null),
        ),
        (
            json!({"defaults": nothing}),
            with(sent(), "/defaults", Value::Null),
        ),
        (
            json!({"alert_emails": nothing}),
            with(sent(), "/alert_emails", json!([])),
        ),
        (
            json!({"description": nothing}),
            with(sent(), "/description", "".into()),
        ),
        (
            json!({"defaults": {"metadata": {"team": nothing}}}),
            with(sent(), "/defaults/metadata", json!({})),
        ),
    ] {
        let world = world(1);
        SERVICE.found(&world, &SERVICE.key());
        SERVICE.put(&world, now.clone());
        let mut after = SERVICE.key();
        for (field, value) in now.as_object().into_iter().flatten() {
            after[field] = value.clone();
        }
        SERVICE.get(&world, &after);
        let run = SERVICE.import(&world, &with(file.clone(), "/name", "harbor".into()));
        assert_eq!(
            run.code(),
            Some(0),
            "{file}: {}{}",
            run.stdout_text(),
            run.stderr_text()
        );
        assert_eq!(data(&run)[0]["result"], "updated", "{file}");
        world.done();
    }
}

/// The service then chooses when the usage starts again, so the old time is not sent.
#[test]
fn another_period_leaves_the_next_reset_to_the_service() {
    let world = world(1);
    SERVICE.found(&world, &SERVICE.key());
    let limits = json!({
        "type": "cost", "credit_limit": 500, "alert_threshold": 400, "periodic_reset": null, "periodic_reset_days": 14,
    });
    SERVICE.put(&world, with(sent(), "/usage_limits", limits.clone()));
    let after = with(SERVICE.key(), "/usage_limits", limits);
    let after = with(
        after,
        "/usage_limits/next_usage_reset_at",
        "2099-02-02T00:00:00Z".into(),
    );
    SERVICE.get(&world, &after);
    let file = json!({"name": "harbor", "usage_limits": {"periodic_reset": null, "periodic_reset_days": 14}});
    let run = SERVICE.import(&world, &file);
    assert_eq!(
        run.code(),
        Some(0),
        "{}{}",
        run.stdout_text(),
        run.stderr_text()
    );
    world.done();
}

/// Other parts of the gateway count in the limit itself. That is shown, and no reason to refuse every change.
#[test]
fn what_the_service_counts_in_a_limit_is_never_sent() {
    let world = world(1);
    let counted = |usage: u32| {
        let key = with(SERVICE.key(), "/usage_limits/current_usage", usage.into());
        with(key, "/rate_limits/0/id", uuid(7).into())
    };
    SERVICE.found(&world, &counted(12));
    SERVICE.put(&world, with(sent(), "/description", "By day".into()));
    SERVICE.get(&world, &with(counted(13), "/description", "By day".into()));
    let run = SERVICE.run(&world, &["update", "harbor", "--description", "By day"]);
    assert_eq!(data(&run)["usage_limits"]["current_usage"], 13);
    world.done();
}

/// No document has it, but the service shows it, and a change could take it away.
#[test]
fn a_key_with_a_limit_on_addresses_is_not_changed() {
    let change: &[&str] = &["update", "harbor", "--name", "mole"];
    let reset: &[&str] = &["reset-usage", "harbor", "--force"];
    for words in [change, reset] {
        for (addresses, is_refused) in [(json!(["203.0.113.7"]), true), (json!([]), false)] {
            let world = world(1);
            let item = with(SERVICE.key(), "/allowed_ips", addresses);
            SERVICE.found(&world, &item);
            let run = SERVICE.run(&world, &[words, &["--dry-run"]].concat());
            if is_refused {
                let error = failure(&run, 1);
                says(&error, &["`allowed_ips`", "Strata Cloud Manager"]);
            } else {
                assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            }
            world.done();
        }
    }
}

#[test]
fn what_the_service_does_not_take_is_refused_before_it_is_sent() {
    let long = json!({"rotation_policy": {"key_transition_period_ms": 1000}});
    for (file, word) in [
        (json!({"scopes": null}), "`scopes`"),
        (json!({"scopes": []}), "`scopes`"),
        (
            json!({"usage_limits": {"credit_limit": "much"}}),
            "`usage_limits.credit_limit`",
        ),
        (json!({"usage_limits": {"colour": "red"}}), "`usage_limits"),
        (json!({"alert_emails": ["nobody"]}), "`alert_emails.0`"),
        (json!({"expires_at": "soon"}), "`expires_at`"),
        (json!({"colour": "red"}), "colour"),
        (long, "`rotation_policy.key_transition_period_ms`"),
        (json!({"reset_usage": true}), "`reset-usage`"),
        (json!({"reset_usage": "true"}), "`reset-usage`"),
        (json!({"reset_usage": 3}), "`reset-usage`"),
    ] {
        let world = world(1);
        SERVICE.found(&world, &SERVICE.key());
        let run = SERVICE.import(&world, &with(file.clone(), "/name", "harbor".into()));
        let text = refused(&run);
        // The SDK does not name a field that it does not know.
        if word != "colour" {
            says(&text, &[word]);
        }
        world.done();
    }
}

#[test]
fn no_import_makes_a_key() {
    for kind in KINDS {
        let world = world(1);
        kind.list(&world, &[]);
        let run = kind.import(
            &world,
            &json!({"name": "harbor", "scopes": ["berths.read"]}),
        );
        says(&refused(&run), &["`create`", "--secret-output"]);
        world.done();
    }
}

#[test]
fn the_person_of_a_key_does_not_change() {
    let world = world(1);
    USER.found(&world, &USER.key());
    let run = USER.import(&world, &json!({"name": "harbor", "user_id": uuid(5)}));
    says(&refused(&run), &["`user_id`", "only `create`"]);
    world.done();
}

#[test]
fn an_expiry_in_the_past_is_pointed_out() {
    let world = world(1);
    SERVICE.found(&world, &SERVICE.key());
    let run = SERVICE.run(
        &world,
        &[
            "update",
            "harbor",
            "--expires-at",
            "2020-01-01T00:00:00Z",
            "--dry-run",
        ],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    says(&run.stderr_text(), &["`expires_at` is in the past"]);
    world.done();
}

/// The SDK takes no time beside a period, and nobody says that the service shows the policy at all.
#[test]
fn a_rotation_policy_goes_back_as_far_as_the_service_takes_it() {
    let next = "2099-03-01T00:00:00Z";
    let once = json!({"next_rotation_at": next, "key_transition_period_ms": 3_600_000});
    let weekly = json!({"rotation_period": "weekly", "next_rotation_at": next});
    for (policy, goes_back) in [
        (once.clone(), once),
        (weekly, json!({"rotation_period": "weekly"})),
    ] {
        let world = world(1);
        let key = with(SERVICE.key(), "/rotation_policy", policy);
        SERVICE.found(&world, &key);
        let body = with(sent(), "/rotation_policy", goes_back);
        SERVICE.put(&world, with(body, "/description", "By day".into()));
        SERVICE.get(&world, &with(key, "/description", "By day".into()));
        let words = ["update", "harbor", "--description", "By day"];
        assert_eq!(data(&SERVICE.run(&world, &words))["description"], "By day");
        world.done();
    }

    let world = world(1);
    let policy = json!({"rotation_period": "monthly"});
    let file = json!({"name": "harbor", "rotation_policy": policy});
    SERVICE.found(&world, &SERVICE.key());
    SERVICE.put(&world, with(sent(), "/rotation_policy", policy));
    SERVICE.get(&world, &SERVICE.key());
    says(
        &refused(&SERVICE.import(&world, &file)),
        &["`rotation_policy` is not what was asked for"],
    );
    world.done();
}

/// The vendor lets a user set these times. `scm` would leave them out, and the key would get something else than
/// the file says.
#[test]
fn a_time_that_scm_cannot_set_is_refused() {
    let next = "2099-03-01T00:00:00Z";
    for (settings, word) in [
        (
            json!({"rotation_policy": {"next_rotation_at": next}}),
            "`rotation_policy.next_rotation_at`",
        ),
        (
            json!({"rotation_policy": {"next_rotation_at": next, "key_transition_period_ms": 3_600_000}}),
            "`rotation_policy.next_rotation_at`",
        ),
        (
            json!({"rotation_policy": {"next_rotation_at": next, "rotation_period": "weekly"}}),
            "`rotation_policy.next_rotation_at`",
        ),
        (
            json!({"rotation_policy": {"next_rotation_at": "2020-03-01T00:00:00Z", "key_transition_period_ms": 3_600_000}}),
            "`rotation_policy.next_rotation_at`",
        ),
        (
            json!({"usage_limits": {
                "type": "tokens", "credit_limit": 5, "periodic_reset": "weekly", "next_usage_reset_at": next,
            }}),
            "`usage_limits.next_usage_reset_at`",
        ),
    ] {
        let file = with(settings, "/name", "harbor".into());
        let file = with(file, "/scopes", json!(["berths.read"]));
        let world = world(1);
        let path = typed(&world, "made");
        let words = ["create", "--file", "-", "--secret-output", &path];
        let error = failure(&SERVICE.run_with(&world, &words, &file.to_string()), 1);
        says(&error, &[word, "remove the field"]);
        assert!(!Path::new(&path).exists());
        SERVICE.found(&world, &SERVICE.key());
        says(&refused(&SERVICE.import(&world, &file)), &[word]);
        world.done();
    }

    // Another date than that of the policy that is there.
    let once = json!({"next_rotation_at": next, "key_transition_period_ms": 3_600_000});
    let key = with(SERVICE.key(), "/rotation_policy", once.clone());
    let world = world(1);
    let other = with(json!({"rotation_policy": once}), "/name", "harbor".into());
    let other = with(
        other,
        "/rotation_policy/next_rotation_at",
        "2099-04-01T00:00:00Z".into(),
    );
    SERVICE.found(&world, &key);
    says(
        &refused(&SERVICE.import(&world, &other)),
        &["`rotation_policy.next_rotation_at`"],
    );
    world.done();
}

/// The service has moved the times on since the export.
#[test]
fn an_old_export_can_still_be_imported() {
    let weekly = |next: &str| json!({"rotation_period": "weekly", "next_rotation_at": next});
    let now = with(
        SERVICE.key(),
        "/rotation_policy",
        weekly("2099-03-01T00:00:00Z"),
    );
    let old = with(
        now.clone(),
        "/rotation_policy",
        weekly("2020-03-01T00:00:00Z"),
    );
    let old = with(
        old,
        "/usage_limits/next_usage_reset_at",
        "2020-01-01T00:00:00Z".into(),
    );
    let old = without(old, "reset_usage");
    let world = world(1);
    SERVICE.found(&world, &now);
    let report = data(&SERVICE.import(&world, &old));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// Every scope that the SDK knows.
#[test]
fn the_help_names_the_known_scopes() {
    for kind in KINDS {
        let world = world(0);
        let run = done(
            world
                .runner(&["airs", "gateway", kind.name, "create", "--help"])
                .run(),
        );
        let help = run.stdout_text();
        for scope in [
            "agents.invoke",
            "completions.write",
            "logs.write",
            "mcp.invoke",
            "prompts.render",
        ] {
            assert!(help.contains(scope), "`{scope}` is not in: {help}");
        }
        world.done();
    }
}

/// Metadata is for people to read, but anything can be in it.
#[test]
fn metadata_is_shown_unless_it_looks_like_a_key() {
    let world = world(2);
    let token = "s3cret-0123456789-abcdef";
    let item = with(SERVICE.key(), "/defaults/metadata/berth", token.into());
    SERVICE.found(&world, &item);
    let run = SERVICE.run(&world, &["get", "harbor"]);
    let metadata = data(&run)["defaults"]["metadata"].clone();
    assert_eq!(metadata, json!({"team": "quay", "berth": "[redacted]"}));
    has_no_key(&world, &run);

    // It goes back as it was.
    SERVICE.found(&world, &item);
    let body = with(sent(), "/defaults/metadata/berth", token.into());
    SERVICE.put(&world, with(body, "/name", "pier".into()));
    SERVICE.get(&world, &with(item, "/name", "pier".into()));
    let run = SERVICE.run(&world, &["update", "harbor", "--name", "pier"]);
    assert_eq!(data(&run)["name"], "pier");
    world.done();
}

// The order to start counting again.

#[test]
fn usage_is_reset_by_an_action_that_keeps_the_rest() {
    for kind in KINDS {
        let world = world(2);
        kind.found_to_send(&world, &kind.key());
        kind.put(&world, with(sent(), "/reset_usage", true.into()));
        // The service moves this one on by itself.
        let after = with(kind.key(), "/reset_usage", 4.into());
        let next = "/usage_limits/next_usage_reset_at";
        kind.get(&world, &with(after, next, "2099-02-01T00:00:00Z".into()));
        let run = kind.run(&world, &["reset-usage", "harbor", "--force"]);
        assert_eq!(data(&run)["id"], uuid(1));
        says(&run.stderr_text(), &["`reset-usage` is done", UNSEEN]);
        world.done();
    }
}

#[test]
fn a_reset_that_loses_something_fails() {
    let world = world(4);
    SERVICE.found_to_send(&world, &SERVICE.key());
    SERVICE.put(&world, with(sent(), "/reset_usage", true.into()));
    SERVICE.get(&world, &without(SERVICE.key(), "rate_limits"));
    let error = failure(
        &SERVICE.run(&world, &["reset-usage", "harbor", "--force"]),
        1,
    );
    says(&error, &["`rate_limits`", "`get`"]);

    SERVICE.found_to_send(&world, &SERVICE.key());
    SERVICE.put(&world, with(sent(), "/reset_usage", true.into()));
    world.expect(Expect::get(SERVICE.one(1)), 400, json!({}));
    let error = failure(
        &SERVICE.run(&world, &["reset-usage", "harbor", "--force"]),
        1,
    );
    says(&error, &["was reset", "not known"]);
    world.done();
}

/// What a change says of the settings that `get` may not show.
const UNSEEN: &str = "It is not proven that the service keeps what a change leaves out";

/// It is a change like any other, so the user has to know what it could lose, and before the question.
#[test]
fn a_reset_says_what_it_could_lose() {
    let world = world(2);
    for (words, code) in [
        (&["reset-usage", "harbor", "--dry-run"][..], 0),
        // Nobody is there to answer.
        (&["reset-usage", "harbor"], 1),
    ] {
        SERVICE.found(&world, &SERVICE.key());
        let run = SERVICE.run(&world, words);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        says(&run.stderr_text(), &[UNSEEN, "Strata Cloud Manager"]);
    }
    let help = ["airs", "gateway", SERVICE.name, "reset-usage", "--help"];
    let help = done(world.runner(&help).run());
    says(&help.stdout_text(), &[UNSEEN]);
    world.done();
}

#[test]
fn a_reset_that_cannot_be_sent_is_refused_by_a_dry_run_too() {
    for (pointer, value, word) in [
        ("/usage_limits/type", "requests", "`usage_limits.type`"),
        // The mask would take the place of the real one.
        (
            "/defaults/metadata/berth",
            "ab****yz",
            "`defaults.metadata.berth`",
        ),
    ] {
        let world = world(2);
        for flag in ["--dry-run", "--force"] {
            SERVICE.found(&world, &with(SERVICE.key(), pointer, value.into()));
            let error = failure(&SERVICE.run(&world, &["reset-usage", "harbor", flag]), 1);
            says(&error, &[word]);
        }
        world.done();
    }
}

/// Somebody may change the key while the question is open.
#[test]
fn a_reset_sends_the_key_as_it_is_right_before() {
    let world = world(2);
    SERVICE.found(&world, &SERVICE.key());
    let now = with(SERVICE.key(), "/description", "By day".into());
    SERVICE.get(&world, &now);
    let body = with(sent(), "/description", "By day".into());
    SERVICE.put(&world, with(body, "/reset_usage", true.into()));
    SERVICE.get(&world, &now);
    let run = SERVICE.run(&world, &["reset-usage", "harbor", "--force"]);
    assert_eq!(data(&run)["description"], "By day");
    world.done();
}

/// What a real service had at the top of its answer after the first change, beside what a user can set.
fn touched(key: Value) -> Value {
    let own = [
        ("allow_config_override", json!(0)),
        ("api_key_defaults_id", uuid(77).into()),
        ("allowed_ips", json!([])),
        ("created_by", uuid(78).into()),
        ("expiry_enforced", json!(0)),
        ("last_reset_at", "2026-12-20T10:00:00Z".into()),
        ("last_rotated_at", "2026-12-20T10:00:00Z".into()),
        ("last_updated_by", uuid(78).into()),
        ("next_usage_reset_at", "2027-01-01T00:00:00Z".into()),
        ("quay_number", json!(4)),
    ];
    let own = own.into_iter();
    own.fold(key, |key, (name, value)| {
        with(key, &format!("/{name}"), value)
    })
}

#[test]
fn what_the_service_sets_by_itself_is_no_fault_of_a_change() {
    for kind in KINDS {
        let mut nulls = touched(kind.key());
        for name in ["allow_config_override", "api_key_defaults_id"] {
            nulls[name] = Value::Null;
        }
        let mut moved = touched(kind.key());
        for name in ["last_updated_by", "api_key_defaults_id"] {
            moved[name] = uuid(79).into();
        }
        moved["next_usage_reset_at"] = "2027-02-01T00:00:00Z".into();
        for (before, after) in [
            (kind.key(), touched(kind.key())),
            (nulls, touched(kind.key())),
            (touched(kind.key()), moved),
        ] {
            let world = world(1);
            kind.found(&world, &before);
            kind.put(&world, with(sent(), "/description", "By day".into()));
            kind.get(&world, &with(after, "/description", "By day".into()));
            let run = kind.run(&world, &["update", "harbor", "--description", "By day"]);
            assert_eq!(data(&run)["description"], "By day");
            world.done();
        }
    }
}

/// The user can set this one, and a key that may do more than before is no small thing.
#[test]
fn whether_a_config_can_be_overridden_is_still_compared() {
    let at = "/defaults/allow_config_override";
    let of = |value: Option<bool>| match value {
        Some(value) => with(SERVICE.key(), at, value.into()),
        None => SERVICE.key(),
    };
    for (before, after, code) in [
        (Some(false), Some(false), 0),
        (Some(false), Some(true), 1),
        (Some(true), Some(false), 1),
        (Some(false), None, 1),
        (None, Some(false), 0),
        (None, Some(true), 1),
    ] {
        let world = world(1);
        SERVICE.found(&world, &of(before));
        world.expect(Expect::put(SERVICE.one(1)).any_body(), 200, json!({}));
        let now = with(touched(of(after)), "/description", "By day".into());
        SERVICE.get(&world, &now);
        let run = SERVICE.run(&world, &["update", "harbor", "--description", "By day"]);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{before:?} {after:?}: {said}");
        assert_eq!(said.contains("`defaults` is not"), code == 1, "{said}");
        world.done();
    }
}

/// So looked the first change of a key that had no defaults.
#[test]
fn defaults_that_only_say_no_are_none() {
    let world = world(1);
    SERVICE.found(&world, &without(SERVICE.key(), "defaults"));
    world.expect(Expect::put(SERVICE.one(1)).any_body(), 200, json!({}));
    let no = json!({"allow_config_override": false});
    let now = with(touched(SERVICE.key()), "/defaults", no);
    SERVICE.get(&world, &with(now, "/description", "By day".into()));
    let run = SERVICE.run(&world, &["update", "harbor", "--description", "By day"]);
    data(&run);
    world.done();
}

/// The service fills in the same as with any other change.
#[test]
fn a_reset_can_be_the_first_change_of_a_key() {
    let no = json!({"allow_config_override": false});
    let yes = json!({"allow_config_override": true});
    for kind in KINDS {
        for (before, after, code) in [
            (None, no.clone(), 0),
            (None, yes.clone(), 1),
            (Some(no.clone()), yes.clone(), 1),
            (Some(yes.clone()), no.clone(), 1),
            (Some(yes.clone()), yes.clone(), 0),
        ] {
            let world = world(2);
            let (mut key, mut body) =
                (without(kind.key(), "defaults"), without(sent(), "defaults"));
            if let Some(before) = before {
                key["defaults"] = before.clone();
                body["defaults"] = before;
            }
            kind.found_to_send(&world, &key);
            kind.put(&world, with(body, "/reset_usage", true.into()));
            kind.get(&world, &with(touched(key), "/defaults", after.clone()));
            let run = kind.run(&world, &["reset-usage", "harbor", "--force"]);
            let said = run.stderr_text();
            assert_eq!(run.code(), Some(code), "{said}");
            assert_eq!(said.contains("`defaults` is not"), code == 1, "{said}");
            if code == 0 {
                assert_eq!(data(&run)["defaults"], after);
            }
            world.done();
        }
    }
}

/// The service puts its own `false` there again, also if a change before has done so already.
#[test]
fn defaults_can_be_taken_away_from_a_key_that_was_changed_before() {
    let at = "/defaults/allow_config_override";
    for before in [None, Some(false), Some(true)] {
        for (after, code) in [(json!(false), 0), (json!(true), 1)] {
            let mut key = without(SERVICE.key(), "defaults");
            key["defaults"] = json!({"config_id": "tideway-1c"});
            if let Some(before) = before {
                key = with(key, at, before.into());
            }
            let world = world(1);
            SERVICE.found(&world, &key);
            world.expect(Expect::put(SERVICE.one(1)).any_body(), 200, json!({}));
            let now = json!({"allow_config_override": after});
            SERVICE.get(&world, &with(key, "/defaults", now));
            let run = SERVICE.import(&world, &json!([{"name": "harbor", "defaults": null}]));
            let said = format!("{}{}", run.stdout_text(), run.stderr_text());
            assert_eq!(run.code(), Some(code), "{before:?} {after}: {said}");
            assert_eq!(said.contains("`defaults` is not"), code == 1, "{said}");
            world.done();
        }
    }
}
