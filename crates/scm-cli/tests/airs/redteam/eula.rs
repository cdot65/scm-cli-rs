//! `scm airs redteam eula`: what is accepted is exactly what was shown. The question itself is tested in
//! `crates/scm-cli-probe/tests/redteam_provisioning.rs`.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::World;
use super::{MANAGEMENT, data, failure, help, run, world};

/// With what a terminal must not get, and with white space at its end that belongs to it.
const TEXT: &str = "THE PILOT'S TERMS\r\n\r\n1.\tKeep off the \u{1b}[2Jrocks.\n2. Pay the ferry\u{202e}man \u{2014} twice.  \n\n";
const SHOWN: &str = "THE PILOT'S TERMS\n\n1.\tKeep off the \\u{1b}[2Jrocks.\n2. Pay the ferry\\u{202e}man \u{2014} twice.  \n";

fn get(what: &str) -> Expect {
    Expect::get(format!("{MANAGEMENT}/v1/eula/{what}"))
}

fn accept(text: &str) -> Expect {
    Expect::post(format!("{MANAGEMENT}/v1/eula/accept")).json(json!({"eula_content": text}))
}

fn open() -> Value {
    json!({"is_accepted": false, "accepted_at": null})
}

fn accepted() -> Value {
    json!({
        "uuid": "5ea00000-0000-4000-8000-000000000001", "is_accepted": true,
        "accepted_at": "2026-12-01T10:00:00Z", "accepted_by_user_id": "purser@quay.example",
    })
}

/// The service has this text, first and when it is looked at again.
fn has(world: &World, texts: &[&str]) {
    world.expect(get("status"), 200, open());
    for text in texts {
        world.expect(get("content"), 200, json!({"content": text}));
    }
}

#[track_caller]
fn force(world: &World, more: &str) -> Run {
    run(world, &format!("eula accept --force{more}"))
}

#[test]
fn the_status_says_who_accepted_it() {
    let world = world(2);
    world.expect(get("status"), 200, accepted());
    assert_eq!(data(&run(&world, "eula get --output json")), accepted());
    world.expect(get("status"), 200, accepted());
    let run = run(&world, "eula get");
    for part in ["true", "2026-12-01T10:00:00Z", "purser@quay.example"] {
        assert!(run.stdout_text().contains(part), "{}", run.stdout_text());
    }
    world.done();
}

#[test]
fn the_text_cannot_control_the_terminal() {
    let world = world(3);
    for format in ["pretty", "table"] {
        world.expect(get("content"), 200, json!({"content": TEXT}));
        let run = run(&world, &format!("eula content --output {format}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), format!("{SHOWN}\n"));
    }
    world.expect(get("content"), 200, json!({"content": TEXT}));
    let run = run(&world, "eula content --output json");
    assert_eq!(data(&run), json!({"content": TEXT}));
    world.done();
}

/// Also with `--quiet`, because it is no status message.
#[test]
fn the_text_that_is_sent_is_the_one_that_was_shown() {
    for more in [" --output json", " --quiet --output json"] {
        let world = world(2);
        has(&world, &[TEXT, TEXT]);
        world.expect(accept(TEXT), 200, accepted());
        let run = force(&world, more);
        assert_eq!(data(&run), accepted());
        assert!(run.stderr_text().contains(SHOWN), "{}", run.stderr_text());
        world.done();
    }
}

#[test]
fn a_text_that_changes_after_it_was_shown_is_not_accepted() {
    // Also if it looks the same.
    for other in [
        TEXT.replace("twice", "thrice"),
        TEXT.replace("\r\n", "\n"),
        TEXT.trim_end().into(),
    ] {
        let world = world(2);
        has(&world, &[TEXT, &other]);
        let error = failure(&force(&world, ""), 1);
        assert!(error.contains("changed"), "{error}");
        assert!(error.contains("nothing was accepted"), "{error}");
        world.done();
    }
}

#[test]
fn an_empty_text_is_not_accepted() {
    for text in [
        "",
        "  \r\n\t ",
        "\u{200b}\u{feff}\u{a0}",
        "\u{1b}\u{7}",
        "---\n",
    ] {
        for flag in ["--force", "--dry-run"] {
            let world = world(1);
            has(&world, &[text]);
            let error = failure(&run(&world, &format!("eula accept {flag}")), 1);
            assert!(error.contains("no text"), "{error}");
            world.done();
        }
    }
}

/// What nobody could read was not shown.
#[test]
fn a_text_in_which_scm_hides_something_is_not_accepted() {
    let world = world(1);
    let text = format!("The word is {}.", world.tenant.client_secret);
    has(&world, &[&text]);
    let error = failure(&force(&world, ""), 1);
    assert!(error.contains("cannot show"), "{error}");
    world.done();
}

#[test]
fn what_was_accepted_already_is_not_accepted_again() {
    for flag in ["--force", "--dry-run", "--output json"] {
        let world = world(1);
        world.expect(get("status"), 200, accepted());
        let run = run(
            &world,
            &format!("eula accept {flag} --output=json")
                .replace("--output json --output=json", "--output=json"),
        );
        assert_eq!(data(&run), accepted());
        assert!(
            run.stderr_text().contains("accepted already"),
            "{}",
            run.stderr_text()
        );
        world.done();
    }
}

#[test]
fn a_dry_run_shows_the_text_and_accepts_nothing() {
    let world = world(1);
    has(&world, &[TEXT]);
    let run = run(&world, "eula accept --dry-run --force");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains(SHOWN));
    assert!(run.stderr_text().contains("nothing was accepted"));
    assert_eq!(run.stdout_text(), "");
    world.done();
}

#[test]
fn without_a_terminal_nobody_accepts_it_by_accident() {
    let world = world(1);
    has(&world, &[TEXT]);
    let error = failure(&run(&world, "eula accept"), 1);
    assert!(error.contains(SHOWN), "{error}");
    assert!(error.contains("`--force`"), "{error}");
    world.done();
}

#[test]
fn an_answer_that_does_not_say_accepted_is_an_error() {
    for reply in [
        Reply::json(200, open()),
        Reply::json(200, json!({})),
        Reply::empty(502),
    ] {
        let world = world(2);
        has(&world, &[TEXT, TEXT]);
        let request = accept(TEXT).bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let error = failure(&force(&world, ""), 1);
        assert!(error.contains("may already have acted on it"), "{error}");
        assert!(error.contains("`eula get`"), "{error}");
        world.done();
    }
}

#[test]
fn help_calls_it_a_legal_act() {
    let world = world(0);
    let help = help(&world, "eula accept");
    assert!(help.contains("legal act"), "{help}");
    world.done();
}
