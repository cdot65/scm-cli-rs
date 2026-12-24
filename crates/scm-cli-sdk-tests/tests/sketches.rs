//! The shape of a resource description on real SDK clients (ADR 0006).

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Sandbox};
use serde_json::{Value, json};

const SKETCHES: &str = env!("CARGO_BIN_EXE_resource-sketches");
const ID: &str = "00000000-0000-4000-8000-000000000001";

/// Runs a command that makes these requests, and returns its JSON.
fn run(args: &[&str], requests: Vec<(Expect, Value)>) -> Value {
    ok(serde_json::from_slice(
        run_command(args, requests, 0).stdout(),
    ))
}

fn run_command(args: &[&str], requests: Vec<(Expect, Value)>, code: i32) -> Run {
    let sandbox = ok(Sandbox::new());
    let fixture = ok(Fixture::start());
    let tenant = fixture.tenant();
    let url = fixture.url();
    let file = format!(
        "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
         [endpoints]\ntoken = \"{}\"\napps = \"{url}\"\nsase = \"{url}\"\nstrata = \"{url}\"\n",
        tenant.tsg_id,
        tenant.client_id,
        tenant.client_secret,
        fixture.token_url()
    );
    ok(sandbox.write_config("tenants/lab.toml", file));
    ok(sandbox.write_config("selected-tenant", "lab\n"));
    fixture.expect_token(&tenant);
    for (expect, answer) in requests {
        fixture.expect(
            expect.bearer(&tenant.access_token),
            Reply::json(200, answer),
        );
    }
    let runner = Runner::new(&sandbox, SKETCHES).args(args);
    let run = ok(runner.args(["--output", "json"]).run());
    assert_eq!(run.code(), Some(code), "{args:?}: {}", run.stderr_text());
    ok(fixture.verify());
    run
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_rule_is_changed_in_the_rulebase_that_was_typed() {
    let rules = "/config/security/v1/security-rules";
    let rule = |to: &str| {
        json!({
            "id": ID, "name": "web", "folder": "Texas", "action": "allow", "from": ["any"],
            "to": [to],
        })
    };
    let sent = json!({
        "name": "web", "folder": "Texas", "action": "allow", "from": ["any"], "to": ["dmz"],
    });
    let list = Expect::get(rules)
        .query("folder", "Texas")
        .query("name", "web")
        .query("limit", "200")
        .query("offset", "0")
        .query("position", "post");
    let words = "firewalls security rules update web --folder Texas --rulebase post --to dmz";
    let shown = run(
        &words.split(' ').collect::<Vec<_>>(),
        vec![
            (
                list,
                json!({"data": [rule("any")], "total": 1, "offset": 0, "limit": 200}),
            ),
            (Expect::get(format!("{rules}/{ID}")), rule("any")),
            (
                Expect::put(format!("{rules}/{ID}"))
                    .query("position", "post")
                    .json(sent),
                rule("dmz"),
            ),
        ],
    );
    assert_eq!(shown["to"], json!(["dmz"]));
}

#[test]
fn a_rule_is_moved_by_its_name() {
    let rules = "/config/security/v1/security-rules";
    let words = "firewalls security rules move web --folder Texas --rulebase post --end top";
    let list = Expect::get(rules)
        .query("folder", "Texas")
        .query("name", "web")
        .query("limit", "200")
        .query("offset", "0")
        .query("position", "post");
    let rule = json!({"id": ID, "name": "web", "folder": "Texas"});
    let moved = Expect::post(format!("{rules}/{ID}:move"))
        .json(json!({"destination": "top", "rulebase": "post"}));
    let run = run_command(
        &words.split(' ').collect::<Vec<_>>(),
        vec![
            (
                list,
                json!({"data": [rule], "total": 1, "offset": 0, "limit": 200}),
            ),
            (moved, json!({})),
        ],
        0,
    );
    assert_eq!(run.stdout_text(), "");
    assert!(
        run.stderr_text()
            .contains("`move` is done for the security rule web")
    );
}

/// An action counts as a change: it says what every change says, and leaves alone what the service made itself.
#[test]
fn an_action_follows_the_rules_for_changes() {
    let path = format!("/config/security/v1/security-rules/{ID}");
    let words = format!("firewalls security rules move {ID} --rulebase post --end top");
    let words: Vec<_> = words.split(' ').collect();
    let of_folder = json!({"id": ID, "name": "web", "folder": "Texas"});
    let requests = vec![
        (Expect::get(&path), of_folder),
        (Expect::post(format!("{path}:move")).any_body(), json!({})),
    ];
    let moved = run_command(&words, requests, 0);
    assert!(
        moved.stderr_text().ends_with("It is not live yet.\n"),
        "{}",
        moved.stderr_text()
    );
    let of_service = json!({"id": ID, "name": "web"});
    let refused = run_command(&words, vec![(Expect::get(&path), of_service)], 1);
    let error = refused.stderr_text();
    assert!(error.contains("names no folder"), "{error}");
}

#[test]
fn a_rulebase_is_never_assumed() {
    let sandbox = ok(Sandbox::new());
    let words = [
        "firewalls",
        "security",
        "rules",
        "list",
        "--folder",
        "Texas",
    ];
    let run = ok(Runner::new(&sandbox, SKETCHES).args(words).run());
    assert_eq!(run.code(), Some(2));
    assert!(
        run.stderr_text().contains("`--rulebase"),
        "{}",
        run.stderr_text()
    );
}
