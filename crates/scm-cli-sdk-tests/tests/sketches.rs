//! The shape of a resource description on real SDK clients (ADR 0006).

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Sandbox};
use serde_json::{Value, json};

const SKETCHES: &str = env!("CARGO_BIN_EXE_resource-sketches");
const ID: &str = "00000000-0000-4000-8000-000000000001";

/// Runs a command that makes these requests, and returns its JSON.
fn run(args: &[&str], requests: Vec<(Expect, Value)>) -> Value {
    run_as(args, |_| requests)
}

/// The same, for requests that have the TSG ID in them.
fn run_as(args: &[&str], requests: impl FnOnce(&str) -> Vec<(Expect, Value)>) -> Value {
    ok(serde_json::from_slice(run_command(args, requests).stdout()))
}

fn run_command(args: &[&str], requests: impl FnOnce(&str) -> Vec<(Expect, Value)>) -> Run {
    run_to(0, args, requests)
}

/// The same, for a command that ends with this exit code.
fn run_to(code: i32, args: &[&str], requests: impl FnOnce(&str) -> Vec<(Expect, Value)>) -> Run {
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
    for (expect, answer) in requests(&tenant.tsg_id) {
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
fn a_strata_address_keeps_what_the_sdk_does_not_know() {
    let path = format!("/config/objects/v1/addresses/{ID}");
    let there =
        json!({"id": ID, "name": "web", "folder": "Texas", "fqdn": "a.example", "new": [1]});
    let sent = json!({"name": "web", "folder": "Texas", "ip_netmask": "192.0.2.1", "new": [1]});
    let answer = json!({"id": ID, "name": "web", "folder": "Texas", "ip_netmask": "192.0.2.1"});
    let command = [
        "firewalls",
        "objects",
        "addresses",
        "update",
        ID,
        "--ip-netmask",
        "192.0.2.1",
    ];
    let shown = run(
        &command,
        vec![
            (Expect::get(&path), there),
            (Expect::put(&path).json(sent), answer),
        ],
    );
    assert_eq!(shown["ip_netmask"], "192.0.2.1");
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
    let run = run_command(&words.split(' ').collect::<Vec<_>>(), |_| {
        vec![
            (
                list,
                json!({"data": [rule], "total": 1, "offset": 0, "limit": 200}),
            ),
            (moved, json!({})),
        ]
    });
    assert_eq!(run.stdout_text(), "");
    assert!(
        run.stderr_text()
            .contains("`move` is done for the security rule web")
    );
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

#[test]
fn customer_apps_are_listed_in_a_workspace() {
    let app = |name: &str| {
        json!({
            "app_name": name, "customer_appId": "1", "tsg_id": "1", "cloud_provider": "c",
            "environment": "e", "api_keys_dp_info": [],
        })
    };
    // Both ways in which the service ends a list.
    for last in [
        json!({"customer_apps": [app("b")], "next_offset": 0}),
        json!({"customer_apps": [app("b")]}),
    ] {
        let words =
            "airs customer-apps list --all --workspace 00000000-0000-4000-8000-000000000001";
        let shown = run_as(&words.split(' ').collect::<Vec<_>>(), |tsg_id| {
            let page = |offset: &str| {
                Expect::get(format!("/aisec/v1/mgmt/customerapp/tsg/{tsg_id}"))
                    .query("offset", offset)
                    .query("limit", "100")
                    .header("x-workspace-id", "00000000-0000-4000-8000-000000000001")
            };
            let first = json!({"customer_apps": [app("a")], "next_offset": 1});
            vec![(page("0"), first), (page("1"), last)]
        });
        assert_eq!(shown.as_array().map(Vec::len), Some(2));
    }
}

#[test]
fn an_answer_without_customer_apps_or_with_a_strange_offset_is_an_error() {
    for answer in [
        json!({}),
        json!({"next_offset": 0}),
        json!({"customer_apps": [], "next_offset": -1}),
        json!({"customer_apps": [], "next_offset": 1.5}),
    ] {
        let words = "airs customer-apps list --all";
        let run = run_to(1, &words.split(' ').collect::<Vec<_>>(), |tsg_id| {
            let list = Expect::get(format!("/aisec/v1/mgmt/customerapp/tsg/{tsg_id}"))
                .query("offset", "0")
                .query("limit", "100")
                .header("x-workspace-id", "workspace_default");
            vec![(list, answer)]
        });
        assert_eq!(run.stdout_text(), "");
        let error = run.stderr_text();
        assert!(error.contains("does not understand"), "{error}");
    }
}
