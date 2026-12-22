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
    assert_eq!(run.code(), Some(0), "{args:?}: {}", run.stderr_text());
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
    let words = "firewalls security rules update web --folder Texas --position post --to dmz";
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
    let words = "firewalls security rules move web --folder Texas --position post --end top";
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
        run.stderr_text().contains("`--position"),
        "{}",
        run.stderr_text()
    );
}

#[test]
fn iam_scopes_go_by_name() {
    let binding = json!({"resource_type": "airs_workspace", "resource_id": "w"});
    let scope = |description: &str| {
        json!({
            "name": "s", "description": description, "resources": [binding], "id": "s:1",
            "tsg_id": "1",
        })
    };
    let sent = json!({"name": "s", "description": "new", "resources": [binding]});
    let shown = run(
        &["iam", "scopes", "update", "s", "--description", "new"],
        vec![
            (Expect::get("/iam/v1/scopes/s"), scope("old")),
            (Expect::put("/iam/v1/scopes/s").json(sent), scope("new")),
        ],
    );
    assert_eq!(shown["description"], "new");
}

#[test]
fn iam_access_policies_go_by_id() {
    let policy =
        json!({"id": "p1", "principal": "a@b.example", "role": "r", "resource": "prn:1::::"});
    let shown = run(
        &["iam", "access-policies", "list"],
        vec![(
            Expect::get("/iam/v1/access_policies"),
            json!({"items": [policy], "count": 1}),
        )],
    );
    assert_eq!(shown[0]["principal"], "a@b.example");
}

#[test]
fn the_filters_of_an_api_become_its_queries() {
    let list = Expect::get("/iam/v1/access_policies");
    let words = "iam access-policies list --principal a@b.example --role r";
    let filtered = list.query("principal", "a@b.example").query("role", "r");
    let none = json!({"items": [], "count": 0});
    let shown = run(
        &words.split(' ').collect::<Vec<_>>(),
        vec![(filtered, none)],
    );
    assert_eq!(shown, json!([]));

    let tree = json!({"id": "1", "display_name": "Top", "children": [{"id": "2"}]});
    let list = Expect::get("/tenancy/v1/tenant_service_groups").query("hierarchy", "true");
    let shown = run(
        &["tenancy", "tenants", "list", "--hierarchy"],
        vec![(list, json!({"items": [tree], "count": 1}))],
    );
    assert_eq!(shown[0]["children"][0]["id"], "2");
}

#[test]
fn a_tenant_gets_only_the_changes() {
    let tenants = "/tenancy/v1/tenant_service_groups";
    let tenant = json!({"id": "12", "display_name": "Lab", "vertical": "v", "parent_id": "1"});
    let shown = run(
        &[
            "tenancy",
            "tenants",
            "update",
            "Lab",
            "--support-contact",
            "c",
        ],
        vec![
            (Expect::get(tenants), json!({"items": [tenant], "count": 1})),
            (Expect::get(format!("{tenants}/12")), tenant.clone()),
            (
                Expect::put(format!("{tenants}/12")).json(json!({"support_contact": "c"})),
                tenant,
            ),
        ],
    );
    assert_eq!(shown["display_name"], "Lab");
}

#[test]
fn the_tenants_above_one_are_a_list() {
    let tenants = "/tenancy/v1/tenant_service_groups";
    let tenant = |id: &str| json!({"id": id, "display_name": "Lab"});
    let shown = run(
        &["tenancy", "tenants", "ancestors", "12"],
        vec![
            (Expect::get(format!("{tenants}/12")), tenant("12")),
            (Expect::get(tenants), json!({"items": [tenant("12")]})),
            (
                Expect::post(format!("{tenants}/12/operations/list_ancestors")).any_body(),
                json!({"items": [tenant("1"), tenant("2")], "count": 2}),
            ),
        ],
    );
    assert_eq!(shown[1]["id"], "2");
}

#[test]
fn customer_apps_are_listed_in_a_workspace() {
    let app = |name: &str| {
        json!({
            "app_name": name, "customer_appId": "1", "tsg_id": "1", "cloud_provider": "c",
            "environment": "e", "api_keys_dp_info": [],
        })
    };
    let shown = run_as(
        &[
            "airs",
            "customer-apps",
            "list",
            "--workspace",
            "ws-1",
            "--all",
        ],
        |tsg_id| {
            let page = |offset: &str| {
                Expect::get(format!("/v1/mgmt/customerapp/tsg/{tsg_id}"))
                    .query("offset", offset)
                    .query("limit", "100")
                    .header("x-workspace-id", "ws-1")
            };
            vec![
                (
                    page("0"),
                    json!({"customer_apps": [app("a")], "next_offset": 1}),
                ),
                (page("1"), json!({"customer_apps": [app("b")]})),
            ]
        },
    );
    assert_eq!(shown.as_array().map(Vec::len), Some(2));
}

/// Its type for a change has no name, but would send one.
#[test]
fn a_service_account_keeps_its_name() {
    let path = "/iam/v1/service_accounts/7";
    let there = json!({"id": "7", "name": "ci", "description": "old"});
    let words = "iam service-accounts update 7 --description new";
    let shown = run(
        &words.split(' ').collect::<Vec<_>>(),
        vec![
            (
                Expect::get("/iam/v1/service_accounts"),
                json!({"items": [there], "count": 1}),
            ),
            (Expect::get(path), there.clone()),
            (Expect::put(path).json(json!({"description": "new"})), there),
        ],
    );
    assert_eq!(shown["name"], "ci");
}

#[test]
fn a_user_is_created_with_an_email_address_as_the_name() {
    let user = json!({"email": "a@b.example", "firstname": "A", "lastname": "B"});
    let words = "iam users create --email a@b.example --firstname A --lastname B";
    let run = run_command(&words.split(' ').collect::<Vec<_>>(), |_| {
        let request = Expect::post("/iam/v1/sso_users").json(user.clone());
        vec![(request, user.clone())]
    });
    let status = run.stderr_text();
    assert!(status.contains("created the user a@b.example"), "{status}");
}

/// The SDK holds this secret in a type that hides it, but gives it to who asks.
#[test]
fn the_client_secret_of_a_service_account_goes_to_a_file() {
    let folder = ok(Sandbox::new());
    let path = folder.home().join("secret");
    let account = json!({
        "id": "7", "name": "ci", "client_id": "svc@example", "client_secret": "made-s3cret",
    });
    let words = "iam service-accounts create --name ci --secret-output";
    let mut args: Vec<&str> = words.split(' ').collect();
    args.push(ok(path.to_str().ok_or("not UTF-8")));
    let sent = Expect::post("/iam/v1/service_accounts").json(json!({"name": "ci"}));
    let shown = run(&args, vec![(sent, account)]);
    assert_eq!(shown["client_secret"], "[redacted]");
    assert_eq!(shown["client_id"], "svc@example");
    assert_eq!(ok(std::fs::read_to_string(&path)), "made-s3cret");
}
