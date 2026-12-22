//! The question of `scm tenancy delete`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/tenancy.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const TENANTS: &str = "/tenancy/v1/tenant_service_groups";

/// Types `typed` at the question of `scm tenancy delete Acme`, which asks for the tenants below it and
/// gets this answer. Returns the exit code and what the terminal shows.
fn delete(typed: &str, status: u16, below: Value, deletes: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, status, answer| {
        fixture.expect(
            request.bearer(&tenant.access_token),
            Reply::json(status, answer),
        );
    };
    let acme = json!({"id": "1000000012", "display_name": "Acme"});
    let other = json!({"id": "1000000099", "display_name": "Acme East"});
    let one = format!("{TENANTS}/1000000012");
    fixture.expect_token(&tenant);
    let all = json!({"items": [other, acme], "count": 2});
    expect(Expect::get(TENANTS), 200, all);
    let children = format!("{one}/operations/list_children");
    expect(Expect::post(children), status, below);
    if deletes {
        fixture.expect_token(&tenant);
        expect(Expect::delete(one), 200, acme);
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "tenancy", "delete", "Acme"])
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = run.stdout_text().into_owned();
    fixture
        .verify()
        .unwrap_or_else(|error| panic!("{error}: {shown}"));
    (run.code(), shown)
}

fn children(count: usize) -> Value {
    let ids = (0..count).map(|index| json!({"id": format!("200000000{index}")}));
    json!({"items": ids.collect::<Vec<_>>(), "count": count})
}

#[test]
fn delete_names_the_tenant_and_what_is_below_it() {
    let (code, shown) = delete("y\n", 200, children(2), true);
    assert_eq!(code, Some(0), "{shown}");
    let question =
        "Delete the tenant Acme (ID 1000000012), which has 2 tenants directly below it? [y/N]";
    assert!(shown.contains(question), "{shown}");

    let (code, shown) = delete("n\n", 200, children(0), false);
    assert_eq!(code, Some(1), "{shown}");
    assert!(
        shown.contains("Delete the tenant Acme (ID 1000000012)? [y/N]"),
        "{shown}"
    );
}

#[test]
fn nothing_is_asked_if_nobody_knows_what_is_below_the_tenant() {
    let (code, shown) = delete("y\n", 400, json!({}), false);
    assert_eq!(code, Some(1), "{shown}");
    assert!(!shown.contains("[y/N]"), "{shown}");
}
