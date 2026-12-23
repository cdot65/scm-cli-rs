//! The question of `scm airs gateway auth-settings` in the shipped `scm`, answered on a terminal. Everything else is
//! tested in `crates/scm-cli/tests/airs/gateway_auth_settings.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

fn settings(domain: &str, token: &str) -> Value {
    json!({
        "auth_settings": {"issuer": "https://login.harbour.example", "client_secret": "s3cret-client"},
        "domains": [domain], "scim_token": token,
    })
}

/// Changes the domain with `command` and answers the question with `typed`. `agrees` says what the service then gets.
fn ask(command: &str, typed: &str, agrees: bool) -> (Option<i32>, String) {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    let fixture = Fixture::start().unwrap_or_else(|error| panic!("{error}"));
    let tenant = fixture.tenant();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\napps = \"{}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url(),
        fixture.url()
    );
    for (path, text) in [("tenants/lab.toml", &*file), ("selected-tenant", "lab\n")] {
        assert!(sandbox.write_config(path, text).is_ok());
    }
    let new = sandbox.home().join("new.json");
    let changes = settings("quay.example", "s3cret-new-token").to_string();
    assert!(std::fs::write(&new, changes).is_ok());
    let path = format!(
        "/ai_gw/admin/v2/organisations/{}/auth-settings",
        tenant.tsg_id
    );
    let expect = |request: Expect, answer| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let old = json!({"success": true, "data": settings("pier.example", "s3cret-old-token")});
    fixture.expect_token(&tenant);
    expect(Expect::get(&*path), old.clone());
    if agrees {
        fixture.expect_token(&tenant);
        expect(Expect::get(&*path), old);
        let now = settings("quay.example", "s3cret-new-token");
        expect(
            Expect::put(&*path).json(now.clone()),
            json!({"success": true}),
        );
        expect(Expect::get(&*path), json!({"success": true, "data": now}));
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "airs", "gateway", "auth-settings", command, "--file"])
        .args([&new])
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
fn it_says_what_changes_and_that_it_can_lock_people_out() {
    for command in ["update", "import"] {
        let (ended, shown) = ask(command, "n\n", false);
        assert_eq!(ended, Some(1), "{shown}");
        for part in [
            "Change the auth settings",
            "can lock people out, and scm too",
            "add the domain quay.example",
            "remove the domain pier.example",
            "a new `scim_token`",
            "[y/N]",
            "nothing changed",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert!(!shown.contains("s3cret"), "{shown}");

        let (ended, shown) = ask(command, "yes\n", true);
        assert_eq!(ended, Some(0), "{shown}");
        assert!(!shown.contains("s3cret"), "{shown}");
    }
}
