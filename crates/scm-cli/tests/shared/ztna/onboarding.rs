//! `license` and `onboarding`: what is there once for a tenant.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::{API, in_region};
use crate::jobs::assert_has;
use crate::{World, data, failure};

const START: &str = "sase ztna onboarding start";
const REMOVE: &str = "sase ztna onboarding start-offboarding";

fn at(method: fn(String) -> Expect, path: &str) -> Expect {
    in_region(method(format!("{API}/{path}")))
}

impl World {
    /// Expects one look for each state.
    fn states(&self, states: &[&str]) {
        for state in states {
            self.expect(at(Expect::get, "tenant:status"), json!({"status": state}));
        }
    }
}

fn state(state: &str) -> Value {
    json!({"status": state})
}

#[test]
fn the_license_is_shown_and_an_empty_answer_is_none() {
    let world = World::ztna(3);
    let license = json!({
        "license_name": "ztna-large", "max_applications": 300, "max_connectors": 20.5, "applications": 7,
        "connectors": 2, "expiry": "2027-01-01T00:00:00Z",
    });
    for output in ["json", "table"] {
        world.expect(at(Expect::get, "license"), license.clone());
        let run = world.run(&format!("sase ztna license get --output {output}"));
        if output == "json" {
            assert_eq!(data(&run), license);
        } else {
            assert_has(&run.stdout_text(), &["ztna-large", "300", "20.5", "Expiry"]);
        }
    }
    world.expect(at(Expect::get, "license"), json!({}));
    let error = failure(&world.run("sase ztna license get"), 1);
    assert!(error.contains("nothing of a license"), "{error}");
    world.done();
}

/// The names of these requests do not say that they only read.
#[test]
fn a_read_that_fails_does_not_say_that_something_may_have_changed() {
    for (words, path) in [
        ("license get", "license"),
        ("onboarding get", "tenant:status"),
    ] {
        let world = World::ztna(1);
        world.expect_status(at(Expect::get, path), 424, json!({}));
        let error = failure(&world.run(&format!("sase ztna {words}")), 1);
        assert!(error.contains("without the license"), "{error}");
        assert!(!error.contains("may already have acted"), "{error}");
        world.done();
    }
}

#[test]
fn the_state_is_shown_and_one_that_is_missing_is_an_error() {
    let world = World::ztna(2);
    world.states(&["delete_in_progress"]);
    let get = world.run("sase ztna onboarding get --output json");
    assert_eq!(data(&get), state("delete_in_progress"));
    world.expect(at(Expect::get, "tenant:status"), json!({}));
    let error = failure(&world.run("sase ztna onboarding get"), 1);
    assert!(error.contains("no state"), "{error}");
    world.done();
}

#[test]
fn onboarding_is_only_requested() {
    let world = World::ztna(2);
    world.states(&["not_found"]);
    let dry = world.run(&format!("{START} --dry-run --output json"));
    assert_eq!(data(&dry), state("not_found"));
    assert_has(&dry.stderr_text(), &["dry run", "lab", "region americas"]);

    world.states(&["not_found"]);
    world.expect_nothing(at(Expect::post, "tenant:start-onboarding"), 202);
    world.states(&["not_found"]);
    let run = world.run(&format!("{START} --output json"));
    assert_eq!(data(&run), state("not_found"));
    assert_has(
        &run.stderr_text(),
        &["asked the service", "`onboarding get`"],
    );
    world.done();
}

#[test]
fn nothing_is_sent_if_the_state_does_not_need_it_or_is_not_known() {
    for (words, now, code, says) in [
        (START, "ok", 0, "nothing changed"),
        (START, "delete_in_progress", 1, "being removed"),
        (START, "s3cret", 1, "does not know"),
        (REMOVE, "not_found", 0, "nothing changed"),
        (REMOVE, "delete_in_progress", 0, "nothing changed"),
        (REMOVE, "s3cret", 1, "does not know"),
    ] {
        let world = World::ztna(1);
        world.states(&[now]);
        let run = world.run(&format!("{words} --output json"));
        assert_eq!(run.code(), Some(code), "{words} {now}");
        assert_has(&run.stderr_text(), &[says]);
        if code == 0 {
            assert_eq!(data(&run), state(now));
        }
        world.done();
    }
}

#[test]
fn offboarding_asks_and_says_what_goes_and_what_stays() {
    let world = World::ztna(2);
    world.states(&["ok"]);
    let dry = world.run(&format!("{REMOVE} --dry-run --output json"));
    assert_eq!(data(&dry), state("ok"));
    let what = "every connector, connector group and application";
    let stays = "the tenant itself stays";
    assert_has(
        &dry.stderr_text(),
        &["dry run", what, stays, "region americas"],
    );
    // There is no terminal to ask on.
    world.states(&["ok"]);
    let error = failure(&world.run(REMOVE), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn offboarding_is_sent_once_after_a_second_look() {
    let world = World::ztna(2);
    world.states(&["ok", "ok"]);
    let post = || at(Expect::post, "tenant:start-offboarding");
    world.expect_status(post(), 202, json!({"msg": "s3cret"}));
    world.states(&["delete_in_progress"]);
    let run = world.run(&format!("{REMOVE} --force --output json"));
    assert_eq!(data(&run), state("delete_in_progress"));
    let said = run.stderr_text().into_owned();
    assert_has(&said, &["asked the service", "`onboarding get`"]);
    assert!(!said.contains("s3cret"), "{said}");
    world.done();

    // Somebody else did it during the question.
    let world = World::ztna(2);
    world.states(&["ok", "delete_in_progress"]);
    let run = world.run(&format!("{REMOVE} --force --output json"));
    assert_eq!(data(&run), state("delete_in_progress"));
    assert_has(&run.stderr_text(), &["nothing changed"]);
    world.done();
}

#[test]
fn a_request_that_fails_is_not_repeated() {
    for (words, path, looks) in [
        (START, "tenant:start-onboarding", &["not_found"][..]),
        (REMOVE, "tenant:start-offboarding", &["ok", "ok"]),
    ] {
        let force = if words == REMOVE { "--force" } else { "" };
        for status in [401, 503] {
            let world = World::ztna(looks.len());
            world.states(looks);
            world.expect_status(at(Expect::post, path), status, json!({}));
            let error = failure(&world.run(&format!("{words} {force}")), 1);
            let is_unsure =
                error.contains("may already have acted on it; look with `onboarding get`");
            assert_eq!(is_unsure, status == 503, "{error}");
            world.done();
        }
        // The service took it, whatever comes after that.
        let world = World::ztna(looks.len());
        world.states(looks);
        world.expect_nothing(at(Expect::post, path), 202);
        world.expect_status(at(Expect::get, "tenant:status"), 400, json!({}));
        let error = failure(&world.run(&format!("{words} {force}")), 1);
        assert_has(&error, &["took the request", "HTTP 400", "onboarding get"]);
        world.done();

        let world = World::ztna(looks.len());
        world.states(looks);
        world.expect_nothing(at(Expect::post, path), 202);
        world.expect(at(Expect::get, "tenant:status"), json!({}));
        let error = failure(&world.run(&format!("{words} {force}")), 1);
        assert_has(&error, &["took the request", "no state", "onboarding get"]);
        world.done();
    }
}
