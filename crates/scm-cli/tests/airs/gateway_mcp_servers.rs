//! `scm airs gateway mcp-servers`: what one workspace uses of the MCP integrations. What a server offers, and who
//! uses it, is in the two modules beside this one.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, gateway_mcp_integrations, traced};

const PATH: &str = "/ai_gw/v2/mcp-servers";
const INTEGRATIONS: &str = "/ai_gw/admin/v2/mcp-integrations";
pub(crate) const REEF: &str = "5e000000-0000-4000-8000-00000000000e";
const SHOAL: &str = "5e000000-0000-4000-8000-00000000000f";
const BUOY: &str = "1b000000-0000-4000-8000-000000000001";

pub(crate) fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

pub(crate) fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// Every request says in which workspace it acts.
pub(crate) fn in_reef(expect: Expect) -> Expect {
    expect.query("workspace_id", REEF)
}

/// As the list has it.
pub(crate) fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "organisation_id": uuid(900), "name": name, "description": "Steers the ferry",
        "tags": {"env": "lab"}, "status": "active", "created_at": "2026-12-01T10:00:00Z", "owner_id": uuid(901),
        "slug": slug, "workspace_id": REEF, "mcp_integration_id": BUOY, "mcp_integration_slug": "buoy",
        "mcp_integration_url": "https://tools.example/mcp", "auth_type": "headers", "workspace_name": "Reef",
        "workspace_slug": "reef", "url": "https://mcp.gateway.example/reef/tiller",
    })
}

/// As `get` returns it, with settings of the integration that no document has.
fn tiller() -> Value {
    json!({
        "id": uuid(1), "slug": "tiller", "name": "Tiller", "status": "active", "description": "Steers the ferry",
        "created_at": "2026-12-01T10:00:00Z", "mcp_integration_id": BUOY, "workspace_id": REEF,
        "tags": {"env": "lab"},
        "mcp_integration_details": {
            "id": BUOY, "slug": "buoy", "status": "active", "url": "https://tools.example/mcp", "transport": "http",
            "auth_type": "oauth_client_credentials",
            "configurations": {
                "oauth_client_credentials": {
                    "client_id": "ferry-client", "client_secret": "s3cret-tide-1",
                    "token_endpoint": "https://login.example/token",
                },
                "headers": {"X-Tide": "s3cret-tide-2"}, "jwt_validation": {"key": "s3cret-tide-3"},
                "passthrough_headers": ["X-Trace"],
            },
        },
    })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// Only `apps`: a request to another endpoint would leave this machine.
pub(crate) fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn page(number: &str) -> Expect {
    let page = Expect::get(PATH).query("current_page", number);
    in_reef(page.query("page_size", "100"))
}

pub(crate) fn list(world: &World, items: &[Value]) {
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(page("0"), 200, answer);
}

/// The search by name that comes before each command on the server.
pub(crate) fn searched(world: &World) {
    list(world, &[listed(1, "Tiller", "tiller")]);
}

fn get(world: &World, item: &Value) {
    let id = item["id"].as_str().unwrap_or_default();
    let expect = in_reef(Expect::get(format!("{PATH}/{id}")));
    world.expect(expect, 200, item.clone());
}

fn found(world: &World, item: &Value) {
    searched(world);
    get(world, item);
}

/// The look at the settings of the integration that comes before each list of capabilities.
pub(crate) fn looked_at(world: &World, headers: Value) {
    let mut item = tiller();
    item["mcp_integration_details"]["configurations"]["headers"] = headers;
    get(world, &item);
    integration(world, &json!({}));
}

/// The server as a real tenant sends it, which does not say what its integration has.
pub(crate) fn looked_at_alone(world: &World) {
    get(world, &without_details());
}

fn without_details() -> Value {
    let mut item = tiller();
    if let Some(fields) = item.as_object_mut() {
        fields.remove("mcp_integration_details");
    }
    item
}

/// The look at the integration of a server, with these `configurations`.
fn integration(world: &World, configurations: &Value) {
    let item = with(gateway_mcp_integrations::buoy(), "id", BUOY.into());
    let item = with(item, "configurations", configurations.clone());
    world.expect(Expect::get(format!("{INTEGRATIONS}/{BUOY}")), 200, item);
}

/// The same with a server that does not say what its integration has, as a real tenant answers. `status` is that of
/// the look at the integration itself, whose address is `url`.
pub(crate) fn looked_up(world: &World, status: u16, url: &str) {
    looked_at_alone(world);
    let mut integration = with(gateway_mcp_integrations::buoy(), "id", BUOY.into());
    integration["url"] = url.into();
    integration["configurations"] = json!({"headers": {"Authorization": "Bearer s3cret-tide-2"}});
    let expect = Expect::get(format!("{INTEGRATIONS}/{BUOY}"));
    if status == 200 {
        world.expect(expect, 200, integration);
    } else {
        world.expect(expect.times(2), status, no_grant());
    }
}

fn put(world: &World, body: Value) {
    let answer = json!({"id": uuid(1), "slug": "tiller"});
    world.expect(in_reef(Expect::put(path(1)).json(body)), 200, answer);
}

fn post(body: Value) -> Expect {
    in_reef(Expect::post(PATH).json(body))
}

fn integrations(world: &World, items: &[Value]) {
    let query = Expect::get(INTEGRATIONS).query("current_page", "0");
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(query.query("page_size", "1000"), 200, answer);
}

fn buoy() -> Value {
    json!({
        "id": BUOY, "name": "Buoy", "slug": "buoy", "url": "https://tools.example/mcp", "auth_type": "none",
        "transport": "http", "status": "active", "owner_id": uuid(901), "organisation_id": uuid(900),
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z", "type": "organisation",
        "workspaces_count": 1, "configurations": "{}", "object": "mcp-integration",
    })
}

/// Runs `scm airs gateway mcp-servers <words> --workspace <REEF>` with a trace.
#[track_caller]
pub(crate) fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "mcp-servers"];
    let end = ["--workspace", REEF, "--output", "json", "--debug"];
    let args = [&start[..], words, &end].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
pub(crate) fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

fn no_grant() -> Value {
    json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}})
}

const NEW: [&str; 5] = ["create", "--name", "Tiller", "--integration", "Buoy"];

fn new_body() -> Value {
    json!({"name": "Tiller", "mcp_integration_id": BUOY, "workspace_id": REEF})
}

// Lists and what is shown.

/// A real tenant left totals out that the vendor documents.
#[test]
fn the_list_has_pages_from_zero_and_needs_no_total() {
    let world = world(2);
    let query = |number| page(number).query("tags", r#"{"env":"lab"}"#);
    let first = json!({"data": [listed(1, "Tiller", "tiller")]});
    world.expect(query("0"), 200, first);
    world.expect(query("1"), 200, json!({"data": []}));
    let shown = data(&run(&world, &["list", "--tag", "env=lab"]));
    assert_eq!(shown[0]["mcp_integration_slug"], "buoy");
    assert_eq!(shown[0]["url"], "https://mcp.gateway.example/reef/tiller");
    let two = [listed(1, "Tiller", "tiller"), listed(2, "Rudder", "rudder")];
    let answer = json!({"total": 3, "data": two});
    world.expect(page("0"), 200, answer);
    world.expect(page("1"), 200, json!({"total": 3, "data": []}));
    let error = failure(&run(&world, &["list"]), 1);
    assert!(error.contains("2 of 3"), "{error}");
    world.done();
}

#[test]
fn no_setting_of_the_integration_and_no_unknown_field_is_shown() {
    let world = world(2);
    let mut item = tiller();
    item["harbour"] = "s3cret-tide-4".into();
    item["mcp_integration_details"]["berth"] = json!({"deep": "s3cret-tide-5"});
    item["mcp_integration_details"]["url"] = "https://ada:s3cret-tide-6@tools.example/mcp".into();
    found(&world, &item);
    let get = run(&world, &["get", "tiller"]);
    let shown = data(&get);
    let details = &shown["mcp_integration_details"];
    assert_eq!(details["configurations"], "[redacted]");
    assert_eq!(details["berth"], "[redacted]");
    assert_eq!(details["transport"], "http");
    assert_eq!(shown["harbour"], "[redacted]");
    assert_eq!(shown["tags"], json!({"env": "lab"}));
    let mut in_list = listed(1, "Tiller", "tiller");
    in_list["mcp_integration_url"] = "https://tools.example/s/s3cret77tide9/mcp".into();
    list(&world, &[in_list]);
    let list = run(&world, &["list"]);
    data(&list);
    for run in [&get, &list] {
        assert!(!run.stdout_text().contains("s3cret"));
        assert!(!run.stderr_text().contains("s3cret"));
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

#[test]
fn every_command_needs_a_workspace() {
    let world = world(0);
    for words in [
        &["list"][..],
        &["get", "Tiller"],
        &NEW,
        &["update", "Tiller", "--name", "Helm"],
        &["delete", "Tiller"],
        &["export"],
        &["import", "--file", "-"],
        &["test", "Tiller"],
        &["list-capabilities", "Tiller"],
        &["set-capabilities", "Tiller", "--file", "-"],
        &["list-users", "Tiller"],
        &["set-users", "Tiller", "--file", "-"],
        &["list-connections", "Tiller"],
        &["disconnect", "Tiller", "--all-users"],
    ] {
        let args = [&["airs", "gateway", "mcp-servers"], words].concat();
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("--workspace"), "{error}");
    }
    world.done();
}

#[test]
fn two_servers_with_one_name_need_an_id() {
    let world = world(1);
    let two = [listed(1, "Tiller", "tiller"), listed(2, "Tiller", "other")];
    list(&world, &two);
    let error = failure(&run(&world, &["delete", "Tiller", "--force"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

/// The service may find an item by its ID wherever it is.
#[test]
fn a_server_of_another_workspace_is_refused() {
    let world = world(1);
    get(&world, &with(tiller(), "workspace_id", SHOAL.into()));
    let error = failure(&run(&world, &["delete", &uuid(1), "--force"]), 1);
    assert!(error.contains("another workspace"), "{error}");
    world.done();
}

/// A deletion by name has only what the list says.
#[test]
fn a_listed_server_of_another_workspace_is_never_touched() {
    let world = world(1);
    let foreign = with(listed(1, "Tiller", "tiller"), "workspace_id", SHOAL.into());
    world.expect(page("0"), 200, json!({"data": [foreign]}));
    failure(&run(&world, &["delete", "Tiller", "--force"]), 1);
    world.done();
}

// A new one.

#[test]
fn a_new_server_names_its_integration_and_its_workspace() {
    let world = world(2);
    integrations(&world, &[buoy()]);
    let dry = run(&world, &[&NEW[..], &["--dry-run"]].concat());
    assert_eq!(data(&dry)["mcp_integration_id"], BUOY);
    integrations(&world, &[buoy()]);
    let receipt = json!({"id": uuid(1), "slug": "tiller"});
    world.expect(post(new_body()), 200, receipt);
    get(&world, &tiller());
    let run = run(&world, &NEW);
    assert_eq!(data(&run)["slug"], "tiller");
    world.done();
}

/// Whoever may only use the workspace has no access to the integrations of the tenant.
#[test]
fn the_id_of_an_integration_needs_no_look_at_it() {
    let world = world(3);
    let words = ["create", "--name", "Tiller", "--integration", BUOY];
    let receipt = json!({"id": uuid(1), "slug": "tiller"});
    world.expect(post(new_body()), 200, receipt);
    get(&world, &tiller());
    data(&run(&world, &words));
    // The SDK signs in again and tries once more.
    let query = Expect::get(INTEGRATIONS).query("current_page", "0");
    let refused = query.query("page_size", "1000").times(2);
    world.expect(refused, 403, no_grant());
    let error = failure(&run(&world, &NEW), 1);
    assert!(error.contains("`--integration`"), "{error}");
    assert!(error.contains("ID works without"), "{error}");
    world.done();
}

/// The service has it in lower case, and the server is what was asked for.
#[test]
fn the_id_of_an_integration_can_be_typed_in_capital_letters() {
    const TYPED: &str = "1B000000-0000-4000-8000-00000000000A";
    let id = TYPED.to_ascii_lowercase();
    let file = json!({"name": "Tiller", "mcp_integration_id": TYPED}).to_string();
    for (words, stdin) in [
        (
            &["create", "--name", "Tiller", "--integration", TYPED][..],
            "",
        ),
        (&["create", "--file", "-"], &file),
    ] {
        let world = world(1);
        let body = with(new_body(), "mcp_integration_id", id.as_str().into());
        let receipt = json!({"id": uuid(1), "slug": "tiller"});
        world.expect(post(body), 200, receipt);
        get(
            &world,
            &with(tiller(), "mcp_integration_id", id.as_str().into()),
        );
        let run = run_with(&world, words, stdin);
        assert_eq!(data(&run)["mcp_integration_id"], id.as_str());
        world.done();
    }
}

/// The gateway has one code for a missing grant and for this.
#[test]
fn an_integration_that_is_not_enabled_in_the_workspace_is_named() {
    let world = world(1);
    let words = ["create", "--name", "Tiller", "--integration", BUOY];
    let answer = no_grant();
    world.expect(post(new_body()), 403, answer);
    let error = failure(&run(&world, &words), 1);
    let command = format!("`mcp-integrations set-workspaces {BUOY} --enable {REEF}`");
    for part in ["lacks a grant", "not enabled", &command] {
        assert!(error.contains(part), "{part}: {error}");
    }
    world.done();
}

// Changes.

/// Nobody knows whether a PUT keeps what is left out.
#[test]
fn a_change_sends_all_that_the_service_takes() {
    let world = world(1);
    found(&world, &tiller());
    put(
        &world,
        json!({"name": "Helm", "description": "Steers the ferry", "tags": {"env": "lab"}}),
    );
    get(&world, &with(tiller(), "name", "Helm".into()));
    let run = run(&world, &["update", "Tiller", "--name", "Helm"]);
    assert_eq!(data(&run)["name"], "Helm");
    world.done();
}

#[test]
fn a_file_takes_away_one_tag() {
    let world = world(1);
    found(&world, &tiller());
    put(
        &world,
        json!({"name": "Tiller", "description": "Steers the ferry", "tags": {"team": "deck"}}),
    );
    get(&world, &with(tiller(), "tags", json!({"team": "deck"})));
    let file = json!({"tags": {"env": null, "team": "deck"}}).to_string();
    let words = ["update", "Tiller", "--file", "-"];
    data(&run_with(&world, &words, &file));
    world.done();
}

#[test]
fn a_field_that_got_lost_is_an_error() {
    let world = world(1);
    found(&world, &tiller());
    let body = json!({"name": "Helm", "description": "Steers the ferry", "tags": {"env": "lab"}});
    put(&world, body);
    let mut after = with(tiller(), "name", "Helm".into());
    after["tags"] = Value::Null;
    get(&world, &after);
    let error = failure(&run(&world, &["update", "Tiller", "--name", "Helm"]), 1);
    assert!(error.contains("`tags`"), "{error}");
    world.done();
}

/// No request can have it, so the server could work from everywhere afterwards.
#[test]
fn a_limit_that_cannot_be_sent_stops_a_change() {
    let words = ["update", "Tiller", "--name", "Helm", "--dry-run"];
    for (addresses, is_limit) in [
        (json!(["192.0.2.0/24"]), true),
        (json!([]), false),
        (Value::Null, false),
    ] {
        let world = world(1);
        found(&world, &with(tiller(), "allowed_ips", addresses));
        let run = run(&world, &words);
        if is_limit {
            let error = failure(&run, 1);
            assert!(error.contains("allowed_ips"), "{error}");
        } else {
            data(&run);
        }
        world.done();
    }
}

#[test]
fn the_integration_of_a_server_cannot_change() {
    let world = world(1);
    found(&world, &tiller());
    let file = json!({"mcp_integration_id": uuid(7), "name": "Helm"}).to_string();
    let words = ["update", "Tiller", "--file", "-"];
    let error = failure(&run_with(&world, &words, &file), 1);
    assert!(error.contains("mcp_integration_id"), "{error}");
    world.done();
}

#[test]
fn a_deletion_says_who_may_miss_the_server() {
    let world = world(2);
    searched(&world);
    let dry = run(&world, &["delete", "Tiller", "--dry-run"]);
    for part in ["guardrails", "people", "nothing changed"] {
        assert!(dry.stderr_text().contains(part), "{}", dry.stderr_text());
    }
    searched(&world);
    let error = failure(&run(&world, &["delete", "Tiller"]), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();

    let world = self::world(2);
    searched(&world);
    world.expect(in_reef(Expect::delete(path(1))), 200, json!({}));
    let run = run(&world, &["delete", "Tiller", "--force"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

// Files.

/// What the service shows of the integration and the workspace.
const OF_OTHERS: [&str; 8] = [
    "url",
    "auth_type",
    "mcp_integration_slug",
    "mcp_integration_url",
    "mcp_integration_details",
    "workspace_id",
    "workspace_name",
    "workspace_slug",
];

#[test]
fn an_export_comes_back_unchanged_and_without_the_integration() {
    let world = world(3);
    let mut whole = listed(1, "Tiller", "tiller");
    whole["mcp_integration_details"] = tiller()["mcp_integration_details"].take();
    found(&world, &whole);
    let file = data(&run(&world, &["export"]));
    assert_eq!(file[0]["mcp_integration_id"], BUOY);
    for field in OF_OTHERS {
        assert!(file[0].get(field).is_none(), "{field}: {file}");
    }
    found(&world, &whole);
    let words = ["import", "--file", "-"];
    let same = data(&run_with(&world, &words, &file.to_string()));
    assert_eq!(same[0]["result"], "unchanged");
    // In another place, the same file makes a new one, without a look at the integration.
    list(&world, &[]);
    let body = json!({
        "name": "Tiller", "slug": "tiller", "description": "Steers the ferry", "tags": {"env": "lab"},
        "mcp_integration_id": BUOY, "workspace_id": REEF,
    });
    world.expect(post(body), 200, json!({"id": uuid(1), "slug": "tiller"}));
    get(&world, &tiller());
    let new = data(&run_with(&world, &words, &file.to_string()));
    assert_eq!(new[0]["result"], "created");
    world.done();
}

// The test of a server.

fn tested(world: &World, status: u16, answer: Value) -> Run {
    found(world, &tiller());
    integration(world, &json!({}));
    let test = in_reef(Expect::post(format!("{}/test", path(1))));
    world.expect(test, status, answer);
    run(world, &["test", "Tiller"])
}

fn passed() -> Value {
    json!({
        "success": true, "status_code": 200, "response_time_ms": 41, "url": "https://tools.example/mcp",
        "server_name": "buoy-tools", "error": null,
    })
}

#[test]
fn a_test_passes_only_if_the_answer_says_so() {
    let world = world(1);
    let report = data(&tested(&world, 200, passed()));
    assert_eq!(report["response_time_ms"], 41);
    world.done();
    for answer in [
        json!({}),
        with(passed(), "success", false.into()),
        with(passed(), "error", "no route".into()),
        with(passed(), "status_code", 401.into()),
    ] {
        let world = self::world(1);
        let run = tested(&world, 200, answer.clone());
        assert_eq!(run.code(), Some(1), "{answer}: {}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(report["error"], answer["error"]);
        assert!(run.stderr_text().contains("Tiller"));
        world.done();
    }
}

/// The server can send back what the gateway signed in with.
#[test]
fn a_failed_test_shows_no_secret() {
    let world = world(1);
    let mut answer = with(passed(), "success", false.into());
    answer["error"] = "no \u{1b}[2J access with s3cret-tide-2 or tide8key9for0ferry".into();
    answer["url"] = "https://ada:s3cret-tide-9@tools.example/mcp".into();
    let run = tested(&world, 200, answer);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cret"), "{text}");
        assert!(!text.contains("tide8key"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// A header has more than the secret, and the server can send back only that.
#[test]
fn a_part_of_a_header_is_a_secret_too() {
    let bearer = json!({"Authorization": "Bearer s3cret-tide-2"});
    // ada:s3cret-tide-2
    let basic = json!({"Authorization": "Basic YWRhOnMzY3JldC10aWRlLTI="});
    for configurations in [
        json!({ "headers": bearer }),
        json!({ "custom_headers": bearer }),
        json!({ "headers": basic }),
        json!({ "custom_headers": basic }),
    ] {
        let world = world(1);
        let mut item = tiller();
        item["mcp_integration_details"]["configurations"] = configurations.clone();
        found(&world, &item);
        integration(&world, &json!({}));
        let mut answer = with(passed(), "success", false.into());
        answer["error"] = "token s3cret-tide-2 was refused".into();
        let test = in_reef(Expect::post(format!("{}/test", path(1))));
        world.expect(test, 200, answer);
        let run = run(&world, &["test", "Tiller"]);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(
            report["error"], "token [redacted] was refused",
            "{configurations}"
        );
        assert!(!run.stderr_text().contains("s3cret"));
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

#[test]
fn a_test_without_an_answer_says_what_may_have_happened() {
    let world = world(1);
    let error = failure(&tested(&world, 500, json!({})), 1);
    assert!(error.contains("may have contacted"), "{error}");
    world.done();
}

/// Runs `test`, whose answer has `text` as the error, and returns what the report shows of that.
fn error_shown(world: &World, text: &str) -> Value {
    let mut answer = with(passed(), "success", false.into());
    answer["error"] = text.into();
    let test = in_reef(Expect::post(format!("{}/test", path(1))));
    world.expect(test, 200, answer);
    let run = run(world, &["test", "Tiller"]);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    serde_json::from_slice::<Value>(run.stdout()).unwrap_or_default()["error"].take()
}

/// What the server says of its integration can be a mask or nothing, and the integration has the secret in the clear.
#[test]
fn the_secrets_of_the_integration_are_hidden_whatever_the_server_has_of_it() {
    let known = json!({"headers": {"Authorization": "Bearer s3cret-tide-2"}});
    for configurations in [
        json!({"custom_headers": {"Authorization": "Bearer ****"}}),
        json!({"headers": {"Authorization": ""}}),
        json!({}),
        Value::Null,
        // One of two.
        json!({"headers": {"X-Tide": "s3cret-tide-1"}}),
    ] {
        for has_id in [true, false] {
            let world = world(1);
            let mut item = tiller();
            item["mcp_integration_details"]["configurations"] = configurations.clone();
            if !has_id {
                item.as_object_mut().unwrap().remove("mcp_integration_id");
            }
            found(&world, &item);
            integration(&world, &known);
            let shown = error_shown(&world, "token s3cret-tide-2 was refused");
            assert_eq!(shown, "token [redacted] was refused", "{configurations}");
            assert!(!traced(&world).contains("s3cret"));
            world.done();
        }
    }
}

/// Whoever may use a server need not have access to its integration.
#[test]
fn a_test_works_without_access_to_the_integration() {
    // The SDK signs in again after each refusal.
    for (status, sign_ins, times) in [(401, 3, 2), (403, 3, 2), (404, 1, 1)] {
        let world = world(sign_ins);
        found(&world, &tiller());
        let look = Expect::get(format!("{INTEGRATIONS}/{BUOY}"));
        world.expect(look.times(times), status, no_grant());
        let test = in_reef(Expect::post(format!("{}/test", path(1))));
        world.expect(test, 200, passed());
        assert_eq!(data(&run(&world, &["test", "Tiller"]))["success"], true);
        world.done();
    }
}

/// The SDK does not take these nulls, and the service has sent the secret.
#[test]
fn a_null_in_the_integration_does_not_show_its_secret() {
    for configurations in [
        json!({"custom_headers": null, "headers": {"Authorization": "Bearer s3cret-tide-9"}}),
        json!({
            "passthrough_header": null,
            "oauth_client_credentials": {"client_id": "a", "client_secret": "s3cret-tide-9"},
        }),
    ] {
        let world = world(1);
        searched(&world);
        looked_at_alone(&world);
        // It is read once more then.
        integration(&world, &configurations);
        integration(&world, &configurations);
        let shown = error_shown(&world, "token s3cret-tide-9 was refused");
        assert_eq!(shown, "token [redacted] was refused");
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

/// Then nobody knows what to hide, although the caller may have access. The server outside gets no request.
#[test]
fn an_integration_that_cannot_be_read_stops_what_would_show_its_secrets() {
    let odd = json!({"id": BUOY, "configurations": 7});
    for (status, answer, times) in [(503, json!({}), 3), (400, json!({}), 1), (200, odd, 2)] {
        for words in [
            &["test", "Tiller"][..],
            &["list-capabilities", "Tiller"],
            &["set-capabilities", "Tiller", "--file", "-", "--force"],
        ] {
            let world = world(1);
            searched(&world);
            looked_at_alone(&world);
            let look = Expect::get(format!("{INTEGRATIONS}/{BUOY}"));
            world.expect(look.times(times), status, answer.clone());
            let file = r#"[{"type": "tool", "name": "ring-bell", "enabled": false}]"#;
            let run = run_with(&world, words, file);
            let error = failure(&run, 1);
            assert!(error.contains("cannot hide its secrets"), "{error}");
            world.done();
        }
    }
}

/// The gateway has little to say of a server that it did not reach. One request is all that the server gets.
#[test]
fn a_test_with_nulls_in_its_answer_shows_its_report() {
    for name in ["server_name", "success"] {
        let world = world(1);
        let answer = json!({
            "success": false, "status_code": null, "response_time_ms": null, "url": null, "server_name": "buoy-tools",
            "error": "connection refused by s3cret-tide-2",
        });
        let run = tested(&world, 200, with(answer, name, Value::Null));
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let report: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(report["error"], "connection refused by [redacted]");
        assert!(run.stderr_text().contains("does not say that the test"));
        world.done();
    }
}

/// It could be anything, also a secret.
#[test]
fn a_test_with_an_answer_that_is_no_report_shows_nothing_of_it() {
    for answer in [json!("s3cret8key9"), json!(["s3cret8key9"])] {
        let world = world(1);
        let run = tested(&world, 200, answer);
        let error = failure(&run, 1);
        assert!(error.contains("may have contacted"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
        world.done();
    }
}
