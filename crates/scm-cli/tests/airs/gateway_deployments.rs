//! `scm airs gateway deployments`: gateways that a customer runs, for the whole tenant.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use scm_cli_test_harness::{Expect, Reply, Run, Runner};
use serde_json::{Value, json};

use super::{SCM, World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/deployments";
const SERVICE: &str = "/airs/workspace/v1/workspaces";
const GATEWAY: &str = "/ai_gw/v2/workspaces";

const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000b";
const MOLE: &str = "5e000000-0000-4000-8000-00000000000c";
const LAB_SLUG: &str = "ws-lab-1";
const QUAY_SLUG: &str = "ws-quay-2";
const MOLE_SLUG: &str = "ws-mole-3";
/// Name, UUID and slug of every workspace that the gateway lists.
const KNOWN: [(&str, &str, &str); 3] = [
    ("lab", LAB, LAB_SLUG),
    ("quay", QUAY, QUAY_SLUG),
    ("mole", MOLE, MOLE_SLUG),
];

/// What the service makes. All of them have `s3cret` in them, which nothing may show.
const AUTH: &str = "s3cret-client-auth-of-the-pier";
const PASSWORD: &str = "s3cret-password-of-the-pier";
/// Those that a deployment has had before.
const OLD_AUTH: &str = "s3cret-old-auth-of-the-pier";
const OLD_PASSWORD: &str = "s3cret-old-password-of-the-pier";

/// What a change says before it is sent.
const UNPROVEN: &str = "It is not proven that the service keeps what a change leaves out";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn one(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// As the list has it.
fn listed() -> Value {
    json!({
        "id": uuid(1), "name": "pier", "slug": "pier-7", "type": "production", "status": "active",
        "is_default": 0, "connection_status": "healthy", "created_by": uuid(900),
        "created_at": "2026-12-01T10:00:00.000Z", "last_updated_at": "2026-12-02T10:00:00.000Z",
        "last_synced_at": null, "last_resynced_at": null, "tags": {"dock": "north"}, "object": "deployment",
    })
}

/// As `get` has it, with the secrets that the vendor's documents have there.
fn deployment() -> Value {
    let mut item = listed();
    item["auth_settings"] = json!({
        "gateway_base_url": "https://edge.pier.example", "mcp_gateway_base_url": "https://mcp.pier.example/v1",
        "private_link_endpoint": "https://link.pier.example", "use_private_link_proxy": 0,
        "is_dataservice_hosted": 1, "is_playground_proxy_allowed": 0, "disable_portkey_gateway": 0,
        "workspaces_allowed": [LAB_SLUG, QUAY_SLUG], "jwt_subs_allowed": ["crane", "winch"],
        "jwt_sub_workspace_mapping": {"crane": LAB_SLUG}, "allow_all_workspaces": 0,
    });
    item["deployment_config"] = json!({"region": "harbour", "replicas": 2});
    item["workspaces"] =
        json!([{"id": LAB, "slug": "ws-lab-1"}, {"id": QUAY, "slug": "ws-quay-2"}]);
    item["credentials"] = json!({"username": "pier-user", "password": OLD_PASSWORD});
    item["client_auth"] = OLD_AUTH.into();
    item
}

/// What a change sends of [`deployment`], if nothing changes: all that the service takes, and no order.
fn sent() -> Value {
    json!({
        "name": "pier", "type": "production", "status": "active", "is_default": false, "tags": {"dock": "north"},
        "deployment_config": {"region": "harbour", "replicas": 2},
        "auth_settings": {
            "gateway_base_url": "https://edge.pier.example", "mcp_gateway_base_url": "https://mcp.pier.example/v1",
            "is_dataservice_hosted": 1, "is_playground_proxy_allowed": 0, "workspaces_allowed": [LAB_SLUG, QUAY_SLUG],
            "jwt_subs_allowed": ["crane", "winch"], "jwt_sub_workspace_mapping": {"crane": LAB_SLUG},
            "allow_all_workspaces": false,
        },
    })
}

/// The answer to `create`, and what is needed to use the deployment.
fn made() -> Value {
    json!({
        "id": uuid(1), "organisation_id": uuid(900), "client_auth": AUTH,
        "credentials": {"username": "pier-user", "password": PASSWORD}, "object": "deployment",
    })
}

fn in_file() -> Value {
    json!({
        "id": uuid(1), "client_auth": AUTH, "credentials": {"username": "pier-user", "password": PASSWORD},
    })
}

fn with(mut item: Value, pointer: &str, value: Value) -> Value {
    let (parent, field) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(parent) = item.pointer_mut(parent) {
        parent[field] = value;
    }
    item
}

fn without(mut item: Value, pointer: &str) -> Value {
    let (parent, field) = pointer.rsplit_once('/').unwrap_or_default();
    if let Some(Value::Object(fields)) = item.pointer_mut(parent) {
        fields.remove(field);
    }
    item
}

/// Only these hosts: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps", "sase"], sign_ins))
}

fn list(world: &World, items: &[Value]) {
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(Expect::get(PATH), 200, answer);
}

fn get(world: &World, item: &Value) {
    world.expect(Expect::get(one(1)), 200, item.clone());
}

/// The list and the deployment, as a command that takes the name reads them.
fn found(world: &World, item: &Value) {
    let mut short = listed();
    for (name, value) in short.as_object_mut().into_iter().flatten() {
        *value = item[name].clone();
    }
    list(world, &[short]);
    get(world, item);
}

/// The same for one that the types of the SDK may not take: then it is asked for once more.
fn get_any(world: &World, item: &Value) {
    let settings = &item["auth_settings"];
    let mapping = settings["jwt_sub_workspace_mapping"].as_object();
    let has_settings = item.get("auth_settings").is_some();
    let is_odd = has_settings && !settings["workspaces_allowed"].is_array()
        || has_settings && !settings["allow_all_workspaces"].is_number()
        || mapping.is_some_and(|all| all.values().any(|slug| !slug.is_string()))
        || ["jwt_subs_allowed", "jwt_sub_workspace_mapping"]
            .iter()
            .any(|name| settings.get(name).is_some_and(Value::is_null))
        || item["workspaces"]
            .as_array()
            .is_some_and(|all| all.iter().any(|one| !one["slug"].is_string()));
    for _ in 0..if is_odd { 2 } else { 1 } {
        get(world, item);
    }
}

fn found_any(world: &World, item: &Value) {
    list(world, &[listed()]);
    get_any(world, item);
}

/// What a change of nothing but the name sends.
fn sent_as_mole() -> Value {
    with(sent(), "/name", "mole".into())
}

/// What an action that sends the deployment again reads: the same, and the deployment once more right before.
fn found_to_send(world: &World, item: &Value) {
    found(world, item);
    get(world, item);
}

fn put(world: &World, body: Value) {
    let answer = json!({"success": true, "data": {}});
    world.expect(Expect::put(one(1)).json(body), 200, answer);
}

/// Both services are asked for a workspace, and the gateway has the slugs.
fn looked_up(world: &World, typed: &str) {
    let named = Expect::get(SERVICE)
        .query("exact_name", typed)
        .query("limit", "100")
        .query("offset", "0");
    let answer = json!({"workspaces": [], "total_count": 0, "limit": 100, "offset": 0});
    world.expect(named, 200, answer);
    gateway_lists(world);
}

/// What the gateway knows. It is asked once for all UUIDs.
fn gateway_lists(world: &World) {
    let items = KNOWN.map(|(name, id, slug)| {
        json!({
            "id": id, "slug": slug, "name": name, "icon": null, "description": null,
            "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
            "is_default": 0, "status": "active", "scope_name": "dock", "object": "workspace",
        })
    });
    let answer = json!({"object": "list", "total": 3, "has_more": false, "data": items});
    world.expect(Expect::get(GATEWAY), 200, answer);
}

/// Runs `scm airs gateway deployments <words>`, with a trace, which must not have a secret either.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let args = [
        "airs",
        "gateway",
        "deployments",
        "--debug",
        "--output",
        "json",
    ];
    let args = [&args, words].concat();
    let run = done(world.runner(&args).stdin(stdin).run());
    let texts = [
        run.stdout_text().into_owned(),
        run.stderr_text().into_owned(),
        // A command line that is not right leaves none.
        if run.code() == Some(2) {
            String::new()
        } else {
            traced(world)
        },
    ];
    for text in texts {
        assert!(!text.contains("s3cret"), "{text}");
    }
    run
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn import(world: &World, file: &Value) -> Run {
    run_with(world, &["import", "--file", "-"], &file.to_string())
}

fn typed(world: &World, name: &str) -> String {
    let path = world.sandbox.home().join(name);
    path.to_string_lossy().into_owned()
}

#[track_caller]
fn saved(path: &str) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"));
    assert!(text.ends_with("}\n"), "it is no whole text");
    let mode = fs::metadata(path).map(|data| data.permissions().mode());
    assert_eq!(mode.unwrap_or_default() & 0o777, 0o600);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn works(run: &Run) {
    assert_eq!(
        run.code(),
        Some(0),
        "{}{}",
        run.stdout_text(),
        run.stderr_text()
    );
}

/// The report of an import that failed, and what was said about it.
#[track_caller]
fn refused(run: &Run) -> String {
    assert_eq!(
        run.code(),
        Some(1),
        "{}{}",
        run.stdout_text(),
        run.stderr_text()
    );
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

#[track_caller]
fn says(text: &str, words: &[&str]) {
    for word in words {
        assert!(text.contains(word), "`{word}` is not in: {text}");
    }
}

fn create_words(path: &str) -> [&str; 7] {
    [
        "create",
        "--name",
        "pier",
        "--type",
        "production",
        "--secret-output",
        path,
    ]
}

fn new_body(world: &World) -> Value {
    json!({"name": "pier", "type": "production", "organisation_id": world.tenant.tsg_id})
}

/// What the service has after a `create` with nothing but a name and a type.
fn new_deployment() -> Value {
    let item = without(deployment(), "/tags");
    let item = with(item, "/deployment_config", Value::Null);
    let item = with(item, "/credentials/password", PASSWORD.into());
    with(item, "/client_auth", AUTH.into())
}

// List and get.

/// The vendor documents a total. Other lists of the gateway came without it.
#[test]
fn a_list_is_shown_with_and_without_a_total() {
    let item = with(listed(), "/client_auth", OLD_AUTH.into());
    let item = with(
        item,
        "/credentials",
        json!({"username": "pier-user", "password": OLD_PASSWORD}),
    );
    for (answer, times) in [
        (json!({"object": "list", "total": 1, "data": [item]}), 1),
        (json!({"object": "list", "data": [item]}), 2),
        // The SDK insists on fields that an item need not have.
        (
            json!({"total": 1, "data": [without(item.clone(), "/created_by")]}),
            2,
        ),
    ] {
        let world = world(1);
        for _ in 0..times {
            world.expect(Expect::get(PATH), 200, answer.clone());
        }
        let shown = data(&run(&world, &["list"]));
        assert_eq!(shown[0]["name"], "pier");
        assert_eq!(shown[0]["is_default"], false);
        assert_eq!(shown[0]["client_auth"], "[redacted]");
        assert_eq!(shown[0]["credentials"]["password"], "[redacted]");
        assert_eq!(shown[0]["credentials"]["username"], "pier-user");
        world.done();
    }
}

#[test]
fn a_list_that_is_cut_is_an_error() {
    for (answer, times, words) in [
        (
            json!({"object": "list", "total": 7, "data": [listed()]}),
            1,
            &["1", "7"][..],
        ),
        (
            json!({"object": "list", "total": 0, "data": [listed()]}),
            1,
            &["1", "0"],
        ),
        (
            json!({"object": "list", "has_more": true, "data": [listed()]}),
            2,
            &["more"],
        ),
        (json!({"object": "list"}), 2, &[]),
    ] {
        let world = world(1);
        for _ in 0..times {
            world.expect(Expect::get(PATH), 200, answer.clone());
        }
        says(&failure(&run(&world, &["list"]), 1), words);
        world.done();
    }
}

/// The service has numbers there and takes booleans.
#[test]
fn a_deployment_is_shown_with_booleans_and_without_its_secrets() {
    let item = with(deployment(), "/is_default", 1.into());
    let item = with(item, "/auth_settings/allow_all_workspaces", 1.into());
    let world = world(1);
    for word in ["pier", "pier-7"] {
        found(&world, &item);
        let shown = data(&run(&world, &["get", word]));
        assert_eq!(shown["is_default"], true);
        assert_eq!(shown["auth_settings"]["allow_all_workspaces"], true);
        assert_eq!(shown["auth_settings"]["is_dataservice_hosted"], 1);
        assert_eq!(shown["client_auth"], "[redacted]");
        assert_eq!(shown["credentials"]["password"], "[redacted]");
        assert_eq!(shown["credentials"]["username"], "pier-user");
        if word == "pier" {
            world.fixture.expect_token(&world.tenant);
        }
    }
    world.done();
}

/// Real tenants have more than the documents say, once with a secret in the clear.
#[test]
fn what_nobody_knows_is_hidden() {
    let item = with(deployment(), "/sync", json!({"how": "s3cret-elsewhere"}));
    let item = with(item, "/auth_settings/relay", json!(["s3cret-relay"]));
    let item = with(item, "/credentials/realm", "s3cret-realm".into());
    let item = with(
        item,
        "/deployment_config/seed",
        "s3cret-0123456789-abcdef".into(),
    );
    let item = with(
        item,
        "/deployment_config/cache",
        "redis://u:s3cret-pw@cache.example:1/0?x=s3cret-x".into(),
    );
    let item = with(
        item,
        "/auth_settings/gateway_base_url",
        "https://u:s3cret-pw@edge.example/?k=s3cret-k".into(),
    );
    let item = with(
        item,
        "/workspaces",
        json!([{"id": LAB, "slug": LAB_SLUG, "extra": "s3cret-extra", "key": "s3cret-key"}]),
    );
    let world = world(2);
    found(&world, &item);
    let shown = data(&run(&world, &["get", "pier"]));
    assert_eq!(shown["workspaces"][0]["extra"], "[redacted]");
    assert_eq!(shown["workspaces"][0]["slug"], LAB_SLUG);
    assert_eq!(shown["sync"], "[redacted]");
    assert_eq!(shown["auth_settings"]["relay"], "[redacted]");
    assert_eq!(shown["credentials"]["realm"], "[redacted]");
    assert_eq!(shown["deployment_config"]["seed"], "[redacted]");
    assert_eq!(shown["deployment_config"]["region"], "harbour");
    found(&world, &item);
    let exported = data(&run(&world, &["export", "pier"]));
    assert_eq!(exported.get("sync"), None);
    assert_eq!(exported["auth_settings"].get("relay"), None);
    world.done();
}

/// Nobody can look into it.
#[test]
fn a_configuration_that_is_a_text_is_hidden() {
    for text in ["s3cret-0123456789-abcdef", r#"{"password":"s3cret-qq"}"#] {
        let item = with(deployment(), "/deployment_config", text.into());
        for command in ["get", "export"] {
            let world = world(1);
            list(&world, &[listed()]);
            for _ in 0..2 {
                get(&world, &item);
            }
            let shown = data(&run(&world, &[command, "pier"]));
            assert_eq!(shown["deployment_config"], "[redacted]");
            world.done();
        }
    }
}

/// The SDK insists on settings that a deployment need not show.
#[test]
fn a_deployment_with_less_than_the_documents_say_can_be_read_and_changed() {
    let item = without(deployment(), "/auth_settings/allow_all_workspaces");
    let item = without(item, "/auth_settings/disable_portkey_gateway");
    let item = without(item, "/deployment_config");
    let after = with(item.clone(), "/type", "non_production".into());
    let world = world(1);
    list(&world, &[listed()]);
    for _ in 0..2 {
        get(&world, &item);
    }
    let body = without(sent(), "/auth_settings/allow_all_workspaces");
    let body = without(body, "/deployment_config");
    put(&world, with(body, "/type", "non_production".into()));
    for _ in 0..2 {
        get(&world, &after);
    }
    let run = run(&world, &["update", "pier", "--type", "non_production"]);
    assert_eq!(data(&run)["type"], "non_production");
    world.done();
}

#[test]
fn two_deployments_with_one_name_are_told_apart_by_their_id() {
    let world = world(1);
    let old = with(listed(), "/id", uuid(2).into());
    list(&world, &[listed(), with(old, "/status", "archived".into())]);
    let error = failure(&run(&world, &["delete", "pier", "--force"]), 1);
    says(&error, &[&uuid(1), &uuid(2)]);
    world.done();
}

// Create.

#[test]
fn both_secrets_of_a_new_deployment_are_only_in_the_file() {
    let world = world(1);
    let path = typed(&world, "made");
    world.expect(Expect::post(PATH).json(new_body(&world)), 200, made());
    get(&world, &new_deployment());
    let run = run(&world, &create_words(&path));
    let shown = data(&run);
    assert_eq!(shown["id"], uuid(1));
    assert_eq!(shown["client_auth"], "[redacted]");
    assert_eq!(shown["credentials"]["password"], "[redacted]");
    let messages = run.stderr_text();
    says(
        &messages,
        &[
            "`client_auth`",
            "`credentials.password`",
            &path,
            "created the deployment pier",
        ],
    );
    assert!(!messages.contains("made `"), "{messages}");
    assert_eq!(saved(&path), in_file());
    world.done();
}

/// The SDK's own call would fail on this answer, and the secrets would be lost.
#[test]
fn an_answer_with_the_secrets_and_little_else_is_enough() {
    let world = world(1);
    let path = typed(&world, "made");
    let answer = json!({"id": uuid(1), "client_auth": AUTH, "credentials": {"password": PASSWORD}});
    world.expect(Expect::post(PATH).any_body(), 200, answer);
    get(&world, &new_deployment());
    works(&run(&world, &create_words(&path)));
    let file = saved(&path);
    assert_eq!(file["client_auth"], AUTH);
    assert_eq!(file["credentials"], json!({"password": PASSWORD}));
    world.done();
}

#[test]
fn a_new_deployment_takes_its_settings_from_flags_and_a_file() {
    let world = world(3);
    let path = typed(&world, "made");
    let settings = json!({
        "gateway_base_url": "https://edge.pier.example", "mcp_gateway_base_url": "https://mcp.pier.example/v1",
        "workspaces_allowed": [LAB, MOLE],
    });
    let mut body = new_body(&world);
    body["slug"] = "pier-7".into();
    body["is_default"] = true.into();
    body["auth_settings"] = with(
        json!({"auth_settings": settings}),
        "/auth_settings/workspaces_allowed",
        json!([LAB_SLUG, MOLE_SLUG]),
    )["auth_settings"]
        .take();
    gateway_lists(&world);
    looked_up(&world, "ws-mole-3");
    let words = [
        "create",
        "--name",
        "pier",
        "--type",
        "production",
        "--slug",
        "pier-7",
        "--is-default",
        "true",
        "--gateway-base-url",
        "https://edge.pier.example",
        "--mcp-gateway-base-url",
        "https://mcp.pier.example/v1",
        "--allowed-workspace",
        LAB,
        "--allowed-workspace",
        "ws-mole-3",
        // The same once more.
        "--allowed-workspace",
        MOLE,
        "--dry-run",
    ];
    let run_ = run(&world, &words);
    works(&run_);
    assert_eq!(data(&run_), body);

    // What only an answer has is left out.
    let mut file = with(deployment(), "/auth_settings", settings);
    for secret in ["/client_auth", "/credentials"] {
        file = without(file, secret);
    }
    file["tags"] = json!({"dock": "south"});
    file["is_default"] = true.into();
    file["auth_settings"]["allow_all_workspaces"] = false.into();
    file["auth_settings"]["jwt_subs_allowed"] = Value::Null;
    body["tags"] = json!({"dock": "south"});
    body["deployment_config"] = json!({"region": "harbour", "replicas": 2});
    gateway_lists(&world);
    world.expect(Expect::post(PATH).json(body), 200, made());
    let mut there = with(new_deployment(), "/tags", json!({"dock": "south"}));
    there["is_default"] = 1.into();
    there["deployment_config"] = json!({"region": "harbour", "replicas": 2});
    there["auth_settings"]["workspaces_allowed"] = json!([MOLE_SLUG, LAB_SLUG]);
    let there = without(there, "/workspaces");
    get(&world, &there);
    let words = ["create", "--file", "-", "--secret-output", &path];
    works(&run_with(&world, &words, &file.to_string()));
    assert_eq!(saved(&path), in_file());
    world.done();
}

/// Nothing is made if there is no place for the secrets.
#[test]
fn a_file_that_cannot_take_the_secrets_stops_everything() {
    let world = world(1);
    let there = typed(&world, "there");
    fs::write(&there, "mine").unwrap_or_else(|error| panic!("{error}"));
    let nowhere = typed(&world, "missing/made");
    for path in [&there, &nowhere] {
        says(
            &failure(&run(&world, &create_words(path)), 1),
            &["--secret-output"],
        );
        found(&world, &deployment());
        let words = [
            "rotate-credentials",
            "pier",
            "--force",
            "--secret-output",
            path,
        ];
        says(&failure(&run(&world, &words), 1), &["--secret-output"]);
        world.fixture.expect_token(&world.tenant);
    }
    assert_eq!(fs::read_to_string(&there).unwrap_or_default(), "mine");
    // The last sign-in is for this one, whose file is not even asked for.
    list(&world, &[]);
    failure(&run(&world, &["rotate-credentials", "pier", "--force"]), 2);
    data(&run(&world, &["list"]));
    world.done();
}

/// The vendor's documents promise the password only to a tenant with registry credentials.
#[test]
fn a_password_that_does_not_come_is_no_failure() {
    let nested = json!({"success": true, "data": {"client_auth": AUTH}});
    for (action, answer) in [
        ("create", without(made(), "/credentials")),
        (
            "create",
            with(made(), "/credentials/password", "********".into()),
        ),
        ("rotate-credentials", nested),
    ] {
        let has_user = answer["credentials"].is_object();
        let is_new = action == "create";
        let world = world(if is_new { 1 } else { 2 });
        let path = typed(&world, "made");
        let run = if is_new {
            world.expect(Expect::post(PATH).any_body(), 200, answer);
            get(&world, &new_deployment());
            run(&world, &create_words(&path))
        } else {
            found_to_send(&world, &deployment());
            world.expect(Expect::put(one(1)).any_body(), 200, answer);
            get(&world, &new_credentials(deployment()));
            let words = [action, "pier", "--force", "--secret-output", &path];
            run(&world, &words)
        };
        works(&run);
        let messages = run.stderr_text();
        says(
            &messages,
            &[
                "the secret `client_auth`",
                "did not send `credentials.password`",
                "registry credentials",
            ],
        );
        assert!(!messages.contains("another `client_auth`"), "{messages}");
        let file = json!({"id": uuid(1), "client_auth": AUTH});
        let file = if has_user {
            with(file, "/credentials", json!({"username": "pier-user"}))
        } else {
            file
        };
        assert_eq!(saved(&path), file, "{action}");
        world.done();
    }
}

/// Only a part of it is masked, and nobody can sign in with that either.
#[test]
fn a_secret_that_is_masked_in_part_does_not_count() {
    let nested = |answer: Value| json!({"success": true, "data": answer});
    let no_password = with(made(), "/credentials/password", "ab****yz".into());
    let no_auth = with(made(), "/client_auth", "sk-****1234".into());
    let both = with(no_auth.clone(), "/data", made());
    let without_password = without(in_file(), "/credentials/password");
    for (answer, file, missing) in [
        (&no_password, &without_password, Some("password")),
        (
            &nested(no_password.clone()),
            &without_password,
            Some("password"),
        ),
        (&no_auth, &without(in_file(), "/client_auth"), None),
        // The real one next to it counts.
        (&both, &in_file(), Some("")),
    ] {
        for action in ["create", "rotate-credentials"] {
            let is_new = action == "create";
            let world = world(if is_new { 1 } else { 2 });
            let path = typed(&world, "made");
            let run = if is_new {
                world.expect(Expect::post(PATH).any_body(), 200, answer.clone());
                if missing.is_some() {
                    get(&world, &new_deployment());
                }
                run(&world, &create_words(&path))
            } else {
                found_to_send(&world, &deployment());
                world.expect(Expect::put(one(1)).any_body(), 200, answer.clone());
                if missing.is_some() {
                    get(&world, &new_credentials(deployment()));
                }
                let words = [action, "pier", "--force", "--secret-output", &path];
                run(&world, &words)
            };
            let said = run.stderr_text();
            match missing {
                None => says(
                    &failure(&run, 1),
                    &["did not send `client_auth`", &path, "`rotate-credentials`"],
                ),
                Some("") => works(&run),
                Some(_) => {
                    works(&run);
                    says(&said, &["did not send `credentials.password`", "masked"]);
                }
            }
            assert!(
                !said.contains("ab****yz") && !said.contains("sk-****"),
                "{said}"
            );
            assert_eq!(&saved(&path), file, "{action}");
            world.done();
        }
    }
}

/// The admin plane wraps other answers in `data`, and the password comes only here.
#[test]
fn the_secrets_of_a_new_deployment_can_be_in_data() {
    let world = world(1);
    let path = typed(&world, "made");
    let answer = json!({"success": true, "data": made()});
    world.expect(Expect::post(PATH).any_body(), 200, answer);
    get(&world, &new_deployment());
    let run = run(&world, &create_words(&path));
    assert_eq!(data(&run)["id"], uuid(1));
    says(&run.stderr_text(), &["`credentials.password`", &path]);
    assert_eq!(saved(&path), in_file());
    world.done();
}

#[test]
fn a_password_without_the_client_auth_is_saved_and_fails() {
    for action in ["create", "rotate-credentials"] {
        let answer = without(made(), "/client_auth");
        let world = world(if action == "create" { 1 } else { 2 });
        let path = typed(&world, "made");
        let run = if action == "create" {
            world.expect(Expect::post(PATH).any_body(), 200, answer);
            run(&world, &create_words(&path))
        } else {
            found_to_send(&world, &deployment());
            world.expect(Expect::put(one(1)).any_body(), 200, answer);
            let words = [action, "pier", "--force", "--secret-output", &path];
            run(&world, &words)
        };
        says(
            &failure(&run, 1),
            &["did not send `client_auth`", &path, "`rotate-credentials`"],
        );
        assert_eq!(saved(&path), without(in_file(), "/client_auth"), "{action}");
        world.done();
    }
}

#[test]
fn secrets_that_are_lost_are_not_kept_quiet() {
    for (answer, why) in [
        (
            Reply::json(200, json!({"id": uuid(1)})),
            "did not send `client_auth`",
        ),
        (Reply::json(200, json!([])), "did not send"),
        (
            Reply::json(200, json!({})).body("no JSON"),
            "may already have acted",
        ),
        (Reply::json(502, json!({})), "may already have acted"),
    ] {
        let world = world(3);
        let path = typed(&world, "made");
        let bearer = &world.tenant.access_token;
        world
            .fixture
            .expect(Expect::post(PATH).any_body().bearer(bearer), answer.clone());
        let error = failure(&run(&world, &create_words(&path)), 1);
        says(&error, &[why, "lost", "`list`", "`rotate-credentials`"]);
        assert!(!Path::new(&path).exists());

        found_to_send(&world, &deployment());
        world
            .fixture
            .expect(Expect::put(one(1)).any_body().bearer(bearer), answer);
        let words = [
            "rotate-credentials",
            "pier",
            "--force",
            "--secret-output",
            &path,
        ];
        let error = failure(&run(&world, &words), 1);
        says(
            &error,
            &[
                why,
                "lost",
                "the old credentials may no longer work",
                "`rotate-credentials`",
            ],
        );
        assert!(!Path::new(&path).exists());
        world.done();
    }
}

/// The disk can be full when the secrets come.
#[test]
fn secrets_that_cannot_be_written_are_lost_and_not_shown() {
    let world = world(1);
    let path = typed(&world, "made");
    world.expect(Expect::post(PATH).any_body(), 200, made());
    let mut words = vec!["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"", SCM];
    words.extend(["airs", "gateway", "deployments"]);
    words.extend(create_words(&path));
    let run = done(Runner::new(&world.sandbox, "/bin/sh").args(words).run());
    let error = failure(&run, 1);
    says(&error, &["lost", "`rotate-credentials`"]);
    assert!(!error.contains("s3cret"), "{error}");
    assert!(!Path::new(&path).exists());
    world.done();
}

/// `scm` sends these requests itself, and what it says of a refusal stays the same.
#[test]
fn a_refusal_says_which_grant_may_be_missing() {
    let world = world(3);
    let path = typed(&world, "made");
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    world.expect(Expect::post(PATH).any_body(), 403, answer.clone());
    let error = failure(&run(&world, &create_words(&path)), 1);
    says(&error, &["not allowed", "AB03", "grant"]);
    assert!(!error.contains("lost"), "{error}");
    found_to_send(&world, &deployment());
    world.expect(Expect::put(one(1)).any_body(), 403, answer);
    let words = [
        "rotate-credentials",
        "pier",
        "--force",
        "--secret-output",
        &path,
    ];
    let error = failure(&run(&world, &words), 1);
    says(&error, &["not allowed", "AB03", "grant"]);
    assert!(!error.contains("lost"), "{error}");
    world.done();
}

#[test]
fn what_a_new_deployment_cannot_have_is_refused() {
    let world = world(0);
    let path = typed(&world, "made");
    for (field, value, words) in [
        ("/status", json!("archived"), &["`status`"][..]),
        (
            "/rotate_auth",
            json!(true),
            &["`rotate_auth`", "`rotate-credentials`"],
        ),
        ("/override_existing", json!(true), &["`override_existing`"]),
        (
            "/auth_settings",
            json!({"allow_all_workspaces": true}),
            &["`auth_settings.allow_all_workspaces`", "`update"],
        ),
        (
            "/auth_settings",
            json!({"disable_portkey_gateway": 1}),
            &["`auth_settings.disable_portkey_gateway`"],
        ),
        (
            "/auth_settings",
            json!({"remove_workspaces_allowed": [LAB]}),
            &["`auth_settings.remove_workspaces_allowed`"],
        ),
        ("/type", json!("trial"), &["`type`"]),
    ] {
        let file = with(json!({"name": "pier", "type": "production"}), field, value);
        let words_ = ["create", "--file", "-", "--secret-output", &path];
        says(
            &failure(&run_with(&world, &words_, &file.to_string()), 1),
            words,
        );
        assert!(!Path::new(&path).exists());
    }
    world.done();
}

/// Other users of the machine can see a command line.
#[test]
fn a_flag_takes_no_address_with_a_secret() {
    let world = world(0);
    for flag in ["--gateway-base-url", "--mcp-gateway-base-url"] {
        for address in [
            "https://u:hidden-pw@edge.example",
            "https://edge.example/?key=hidden-key",
        ] {
            let run = run(&world, &["update", "pier", flag, address]);
            let error = failure(&run, 2);
            says(&error, &[flag, "--file"]);
            assert!(!error.contains("hidden-"), "{error}");
        }
    }
    world.done();
}

// Rotate.

#[test]
fn a_rotation_saves_both_secrets_and_keeps_the_rest() {
    let nested = json!({"success": true, "data": {
        "client_auth": AUTH, "credentials": {"username": "pier-user", "password": PASSWORD},
    }});
    for answer in [made(), nested] {
        let world = world(2);
        let path = typed(&world, "made");
        found_to_send(&world, &deployment());
        let body = with(sent(), "/rotate_auth", true.into());
        world.expect(Expect::put(one(1)).json(body), 200, answer);
        get(&world, &new_credentials(deployment()));
        let run = run(
            &world,
            &[
                "rotate-credentials",
                "pier",
                "--force",
                "--secret-output",
                &path,
            ],
        );
        let shown = data(&run);
        assert_eq!(shown["id"], uuid(1));
        assert_eq!(shown["client_auth"], "[redacted]");
        assert_eq!(
            shown["credentials"],
            json!({"username": "pier-user", "password": "[redacted]"})
        );
        says(
            &run.stderr_text(),
            &["`rotate-credentials` is done", UNPROVEN, &path],
        );
        assert_eq!(saved(&path), in_file());
        world.done();
    }
}

fn new_credentials(item: Value) -> Value {
    let item = with(item, "/client_auth", AUTH.into());
    with(item, "/credentials/password", PASSWORD.into())
}

/// The secrets are safe by then.
#[test]
fn a_rotation_that_loses_something_fails_after_it_has_saved() {
    let world = world(2);
    let path = typed(&world, "made");
    found_to_send(&world, &deployment());
    world.expect(Expect::put(one(1)).any_body(), 200, made());
    get(&world, &without(new_credentials(deployment()), "/tags"));
    let words = [
        "rotate-credentials",
        "pier",
        "--force",
        "--secret-output",
        &path,
    ];
    let error = failure(&run(&world, &words), 1);
    says(&error, &["`tags`", "nothing was to change it"]);
    assert_eq!(saved(&path), in_file());
    world.done();
}

/// The service can fill in what no document has. Nothing is lost by that, but what goes away is.
#[test]
fn an_unknown_setting_that_appears_is_no_loss() {
    let name = "/auth_settings/last_checked_at";
    let time = json!("2026-12-23T10:00:00Z");
    let none = deployment();
    let null = with(none.clone(), name, Value::Null);
    let some = with(none.clone(), name, time);
    for (before, now, code) in [(&none, &some, 0), (&null, &some, 0), (&some, &none, 1)] {
        let world = world(3);
        found(&world, before);
        put(&world, sent_as_mole());
        get(&world, &with(now.clone(), "/name", "mole".into()));
        let changed = run(&world, &["update", "pier", "--name", "mole"]);

        let path = typed(&world, "made");
        found_to_send(&world, before);
        world.expect(Expect::put(one(1)).any_body(), 200, made());
        get(&world, &new_credentials(now.clone()));
        let words = ["rotate-credentials", "pier", "--force", "--secret-output"];
        let rotated = run(&world, &[&words[..], &[&path]].concat());
        for run in [changed, rotated] {
            let said = run.stderr_text();
            assert_eq!(run.code(), Some(code), "{said}");
            assert_eq!(said.contains("`auth_settings`"), code == 1, "{said}");
        }
        assert_eq!(saved(&path), in_file());
        world.done();
    }
}

#[test]
fn what_takes_something_away_asks_first_and_says_what() {
    let world = world(4);
    let path = typed(&world, "made");
    let rotate = ["rotate-credentials", "pier", "--secret-output", &path];
    let words = ["old credentials", "nobody says"];
    found(&world, &deployment());
    says(&failure(&run(&world, &rotate), 1), &["--force"]);
    found(&world, &deployment());
    let dry = run(&world, &["rotate-credentials", "pier", "--dry-run"]);
    works(&dry);
    says(
        &dry.stderr_text(),
        &["would rotate credentials of the deployment pier"],
    );
    says(&dry.stderr_text(), &words);
    list(&world, &[listed()]);
    says(&failure(&run(&world, &["delete", "pier"]), 1), &["--force"]);
    list(&world, &[listed()]);
    let dry = run(&world, &["delete", "pier", "--dry-run"]);
    works(&dry);
    says(
        &dry.stderr_text(),
        &["would delete the deployment pier", "archives"],
    );
    assert!(!Path::new(&path).exists());
    world.done();
}

// Delete.

#[test]
fn a_deletion_names_the_tenant_and_says_that_it_archives() {
    let world = world(2);
    list(&world, &[listed()]);
    let delete = Expect::delete(one(1)).query("organisation_id", world.tenant.tsg_id.clone());
    world.expect(delete, 200, json!({}));
    let run = run(&world, &["delete", "pier", "--force"]);
    works(&run);
    says(
        &run.stderr_text(),
        &["deleted the deployment pier", "archive", "`list`"],
    );
    let help = ["airs", "gateway", "deployments", "delete", "--help"];
    says(
        &done(world.runner(&help).run()).stdout_text(),
        &["archives"],
    );
    world.done();
}

// Update.

/// Nobody knows whether the service keeps what a change leaves out.
#[test]
fn a_change_sends_everything_but_orders_and_secrets() {
    let world = world(1);
    found(&world, &deployment());
    put(&world, with(sent(), "/name", "mole".into()));
    // What the service adds or counts by itself is no loss.
    let after = with(deployment(), "/name", "mole".into());
    let after = with(after, "/connection_status", "unknown".into());
    // Nor is another order.
    let after = with(
        after,
        "/workspaces",
        json!([{"id": QUAY, "slug": QUAY_SLUG}, {"id": LAB, "slug": LAB_SLUG}]),
    );
    let after = with(after, "/heard_from_at", "2026-12-23T10:00:00Z".into());
    get(
        &world,
        &with(after, "/last_synced_at", "2026-12-23T10:00:00Z".into()),
    );
    let run = run(&world, &["update", "pier", "--name", "mole"]);
    assert_eq!(data(&run)["name"], "mole");
    says(&run.stderr_text(), &[UNPROVEN]);
    world.done();
}

#[test]
fn a_change_that_loses_something_fails() {
    for (field, name) in [
        ("/tags", "`tags`"),
        ("/deployment_config", "`deployment_config`"),
        ("/auth_settings/jwt_subs_allowed", "`auth_settings`"),
        // No request takes this one.
        ("/auth_settings/private_link_endpoint", "`auth_settings`"),
        ("/workspaces", "`workspaces`"),
    ] {
        let world = world(1);
        found(&world, &deployment());
        put(&world, with(sent(), "/type", "non_production".into()));
        let after = with(deployment(), "/type", "non_production".into());
        // The SDK insists on this one, and takes null.
        let after = if field == "/deployment_config" {
            with(after, field, Value::Null)
        } else {
            without(after, field)
        };
        get(&world, &after);
        let words = ["update", "pier", "--type", "non_production"];
        let error = failure(&run(&world, &words), 1);
        says(&error, &[name, "nothing was to change it"]);
        world.done();
    }
}

/// Numbers and booleans, addresses in another order, slugs and IDs: all the same.
#[test]
fn what_is_there_already_sends_nothing() {
    let world = world(5);
    gateway_lists(&world);
    found(&world, &deployment());
    let words = [
        "update",
        "pier",
        "--is-default",
        "false",
        "--allow-all-workspaces",
        "false",
        "--allowed-workspace",
        QUAY,
        "--allowed-workspace",
        LAB,
    ];
    says(&run(&world, &words).stderr_text(), &["nothing changed"]);

    // What `export` writes is what the service has, and the secrets are not in it.
    found(&world, &deployment());
    let export = run(&world, &["export", "pier"]);
    let exported = data(&export);
    assert_eq!(exported["is_default"], false);
    assert_eq!(exported["auth_settings"]["allow_all_workspaces"], false);
    assert_eq!(
        exported["auth_settings"]["workspaces_allowed"],
        json!([LAB, QUAY])
    );
    assert_eq!(exported.get("client_auth"), None);
    assert_eq!(exported.get("credentials"), None);
    assert!(
        !export.stderr_text().contains("had a secret"),
        "{}",
        export.stderr_text()
    );
    gateway_lists(&world);
    found(&world, &deployment());
    let report = data(&import(&world, &exported));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// A shorter list alone would most likely take nothing away.
#[test]
fn a_shorter_list_takes_the_others_away_and_names_them() {
    let world = world(2);
    gateway_lists(&world);
    found(&world, &deployment());
    let body = with(
        sent(),
        "/auth_settings/workspaces_allowed",
        json!([LAB_SLUG]),
    );
    put(
        &world,
        with(
            body,
            "/auth_settings/remove_workspaces_allowed",
            json!([QUAY_SLUG]),
        ),
    );
    let after = with(
        deployment(),
        "/auth_settings/workspaces_allowed",
        json!([LAB_SLUG]),
    );
    get(
        &world,
        &with(
            after,
            "/workspaces",
            json!([{"id": LAB, "slug": "ws-lab-1"}]),
        ),
    );
    let run_ = run(&world, &["update", "pier", "--allowed-workspace", LAB]);
    assert_eq!(
        data(&run_)["auth_settings"]["workspaces_allowed"],
        json!([LAB_SLUG])
    );
    says(
        &run_.stderr_text(),
        &["takes the workspace ws-quay-2", QUAY],
    );
    world.done();

    // The same for who may sign in, with a file.
    let world = self::world(1);
    found(&world, &deployment());
    let body = with(sent(), "/auth_settings/jwt_subs_allowed", json!(["crane"]));
    put(
        &world,
        with(body, "/auth_settings/remove_subs_allowed", json!(["winch"])),
    );
    get(
        &world,
        &with(
            deployment(),
            "/auth_settings/jwt_subs_allowed",
            json!(["crane"]),
        ),
    );
    let file = json!({"name": "pier", "auth_settings": {"jwt_subs_allowed": ["crane"]}});
    let run_ = import(&world, &file);
    works(&run_);
    // In the report of the import.
    says(&run_.stdout_text(), &["winch"]);
    world.done();
}

#[test]
fn a_workspace_that_stays_although_it_was_taken_away_is_an_error() {
    let world = world(2);
    gateway_lists(&world);
    found(&world, &deployment());
    world.expect(
        Expect::put(one(1)).any_body(),
        200,
        json!({"success": true}),
    );
    get(&world, &deployment());
    let error = failure(
        &run(&world, &["update", "pier", "--allowed-workspace", LAB]),
        1,
    );
    says(&error, &["`auth_settings` is not what was asked for"]);
    world.done();
}

/// The vendor's documents want the slug. A list that has IDs anyway goes back as it is.
#[test]
fn a_workspace_can_be_given_by_its_name_or_slug() {
    for (typed, lab, quay) in [
        ("mole", LAB_SLUG, QUAY_SLUG),
        ("ws-mole-3", LAB_SLUG, QUAY_SLUG),
        ("mole", LAB, QUAY),
    ] {
        let list = "/auth_settings/workspaces_allowed";
        let world = world(2);
        let item = with(deployment(), list, json!([lab, quay]));
        gateway_lists(&world);
        looked_up(&world, typed);
        found(&world, &item);
        let body = with(sent(), list, json!([lab, MOLE_SLUG]));
        let order = "/auth_settings/remove_workspaces_allowed";
        put(&world, with(body, order, json!([quay])));
        let after = with(item, list, json!([MOLE_SLUG, lab]));
        let served = json!([{"id": MOLE, "slug": MOLE_SLUG}, {"id": LAB, "slug": LAB_SLUG}]);
        get(&world, &with(after, "/workspaces", served));
        let file =
            json!({"auth_settings": {"workspaces_allowed": [LAB.to_uppercase(), typed, typed]}});
        let run = run_with(
            &world,
            &["update", "pier", "--file", "-"],
            &file.to_string(),
        );
        works(&run);
        says(&run.stderr_text(), &["ws-quay-2"]);
        world.done();
    }
}

/// The SDK takes `workspaces` for optional. The one that stays must never be ordered away.
#[test]
fn a_list_without_the_ids_of_its_workspaces_can_be_changed() {
    let item = without(deployment(), "/workspaces");
    let list = "/auth_settings/workspaces_allowed";
    for typed in [LAB, LAB_SLUG] {
        let world = world(2);
        if typed == LAB {
            gateway_lists(&world);
        } else {
            looked_up(&world, typed);
        }
        found(&world, &item);
        let body = with(sent(), list, json!([LAB_SLUG]));
        let order = "/auth_settings/remove_workspaces_allowed";
        put(&world, with(body, order, json!([QUAY_SLUG])));
        get(&world, &with(item.clone(), list, json!([LAB_SLUG])));
        let run = run(&world, &["update", "pier", "--allowed-workspace", typed]);
        works(&run);
        let messages = run.stderr_text();
        says(&messages, &["takes the workspace ws-quay-2 from"]);
        world.done();
    }
    // Its own export changes nothing.
    let world = world(3);
    found(&world, &item);
    let exported = data(&run(&world, &["export", "pier"]));
    looked_up(&world, LAB_SLUG);
    looked_up(&world, QUAY_SLUG);
    found(&world, &item);
    let report = data(&import(&world, &exported));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// The same workspace could seem to be new and to be gone.
#[test]
fn a_workspace_whose_slug_nobody_knows_stops_a_change_of_the_list() {
    let list = "/auth_settings/workspaces_allowed";
    let ids = with(deployment(), list, json!([LAB, QUAY]));
    let ids = without(ids, "/workspaces");
    let elsewhere = uuid(77);
    for (item, typed, words) in [
        (&ids, LAB, [LAB, "does not show its slug"]),
        (&deployment(), &*elsewhere, [&elsewhere, "only active"]),
    ] {
        let world = world(2);
        gateway_lists(&world);
        found(&world, item);
        let run = run(&world, &["update", "pier", "--allowed-workspace", typed]);
        says(&failure(&run, 1), &words);
        world.done();
    }
    // The gateway lists only active ones. One that is there may stay.
    let known = json!([{"id": elsewhere, "slug": "ws-old-9"}]);
    let item = with(deployment(), "/workspaces", known);
    let item = with(item, list, json!(["ws-old-9"]));
    let world = world(2);
    gateway_lists(&world);
    found(&world, &item);
    let words = ["update", "pier", "--allowed-workspace", &elsewhere];
    says(&run(&world, &words).stderr_text(), &["nothing changed"]);
    world.done();
}

/// The gateway lists only active workspaces, and `get` shows the slugs of all that the deployment serves.
#[test]
fn a_slug_that_the_deployment_shows_can_stay() {
    let list = "/auth_settings/workspaces_allowed";
    let served = json!([{"id": LAB, "slug": LAB_SLUG}, {"id": uuid(77), "slug": "ws-old-9"}]);
    let item = with(deployment(), "/workspaces", served);
    // The list can have its ID, and then that goes back.
    for form in ["ws-old-9", &*uuid(77)] {
        let item = with(item.clone(), list, json!([LAB_SLUG, form]));
        let world = world(2);
        for slug in [LAB_SLUG, MOLE_SLUG, "ws-old-9"] {
            looked_up(&world, slug);
        }
        found(&world, &item);
        put(
            &world,
            with(sent(), list, json!([LAB_SLUG, form, MOLE_SLUG])),
        );
        let after = with(item, list, json!([LAB_SLUG, form, MOLE_SLUG]));
        let served = json!([{"id": LAB, "slug": LAB_SLUG}, {"id": uuid(77), "slug": "ws-old-9"},
            {"id": MOLE, "slug": MOLE_SLUG}]);
        get(&world, &with(after, "/workspaces", served));
        let mut words = vec!["update", "pier"];
        for slug in [LAB_SLUG, "ws-old-9", MOLE_SLUG] {
            words.extend(["--allowed-workspace", slug]);
        }
        works(&run(&world, &words));
        world.done();
    }
    // The export of one that shows no IDs has slugs too.
    let item = with(
        without(deployment(), "/workspaces"),
        list,
        json!(["ws-old-9"]),
    );
    let world = world(3);
    found_any(&world, &item);
    let exported = data(&run(&world, &["export", "pier"]));
    looked_up(&world, "ws-old-9");
    found_any(&world, &item);
    let report = data(&import(&world, &exported));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

/// The Workspace Service can know a workspace that the gateway does not list, by a name that is its slug too.
#[test]
fn a_slug_that_is_also_a_name_can_stay() {
    let list = "/auth_settings/workspaces_allowed";
    let served = json!([{"id": uuid(77), "slug": "old"}]);
    let item = with(
        with(deployment(), "/workspaces", served),
        list,
        json!(["old"]),
    );
    for (item, code) in [(item, 0), (deployment(), 1)] {
        let world = world(2);
        let named = Expect::get(SERVICE)
            .query("exact_name", "old")
            .query("limit", "100")
            .query("offset", "0");
        let known = json!({
            "id": uuid(77), "name": "old", "description": null, "scope_name": "dock", "is_default": false,
            "status": "inactive", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z", "updated_at": null,
            "created_by": "ops@example.test",
        });
        let answer = json!({"workspaces": [known], "total_count": 1, "limit": 100, "offset": 0});
        world.expect(named, 200, answer);
        gateway_lists(&world);
        found(&world, &item);
        let run = run(&world, &["update", "pier", "--allowed-workspace", "old"]);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{said}");
        says(
            &said,
            &[if code == 0 {
                "nothing changed"
            } else {
                "only active"
            }],
        );
        world.done();
    }
}

/// The vendor's documents say that an empty list means every workspace.
#[test]
fn a_change_does_not_let_every_workspace_in_by_an_empty_list() {
    let list = "/auth_settings/workspaces_allowed";
    let all = "/auth_settings/allow_all_workspaces";
    let open = without(with(deployment(), list, json!([])), "/workspaces");
    let every = with(open.clone(), all, 1.into());
    let empty = json!({"auth_settings": {"workspaces_allowed": []}});
    let not_all = json!({"auth_settings": {"allow_all_workspaces": false}});
    for (item, file) in [(deployment(), empty), (every, not_all)] {
        let world = world(1);
        found(&world, &item);
        let words = ["update", "pier", "--file", "-", "--dry-run"];
        let error = failure(&run_with(&world, &words, &file.to_string()), 1);
        says(&error, &["every workspace", "--allow-all-workspaces true"]);
        assert!(!error.contains("only those"), "{error}");
        world.done();
    }
    // One that is open already can be changed.
    let world = world(1);
    found(&world, &open);
    let words = ["update", "pier", "--name", "mole", "--dry-run"];
    works(&run(&world, &words));
    world.done();
}

/// The vendor's documents say that the service lets in whatever the mapping names.
#[test]
fn what_the_mapping_names_cannot_be_taken_away() {
    let both = json!({"auth_settings": {
        "jwt_subs_allowed": ["winch"], "jwt_sub_workspace_mapping": {"crane": null},
    }});
    for (settings, words) in [
        (
            json!({"workspaces_allowed": [QUAY]}),
            &["`auth_settings.jwt_sub_workspace_mapping.crane`", LAB_SLUG][..],
        ),
        (
            json!({"jwt_subs_allowed": ["winch"]}),
            &["`auth_settings.jwt_sub_workspace_mapping.crane`"],
        ),
        (both["auth_settings"].clone(), &[]),
    ] {
        let has_workspaces = settings.get("workspaces_allowed").is_some();
        let world = world(if has_workspaces { 2 } else { 1 });
        if has_workspaces {
            gateway_lists(&world);
        }
        found(&world, &deployment());
        let file = json!({"auth_settings": settings}).to_string();
        let words_ = ["update", "pier", "--file", "-", "--dry-run"];
        let run = run_with(&world, &words_, &file);
        if words.is_empty() {
            works(&run);
        } else {
            says(&failure(&run, 1), words);
        }
        world.done();
    }
}

/// So a new entry in the mapping makes both lists longer.
#[test]
fn what_the_mapping_adds_to_the_lists_is_no_loss() {
    let world = world(1);
    found(&world, &deployment());
    let mapping = "/auth_settings/jwt_sub_workspace_mapping";
    let new = json!({"crane": LAB_SLUG, "buoy": MOLE_SLUG});
    put(&world, with(sent(), mapping, new.clone()));
    let after = with(deployment(), mapping, new);
    let after = with(
        after,
        "/auth_settings/workspaces_allowed",
        json!([LAB_SLUG, QUAY_SLUG, MOLE_SLUG]),
    );
    let after = with(
        after,
        "/auth_settings/jwt_subs_allowed",
        json!(["crane", "winch", "buoy"]),
    );
    let served = KNOWN.map(|(_, id, slug)| json!({"id": id, "slug": slug}));
    get(&world, &with(after, "/workspaces", json!(served)));
    let file = json!({"auth_settings": {"jwt_sub_workspace_mapping": {"buoy": MOLE_SLUG}}});
    let words = ["update", "pier", "--file", "-"];
    works(&run_with(&world, &words, &file.to_string()));
    world.done();
}

/// The service may show null or nothing for what is empty.
#[test]
fn what_was_emptied_can_be_shown_in_any_way() {
    let mapping = "/auth_settings/jwt_sub_workspace_mapping";
    let subjects = "/auth_settings/jwt_subs_allowed";
    let without_mapping = without(deployment(), mapping);
    let without_subjects = without(sent(), mapping);
    let without_subjects = with(without_subjects, subjects, json!([]));
    let order = "/auth_settings/remove_subs_allowed";
    let without_subjects = with(without_subjects, order, json!(["crane", "winch"]));
    for (item, pointer, file, body) in [
        (
            deployment(),
            mapping,
            json!({"jwt_sub_workspace_mapping": {"crane": null}}),
            with(sent(), mapping, json!({})),
        ),
        (
            without_mapping,
            subjects,
            json!({"jwt_subs_allowed": []}),
            without_subjects,
        ),
    ] {
        let file = json!({"name": "pier", "auth_settings": file});
        let empty = if pointer == mapping {
            json!({})
        } else {
            json!([])
        };
        for now in [
            with(item.clone(), pointer, empty),
            with(item.clone(), pointer, Value::Null),
            without(item.clone(), pointer),
        ] {
            let world = world(2);
            found_any(&world, &item);
            put(&world, body.clone());
            get_any(&world, &now);
            let run = import(&world, &file);
            works(&run);
            assert_eq!(data(&run)[0]["result"], "updated");
            // The same file once more has nothing to do.
            found_any(&world, &now);
            let report = data(&import(&world, &file));
            assert_eq!(report[0]["result"], "unchanged", "{now}");
            world.done();
        }
        // What is still there is an error.
        let world = world(1);
        found_any(&world, &item);
        put(&world, body);
        get_any(&world, &item);
        says(&refused(&import(&world, &file)), &["`auth_settings`"]);
        world.done();
    }
}

#[test]
fn a_deployment_that_does_not_show_all_workspaces_does_not_serve_all() {
    let all = "/auth_settings/allow_all_workspaces";
    for item in [
        without(deployment(), all),
        with(deployment(), all, Value::Null),
    ] {
        let world = world(1);
        found_any(&world, &item);
        let words = ["update", "pier", "--allow-all-workspaces", "false"];
        says(&run(&world, &words).stderr_text(), &["nothing changed"]);
        world.done();

        // It can come and go, as long as it is not on.
        for (now, code) in [(json!(0), 0), (json!(1), 1)] {
            let world = self::world(1);
            found_any(&world, &item);
            put(&world, without(sent_as_mole(), all));
            let after = with(deployment(), "/name", "mole".into());
            get(&world, &with(after, all, now));
            let run = run(&world, &["update", "pier", "--name", "mole"]);
            assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
            world.done();
        }
    }
}

/// Settings with nothing in them can be shown as null or not at all too.
#[test]
fn settings_that_are_not_there_are_the_same_as_empty_ones() {
    let bare = without(deployment(), "/workspaces");
    let shown = [
        with(bare.clone(), "/auth_settings", json!({})),
        with(bare.clone(), "/auth_settings", Value::Null),
        without(bare, "/auth_settings"),
    ];
    for item in &shown {
        for settings in [
            json!({}),
            json!({"allow_all_workspaces": false}),
            json!({"jwt_subs_allowed": [], "jwt_sub_workspace_mapping": {}}),
            json!({"workspaces_allowed": []}),
        ] {
            let world = world(1);
            found_any(&world, item);
            let file = json!({"name": "pier", "auth_settings": settings});
            let run = import(&world, &file);
            works(&run);
            assert_eq!(data(&run)[0]["result"], "unchanged", "{item} {settings}");
            world.done();
        }

        // A change of something else can make the service show them in another way.
        let body = without(sent_as_mole(), "/auth_settings");
        let body = if item["auth_settings"].is_object() {
            with(body, "/auth_settings", json!({}))
        } else {
            body
        };
        for now in &shown {
            let world = world(1);
            found_any(&world, item);
            put(&world, body.clone());
            get_any(&world, &with(now.clone(), "/name", "mole".into()));
            let file = json!({"name": "mole", "auth_settings": {"allow_all_workspaces": false}});
            let words = ["update", "pier", "--file", "-"];
            works(&run_with(&world, &words, &file.to_string()));
            world.done();
        }

        // What appears in them is an error.
        let world = world(1);
        found_any(&world, item);
        put(&world, body);
        let after = with(item.clone(), "/name", "mole".into());
        let open = json!({"allow_all_workspaces": 1});
        get_any(&world, &with(after, "/auth_settings", open));
        let run = run(&world, &["update", "pier", "--name", "mole"]);
        says(&failure(&run, 1), &["`auth_settings`"]);
        world.done();
    }
}

/// A new deployment may show nothing of what was asked to be off, and more than what was asked for.
#[test]
fn a_new_deployment_need_not_show_settings_that_are_empty() {
    for settings in [
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"allow_all_workspaces": 0, "gateway_base_url": "https://edge.pier.example"})),
    ] {
        let world = world(1);
        let path = typed(&world, "made");
        let body = with(new_body(&world), "/auth_settings", json!({}));
        world.expect(Expect::post(PATH).json(body), 200, made());
        let there = without(new_deployment(), "/auth_settings");
        let there = without(there, "/workspaces");
        let there = match settings {
            Some(settings) => with(there, "/auth_settings", settings),
            None => there,
        };
        get_any(&world, &there);
        let words = [
            &create_words(&path)[..],
            &["--allow-all-workspaces", "false"],
        ]
        .concat();
        works(&run(&world, &words));
        world.done();
    }
}

/// Only a slug is shown there. In any other form there could be a secret.
#[test]
fn a_mapping_that_is_no_text_hides_its_secrets() {
    let mapping = "/auth_settings/jwt_sub_workspace_mapping";
    let odd = json!({
        "ci-token": LAB_SLUG, "crane": {"token": "s3cret-nested-1"}, "api-token": {"value": "s3cret-nested-2"},
    });
    let world = world(1);
    found_any(&world, &with(deployment(), mapping, odd));
    let run = run(&world, &["get", "pier"]);
    works(&run);
    let hidden = "[redacted]";
    assert_eq!(
        data(&run).pointer(mapping),
        Some(&json!({
            "ci-token": LAB_SLUG, "crane": {"token": hidden}, "api-token": {"value": hidden},
        }))
    );
    world.done();
}

/// `scm` cannot tell what a subject is called, and the value is the slug of a workspace.
#[test]
fn a_subject_that_is_called_like_a_secret_hides_no_workspace() {
    let mapping = "/auth_settings/jwt_sub_workspace_mapping";
    let item = with(deployment(), mapping, json!({"ci-token": LAB_SLUG}));
    let world = world(4);
    found(&world, &item);
    let shown = data(&run(&world, &["get", "pier"]));
    assert_eq!(shown.pointer(mapping), Some(&json!({"ci-token": LAB_SLUG})));
    assert_eq!(
        shown["auth_settings"]["workspaces_allowed"],
        json!([LAB_SLUG, QUAY_SLUG])
    );
    assert_eq!(shown["workspaces"][0]["slug"], LAB_SLUG);

    found(&world, &item);
    let export = run(&world, &["export", "pier"]);
    let said = export.stderr_text();
    assert!(!said.contains("had a secret"), "{said}");
    let exported = without(data(&export), "/auth_settings/workspaces_allowed");
    found(&world, &item);
    let report = data(&import(&world, &exported));
    assert_eq!(report[0]["result"], "unchanged");

    // Another workspace for that subject is noticed.
    found(&world, &item);
    let body = with(sent_as_mole(), mapping, json!({"ci-token": LAB_SLUG}));
    put(&world, body);
    let after = with(item, "/name", "mole".into());
    get(
        &world,
        &with(after, mapping, json!({"ci-token": QUAY_SLUG})),
    );
    let error = failure(&run(&world, &["update", "pier", "--name", "mole"]), 1);
    says(&error, &["`auth_settings`"]);
    world.done();
}

/// The vendor's documents say that the service then shows the private link as the address of the gateway.
#[test]
fn an_address_behind_the_private_link_proxy_stops_a_change() {
    let item = with(
        deployment(),
        "/auth_settings/use_private_link_proxy",
        1.into(),
    );
    let item = without(item, "/auth_settings/private_link_endpoint");
    let item = with(
        item,
        "/auth_settings/gateway_base_url",
        "https://link.pier.example".into(),
    );
    for words in [
        &["update", "pier", "--name", "mole"][..],
        &["rotate-credentials", "pier", "--dry-run"],
    ] {
        let world = world(1);
        found(&world, &item);
        says(
            &failure(&run(&world, words), 1),
            &["`auth_settings.gateway_base_url`", "private link"],
        );
        world.done();
    }
}

/// Then only `workspaces` says whom the deployment serves, and a change could take that away.
#[test]
fn workspaces_without_the_list_go_back_too() {
    for (all, goes_back) in [(0, true), (1, false)] {
        let item = without(deployment(), "/auth_settings/workspaces_allowed");
        let item = with(item, "/auth_settings/allow_all_workspaces", all.into());
        let world = world(1);
        list(&world, &[listed()]);
        // Once for the types of the SDK, which insist on the list.
        for _ in 0..2 {
            get(&world, &item);
        }
        let body = with(sent(), "/name", "mole".into());
        put(
            &world,
            if goes_back {
                body
            } else {
                let body = with(body, "/auth_settings/allow_all_workspaces", true.into());
                without(body, "/auth_settings/workspaces_allowed")
            },
        );
        for _ in 0..2 {
            get(&world, &with(item.clone(), "/name", "mole".into()));
        }
        works(&run(&world, &["update", "pier", "--name", "mole"]));
        world.done();
    }
}

/// The vendor's documents say that an empty list means every workspace, and `workspaces` names some.
#[test]
fn an_empty_list_beside_workspaces_stops_a_change() {
    let item = with(deployment(), "/auth_settings/workspaces_allowed", json!([]));
    let item = without(item, "/auth_settings/jwt_sub_workspace_mapping");
    for words in [
        &["update", "pier", "--name", "mole"][..],
        &["update", "pier", "--allowed-workspace", MOLE, "--dry-run"],
        &["rotate-credentials", "pier", "--dry-run"],
    ] {
        let names_one = words.contains(&MOLE);
        let world = world(if names_one { 2 } else { 1 });
        if names_one {
            gateway_lists(&world);
        }
        found(&world, &item);
        says(
            &failure(&run(&world, words), 1),
            &[
                "`auth_settings.workspaces_allowed` is empty",
                "`workspaces`",
                "Strata Cloud Manager",
            ],
        );
        world.done();
    }
    // It is shown as it is, and what is so already needs no change.
    let world = world(2);
    found(&world, &item);
    let shown = data(&run(&world, &["get", "pier"]));
    assert_eq!(shown["auth_settings"]["workspaces_allowed"], json!([]));
    found(&world, &item);
    let words = ["update", "pier", "--allow-all-workspaces", "false"];
    says(&run(&world, &words).stderr_text(), &["nothing changed"]);
    world.done();
}

/// It is there by its ID.
#[test]
fn a_workspace_without_a_slug_is_not_lost() {
    let item = without(deployment(), "/auth_settings/workspaces_allowed");
    let served = json!([{"id": LAB, "slug": null}, {"id": QUAY, "slug": QUAY_SLUG}]);
    let nameless = with(item, "/workspaces", served);
    let world = world(1);
    found_any(&world, &nameless);
    let body = with(
        sent_as_mole(),
        "/auth_settings/workspaces_allowed",
        json!([LAB, QUAY_SLUG]),
    );
    put(&world, body);
    get_any(&world, &with(nameless.clone(), "/name", "mole".into()));
    works(&run(&world, &["update", "pier", "--name", "mole"]));
    world.done();

    // What goes is named, also by its ID.
    let world = self::world(2);
    gateway_lists(&world);
    let words = ["update", "pier", "--allowed-workspace", QUAY, "--dry-run"];
    let unmapped = without(nameless, "/auth_settings/jwt_sub_workspace_mapping");
    found_any(&world, &unmapped);
    let run_ = run(&world, &words);
    works(&run_);
    let named = format!("takes the workspace with the ID {LAB} from");
    says(&run_.stderr_text(), &[&named]);
    world.done();
}

/// The change would take the deployment from it without a word.
#[test]
fn a_workspace_with_neither_slug_nor_id_stops_a_change() {
    let item = without(deployment(), "/auth_settings/workspaces_allowed");
    let served = json!([{"id": null, "slug": null}, {"id": QUAY, "slug": QUAY_SLUG}]);
    let unclear = with(item, "/workspaces", served);
    for words in [
        &["update", "pier", "--name", "mole"][..],
        &["rotate-credentials", "pier", "--dry-run"],
    ] {
        let world = world(1);
        found_any(&world, &unclear);
        says(
            &failure(&run(&world, words), 1),
            &["`workspaces`", "Strata Cloud Manager"],
        );
        world.done();
    }
}

/// Every name in the file is looked up before the first deployment is read.
#[test]
fn an_import_takes_names_of_workspaces_too() {
    let world = world(2);
    gateway_lists(&world);
    looked_up(&world, "quay");
    found(&world, &deployment());
    let file = json!({"name": "pier", "auth_settings": {"workspaces_allowed": [LAB, "quay"]}});
    let report = data(&import(&world, &file));
    assert_eq!(report[0]["result"], "unchanged");
    world.done();
}

#[test]
fn an_archived_deployment_can_be_changed_and_asked_to_come_back() {
    let item = with(deployment(), "/status", "archived".into());
    let world = world(3);
    found(&world, &item);
    let body = with(sent(), "/status", "archived".into());
    put(&world, with(body, "/name", "mole".into()));
    get(&world, &with(item.clone(), "/name", "mole".into()));
    works(&run(&world, &["update", "pier", "--name", "mole"]));

    found(&world, &item);
    put(&world, sent());
    get(&world, &deployment());
    let words = ["update", "pier", "--file", "-"];
    let run_ = run_with(&world, &words, &json!({"status": "active"}).to_string());
    assert_eq!(data(&run_)["status"], "active");

    list(&world, &[with(listed(), "/status", "archived".into())]);
    let dry = run(&world, &["delete", "pier", "--dry-run"]);
    says(&dry.stderr_text(), &["archived already"]);
    world.done();
}

#[test]
fn a_workspace_that_nobody_knows_changes_nothing() {
    let world = world(3);
    looked_up(&world, "buoy");
    // Only the deployment says whether it is one that is there already.
    found(&world, &deployment());
    let words = ["update", "pier", "--allowed-workspace", "buoy"];
    let error = failure(&run(&world, &words), 1);
    says(&error, &["`buoy`", "no workspace"]);

    looked_up(&world, "buoy");
    let path = typed(&world, "made");
    let words = [&create_words(&path)[..], &["--allowed-workspace", "buoy"]].concat();
    says(
        &failure(&run(&world, &words), 1),
        &["`buoy`", "no workspace"],
    );
    assert!(!Path::new(&path).exists());
    world.done();
}

/// Nobody says which of the two counts.
#[test]
fn a_list_does_not_go_with_all_workspaces() {
    let all = with(
        deployment(),
        "/auth_settings/allow_all_workspaces",
        1.into(),
    );
    let world = world(7);
    gateway_lists(&world);
    found(&world, &deployment());
    let words = [
        "update",
        "pier",
        "--allow-all-workspaces",
        "true",
        "--allowed-workspace",
        LAB,
    ];
    says(
        &failure(&run(&world, &words), 1),
        &["`auth_settings.allow_all_workspaces`", "every workspace"],
    );
    gateway_lists(&world);
    found(&world, &all);
    let words = ["update", "pier", "--allowed-workspace", LAB];
    says(
        &failure(&run(&world, &words), 1),
        &["`auth_settings.allow_all_workspaces`", "false"],
    );
    // Together they say what is meant, and what is lost.
    gateway_lists(&world);
    found(&world, &all);
    let words = [
        "update",
        "pier",
        "--allow-all-workspaces",
        "false",
        "--allowed-workspace",
        LAB,
        "--dry-run",
    ];
    let run = run(&world, &words);
    works(&run);
    says(&run.stderr_text(), &["no longer serves every workspace"]);
    // A list that is there goes along.
    found(&world, &deployment());
    let words = [
        "update",
        "pier",
        "--allow-all-workspaces",
        "true",
        "--dry-run",
    ];
    let run = self::run(&world, &words);
    works(&run);
    says(
        &run.stderr_text(),
        &["the list", "stays", "which of the two counts"],
    );
    world.done();
}

#[test]
fn a_new_default_says_what_nobody_knows() {
    let world = world(1);
    found(&world, &deployment());
    let run = run(
        &world,
        &["update", "pier", "--is-default", "true", "--dry-run"],
    );
    assert_eq!(data(&run)["is_default"], true);
    says(&run.stderr_text(), &["the default", "before"]);
    world.done();
}

/// Neither true nor false, so it cannot go back.
#[test]
fn a_number_that_nobody_knows_stops_a_change() {
    for pointer in ["/is_default", "/auth_settings/allow_all_workspaces"] {
        let world = world(2);
        let item = with(deployment(), pointer, 2.into());
        let short = with(listed(), "/is_default", item["is_default"].clone());
        for command in [&["get", "pier"][..], &["update", "pier", "--name", "mole"]] {
            list(&world, std::slice::from_ref(&short));
            get(&world, &item);
            let run = run(&world, command);
            if command[0] == "get" {
                assert_eq!(data(&run).pointer(pointer), Some(&2.into()));
            } else {
                let name = pointer[1..].replace('/', ".");
                says(&failure(&run, 1), &[&format!("`{name}`"), "2"]);
            }
        }
        world.done();
    }
}

/// A change could take the limit away, and `scm` cannot send it.
#[test]
fn a_limit_that_cannot_be_sent_stops_a_change() {
    for (pointer, value, is_refused) in [
        // Every deployment of a real tenant had it, and its organisation has it too.
        ("/auth_settings/disable_portkey_gateway", json!(1), false),
        ("/auth_settings/allowed_ips", json!(["203.0.113.7"]), true),
        ("/allowed_ips", json!(["203.0.113.7"]), true),
        ("/auth_settings/allowed_ips", json!([]), false),
        ("/allowed_ips", Value::Null, false),
        ("/auth_settings/theme", json!("blue"), false),
    ] {
        for words in [
            &["update", "pier", "--name", "mole", "--dry-run"][..],
            &["rotate-credentials", "pier", "--dry-run"],
        ] {
            let world = world(1);
            found(&world, &with(deployment(), pointer, value.clone()));
            let run = run(&world, words);
            if is_refused {
                let name = pointer[1..].replace('/', ".");
                says(
                    &failure(&run, 1),
                    &[&format!("`{name}`"), "Strata Cloud Manager"],
                );
            } else {
                works(&run);
            }
            world.done();
        }
    }
}

#[test]
fn a_setting_that_no_request_takes_has_to_be_there_afterwards() {
    let flag = "/auth_settings/disable_portkey_gateway";
    let before = with(deployment(), flag, 1.into());
    for (now, code) in [(1, 0), (0, 1)] {
        let world = world(1);
        found(&world, &before);
        world.expect(
            Expect::put(one(1)).json(with(sent(), "/name", "mole".into())),
            200,
            json!({}),
        );
        let after = with(before.clone(), "/name", "mole".into());
        get(&world, &with(after, flag, now.into()));
        let run = run(&world, &["update", "pier", "--name", "mole"]);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        if code == 1 {
            says(&run.stderr_text(), &["`auth_settings`"]);
        }
        world.done();
    }
}

/// The name looks like that of a secret, and the time says how long the old credentials work.
#[test]
fn the_end_of_the_old_credentials_is_shown() {
    let world = world(1);
    let end = "2026-12-24T10:00:00Z";
    found(
        &world,
        &with(deployment(), "/previous_client_auth_expires_at", end.into()),
    );
    let shown = data(&run(&world, &["get", "pier"]));
    assert_eq!(shown["previous_client_auth_expires_at"], end);
    world.done();
}

#[test]
fn what_a_change_cannot_do_is_refused() {
    for (file, words) in [
        (
            json!({"rotate_auth": true}),
            &["`rotate_auth`", "`rotate-credentials`"][..],
        ),
        (json!({"override_existing": true}), &["`override_existing`"]),
        (json!({"status": "archived"}), &["`status`", "`delete`"]),
        (json!({"slug": "other"}), &["`slug`", "only `create`"]),
        (
            json!({"auth_settings": {"use_private_link_proxy": 1}}),
            &["`auth_settings.use_private_link_proxy`"],
        ),
        (
            json!({"auth_settings": {"remove_subs_allowed": ["crane"]}}),
            &["`auth_settings.remove_subs_allowed`"],
        ),
        (
            json!({"auth_settings": {"gateway_base_url": null}}),
            &["`auth_settings.gateway_base_url`"],
        ),
        (
            json!({"auth_settings": {"colour": "red"}}),
            &["auth_settings"],
        ),
        (json!({"deployment_config": 7}), &["`deployment_config`"]),
    ] {
        let world = world(1);
        found(&world, &deployment());
        let run = import(&world, &with(file, "/name", "pier".into()));
        says(&refused(&run), words);
        world.done();
    }
    // This is wrong for every deployment, so none is read.
    let world = world(0);
    let error = refused(&import(&world, &json!({"name": "pier", "is_default": 1})));
    says(&error, &["`is_default`", "true or false"]);
    world.done();
}

#[test]
fn a_file_removes_tags_and_the_configuration() {
    for (file, pointer, value) in [
        (json!({"tags": null}), "/tags", Value::Null),
        (json!({"tags": {"dock": null}}), "/tags", Value::Null),
        (
            json!({"deployment_config": null}),
            "/deployment_config",
            Value::Null,
        ),
        (
            json!({"deployment_config": {"replicas": 3}}),
            "/deployment_config/replicas",
            3.into(),
        ),
    ] {
        let world = world(1);
        found(&world, &deployment());
        put(&world, with(sent(), pointer, value.clone()));
        get(&world, &with(deployment(), pointer, value));
        let run = import(&world, &with(file, "/name", "pier".into()));
        works(&run);
        assert_eq!(data(&run)[0]["result"], "updated");
        world.done();
    }
}

/// What the service does not show in the clear cannot go back.
#[test]
fn a_mask_in_the_configuration_stops_a_change() {
    let item = with(deployment(), "/deployment_config/seed", "ab****yz".into());
    for words in [
        &["update", "pier", "--name", "mole"][..],
        &["rotate-credentials", "pier", "--dry-run"],
    ] {
        let world = world(1);
        found(&world, &item);
        says(
            &failure(&run(&world, words), 1),
            &["`deployment_config.seed`"],
        );
        world.done();
    }
}

#[test]
fn no_import_makes_a_deployment() {
    let world = world(1);
    list(&world, &[]);
    let run = import(&world, &json!({"name": "pier", "type": "production"}));
    says(&refused(&run), &["`create`", "--secret-output"]);
    world.done();
}

// Ping.

fn answered(status: &str) -> Value {
    json!({
        "status": status, "gateway_base_url": "https://u:s3cret-pw@edge.example/x?k=s3cret-k",
        "outbound": {
            "status": "healthy", "status_code": 200, "version": "2.4",
            "error": "see https://u:s3cret-pw@edge.example/?k=s3cret-k", "api_key": "s3cret-echo",
        },
        "inbound": {"status": "healthy", "error": ""}, "object": "deployment",
    })
}

#[test]
fn a_ping_fails_unless_the_deployment_is_healthy() {
    for (answer, code) in [
        (answered("healthy"), 0),
        (answered("partial"), 1),
        (answered("unhealthy"), 1),
        (without(answered("healthy"), "/status"), 1),
        // The SDK insists on an address.
        (without(answered("healthy"), "/gateway_base_url"), 0),
    ] {
        let world = world(1);
        list(&world, &[listed()]);
        let is_whole = answer["status"].is_string() && answer["gateway_base_url"].is_string();
        for _ in 0..if is_whole { 1 } else { 2 } {
            world.expect(Expect::get(one(1) + "/ping"), 200, answer.clone());
        }
        let run = run(&world, &["ping", "pier"]);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        let shown = serde_json::from_slice::<Value>(run.stdout()).unwrap_or_default();
        assert_eq!(shown["status"], answer["status"]);
        assert_eq!(shown["outbound"]["version"], "2.4");
        if code == 1 {
            says(&run.stderr_text(), &["the deployment pier", "healthy"]);
        }
        world.done();
    }
}

#[test]
fn a_ping_without_an_answer_says_nothing_of_a_change() {
    let world = world(1);
    list(&world, &[listed()]);
    world.expect(Expect::get(one(1) + "/ping"), 404, json!({}));
    let run = run(&world, &["ping", "pier"]);
    let error = failure(&run, 1);
    assert!(!error.contains("may already have acted"), "{error}");
    assert_eq!(run.stdout_text(), "");
    world.done();
}

#[test]
fn the_help_says_what_the_file_has() {
    let world = world(0);
    for command in ["create", "rotate-credentials"] {
        let args = ["airs", "gateway", "deployments", command, "--help"];
        let help = done(world.runner(&args).run());
        let help = help.stdout_text();
        says(
            &help,
            &[
                "JSON",
                "`client_auth`",
                "`credentials.password`",
                "`credentials.username`",
                "`id`",
            ],
        );
    }
    world.done();
}

/// The service may add something to the settings, but whom the deployment serves must not change without a word.
#[test]
fn a_known_setting_that_comes_by_itself_is_an_error_beside_another_change() {
    let bare = without(deployment(), "/auth_settings/allow_all_workspaces");
    let bare = without(bare, "/auth_settings/disable_portkey_gateway");
    let (address, new) = (
        "/auth_settings/gateway_base_url",
        "https://new.pier.example",
    );
    for (name, value, code) in [
        ("allow_all_workspaces", json!(0), 0),
        ("allow_all_workspaces", json!(1), 1),
        ("disable_portkey_gateway", json!(1), 1),
        ("berth_number", json!(4), 0),
    ] {
        let world = world(1);
        found_any(&world, &bare);
        let body = without(sent(), "/auth_settings/allow_all_workspaces");
        put(&world, with(body, address, new.into()));
        let after = with(bare.clone(), address, new.into());
        let after = with(after, &format!("/auth_settings/{name}"), value);
        // The SDK insists on what is still missing.
        get(&world, &after);
        get(&world, &after);
        let run = run(&world, &["update", "pier", "--gateway-base-url", new]);
        let said = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{name}: {said}");
        assert_eq!(said.contains("`auth_settings` is not"), code == 1, "{said}");
        world.done();
    }
}
