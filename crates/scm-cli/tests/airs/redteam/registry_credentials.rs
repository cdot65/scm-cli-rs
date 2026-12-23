//! `scm airs redteam registry-credentials create`: only its file may have the token.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, traced};
use super::instances::hides;
use super::{MANAGEMENT, data, failure, help, run, world};

const TOKEN: &str = "eyJwaWVy.k3lp+forest/77==";
const EXPIRY: &str = "2027-01-04T06:30:00Z";

fn request() -> Expect {
    Expect::post(format!("{MANAGEMENT}/v1/registry-credentials"))
}

fn file(world: &World, name: &str) -> String {
    world.sandbox.home().join(name).display().to_string()
}

#[track_caller]
fn ask(world: &World, answer: Value, name: &str, more: &str) -> Run {
    world.expect(request(), 200, answer);
    let path = file(world, name);
    run(
        world,
        &format!("registry-credentials create --secret-output {path}{more}"),
    )
}

#[test]
fn the_token_goes_to_its_file_and_nowhere_else() {
    let world = world(3);
    for format in ["json", "pretty", "table"] {
        let answer =
            json!({"token": TOKEN, "expiry": EXPIRY, "login": format!("docker -p {TOKEN}")});
        let run = ask(
            &world,
            answer,
            format,
            &format!(" --debug --output {format}"),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        hides(&run, &[TOKEN, "k3lp", "docker"]);
        assert!(run.stdout_text().contains(EXPIRY));
        if format == "json" {
            assert_eq!(data(&run), json!({"expiry": EXPIRY}));
        }
        let path = file(&world, format);
        assert!(run.stderr_text().contains(&path), "{}", run.stderr_text());
        assert_eq!(fs::read_to_string(&path).unwrap(), TOKEN);
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(!traced(&world).contains("k3lp"));
    world.done();
}

#[test]
fn an_expiry_that_is_no_time_is_not_shown() {
    let world = world(1);
    let answer = json!({"token": TOKEN, "expiry": format!("never {TOKEN}")});
    let run = ask(&world, answer, "token", " --output json");
    assert_eq!(data(&run), json!({"expiry": null}));
    assert!(run.stderr_text().contains("did not say when it expires"));
    hides(&run, &[TOKEN]);
    world.done();
}

#[test]
fn a_token_that_cannot_be_used_is_not_saved_and_not_shown() {
    for token in [
        "",
        "   ",
        "****",
        "[redacted]",
        "k3lp forest",
        "k3lp\nforest",
        "k3lp\u{1b}[2J",
        "k3",
    ] {
        let world = world(1);
        let run = ask(
            &world,
            json!({"token": token, "expiry": EXPIRY}),
            "token",
            " --debug",
        );
        let error = failure(&run, 1);
        assert!(error.contains("usable `token`"), "{token}: {error}");
        assert!(!error.contains("k3lp"), "{error}");
        assert!(!fs::exists(file(&world, "token")).unwrap());
        world.done();
    }
}

#[test]
fn a_lost_answer_is_not_asked_for_again() {
    for reply in [
        Reply::empty(502),
        Reply::json(200, json!({"expiry": EXPIRY})),
        Reply::json(200, json!([TOKEN])),
    ] {
        let world = world(1);
        world
            .fixture
            .expect(request().bearer(&world.tenant.access_token), reply);
        let path = file(&world, "token");
        let run = run(
            &world,
            &format!("registry-credentials create --secret-output {path}"),
        );
        let error = failure(&run, 1);
        assert!(error.contains("may already have acted on it"), "{error}");
        assert!(error.contains("is lost"), "{error}");
        assert!(!error.contains("k3lp"), "{error}");
        assert!(!fs::exists(path).unwrap());
        world.done();
    }
}

#[test]
fn without_a_new_file_nothing_is_asked_for() {
    let world = world(0);
    assert!(failure(&run(&world, "registry-credentials create"), 2).contains("--secret-output"));
    let taken = file(&world, "taken");
    fs::write(&taken, "mine").unwrap();
    let run_with = |path: &str| {
        run(
            &world,
            &format!("registry-credentials create --secret-output {path}"),
        )
    };
    failure(&run_with(&taken), 1);
    failure(&run_with("-"), 2);
    assert_eq!(fs::read_to_string(&taken).unwrap(), "mine");
    let help = help(&world, "registry-credentials create");
    assert!(help.contains("not known whether"), "{help}");
    world.done();
}
