//! Secrets that the service makes and shows only once, and `--secret-output`.

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;
use scm_cli_test_harness::Signal;

const CREATE: &str = "iam accounts create --name ci --kind a --output json";
const MADE: &str = "made-s3cret-1";

/// The answer to a request that creates an account.
fn created() -> Value {
    json!({"id": "7", "name": "ci", "login": {"client_id": "svc", "client_secret": MADE}})
}

fn with_output<'a>(words: &'a str, path: &'a str) -> Vec<&'a str> {
    args(words, &["--secret-output", path])
}

/// The file has nothing but the secret, and only the user can read it.
fn assert_saved(path: &str) {
    assert_eq!(fs::read_to_string(path).ok().as_deref(), Some(MADE));
    let mode = fs::metadata(path).map(|file| file.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
}

fn typed(world: &World, name: &str) -> String {
    world.path(name).to_string_lossy().into_owned()
}

#[test]
fn a_new_secret_goes_to_its_file_and_nowhere_else() {
    let world = World::new(1);
    let path = typed(&world, "secret");
    let request = Expect::post("/accounts").json(json!({"name": "ci", "kind": "a"}));
    world.expect(request, 201, created());
    let run = world.run(&with_output(CREATE, &path));
    let shown = data(&run);
    assert_eq!(shown["login"]["client_secret"], "[redacted]");
    assert_eq!(shown["login"]["client_id"], "svc");
    let status = run.stderr_text();
    assert!(!status.contains(MADE), "{status}");
    assert!(status.contains(&path), "{status}");
    assert!(status.contains("`login.client_secret`"), "{status}");
    assert!(!status.contains("itself"), "{status}");
    assert_saved(&path);
    world.done();
}

#[test]
fn without_the_flag_nothing_is_sent() {
    let world = World::new(0);
    for words in [CREATE, "iam accounts reset 7", "iam accounts renew 7"] {
        let error = failure(&world.run(&args(words, &[])), 2);
        assert!(error.contains("--secret-output"), "{error}");
    }
    let error = failure(&world.run(&with_output(CREATE, "-")), 2);
    assert!(error.contains("standard output"), "{error}");
    world.done();
}

#[test]
fn a_path_that_cannot_be_used_costs_nothing() {
    let world = World::new(0);
    let kept = world.file("kept", "mine");
    symlink(&kept, world.path("link")).unwrap();
    symlink(world.path("nothing"), world.path("broken")).unwrap();
    for (name, why) in [
        ("kept", "exists already"),
        ("link", "exists already"),
        ("broken", "exists already"),
        (".", "exists already"),
        ("missing/secret", "folder does not exist"),
        ("kept/secret", "folder cannot be opened"),
    ] {
        let path = typed(&world, name);
        let error = failure(&world.run(&with_output(CREATE, &path)), 1);
        assert!(error.contains(why), "{name}: {error}");
        assert!(error.contains("`--secret-output`"), "{error}");
        assert!(!error.contains(&path), "{error}");
    }
    assert_eq!(fs::read_to_string(&kept).unwrap(), "mine");
    assert!(!world.path("nothing").exists());
    world.done();
}

#[test]
fn a_dry_run_needs_and_writes_no_file() {
    let world = World::new(1);
    let path = typed(&world, "secret");
    let there = json!({"id": "7", "name": "ci"});
    let run = world.run(&args(CREATE, &["--dry-run"]));
    assert_eq!(data(&run)["name"], "ci");
    let run = world.run(&args(CREATE, &["--dry-run", "--secret-output", &path]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.expect(Expect::get("/accounts/7"), 200, there.clone());
    world.expect(Expect::get("/accounts"), 200, json!([there]));
    let run = world.run(&args("iam accounts reset 7 --dry-run", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(!world.path("secret").exists());
    world.done();
}

#[test]
fn a_failed_request_leaves_no_file() {
    let world = World::new(3);
    let path = typed(&world, "secret");
    let request = || Expect::post("/accounts").any_body();
    world.expect(request(), 400, json!({}));
    let error = failure(&world.run(&with_output(CREATE, &path)), 1);
    assert!(!error.contains("lost"), "{error}");
    assert!(!world.path("secret").exists());

    // Nobody knows whether the service did it.
    let unclear = [
        Reply::json(500, json!({})),
        Reply::json(201, json!({})).body("not JSON"),
    ];
    for reply in unclear {
        let request = request().bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let error = failure(&world.run(&with_output(CREATE, &path)), 1);
        assert!(error.contains("may already have acted"), "{error}");
        assert!(error.contains("secret that it made is lost"), "{error}");
        assert!(!world.path("secret").exists());
    }
    world.done();
}

#[test]
fn an_interrupted_request_leaves_no_file() {
    let world = World::new(1);
    let path = typed(&world, "secret");
    let request = Expect::post("/accounts")
        .any_body()
        .bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let running = Runner::new(&world.sandbox, PROBE)
        .args(with_output(CREATE, &path))
        .start()
        .unwrap();
    let limit = std::time::Duration::from_secs(20);
    world.fixture.wait_for_requests(2, limit).unwrap();
    // The file is there before the request.
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
    running.signal(Signal::Interrupt).unwrap();
    let run = running.finish().unwrap();
    let error = failure(&run, 130);
    assert!(error.contains("secret that it made is lost"), "{error}");
    assert!(!world.path("secret").exists());
    world.done();
}

#[test]
fn a_secret_that_cannot_be_saved_is_reported_as_lost() {
    let world = World::new(3);
    let path = typed(&world, "secret");
    let request = || Expect::post("/accounts").any_body();
    // The file can be created, but nothing can be written to it.
    let limited = |words: &[&str]| {
        let script = "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"";
        Runner::new(&world.sandbox, "/bin/sh")
            .args(["-c", script, PROBE])
            .args(words)
            .run()
            .unwrap()
    };
    world.expect(request(), 201, created());
    let error = failure(&limited(&with_output(CREATE, &path)), 1);
    assert!(
        error.contains("created the account ci (ID 7), but its secret is lost"),
        "{error}"
    );
    assert!(error.contains("`--secret-output`"), "{error}");
    assert!(!error.contains(MADE), "{error}");
    assert!(!world.path("secret").exists());

    // The service does not send it, or only a mask.
    for login in [json!({}), json!({"client_secret": "****"})] {
        let answer = json!({"id": "7", "name": "ci", "login": login});
        world.expect(request(), 201, answer);
        let error = failure(&world.run(&with_output(CREATE, &path)), 1);
        assert!(error.contains("but its secret is lost"), "{error}");
        assert!(
            error.contains("did not send `login.client_secret`"),
            "{error}"
        );
        assert!(!world.path("secret").exists());
    }
    world.done();
}

#[test]
fn an_action_can_make_a_secret_too() {
    let world = World::new(4);
    let there = json!({"id": "7", "name": "ci"});
    world.expect(Expect::get("/accounts/7").times(3), 200, there.clone());
    world.expect(Expect::get("/accounts").times(3), 200, json!([there]));
    for (words, name) in [
        ("iam accounts reset 7 --force --output json", "reset"),
        ("iam accounts renew 7 --output json", "renew"),
    ] {
        let path = typed(&world, name);
        let request = Expect::post(format!("/accounts/7/{name}")).any_body();
        world.expect(request, 200, json!({"id": "7", "made": MADE}));
        let run = world.run(&with_output(words, &path));
        assert_eq!(data(&run)["made"], "[redacted]");
        let status = run.stderr_text();
        assert!(status.contains(&path), "{status}");
        assert!(!status.contains(MADE), "{status}");
        assert_saved(&path);
    }

    let path = typed(&world, "third");
    let request = Expect::post("/accounts/7/renew").any_body();
    world.expect(request, 200, json!({}));
    let error = failure(&world.run(&with_output("iam accounts renew 7", &path)), 1);
    assert!(
        error.contains("`renew` is done for the account ci (ID 7), but its secret is lost"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_import_changes_such_items_but_creates_none() {
    let world = World::new(2);
    let there = json!({"id": "7", "name": "old", "note": "a"});
    world.expect(Expect::get("/accounts").times(2), 200, json!([there]));
    world.expect(Expect::get("/accounts/7").times(2), 200, there);
    let request = Expect::put("/accounts/7").json(json!({"note": "b"}));
    world.expect(request, 200, json!({}));
    let file = "- {name: new, note: a}\n- {name: old, note: b}\n";
    let import = "iam accounts import --output json --file -";
    for (more, done) in [(&["--dry-run"][..], "would update"), (&[], "updated")] {
        let run = world.run_with(&args(import, more), file);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(report[0]["result"], "failed");
        let detail = report[0]["detail"].as_str().unwrap();
        assert!(detail.contains("`--secret-output`"), "{detail}");
        assert_eq!(report[1]["result"], done);
    }
    world.done();
}
