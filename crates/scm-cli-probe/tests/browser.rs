//! The questions of `browser publish` and `discard`, in the shipped `scm` and answered on a terminal. Everything else is
//! tested in `crates/scm-cli/tests/browser`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const DRAFT: &str = "/seb-api/v1/configuration-management/draft";
const TIME: &str = "2026-02-01T00:00:00Z";

fn draft(name: &str) -> Value {
    json!({
        "data": [{"entityId": "0AG00000000000000000000000001", "entityType": "applicationGroup", "name": name,
            "operation": "created", "lastUpdatedBy": "anna@harbour.example"}],
        "draftUpdateTime": TIME, "pageInfo": {"hasNextPage": false},
    })
}

/// Types `typed` at the question of `command`. `then` are the requests after it, with their answers.
fn run(command: &str, typed: &str, then: Vec<(Expect, Value)>) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\nsase = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    fixture.expect_token(&tenant);
    if !then.is_empty() {
        fixture.expect_token(&tenant);
    }
    for (request, answer) in [(pending(), draft("night watch"))].into_iter().chain(then) {
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(200, answer),
        );
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "browser", command])
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

fn pending() -> Expect {
    Expect::get(format!("{DRAFT}/pending-changes")).query("limit", "1000")
}

#[test]
fn publishing_shows_the_changes_and_asks() {
    let body = json!({"draftUpdateTime": TIME});
    let publish = Expect::post(format!("{DRAFT}/publish")).json(body);
    for (typed, then, code) in [("n\n", vec![], 1), ("y\n", vec![(publish, json!({}))], 0)] {
        let (ended, shown) = run("publish", typed, then);
        assert_eq!(ended, Some(code), "{shown}");
        assert!(
            shown.contains("created applicationGroup `night watch`"),
            "{shown}"
        );
        assert!(shown.contains("Publish all of this now? [y/N]"), "{shown}");
    }
}

#[test]
fn discarding_looks_again_after_the_question() {
    let discard = Expect::post(format!("{DRAFT}/discard"));
    for (typed, then, code) in [
        ("n\n", vec![], 1),
        // Somebody else changed the draft during the question.
        ("y\n", vec![(pending(), draft("day watch"))], 1),
        (
            "y\n",
            vec![
                (pending(), draft("night watch")),
                (discard, json!({"discardedCount": 1})),
            ],
            0,
        ),
    ] {
        let (ended, shown) = run("discard", typed, then);
        assert_eq!(ended, Some(code), "{shown}");
        assert!(shown.contains("Discard all of this now? [y/N]"), "{shown}");
        assert_eq!(shown.contains("discarded 1 change"), code == 0, "{shown}");
    }
}
