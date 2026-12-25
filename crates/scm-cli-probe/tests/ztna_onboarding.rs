//! The question of `scm sase ztna onboarding start-offboarding` in the shipped `scm`, answered on a terminal.
//! Everything else is tested in `crates/scm-cli/tests/shared/ztna/onboarding.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::json;

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

/// Answers the question with `typed`, and returns the exit code and what the terminal showed.
fn ask(typed: &str, agrees: bool) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\nregion = \"americas\"\n\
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
    let at = |method: fn(String) -> Expect, name: &str| {
        let request = method(format!("/sse/connector/v2.0/api/tenant:{name}"));
        request.bearer(&tenant.access_token)
    };
    let state = |state: &str| {
        fixture.expect(
            at(Expect::get, "status"),
            Reply::json(200, json!({"status": state})),
        );
    };
    fixture.expect_token(&tenant);
    state("ok");
    if agrees {
        fixture.expect_token(&tenant);
        state("ok");
        fixture.expect(
            at(Expect::post, "start-offboarding"),
            Reply::json(202, json!({})),
        );
        state("delete_in_progress");
    }
    // `--quiet` must not hide what somebody is asked to agree to.
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([
            SCM,
            "sase",
            "ztna",
            "onboarding",
            "start-offboarding",
            "--quiet",
        ])
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

#[test]
fn the_question_says_what_goes_and_what_stays_and_only_yes_sends_the_request() {
    let (ended, shown) = ask("n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    for part in [
        "Take the tenant lab (TSG ID ",
        "out of ZTNA Connector in the region americas",
        "every connector, connector group and application in it goes",
        "the tenant itself stays",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let (ended, shown) = ask("y\n", true);
    assert_eq!(ended, Some(0), "{shown}");
    assert!(shown.contains("delete_in_progress"), "{shown}");
}
