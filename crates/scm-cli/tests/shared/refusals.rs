//! What an error says of a refusal of Strata. Nobody has seen the body of a real one: the answers have the form of the
//! vendor's specifications.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use crate::folders::{PATH as FOLDERS, tree};
use crate::{DOMAINS, World, done, failure, id, page, texas, whole};

const TAGS: &str = "/config/objects/v1/tags";
const PUSH: &str = "/config/operations/v1/config-versions/candidate:push";
const SAYS: &str = "the service returned an error (HTTP 400)";

/// The form of the vendor's specifications. The second entry, `details` and `help` can quote a configuration.
fn refusal(code: &str, message: &str) -> Value {
    json!({
        "_errors": [
            {"code": code, "message": message, "details": ["invented-detail"], "help": "invented-help"},
            {"code": "E003", "message": "Invalid Object"},
        ],
        "_request_id": "invented-request",
    })
}

/// The error of `objects tags list` for this answer. The SDK signs in again and asks a second time after 401 and 403.
#[track_caller]
fn refused(status: u16, answer: Value) -> String {
    let times = if [401, 403].contains(&status) { 2 } else { 1 };
    let world = done(World::new(times));
    world.expect_status(texas(TAGS, "100", "0").times(times), status, answer);
    let error = failure(&world.run("firewalls objects tags list --folder Texas"), 1);
    world.done();
    error
}

#[test]
fn a_documented_reason_is_shown_with_its_code() {
    for domain in DOMAINS {
        let world = done(World::new(2));
        let reason = refusal("E005", "Object Not Present");
        let path = format!("{TAGS}/{}", id(1));
        world.expect_status(texas(TAGS, "100", "0"), 400, reason.clone());
        let list = failure(
            &world.run(&format!("{domain} objects tags list --folder Texas")),
            1,
        );
        assert_eq!(
            list,
            format!("error: {SAYS}: Object Not Present; its code is E005\n")
        );
        world.expect_status(Expect::get(path), 400, reason);
        let get = failure(
            &world.run(&format!("{domain} objects tags get {}", id(1))),
            1,
        );
        assert_eq!(list, get);
        world.done();
    }
    let error = refused(403, refusal("E007", "The password needs to be changed."));
    assert!(
        error.ends_with("(HTTP 403): The password needs to be changed; its code is E007\n"),
        "{error}"
    );
}

/// Everything that a run left where somebody else could read it.
#[track_caller]
fn left(run: &Run) -> String {
    let stderr = run.stderr_text();
    let trace = stderr
        .lines()
        .find_map(|line| line.strip_prefix("debug trace: "))
        .unwrap_or_default();
    let trace = fs::read_to_string(trace).unwrap_or_default();
    assert!(trace.contains(TAGS), "{trace}");
    format!("{}{stderr}{trace}", run.stdout_text())
}

#[test]
fn no_other_text_of_a_refusal_is_anywhere() {
    for (message, says) in [
        ("Object Not Present", ": Object Not Present"),
        ("Object Not Present: invented-secret", ""),
        ("object not present", ""),
        ("invented-secret", ""),
    ] {
        let world = done(World::new(1));
        world.expect_status(
            Expect::post(TAGS).json(json!({"name": "web", "folder": "Texas"})),
            400,
            refusal("E005", message),
        );
        let run = world.run("firewalls objects tags create --name web --folder Texas --debug");
        assert_eq!(run.code(), Some(1));
        let left = left(&run);
        assert!(
            left.contains(&format!("{SAYS}{says}; its code is E005\n")),
            "{left}"
        );
        for text in [
            "invented",
            "withheld",
            "Invalid Object",
            "E003",
            "object not",
        ] {
            assert!(!left.contains(text), "{text}: {left}");
        }
        world.done();
    }
}

#[test]
fn a_part_that_is_missing_is_left_out() {
    for (answer, says) in [
        (json!({"_errors": [{"code": "E005"}]}), "; its code is E005"),
        (
            json!({"_errors": [{"message": "Name Not Unique"}]}),
            ": Name Not Unique",
        ),
        // It has not the form of a code.
        (refusal("4", "Name Not Unique"), ": Name Not Unique"),
        (json!({"_errors": []}), ""),
        (json!({}), ""),
        (json!({"message": "Name Not Unique"}), ""),
        (json!({"code": "E005"}), "; its code is E005"),
    ] {
        assert_eq!(refused(400, answer), format!("error: {SAYS}{says}\n"));
    }
}

/// The form of RFC 7807 has texts such as `Validation failed`, and the status in words says nothing new.
#[test]
fn what_says_no_more_than_the_status_is_left_out() {
    for (status, answer) in [
        (400, json!({"title": "Validation failed", "status": 400})),
        (
            400,
            json!({"title": "Bad Request", "detail": "Validation failed"}),
        ),
        (400, json!({"detail": "is required", "errors": []})),
        (404, json!({"detail": "Not Found"})),
        (401, refusal("4", "Unauthorized")),
    ] {
        let error = refused(status, answer);
        assert!(error.ends_with(&format!("(HTTP {status})\n")), "{error}");
    }
}

/// The SDK gives it in the same place as the message of `_errors`. Its list of texts for it is fixed too.
#[test]
fn a_detail_alone_is_shown_only_if_the_sdk_knows_it() {
    for (detail, says) in [
        ("Validation failed", ": Validation failed"),
        ("Validation failed: invented-secret", ""),
    ] {
        assert_eq!(
            refused(400, json!({"detail": detail})),
            format!("error: {SAYS}{says}\n")
        );
    }
}

#[test]
fn a_refused_push_has_its_reason_before_what_scm_adds() {
    for (status, more) in [
        (400, "nothing was pushed"),
        (500, "the service may have pushed"),
    ] {
        let world = done(World::new(2));
        let folders = tree();
        world.expect(whole(FOLDERS, "200"), page(0, &folders, folders.len()));
        let push = json!({
            "folders": ["Texas"], "admin": [world.tenant.client_id], "description": "ticket",
        });
        world.expect_status(
            Expect::post(PUSH).json(push),
            status,
            refusal("E003", "Invalid Object"),
        );
        let push = "firewalls commit --folder Texas --description ticket --force";
        let error = failure(&world.run(push), 1);
        let says = format!("(HTTP {status}): Invalid Object; its code is E003; {more}");
        assert!(error.contains(&says), "{error}");
        assert_eq!(error.matches("Invalid Object").count(), 1, "{error}");
        world.done();
    }
}
