//! The question before a change of an item, in the shipped `scm` and answered on a terminal. Everything else is
//! tested in `crates/scm-cli/tests/dlp`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const ID: &str = "00000000000000000000000a";
const QUESTION: &str = "Change the data filtering profile branch uploads (ID 00000000000000000000000a), which decides \
                        what may be sent through every firewall and by every user that it is used for? [y/N]";

fn profile(description: &str, direction: &str) -> Value {
    json!({
        "id": ID, "name": "branch uploads", "type": "custom", "description": description, "direction": direction,
        "log_severity": "low", "file_based": true, "non_file_based": false,
    })
}

/// Types `typed` at the question of a change. After a yes, the profile has `direction` when it is read again.
fn change(typed: &str, direction: Option<&str>) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\ndlp = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    let path = format!("/v2/api/data-filtering-profiles/{ID}");
    let expect = |request: Expect, answer: Value| {
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(200, answer),
        );
    };
    fixture.expect_token(&tenant);
    expect(Expect::get(&path), profile("Old", "c2s"));
    if let Some(direction) = direction {
        fixture.expect_token(&tenant);
        expect(Expect::get(&path), profile("Old", direction));
        if direction == "c2s" {
            let body = json!({
                "description": "New", "direction": "c2s", "log_severity": "LOW", "file_based": true,
                "non_file_based": false,
            });
            expect(Expect::put(&path).json(body), profile("New", "c2s"));
            expect(Expect::get(&path), profile("New", "c2s"));
        }
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "dlp", "filtering-profiles", "update", ID])
        .args(["--description", "New"])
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
fn a_change_of_an_item_asks_first_and_names_it() {
    for (typed, direction, code) in [
        ("n\n", None, 1),
        ("y\n", Some("c2s"), 0),
        // Somebody else changed it during the question.
        ("y\n", Some("both"), 1),
    ] {
        let (ended, shown) = change(typed, direction);
        assert_eq!(ended, Some(code), "{shown}");
        assert!(shown.contains(QUESTION), "{shown}");
    }
}
