//! The question of `scm airs gateway usage-limits reset-entity` in the shipped `scm`, answered on a terminal.
//! Everything else is tested in `crates/scm-cli/tests/airs/gateway_usage_limit_entities.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const REEF: &str = "5e000000-0000-4000-8000-00000000000e";
const BUDGET: &str = "00000000-0000-4000-8000-000000000001";

/// Answers the question with `typed`, and returns the exit code and what the terminal showed.
fn ask(typed: &str, agrees: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, answer: Value| {
        let request = request.query("workspace_id", REEF);
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let path = "/ai_gw/v2/policies/usage-limits";
    let budget = json!({
        "id": BUDGET, "name": "Ferry budget", "type": "cost", "status": "active", "credit_limit": 12.5,
        "conditions": [{"key": "api_key", "value": "*"}], "group_by": [{"key": "metadata.crew"}],
        "workspace_id": REEF, "organisation_id": BUDGET, "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z",
    });
    let page = |path: &str| {
        let page = Expect::get(path).query("current_page", "0");
        page.query("page_size", "100")
    };
    let entities = |usage: f64| {
        let ada = json!({"id": "e-2", "value_key": "metadata.crew:ada@example.com", "current_usage": usage});
        let page = page(&format!("{path}/{BUDGET}/entities"));
        expect(page, json!({"total": 1, "data": [ada]}));
    };
    fixture.expect_token(&tenant);
    expect(page(path), json!({"total": 1, "data": [budget]}));
    entities(12.75);
    if agrees {
        fixture.expect_token(&tenant);
        let reset = format!("{path}/{BUDGET}/entities/e-2/reset");
        expect(Expect::put(reset), json!({}));
        entities(0.0);
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([SCM, "airs", "gateway", "usage-limits", "reset-entity"])
        .args(["Ferry budget", "--entity", "e-2", "--workspace", REEF])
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
fn the_question_names_what_it_resets() {
    let (ended, shown) = ask("n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    let question = format!(
        "Reset the usage of the entity e-2 of the usage limit Ferry budget (ID {BUDGET}), which has used 12.75 of \
         12.5? [y/N]"
    );
    for part in [&*question, "nothing changed"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("ada"), "{shown}");
    let (ended, shown) = ask("y\n", true);
    assert_eq!(ended, Some(0), "{shown}");
}
