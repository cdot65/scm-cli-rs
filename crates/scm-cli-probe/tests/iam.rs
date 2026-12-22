//! The question of a delete in the shipped `scm`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/iam.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::json;

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const ACCOUNTS: &str = "/iam/v1/service_accounts";

/// Types `typed` at the question of `scm iam service-accounts delete ci`. Returns the exit code and
/// what the terminal shows.
fn delete(typed: &str, deletes: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, reply| {
        fixture.expect(request.bearer(&tenant.access_token), reply);
    };
    let all = json!({"count": 1, "items": [{"id": "sa-1", "name": "ci"}]});
    fixture.expect_token(&tenant);
    expect(Expect::get(ACCOUNTS), Reply::json(200, all));
    if deletes {
        fixture.expect_token(&tenant);
        expect(
            Expect::delete(format!("{ACCOUNTS}/sa-1")),
            Reply::empty(204),
        );
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "iam", "service-accounts", "delete", "ci"])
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
fn delete_asks_first_and_names_the_item() {
    for (typed, code) in [("y\n", 0), ("n\n", 1)] {
        let (ended, shown) = delete(typed, code == 0);
        assert_eq!(ended, Some(code), "{shown}");
        let question = "Delete the service account ci (ID sa-1)? [y/N]";
        assert!(shown.contains(question), "{shown}");
    }
}
