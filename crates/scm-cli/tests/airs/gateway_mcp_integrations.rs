//! `scm airs gateway mcp-integrations`: the MCP servers outside that the AI Gateway can reach.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/mcp-integrations";
const LAB: &str = "5e000000-0000-4000-8000-00000000000a";

pub(super) fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

pub(super) fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// As the list has it: `configurations` is a text there, and what is known of the server is beside it.
fn listed(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "organisation_id": uuid(900), "name": name, "slug": slug, "owner_id": uuid(901),
        "status": "active", "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "description": "Tools of the harbour", "type": "organisation", "workspace_id": null,
        "url": "https://tools.example/mcp", "auth_type": "none", "transport": "http", "workspaces_count": 2,
        "tags": {"team": "quay"}, "configurations": "{\"custom_headers\":{\"X-Tide\":\"s3cret-in-list-1\"}}",
        "metadata": {"title": "Tide tables", "server_name": "tides", "sync_status": "synced"},
        "object": "mcp-integration",
    })
}

fn without(mut item: Value, gone: &[&str]) -> Value {
    if let Some(fields) = item.as_object_mut() {
        fields.retain(|name, _| !gone.contains(&name.as_str()));
    }
    item
}

/// As `list` shows it.
fn shown(number: usize, name: &str, slug: &str) -> Value {
    without(listed(number, name, slug), &["configurations"])
}

/// As `get` returns it, with these `configurations`.
fn whole(configurations: Value) -> Value {
    let gone = ["organisation_id", "workspaces_count", "metadata"];
    let mut item = without(shown(1, "Buoy", "buoy"), &gone);
    item["configurations"] = configurations;
    item["secret_mappings"] = Value::Null;
    item["global_workspace_access"] = json!({"enabled": false});
    item
}

pub(super) fn buoy() -> Value {
    whole(json!({}))
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn signed_in_by(auth_type: &str, configurations: Value) -> Value {
    with(whole(configurations), "auth_type", auth_type.into())
}

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn at_page(world: &World, number: usize) -> Expect {
    Expect::get(PATH)
        .query("current_page", number.to_string())
        .query("page_size", "1000")
        .header("x-tsg-id", &*world.tenant.tsg_id)
}

fn page(world: &World, number: usize, items: &[Value], total: usize, has_more: Option<bool>) {
    let mut answer = json!({"object": "list", "total": total, "data": items});
    if let Some(has_more) = has_more {
        answer["has_more"] = has_more.into();
    }
    world.expect(at_page(world, number), 200, answer);
}

/// The search by name, which every command on an integration starts with.
pub(super) fn searched(world: &World) {
    page(world, 0, &[listed(1, "Buoy", "buoy")], 1, Some(false));
}

fn found(world: &World, item: &Value) {
    searched(world);
    world.expect(Expect::get(path(1)), 200, item.clone());
}

/// Runs `scm airs gateway mcp-integrations <words>`.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    // With a trace, which must not have a secret either.
    let args = [
        "airs",
        "gateway",
        "mcp-integrations",
        "--debug",
        "--output",
        "json",
    ];
    done(world.runner(&[&args, words].concat()).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn run_from(world: &World, words: &[&str], file: &Value) -> Run {
    run_with(
        world,
        &[words, &["--file", "-"]].concat(),
        &file.to_string(),
    )
}

/// What a change of `buoy` sends: all that it takes and that was read.
fn sent(description: &str) -> Value {
    json!({
        "name": "Buoy", "description": description, "tags": {"team": "quay"}, "configurations": {},
        "url": "https://tools.example/mcp", "auth_type": "none", "transport": "http",
    })
}

#[track_caller]
fn is_silent(run: &Run) {
    for text in [run.stdout_text(), run.stderr_text()] {
        assert!(!text.contains("s3cret"), "{text}");
    }
}

// Lists.

#[test]
fn a_list_is_read_from_page_zero_to_its_total_and_leaves_the_settings_out() {
    let world = world(1);
    let both = [listed(1, "Buoy", "buoy"), listed(2, "Lamp", "lamp")];
    page(&world, 0, &both[..1], 2, Some(true));
    page(&world, 1, &both[1..], 2, Some(false));
    let run = run(&world, &["list", "--all"]);
    assert_eq!(
        data(&run),
        json!([shown(1, "Buoy", "buoy"), shown(2, "Lamp", "lamp")])
    );
    is_silent(&run);
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let world = world(1);
    page(&world, 0, &[listed(1, "Buoy", "buoy")], 3, None);
    page(&world, 1, &[], 3, None);
    let error = failure(&run(&world, &["list", "--all"]), 1);
    assert!(error.contains("(1 of 3)"), "{error}");
    world.done();
}

#[test]
fn a_list_can_be_filtered() {
    let world = world(1);
    let filtered = at_page(&world, 0)
        .query("workspace_id", LAB)
        .query("tags", r#"{"team":"quay"}"#)
        .query("type", "workspace");
    let answer = json!({"object": "list", "total": 0, "data": []});
    world.expect(filtered, 200, answer);
    let words = [
        "list",
        "--all",
        "--in-workspace",
        LAB,
        "--tag",
        "team=quay",
        "--type",
        "workspace",
    ];
    assert_eq!(data(&run(&world, &words)), json!([]));
    world.done();
}

#[test]
fn one_is_found_by_its_name_slug_or_id() {
    let world = world(3);
    for word in ["Buoy", "buoy"] {
        found(&world, &buoy());
        assert_eq!(data(&run(&world, &["get", word])), buoy());
    }
    world.expect(Expect::get(path(1)), 200, buoy());
    searched(&world);
    assert_eq!(data(&run(&world, &["get", &uuid(1)])), buoy());
    world.done();
}

#[test]
fn two_with_one_name_want_an_id() {
    let world = world(1);
    let both = [listed(1, "Buoy", "buoy"), listed(2, "Buoy", "buoy-2")];
    page(&world, 0, &both, 2, None);
    let error = failure(&run(&world, &["delete", "Buoy", "--force"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

/// Seen with a real tenant, for one that nobody has set the access for.
#[test]
fn an_integration_without_global_access_can_be_read_and_changed() {
    let item = with(buoy(), "global_workspace_access", Value::Null);
    let world = world(2);
    found(&world, &item);
    assert_eq!(data(&run(&world, &["get", "Buoy"])), item);
    found(&world, &item);
    world.expect(Expect::put(path(1)).json(sent("Tugs")), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let run = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    assert_eq!(data(&run), after);
    world.done();
}

// Secrets.

/// With a word in each secret.
fn with_every_secret() -> Value {
    json!({
        "client_id": "tide-client", "client_secret": "s3cret-client-1", "oauth_client_id": "tide-oauth",
        "oauth_client_secret": "s3cret-oauth-2", "custom_headers": {"X-Tide": "s3cret-header-3"},
        "passthrough_header": {"x-berth": {"example": "s3cret-berth-4"}},
        "oauth_metadata": {"token_endpoint": "https://ada:s3cret-point-5@login.example", "deep": ["s3cret-deep-6"]},
        "harbour_pass": "s3cret-unknown-7", "nested": {"deeper": "s3cret-nested-8"},
    })
}

#[test]
fn no_secret_is_shown() {
    let settings = with_every_secret();
    let text = Value::from(settings.to_string());
    assert!(text.is_string());
    let mut item = whole(settings);
    item["url"] = "https://ada:s3cret-user-9@tools.example/mcp?token=s3cret-query-10".into();
    let world = world(3);
    let mut in_list = listed(1, "Buoy", "buoy");
    in_list["url"] = item["url"].clone();
    page(&world, 0, &[in_list], 1, None);
    let list = run(&world, &["list", "--all"]);
    data(&list);
    found(&world, &item);
    let get = run(&world, &["get", "Buoy"]);
    let shown = data(&get);
    found(&world, &item);
    let export = run(&world, &["export", "Buoy"]);
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    for run in [&list, &get, &export] {
        is_silent(run);
    }
    assert!(!traced(&world).contains("s3cret"));
    let settings = &shown["configurations"];
    assert_eq!(settings["client_id"], "tide-client");
    assert_eq!(settings["custom_headers"], json!({"X-Tide": "[redacted]"}));
    assert_eq!(
        settings["passthrough_header"],
        json!({"x-berth": "[redacted]"})
    );
    assert_eq!(settings["harbour_pass"], "[redacted]");
    assert_eq!(settings["oauth_metadata"], "[redacted]");
    assert!(
        shown["url"].as_str().unwrap().contains("tools.example/mcp"),
        "{shown}"
    );
    world.done();
}

/// Some servers want a key in the path of their address.
#[test]
fn a_key_in_the_path_of_an_address_is_hidden_and_goes_back() {
    let url = "https://tools.example/s/s3cret8key9in0path/mcp";
    let item = with(buoy(), "url", url.into());
    let world = world(3);
    page(
        &world,
        0,
        &[with(listed(1, "Buoy", "buoy"), "url", url.into())],
        1,
        None,
    );
    let list = run(&world, &["list", "--all"]);
    assert_eq!(data(&list)[0]["url"], "[redacted]");
    found(&world, &item);
    let body = with(sent("Tugs"), "url", url.into());
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let update = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    data(&update);
    // One without a key takes its place.
    found(&world, &after);
    let body = with(sent("Tugs"), "url", "https://new.example/mcp".into());
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let last = with(after, "url", "https://new.example/mcp".into());
    world.expect(Expect::get(path(1)), 200, last.clone());
    let words = ["update", "Buoy", "--url", "https://new.example/mcp"];
    let moved = run(&world, &words);
    assert_eq!(data(&moved), last);
    for run in [&list, &update, &moved] {
        is_silent(run);
    }
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// Other users see the command line.
#[test]
fn a_password_in_an_address_is_no_flag_value() {
    let world = world(0);
    let words = [
        "update",
        "Buoy",
        "--url",
        "https://ada:s3cret-typed@tools.example",
    ];
    let error = failure(&run(&world, &words), 2);
    assert!(error.contains("--url"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}

/// `scm` hides such an address, so it is no flag value either.
#[test]
fn an_address_with_a_key_in_its_path_is_no_flag_value() {
    let url = "https://tools.example/s/s3cret8key9in0path/mcp";
    let world = world(0);
    let create = NEW.map(|word| {
        if word.starts_with("https://") {
            url
        } else {
            word
        }
    });
    for words in [&create[..], &["update", "Buoy", "--url", url]] {
        for more in [&[][..], &["--dry-run"]] {
            let run = run(&world, &[words, more].concat());
            let error = failure(&run, 2);
            assert!(error.contains("`--url`"), "{error}");
            assert!(error.contains("key in its path"), "{error}");
            assert!(error.contains("--file"), "{error}");
            is_silent(&run);
        }
    }
    let mut file = new_body(&world);
    file.as_object_mut().unwrap().remove("organisation_id");
    file["url"] = url.into();
    let dry = run_from(&world, &["create", "--dry-run"], &file);
    assert_eq!(data(&dry)["url"], "[redacted]");
    is_silent(&dry);
    world.done();
}

/// The service can repeat a header, for example when it says why it could not sign in.
#[test]
fn a_secret_that_only_the_list_was_asked_for_is_hidden_where_it_is_repeated() {
    let mut item = listed(1, "Buoy", "buoy");
    item["configurations"] = json!({"custom_headers": {"X-Tide": "s3cret-9"}})
        .to_string()
        .into();
    item["metadata"]["sync_error"] = "server refused X-Tide: s3cret-9".into();
    let world = world(2);
    page(&world, 0, &[item.clone()], 1, None);
    let list = run(&world, &["list", "--all"]);
    let shown = &data(&list)[0];
    assert_eq!(
        shown["metadata"]["sync_error"],
        "server refused X-Tide: [redacted]"
    );
    assert!(shown.get("configurations").is_none(), "{shown}");
    page(&world, 0, &[item], 1, None);
    let mut there = metadata();
    there["sync_error"] = "server refused X-Tide: s3cret-9".into();
    world.expect(
        Expect::get(format!("{}/metadata", path(1))),
        200,
        there.clone(),
    );
    let metadata = run(&world, &["show-metadata", "Buoy"]);
    assert_eq!(
        data(&metadata)["sync_error"],
        "server refused X-Tide: [redacted]"
    );
    for run in [&list, &metadata] {
        is_silent(run);
    }
    world.done();
}

/// Also if only a part of the address is there, or another form of it.
#[test]
fn a_key_in_the_path_of_an_address_is_hidden_in_the_texts_about_the_server() {
    let url = "https://tools.example/s/s3cret77/mcp";
    for text in [
        "404 for POST /s/s3cret77/mcp",
        "404 from https://tools.example:443/s/s3cret77/mcp/",
        "404 from https://tools.example/s/s3cret77/mcp",
    ] {
        let mut there = metadata();
        there["sync_error"] = text.into();
        let world = world(3);
        let item = with(listed(1, "Buoy", "buoy"), "url", url.into());
        let item = with(item, "metadata", there.clone());
        page(&world, 0, std::slice::from_ref(&item), 1, None);
        let list = run(&world, &["list", "--all"]);
        page(&world, 0, std::slice::from_ref(&item), 1, None);
        let whole = with(with(buoy(), "url", url.into()), "metadata", there.clone());
        world.expect(Expect::get(path(1)), 200, whole);
        let get = run(&world, &["get", "Buoy"]);
        page(&world, 0, &[item], 1, None);
        world.expect(Expect::get(format!("{}/metadata", path(1))), 200, there);
        let metadata = run(&world, &["show-metadata", "Buoy"]);
        for run in [&list, &get, &metadata] {
            data(run);
            assert!(run.stdout_text().contains("404 f"), "{}", run.stdout_text());
            is_silent(run);
        }
        world.done();
    }
}

#[test]
fn the_names_in_a_vault_are_shown_and_sent_back() {
    let mapping = json!({
        "target_field": "configurations.client_secret", "secret_reference_id": "vault-1",
        "secret_key": "harbour/buoy",
    });
    let item = signed_in_by("oauth_client_credentials", json!({"client_id": "tide"}));
    let mut as_read = mapping.clone();
    as_read["id"] = uuid(7).into();
    let item = with(item, "secret_mappings", json!([as_read]));
    let world = world(2);
    found(&world, &item);
    let got = data(&run(&world, &["get", "Buoy"]));
    assert_eq!(got["secret_mappings"][0]["secret_key"], "harbour/buoy");
    found(&world, &item);
    let mut body = sent("Tugs");
    body["auth_type"] = "oauth_client_credentials".into();
    body["configurations"] = json!({"client_id": "tide"});
    body["secret_mappings"] = json!([mapping]);
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after.clone());
    let changed = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    assert_eq!(data(&changed), after);
    world.done();
}

// Create.

const NEW: [&str; 11] = [
    "create",
    "--name",
    "Buoy",
    "--slug",
    "buoy",
    "--url",
    "https://tools.example/mcp",
    "--auth-type",
    "none",
    "--transport",
    "http",
];

fn new_body(world: &World) -> Value {
    json!({
        "name": "Buoy", "slug": "buoy", "organisation_id": world.tenant.tsg_id,
        "url": "https://tools.example/mcp", "auth_type": "none", "transport": "http",
    })
}

#[test]
fn one_without_a_sign_in_needs_no_file() {
    let world = world(1);
    let receipt = json!({"id": uuid(1), "slug": "buoy", "object": "mcp-integration"});
    world.expect(Expect::post(PATH).json(new_body(&world)), 200, receipt);
    world.expect(Expect::get(path(1)), 200, buoy());
    let run = run(&world, &NEW);
    assert_eq!(data(&run), buoy());
    assert!(
        run.stderr_text()
            .contains("created the MCP integration Buoy")
    );
    world.done();
}

#[test]
fn a_file_has_the_secrets_the_workspace_and_the_tags() {
    let file = json!({
        "name": "Buoy", "slug": "buoy", "url": "https://tools.example/mcp", "auth_type": "headers",
        "transport": "sse", "workspace_id": LAB, "tags": {"team": "quay"}, "description": null,
        "configurations": {"custom_headers": {"X-Tide": "s3cret-tide-1"}},
    });
    let world = world(1);
    let mut body = file.clone();
    body["organisation_id"] = world.tenant.tsg_id.as_str().into();
    body.as_object_mut().unwrap().remove("description");
    world.expect(
        Expect::post(PATH).json(body.clone()),
        200,
        json!({"id": uuid(1)}),
    );
    let mut made = signed_in_by("headers", file["configurations"].clone());
    made["workspace_id"] = LAB.into();
    made["type"] = "workspace".into();
    made["transport"] = "sse".into();
    made["description"] = Value::Null;
    world.expect(Expect::get(path(1)), 200, made);
    let run = run_from(&world, &["create"], &file);
    assert_eq!(data(&run)["workspace_id"], LAB);
    is_silent(&run);
    assert!(!traced(&world).contains("s3cret"));
    let dry = run_from(&world, &["create", "--dry-run"], &file);
    body["configurations"]["custom_headers"]["X-Tide"] = "[redacted]".into();
    assert_eq!(data(&dry), body);
    world.done();
}

#[test]
fn what_a_new_one_needs_is_named_before_anything_is_sent() {
    let whole = json!({
        "name": "Buoy", "slug": "buoy", "url": "https://tools.example/mcp", "auth_type": "none",
        "transport": "http",
    });
    for field in ["name", "slug", "url", "auth_type", "transport"] {
        let mut file = whole.clone();
        file.as_object_mut().unwrap().remove(field);
        let world = world(0);
        let error = failure(&run_from(&world, &["create"], &file), 1);
        assert!(error.contains(&format!("`{field}` is required")), "{error}");
        world.done();
    }
}

/// No later change without a file would be possible either.
#[test]
fn a_new_one_that_signs_in_with_headers_needs_them() {
    let world = world(0);
    let words = NEW.map(|word| if word == "none" { "headers" } else { word });
    for more in [&[][..], &["--dry-run"]] {
        let error = failure(&run(&world, &[&words, more].concat()), 1);
        assert!(error.contains("`auth_type`"), "{error}");
        assert!(error.contains("configurations.custom_headers"), "{error}");
        assert!(error.contains("--file"), "{error}");
    }
    let mut file = new_body(&world);
    file.as_object_mut().unwrap().remove("organisation_id");
    file["auth_type"] = "headers".into();
    for (field, value) in [
        (
            "secret_mappings",
            json!([{"target_field": "custom_headers.X-Tide", "secret_reference_id": "vault-1"}]),
        ),
        (
            "configurations",
            json!({"passthrough_headers": {"x-berth": "x-berth"}}),
        ),
    ] {
        let file = with(file.clone(), field, value);
        data(&run_from(&world, &["create", "--dry-run"], &file));
    }
    // No document says that a new one can be without any.
    for name in ["custom_headers", "headers"] {
        let file = with(file.clone(), "configurations", json!({name: null}));
        let error = failure(&run_from(&world, &["create", "--dry-run"], &file), 1);
        assert!(error.contains("configurations.custom_headers"), "{error}");
    }
    world.done();
}

/// The service gives one code for three causes, also for a server that it cannot reach. A real tenant gave it for
/// another address of a server that was not on the allowlist yet.
#[test]
fn a_refused_host_names_the_causes_for_a_new_integration_and_a_change() {
    let refused = json!({"success": false, "data": {"message": "no", "errorCode": "AB01"}});
    let world = world(2);
    world.expect(Expect::post(PATH).any_body(), 400, refused.clone());
    let error = failure(&run(&world, &NEW), 1);
    assert!(error.contains("cannot be resolved"), "{error}");
    found(&world, &buoy());
    world.expect(Expect::put(path(1)).any_body(), 400, refused);
    let error = failure(&run(&world, &["update", "Buoy", "--description", "x"]), 1);
    assert!(error.contains("cannot be resolved"), "{error}");
    assert!(error.contains("egress-allowlist list"), "{error}");
    world.done();
}

#[test]
fn a_missing_grant_names_the_root_of_the_tenant() {
    let world = world(2);
    let refused = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    // The SDK signs in again and tries once more.
    world.expect(at_page(&world, 0).times(2), 403, refused);
    let error = failure(&run(&world, &["list", "--all"]), 1);
    assert!(error.contains("tenant's root"), "{error}");
    world.done();
}

#[test]
fn a_lost_answer_to_create_is_not_followed_by_another_request() {
    let world = world(1);
    world.expect(Expect::post(PATH).any_body(), 500, json!({}));
    let error = failure(&run(&world, &NEW), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

// Changes.

/// Nobody says whether the service keeps what a change leaves out.
#[test]
fn a_change_sends_what_it_does_not_name_with_the_secrets_that_were_read() {
    let settings = with_every_secret();
    let item = whole(settings.clone());
    let world = world(1);
    found(&world, &item);
    let body = with(sent("Tugs"), "configurations", settings);
    world.expect(Expect::put(path(1)).json(body), 200, json!({"id": uuid(1)}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after);
    let run = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    assert_eq!(data(&run)["description"], "Tugs");
    is_silent(&run);
    world.done();
}

/// The form of a real tenant, which no document has: the settings for signing in are in an object of their own, with
/// the secret in the clear.
fn signed_in_with_client(secret: Value) -> Value {
    signed_in_by(
        "oauth_client_credentials",
        json!({
            "oauth_client_credentials": {
                "client_id": "tide-client", "client_secret": secret,
                "token_endpoint": "https://login.example/token",
            },
            "external_auth_config": {
                "issuer": "https://login.example/", "jwks_uri": "https://login.example/keys?sig=s3cret-sig-1",
                "extra": "s3cret-extra-1",
            },
            "headers": {}, "passthrough_headers": {}, "request_timeout": null,
        }),
    )
}

#[test]
fn settings_in_an_object_of_their_own_are_shown_without_secrets_and_go_back() {
    let world = world(2);
    let item = signed_in_with_client("s3cret-client-1".into());
    found(&world, &item);
    let got = run(&world, &["get", "Buoy"]);
    let settings = &data(&got)["configurations"];
    assert_eq!(
        settings["oauth_client_credentials"],
        json!({
            "client_id": "tide-client", "client_secret": "[redacted]",
            "token_endpoint": "https://login.example/token",
        })
    );
    assert_eq!(
        settings["external_auth_config"],
        json!({
            "issuer": "https://login.example/", "jwks_uri": "[redacted]", "extra": "[redacted]",
        })
    );
    is_silent(&got);

    found(&world, &item);
    let mut body = sent("Tugs");
    body["auth_type"] = "oauth_client_credentials".into();
    body["configurations"] = item["configurations"].clone();
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after);
    let changed = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    assert_eq!(data(&changed)["description"], "Tugs");
    is_silent(&changed);
    world.done();
}

#[test]
fn headers_under_their_other_name_are_hidden_and_go_back() {
    let world = world(2);
    let item = signed_in_by("headers", json!({"headers": {"X-Tide": "s3cret-tide-1"}}));
    found(&world, &item);
    let got = run(&world, &["get", "Buoy"]);
    assert_eq!(
        data(&got)["configurations"]["headers"],
        json!({"X-Tide": "[redacted]"})
    );
    is_silent(&got);
    found(&world, &item);
    let words = ["update", "Buoy", "--description", "Tugs", "--dry-run"];
    is_silent(&run(&world, &words));
    world.done();
}

/// The service reports ways to sign in that the vendor's documents do not have for a request.
#[test]
fn a_way_to_sign_in_that_only_the_service_names_goes_back() {
    let mut item = signed_in_by(
        "oauth_client_credentials",
        json!({"client_secret": "s3cret-1a"}),
    );
    item["transport"] = "interactive".into();
    let world = world(1);
    found(&world, &item);
    let words = ["update", "Buoy", "--description", "Tugs", "--dry-run"];
    let body = data(&run(&world, &words));
    assert_eq!(body["auth_type"], "oauth_client_credentials");
    assert_eq!(body["transport"], "interactive");
    world.done();
}

#[test]
fn a_change_that_could_erase_a_secret_is_refused() {
    let cases = [
        (
            signed_in_by("headers", json!({"custom_headers": {"X-Tide": "*****"}})),
            "configurations.custom_headers",
        ),
        (
            whole(json!({"client_secret": "ab****yz"})),
            "configurations.client_secret",
        ),
        (
            whole(json!({"harbour": {"pass": "ab****yz"}})),
            "configurations.harbour",
        ),
        // A header without its value.
        (
            signed_in_by(
                "headers",
                json!({"custom_headers": {"X-Berth": "s3cret-1b", "X-Tide": ""}}),
            ),
            "configurations.custom_headers.X-Tide",
        ),
        (
            signed_in_by("headers", json!({"custom_headers": {"X-Tide": null}})),
            "configurations.custom_headers.X-Tide",
        ),
        // The service says how it signs in, and does not show with what.
        (
            signed_in_by("headers", json!({})),
            "configurations.custom_headers",
        ),
        (
            signed_in_by("oauth_client_credentials", json!({"scope": "read"})),
            "configurations.client_secret",
        ),
        (
            signed_in_with_client(Value::Null),
            "`configurations.oauth_client_credentials.client_secret`",
        ),
        (
            signed_in_with_client("".into()),
            "`configurations.oauth_client_credentials.client_secret`",
        ),
        // The place is known without an ID in it too.
        (
            signed_in_by(
                "oauth_client_credentials",
                json!({"oauth_client_credentials": {"scope": "read"}}),
            ),
            "`configurations.oauth_client_credentials.client_secret`",
        ),
        // The name that the service uses.
        (
            signed_in_by("headers", json!({"headers": {}})),
            "`configurations.headers`",
        ),
        (
            signed_in_with_client("ab****yz".into()),
            "configurations.oauth_client_credentials",
        ),
        (
            signed_in_by("headers", json!({"headers": {"X-Tide": ""}})),
            "configurations.headers.X-Tide",
        ),
        (
            whole(json!({"client_id": "tide"})),
            "configurations.client_secret",
        ),
        (
            whole(json!({"oauth_client_id": "tide", "client_secret": "s3cret-other-1"})),
            "configurations.oauth_client_secret",
        ),
    ];
    for (item, field) in cases {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            found(&world, &item);
            let words = [&["update", "Buoy", "--description", "Tugs"], more].concat();
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(field), "{item}: {error}");
            assert!(error.contains("--file"), "{error}");
            world.done();
        }
    }
}

/// These have nothing that a change could lose.
#[test]
fn a_way_to_sign_in_without_a_secret_does_not_stop_a_change() {
    for item in [
        signed_in_by("oauth_auto", json!({})),
        // One header is in a vault.
        with(
            signed_in_by("headers", json!({})),
            "secret_mappings",
            json!([{"target_field": "configurations.custom_headers.X-Tide", "secret_reference_id": "vault-1"}]),
        ),
        with(
            signed_in_by("headers", json!({"custom_headers": {"X-Tide": ""}})),
            "secret_mappings",
            json!([{"target_field": "custom_headers.x-tide", "secret_reference_id": "vault-1"}]),
        ),
        // The service shows the secret, whatever else it has.
        signed_in_by(
            "oauth_client_credentials",
            json!({"client_id": "tide", "client_secret": "s3cret-1c", "oauth_client_credentials": {}}),
        ),
        with(
            signed_in_with_client(Value::Null),
            "secret_mappings",
            json!([{
                "target_field": "configurations.oauth_client_credentials.client_secret",
                "secret_reference_id": "vault-1",
            }]),
        ),
        // The gateway passes on what a request has.
        signed_in_by(
            "headers",
            json!({"passthrough_header": {"x-berth": {"type": "string"}}}),
        ),
        signed_in_by(
            "headers",
            json!({"passthrough_headers": {"x-berth": "x-berth"}}),
        ),
    ] {
        let world = world(1);
        found(&world, &item);
        let words = ["update", "Buoy", "--description", "Tugs", "--dry-run"];
        data(&run(&world, &words));
        world.done();
    }
}

#[test]
fn a_file_that_has_the_secret_or_says_that_there_is_none_makes_the_change_possible() {
    let world = world(2);
    let item = whole(json!({"client_id": "tide"}));
    for secret in [json!("s3cret-client-2"), Value::Null] {
        found(&world, &item);
        let settings = json!({"client_id": "tide", "client_secret": secret});
        let mut body = with(sent("Tugs"), "configurations", settings.clone());
        body["description"] = "Tugs".into();
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        let after = with(whole(settings), "description", "Tugs".into());
        world.expect(Expect::get(path(1)), 200, after);
        let file = json!({"description": "Tugs", "configurations": {"client_secret": secret}});
        let run = run_from(&world, &["update", "Buoy"], &file);
        data(&run);
        is_silent(&run);
    }
    world.done();
}

/// Changes `item` with a file that has these `configurations` too. `sent` are those of the request, and `after` those
/// that the service shows then.
#[track_caller]
fn changed_from(item: &Value, given: &Value, sent_settings: &Value, after: &Value) {
    for verb in ["update", "import"] {
        let world = world(1);
        found(&world, item);
        let mut body = with(sent("Tugs"), "configurations", sent_settings.clone());
        body["auth_type"] = item["auth_type"].clone();
        world.expect(Expect::put(path(1)).json(body), 200, json!({}));
        let after = with(item.clone(), "configurations", after.clone());
        let after = with(after, "description", "Tugs".into());
        world.expect(Expect::get(path(1)), 200, after);
        let run = if verb == "update" {
            let file = json!({"description": "Tugs", "configurations": given});
            run_from(&world, &["update", "Buoy"], &file)
        } else {
            // A whole item, as an export has it.
            let mut settings = item["configurations"].clone();
            merge(&mut settings, given);
            let file = with(item.clone(), "configurations", settings);
            let file = json!([with(file, "description", "Tugs".into())]);
            run_from(&world, &["import"], &file)
        };
        data(&run);
        is_silent(&run);
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

fn merge(settings: &mut Value, given: &Value) {
    match (settings, given) {
        (Value::Object(settings), Value::Object(given)) => {
            for (name, value) in given {
                merge(settings.entry(name).or_insert(Value::Null), value);
            }
        }
        (settings, given) => *settings = given.clone(),
    }
}

/// In another place, the service could drop it, and the one that it has would be sent back blank.
#[test]
fn a_client_secret_counts_only_where_the_tenant_keeps_it() {
    let mut without = signed_in_with_client(Value::Null);
    let client = without["configurations"]["oauth_client_credentials"].as_object_mut();
    client.unwrap().remove("client_secret");
    for item in [
        signed_in_with_client(Value::Null),
        signed_in_with_client("".into()),
        without,
    ] {
        for given in [json!("s3cret-client-2"), Value::Null] {
            let world = world(1);
            found(&world, &item);
            let file = json!({"description": "Tugs", "configurations": {"client_secret": given}});
            let run = run_from(&world, &["update", "Buoy"], &file);
            let error = failure(&run, 1);
            let place = "`configurations.oauth_client_credentials.client_secret`";
            assert!(error.contains(place), "{error}");
            is_silent(&run);
            world.done();

            let mut settings = item["configurations"].clone();
            settings["oauth_client_credentials"]["client_secret"] = given.clone();
            // The service shows no more of one that is not there than before.
            let now = if given.is_null() {
                &item["configurations"]
            } else {
                &settings
            };
            let given = json!({"oauth_client_credentials": {"client_secret": given}});
            changed_from(&item, &given, &settings, now);
        }
    }
}

/// The same without an ID in the object, which would stop the change too.
#[test]
fn null_for_a_client_secret_counts_only_where_a_secret_does() {
    let item = |settings| signed_in_by("oauth_client_credentials", settings);
    let object = json!({"scope": "read", "client_secret": null});
    let file = json!({"description": "Tugs", "configurations": {"client_secret": null}});
    let world = world(2);
    found(&world, &item(json!({"oauth_client_credentials": object})));
    let error = failure(&run_from(&world, &["update", "Buoy"], &file), 1);
    let place = "`configurations.oauth_client_credentials.client_secret`";
    assert!(error.contains(place), "{error}");
    // This service has a place for it beside the object too.
    let both = json!({"oauth_client_credentials": object, "client_secret": null});
    found(&world, &item(both));
    data(&run_from(&world, &["update", "Buoy", "--dry-run"], &file));
    world.done();
}

/// Whatever the way to sign in is called: an ID is of no use without its secret.
#[test]
fn a_nested_client_id_without_its_secret_stops_a_change() {
    for (auth_type, object, client) in [
        (
            "interactive",
            "oauth_client_credentials",
            json!({"client_id": "tide", "client_secret": null}),
        ),
        (
            "oauth_auto",
            "oauth_client_credentials",
            json!({"client_id": "tide"}),
        ),
        (
            "oauth_auto",
            "external_auth_config",
            json!({"client_id": "tide"}),
        ),
    ] {
        let item = signed_in_by(auth_type, json!({object: client}));
        let world = world(1);
        found(&world, &item);
        let words = ["update", "Buoy", "--description", "Tugs"];
        let error = failure(&run(&world, &words), 1);
        let place = format!("`configurations.{object}.client_secret`");
        assert!(error.contains(&place), "{error}");
        world.done();
        let mut settings = json!({object: client});
        settings[object]["client_secret"] = Value::Null;
        let given = json!({object: {"client_secret": null}});
        changed_from(&item, &given, &settings, &settings);
    }
}

/// Null is the word of the user, also about a secret that the service shows.
#[test]
fn null_takes_a_client_secret_away_that_the_service_shows() {
    let item = signed_in_with_client("s3cret-client-1".into());
    let mut settings = item["configurations"].clone();
    settings["oauth_client_credentials"]["client_secret"] = Value::Null;
    let given = json!({"oauth_client_credentials": {"client_secret": null}});
    changed_from(&item, &given, &settings, &settings);
    let item = whole(json!({"client_id": "tide", "client_secret": "s3cret-client-1"}));
    let settings = json!({"client_id": "tide", "client_secret": null});
    changed_from(&item, &json!({"client_secret": null}), &settings, &settings);
}

/// The SDK takes no null for the two names that the vendor's documents have.
#[test]
fn null_says_that_there_are_no_headers() {
    let empty = json!({"headers": {}, "passthrough_headers": {}});
    let nulled = json!({"headers": null, "passthrough_headers": {}});
    for (auth_type, before, given, sent, after) in [
        ("headers", &empty, json!({"headers": null}), &nulled, &empty),
        (
            "headers",
            &empty,
            json!({"headers": null}),
            &nulled,
            &nulled,
        ),
        (
            "headers",
            &json!({}),
            json!({"custom_headers": null}),
            &json!({}),
            &json!({}),
        ),
        (
            "headers",
            &json!({"custom_headers": {}}),
            json!({"custom_headers": null}),
            &json!({}),
            &json!({"custom_headers": {}}),
        ),
        (
            "headers",
            &json!({"custom_headers": {"X-Tide": "s3cret-tide-1"}}),
            json!({"custom_headers": null}),
            &json!({}),
            &json!({"custom_headers": {}}),
        ),
        (
            "none",
            &json!({"passthrough_header": {"x-berth": {"type": "string"}}}),
            json!({"passthrough_header": null}),
            &json!({}),
            &json!({}),
        ),
    ] {
        changed_from(
            &signed_in_by(auth_type, before.clone()),
            &given,
            sent,
            after,
        );
    }
    // Either name takes real ones: nobody says that the one of the answer is that of a request.
    for name in ["custom_headers", "headers"] {
        let world = world(1);
        found(&world, &signed_in_by("headers", empty.clone()));
        let settings = json!({name: {"X-Tide": "s3cret-tide-1"}});
        let file = json!({"description": "Tugs", "configurations": settings});
        data(&run_from(&world, &["update", "Buoy", "--dry-run"], &file));
        world.done();
    }
    // Those that the gateway only passes on say nothing about the others.
    let world = world(1);
    found(&world, &signed_in_by("headers", empty));
    let file = json!({"description": "Tugs", "configurations": {"passthrough_headers": null}});
    let error = failure(&run_from(&world, &["update", "Buoy"], &file), 1);
    assert!(error.contains("`configurations.headers`"), "{error}");
    world.done();
}

/// The user would believe that a secret is gone which is still there.
#[test]
fn null_for_the_name_of_the_headers_that_the_tenant_does_not_use_is_refused() {
    let real = json!({"X-Tide": "s3cret-tide-1"});
    for (null, used) in [
        ("custom_headers", "headers"),
        ("headers", "custom_headers"),
        ("passthrough_header", "passthrough_headers"),
        ("passthrough_headers", "passthrough_header"),
    ] {
        // The service can show the other name too.
        for beside in [None, Some(json!({}))] {
            let mut settings = json!({used: real});
            if let Some(beside) = beside {
                settings[null] = beside;
            }
            let item = signed_in_by("headers", settings);
            for verb in ["update", "import"] {
                for given in [json!({null: null}), json!({null: null, used: {}})] {
                    let world = world(1);
                    found(&world, &item);
                    let file = json!({"description": "Tugs", "configurations": given});
                    let (run, error) = if verb == "update" {
                        let run = run_from(&world, &["update", "Buoy"], &file);
                        let error = failure(&run, 1);
                        (run, error)
                    } else {
                        let file = json!([with(file, "name", "Buoy".into())]);
                        let run = run_from(&world, &["import"], &file);
                        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
                        let report = run.stdout_text().into_owned();
                        (run, report)
                    };
                    let place = format!("`configurations.{used}`");
                    assert!(error.contains(&place), "{error}");
                    is_silent(&run);
                    world.done();
                }
            }
            // The way that the error names.
            let world = world(1);
            found(&world, &item);
            let file = json!({"auth_type": "none", "configurations": {null: null, used: null}});
            data(&run_from(&world, &["update", "Buoy", "--dry-run"], &file));
            world.done();
        }
        // A file with the headers says what is to be there.
        let world = world(1);
        found(&world, &signed_in_by("headers", json!({used: real})));
        let file = json!({"description": "Tugs", "configurations": {null: null, used: real}});
        data(&run_from(&world, &["update", "Buoy", "--dry-run"], &file));
        world.done();
    }
}

/// The SDK takes no null for `custom_headers`, and a real tenant has the headers under the other name.
#[test]
fn a_null_beside_the_headers_does_not_make_an_integration_unreadable() {
    let settings = json!({"custom_headers": null, "headers": {"X-Tide": "s3cret-tide-1"}});
    let item = signed_in_by("headers", settings);
    let world = world(1);
    searched(&world);
    world.expect(Expect::get(path(1)).times(2), 200, item.clone());
    let mut body = with(sent("Tugs"), "auth_type", "headers".into());
    body["configurations"] = json!({"headers": {"X-Tide": "s3cret-tide-1"}});
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)).times(2), 200, after);
    let run = run(&world, &["update", "Buoy", "--description", "Tugs"]);
    let shown = data(&run);
    assert_eq!(shown["configurations"]["headers"]["X-Tide"], "[redacted]");
    is_silent(&run);
    world.done();
}

/// Each way out that an error names has to work.
#[test]
fn the_advice_for_a_secret_that_is_not_shown_leads_to_no_second_error() {
    let secret = "null for it";
    let auth_type = "another `auth_type`";
    let object = "for `configurations.oauth_client_credentials`";
    let nested = json!({"oauth_client_credentials": {"client_secret": null}});
    for (item, says, never, files) in [
        // Another way to sign in would leave the ID without its secret, and no object at all this way without one.
        (
            signed_in_with_client(Value::Null),
            &[secret][..],
            &[auth_type, object, "another `"][..],
            vec![json!({"configurations": nested})],
        ),
        (
            with(
                signed_in_with_client(Value::Null),
                "auth_type",
                "none".into(),
            ),
            &[secret, object],
            &["another `"],
            vec![
                json!({"configurations": nested}),
                json!({"configurations": {"oauth_client_credentials": null}}),
            ],
        ),
        (
            signed_in_by(
                "oauth_client_credentials",
                json!({"oauth_client_credentials": {"scope": "read"}}),
            ),
            &[secret, auth_type],
            &[object],
            vec![
                json!({"configurations": nested}),
                json!({"auth_type": "none"}),
            ],
        ),
        (
            signed_in_by("headers", json!({"headers": {}})),
            &[secret, auth_type],
            &[],
            vec![
                json!({"configurations": {"headers": null}}),
                json!({"auth_type": "none"}),
            ],
        ),
        (
            signed_in_by(
                "oauth_client_credentials",
                json!({"oauth_client_id": "tide"}),
            ),
            &["`configurations.oauth_client_secret`", secret],
            &["another `"],
            vec![json!({"configurations": {"oauth_client_secret": null}})],
        ),
    ] {
        let world = world(1 + files.len());
        found(&world, &item);
        let words = ["update", "Buoy", "--description", "Tugs"];
        let error = failure(&run(&world, &words), 1);
        for text in says {
            assert!(error.contains(text), "{text}: {error}");
        }
        for text in never {
            assert!(!error.contains(text), "{text}: {error}");
        }
        for file in files {
            found(&world, &item);
            let file = with(file, "description", "Tugs".into());
            data(&run_from(&world, &["update", "Buoy", "--dry-run"], &file));
        }
        world.done();
    }
}

/// A header that is still there after it was taken away is no success.
#[test]
fn headers_that_stay_are_an_error() {
    let settings = json!({"custom_headers": {"X-Tide": "s3cret-tide-1"}});
    let item = whole(settings);
    let world = world(1);
    found(&world, &item);
    world.expect(Expect::put(path(1)).json(sent("Tugs")), 200, json!({}));
    let after = with(item, "description", "Tugs".into());
    world.expect(Expect::get(path(1)), 200, after);
    let file = json!({"description": "Tugs", "configurations": {"custom_headers": null}});
    let run = run_from(&world, &["update", "Buoy"], &file);
    let error = failure(&run, 1);
    assert!(error.contains("`configurations`"), "{error}");
    is_silent(&run);
    world.done();
}

/// The service can show null or an empty text itself, which does not say that there is none. A file does.
#[test]
fn a_file_decides_about_a_secret_that_the_service_shows_blank() {
    for blank in [Value::Null, json!("")] {
        for (auth_type, settings, given) in [
            (
                "none",
                json!({"client_id": "tide", "client_secret": blank}),
                [
                    json!({"client_secret": null}),
                    json!({"client_secret": "s3cret-client-2"}),
                ],
            ),
            (
                "headers",
                json!({"custom_headers": {"X-Tide": blank}}),
                [
                    json!({"custom_headers": {"X-Tide": null}}),
                    json!({"custom_headers": {"X-Tide": "s3cret-tide-2"}}),
                ],
            ),
        ] {
            let item = signed_in_by(auth_type, settings.clone());
            for given in given {
                let world = world(1);
                found(&world, &item);
                let mut wanted = settings.clone();
                for (name, value) in given.as_object().unwrap() {
                    wanted[name] = value.clone();
                }
                let mut body = with(sent("Tugs"), "configurations", wanted.clone());
                body["auth_type"] = auth_type.into();
                world.expect(Expect::put(path(1)).json(body), 200, json!({}));
                // What was denied stays blank.
                let is_denied = !given.to_string().contains("s3cret");
                let now = if is_denied { &settings } else { &wanted };
                let after = with(item.clone(), "configurations", now.clone());
                let after = with(after, "description", "Tugs".into());
                world.expect(Expect::get(path(1)), 200, after);
                let file = json!({"description": "Tugs", "configurations": given});
                let run = run_from(&world, &["update", "Buoy"], &file);
                data(&run);
                is_silent(&run);
                world.done();
            }
            // An empty text says no more than the service does, and what is so already sends nothing.
            let world = world(2);
            found(&world, &item);
            let blank = json!({"client_secret": "", "custom_headers": {"X-Tide": ""}});
            let name = settings.as_object().unwrap().keys().next_back().unwrap();
            let file = json!({"description": "Tugs", "configurations": {name: blank[name]}});
            failure(&run_from(&world, &["update", "Buoy"], &file), 1);
            found(&world, &item);
            let same = run_from(
                &world,
                &["update", "Buoy"],
                &json!({"configurations": settings}),
            );
            data(&same);
            assert!(same.stderr_text().contains("nothing changed"));
            world.done();
        }
    }
}

#[test]
fn null_in_a_file_takes_away_tags_and_the_description() {
    let world = world(1);
    found(&world, &buoy());
    let body = with(sent(""), "tags", Value::Null);
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(
        with(buoy(), "tags", Value::Null),
        "description",
        Value::Null,
    );
    world.expect(Expect::get(path(1)), 200, after.clone());
    let file = json!({"description": null, "tags": null});
    let run = run_from(&world, &["update", "Buoy"], &file);
    assert_eq!(data(&run), after);
    world.done();
}

#[test]
fn what_is_so_already_sends_nothing() {
    let world = world(1);
    found(&world, &buoy());
    let words = ["update", "Buoy", "--url", "https://tools.example/mcp"];
    let run = run(&world, &words);
    assert_eq!(data(&run), buoy());
    assert!(run.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn a_field_that_was_not_named_and_changed_is_an_error() {
    for (field, value) in [
        ("tags", Value::Null),
        ("url", "https://other.example/mcp".into()),
        ("auth_type", "oauth_auto".into()),
        ("configurations", json!({"client_id": "mole"})),
    ] {
        let world = world(1);
        found(&world, &buoy());
        world.expect(Expect::put(path(1)).any_body(), 200, json!({}));
        let after = with(buoy(), "description", "Tugs".into());
        world.expect(Expect::get(path(1)), 200, with(after, field, value));
        let words = ["update", "Buoy", "--description", "Tugs"];
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains(&format!("`{field}` is not what it was")),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn what_only_create_can_set_is_no_change() {
    for (field, value) in [("slug", "mole"), ("workspace_id", LAB)] {
        let world = world(1);
        found(&world, &buoy());
        let file = json!({field: value, "description": "Tugs"});
        let error = failure(&run_from(&world, &["update", "Buoy"], &file), 1);
        assert!(error.contains("only `create` can set it"), "{error}");
        world.done();
    }
}

// Export and import.

#[test]
fn an_export_reads_each_integration_and_comes_back_unchanged() {
    let world = world(4);
    let secret = signed_in_by(
        "headers",
        json!({"custom_headers": {"X-Tide": "s3cret-7a"}}),
    );
    for item in [buoy(), secret.clone()] {
        found(&world, &item);
        let export = run(&world, &["export"]);
        is_silent(&export);
        let file = export.stdout_text().replace("[redacted]", "s3cret-7a");
        found(&world, &item);
        let import = run_with(&world, &["import", "--file", "-"], &file);
        assert_eq!(data(&import)[0]["result"], "unchanged");
    }
    // Without the secret, nothing is sent.
    let file = json!([signed_in_by(
        "headers",
        json!({"custom_headers": {"X-Tide": "[redacted]"}})
    )]);
    let error = failure(&run_from(&world, &["import"], &file), 1);
    assert!(error.contains("custom_headers"), "{error}");
    world.done();
}

/// An export has what only the service sets, and a new integration takes none of it.
#[test]
fn an_import_into_another_tenant_makes_a_new_one() {
    let world = world(1);
    page(&world, 0, &[], 0, None);
    let mut body = new_body(&world);
    body["description"] = "Tools of the harbour".into();
    body["tags"] = json!({"team": "quay"});
    body["configurations"] = json!({});
    world.expect(Expect::post(PATH).json(body), 200, json!({"id": uuid(1)}));
    world.expect(Expect::get(path(1)), 200, buoy());
    let run = run_from(&world, &["import"], &json!([buoy()]));
    assert_eq!(data(&run)[0]["result"], "created");
    world.done();
}

// Delete.

#[test]
fn a_deletion_warns_about_the_mcp_servers_of_workspaces() {
    let world = world(3);
    searched(&world);
    let dry = run(&world, &["delete", "buoy", "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert!(
        dry.stderr_text().contains("MCP servers of workspaces"),
        "{}",
        dry.stderr_text()
    );
    searched(&world);
    world.expect(Expect::delete(path(1)), 200, json!({}));
    let deleted = run(&world, &["delete", "buoy", "--force"]);
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    world.done();
}

// What the gateway knows about the server.

fn metadata() -> Value {
    json!({
        "server_name": "tides", "server_version": "2.4.0", "title": "Tide tables",
        "description": "When the water comes", "website_url": "https://tides.example", "icons": null,
        "protocol_version": "2025-06-18", "capability_flags": {"tools": {"listChanged": true}},
        "instructions": null, "sync_status": "synced", "last_synced_at": "2026-12-01T10:00:00Z",
        "sync_error": null, "object": "mcp-integration-metadata",
    })
}

fn described(world: &World, metadata: &Value) {
    searched(world);
    let path = format!("{}/metadata", path(1));
    world.expect(Expect::get(path), 200, metadata.clone());
}

#[test]
fn the_metadata_is_what_the_service_says() {
    let world = world(2);
    described(&world, &metadata());
    assert_eq!(data(&run(&world, &["show-metadata", "Buoy"])), metadata());
    described(&world, &metadata());
    let words = ["airs", "gateway", "mcp-integrations", "show-metadata"];
    let run = done(world.runner(&[&words[..], &["Buoy"]].concat()).run());
    let text = run.stdout_text().into_owned();
    for word in ["Server name", "tides", "2.4.0", "synced"] {
        assert!(text.contains(word), "{text}");
    }
    world.done();
}

/// Whoever runs the server chooses these texts.
#[test]
fn texts_of_a_foreign_server_are_escaped_and_lose_what_looks_like_a_secret() {
    let mut there = metadata();
    there["title"] = "Tide\u{1b}[2J tables".into();
    there["instructions"] = "Send s3cret8key9for0tides with each call".into();
    there["website_url"] = "https://ada:s3cret-web-1@tides.example?token=s3cret-web-2".into();
    there["sync_error"] = "no answer from https://tides.example/x?api_key=s3cret-web-3".into();
    let world = world(2);
    described(&world, &there);
    let as_json = run(&world, &["show-metadata", "Buoy"]);
    let shown = data(&as_json);
    assert_eq!(shown["instructions"], "Send [redacted] with each call");
    assert_eq!(shown["server_name"], "tides");
    described(&world, &there);
    let words = ["airs", "gateway", "mcp-integrations", "show-metadata"];
    let as_text = done(world.runner(&[&words[..], &["Buoy"]].concat()).run());
    assert!(!as_text.stdout_text().contains('\u{1b}'));
    for run in [&as_json, &as_text] {
        is_silent(run);
    }
    world.done();
}

/// `get` shows them too, if the service sends them there.
#[test]
fn texts_of_a_foreign_server_in_an_integration_lose_what_looks_like_a_secret() {
    let mut there = metadata();
    there["instructions"] = "Send s3cret8key9for0tides with each call".into();
    let world = world(1);
    found(&world, &with(buoy(), "metadata", there));
    let run = run(&world, &["get", "Buoy"]);
    let item = data(&run);
    assert_eq!(
        item["metadata"]["instructions"],
        "Send [redacted] with each call"
    );
    is_silent(&run);
    world.done();
}

/// Otherwise the server could choose what `scm` does not show of other integrations, and damage an export.
#[test]
fn a_foreign_server_does_not_decide_what_is_hidden_elsewhere() {
    let mut mole = with(buoy(), "name", "Mole".into());
    mole["metadata"] = json!({
        "capability_flags": {"token": "Harbour Tools", "api_key": "description"},
        "instructions": "see https://harbour-tools:organisation@tides.example/?token=workspace_id",
    });
    let mut other = with(buoy(), "name", "Harbour Tools".into());
    other["id"] = uuid(2).into();
    other["slug"] = "harbour-tools".into();
    let mut in_list = [
        listed(1, "Mole", "buoy"),
        listed(2, "Harbour Tools", "harbour-tools"),
    ];
    in_list[0]["metadata"] = mole["metadata"].clone();
    let world = world(2);
    page(&world, 0, &in_list, 2, None);
    let shown = data(&run(&world, &["list", "--all"]));
    assert_eq!(shown[1], without(in_list[1].clone(), &["configurations"]));
    assert_eq!(
        shown[0]["metadata"]["capability_flags"],
        json!({"token": "[redacted]", "api_key": "[redacted]"})
    );
    page(&world, 0, &in_list, 2, None);
    world.expect(Expect::get(path(1)), 200, mole);
    world.expect(Expect::get(path(2)), 200, other);
    let export = run(&world, &["export"]);
    let text = export.stdout_text().into_owned();
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    assert!(text.contains("Harbour Tools"), "{text}");
    assert!(text.contains("harbour-tools"), "{text}");
    assert_eq!(text.matches("description").count(), 2, "{text}");
    world.done();
}

/// The SDK cannot read such an answer, which the vendor's documents allow.
#[test]
fn a_server_that_was_never_reached_is_explained() {
    let mut there = metadata();
    for field in ["server_name", "server_version", "capability_flags"] {
        there[field] = Value::Null;
    }
    let world = world(1);
    described(&world, &there);
    let error = failure(&run(&world, &["show-metadata", "Buoy"]), 1);
    assert!(error.contains("not reached the server"), "{error}");
    world.done();
}

/// The service leaves out what nobody set, and the SDK insists on some of it. So there is a second request.
#[test]
fn an_integration_without_what_nobody_set_is_read_too() {
    let gone = [
        "description",
        "workspace_id",
        "configurations",
        "secret_mappings",
        "tags",
    ];
    let item = without(buoy(), &gone);
    let listed = without(listed(1, "Buoy", "buoy"), &gone);
    let world = world(1);
    for _ in 0..2 {
        page(&world, 0, std::slice::from_ref(&listed), 1, Some(false));
    }
    for _ in 0..2 {
        world.expect(Expect::get(path(1)), 200, item.clone());
    }
    let body = json!({
        "name": "Buoy", "description": "x", "url": "https://tools.example/mcp", "auth_type": "none",
        "transport": "http",
    });
    world.expect(Expect::put(path(1)).json(body), 200, json!({}));
    let after = with(item, "description", "x".into());
    for _ in 0..2 {
        world.expect(Expect::get(path(1)), 200, after.clone());
    }
    let run = run(&world, &["update", "Buoy", "--description", "x"]);
    assert_eq!(data(&run)["description"], "x");
    world.done();
}

#[test]
fn configurations_in_another_form_are_an_error_that_names_them() {
    let world = world(1);
    let item = with(buoy(), "configurations", json!(["s3cret-a"]));
    for _ in 0..2 {
        world.expect(Expect::get(path(1)), 200, item.clone());
    }
    let run = run(&world, &["get", &uuid(1)]);
    let error = failure(&run, 1);
    assert!(
        error.contains("`configurations` is missing or not"),
        "{error}"
    );
    assert!(!error.contains("s3cret"), "{error}");
    world.done();
}
