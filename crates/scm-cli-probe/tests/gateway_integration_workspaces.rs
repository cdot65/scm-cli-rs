//! The question of `scm airs gateway integrations set-workspaces` in the shipped `scm`, answered on a terminal.
//! Everything else is tested in `crates/scm-cli/tests/airs/gateway_integration_workspaces.rs`.

use scm_cli_test_harness::{Expect, Fixture, Reply, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const PIER: &str = "00000000-0000-4000-8000-000000000001";
const KEPT: &str = "5e000000-0000-4000-8000-000000000999";

fn uuid(number: usize) -> String {
    format!("5e000000-0000-4000-8000-{number:012}")
}

fn answer(ids: impl IntoIterator<Item = String>) -> Value {
    answer_with(ids.into_iter().map(|id| (id, true)))
}

fn answer_with(rows: impl IntoIterator<Item = (String, bool)>) -> Value {
    let rows = rows.into_iter().map(|(id, enabled)| {
        json!({
            "id": id, "enabled": enabled, "usage_limits": null, "rate_limits": null, "status": "active",
            "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "last_reset_at": null,
        })
    });
    let rows: Vec<Value> = rows.collect();
    json!({
        "object": "list", "total": rows.len(), "workspaces": rows,
        "global_workspace_access": {"enabled": false},
    })
}

/// Answers the question about the removal of 23 workspaces with `typed`.
fn ask(typed: &str, agrees: bool) -> (Option<i32>, String) {
    let before = answer((1..=23).map(uuid).chain([KEPT.into()]));
    ask_about(&before, &[KEPT.into()], typed, agrees)
}

/// Enables `named`, removes the others, and answers the question with `typed`. Only [`KEPT`] is `named` if it agrees.
fn ask_about(before: &Value, named: &[String], typed: &str, agrees: bool) -> (Option<i32>, String) {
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
    let expect = |request: Expect, answer| {
        let request = request.bearer(&tenant.access_token);
        fixture.expect(request, Reply::json(200, answer));
    };
    let start = "/ai_gw/admin/v2/integrations";
    let path = format!("{start}/{PIER}/workspaces");
    let pier = json!({
        "id": PIER, "name": "Pier", "slug": "pier", "owner_id": PIER, "status": "active",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "description": null,
        "workspace_id": null, "ai_provider_id": PIER, "object": "integration",
    });
    fixture.expect_token(&tenant);
    let page = Expect::get(start)
        .query("current_page", "0")
        .query("page_size", "100");
    expect(page, json!({"object": "list", "total": 1, "data": [pier]}));
    expect(Expect::get(&*path), before.clone());
    let quay = json!({
        "id": uuid(1), "slug": "ws-quay", "name": "quay", "icon": null, "description": null,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "is_default": 0, "status": "active", "scope_name": "dock", "object": "workspace",
    });
    let names = json!({"object": "list", "total": 1, "has_more": false, "data": [quay]});
    expect(Expect::get("/ai_gw/v2/workspaces"), names);
    if agrees {
        fixture.expect_token(&tenant);
        expect(Expect::get(&*path), before.clone());
        let kept = json!({"id": KEPT, "enabled": true, "usage_limits": null, "rate_limits": null});
        let body = json!({
            "workspaces": [kept], "global_workspace_access": {"enabled": false},
            "override_existing_workspace_access": true, "create_default_provider": false,
        });
        expect(Expect::put(&*path).json(body), json!({}));
        expect(Expect::get(&*path), answer([KEPT.into()]));
    }
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([
            SCM,
            "airs",
            "gateway",
            "integrations",
            "set-workspaces",
            "Pier",
        ])
        .args(named.iter().flat_map(|id| ["--enable", id]))
        .args(["--remove-others"])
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
fn it_asks_before_it_removes_workspaces_and_names_them() {
    let (ended, shown) = ask("n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    for part in [
        format!("Set the workspaces of the integration Pier (ID {PIER}): "),
        format!("remove the workspace quay (ID {})", uuid(1)),
        format!("remove the workspace {}", uuid(20)),
        "and 3 more (taken away: 3), which `--dry-run` shows? [y/N]".into(),
        "nothing changed".into(),
    ] {
        assert!(shown.contains(&part), "{part}: {shown}");
    }
    assert!(!shown.contains(&uuid(21)), "{shown}");
    let (ended, shown) = ask("y\n", true);
    assert_eq!(ended, Some(0), "{shown}");
}

/// What nobody would miss must not push it out of the question.
#[test]
fn what_is_taken_away_comes_first_in_the_question() {
    let gains: Vec<String> = (101..=122).map(uuid).collect();
    let there = gains.iter().map(|id| (id.clone(), false));
    let before = answer_with(there.chain([(uuid(1), true), (uuid(2), true)]));
    let (ended, shown) = ask_about(&before, &gains, "n\n", false);
    assert_eq!(ended, Some(1), "{shown}");
    let removed = format!(
        "(ID {PIER}): remove the workspace quay (ID {}); remove the workspace {}; enable the workspace {}",
        uuid(1),
        uuid(2),
        uuid(101)
    );
    for part in [&*removed, "and 4 more, which `--dry-run` shows? [y/N]"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}
