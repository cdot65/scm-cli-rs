//! The question before an action on a user, in the shipped `scm` and answered on a terminal. Everything else is tested
//! in `crates/scm-cli/tests/browser`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::json;

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const ID: &str = "0UR00000000000000000000000001";
const QUESTION: &str = "Suspend the user (ID 0UR00000000000000000000000001), who then cannot use the browser on any \
                        device, but for its extension and mobile devices? [y/N]";

/// Types `typed` at the question of `users suspend`.
fn suspend(typed: &str, is_sent: bool) -> (Option<i32>, String) {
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
    let user = json!({"id": ID, "email": "anna@harbour.example", "status": "active"});
    let read = Expect::get("/seb-api/v1/users")
        .query("limit", "1000")
        .bearer(&tenant.access_token);
    let list = json!({"data": [user], "pageInfo": {"hasNextPage": false}});
    fixture.expect(read, Reply::json(200, list));
    if is_sent {
        fixture.expect_token(&tenant);
        let action = Expect::post("/seb-api/v1/users/suspend")
            .json(json!({"userIds": [ID]}))
            .bearer(&tenant.access_token);
        fixture.expect(action, Reply::json(200, json!({"message": "done"})));
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "browser", "users", "suspend", "anna@harbour.example"])
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

/// The address says who it is, so the question has the ID that `scm` found for it.
#[test]
fn an_action_on_a_user_asks_with_the_id() {
    for (typed, is_sent, code) in [("n\n", false, 1), ("y\n", true, 0)] {
        let (ended, shown) = suspend(typed, is_sent);
        assert_eq!(ended, Some(code), "{shown}");
        assert!(shown.contains(QUESTION), "{shown}");
        assert!(!shown.contains("anna@"), "{shown}");
    }
}
