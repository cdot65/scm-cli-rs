//! `list-capabilities` and `set-capabilities` of `scm airs gateway mcp-integrations`: what an MCP server offers, and
//! what of it the gateway lets through.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::gateway_mcp_integrations::{path, searched, uuid};
use super::{World, data, done, failure};

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn at() -> String {
    format!("{}/capabilities", path(1))
}

fn capability(kind: &str, name: &str, enabled: bool) -> Value {
    json!({
        "name": name, "type": kind, "title": null, "description": format!("About {name}"), "icons": null,
        "enabled": enabled, "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "input_schema": null, "output_schema": null, "execution": null, "annotations": null,
        "object": "mcp-integration-capability",
    })
}

fn tool(name: &str, enabled: bool) -> Value {
    capability("tool", name, enabled)
}

fn answer(items: &[Value], total: usize, has_more: bool) -> Value {
    let count = |kind: &str| {
        let of = items.iter().filter(|item| item["type"] == kind);
        let enabled = of.clone().filter(|item| item["enabled"] == true);
        json!({"total": of.count(), "enabled": enabled.count()})
    };
    json!({
        "object": "list", "total": total, "has_more": has_more, "data": items,
        "counts": {
            "tools": count("tool"), "prompts": count("prompt"), "resources": count("resource"),
            "resource_templates": count("resource_template"),
        },
    })
}

fn shown(world: &World, items: &[Value]) {
    world.expect(Expect::get(at()), 200, answer(items, items.len(), false));
}

/// A whole change, from the search to the last look.
fn changed(world: &World, before: &[Value], body: Value, after: &[Value]) {
    searched(world);
    shown(world, before);
    shown(world, before);
    let put = Expect::put(at()).json(json!({ "capabilities": body }));
    world.expect(put, 200, json!({"success": true}));
    shown(world, after);
}

#[track_caller]
fn run_with(world: &World, command: &str, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "mcp-integrations", command, "Buoy"];
    let args = [&start[..], words, &["--output", "json"]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn list(world: &World) -> Run {
    run_with(world, "list-capabilities", &[], "")
}

#[track_caller]
fn set(world: &World, file: &Value, words: &[&str]) -> Run {
    let words = [&["--file", "-"], words].concat();
    run_with(world, "set-capabilities", &words, &file.to_string())
}

/// Runs a change that has to stop before it changes anything.
#[track_caller]
fn refused(before: &[Value], file: &Value) -> String {
    let world = world(1);
    searched(&world);
    shown(&world, before);
    let error = failure(&set(&world, file, &["--force"]), 1);
    world.done();
    error
}

// The list.

#[test]
fn the_list_has_every_kind_and_the_disabled_ones() {
    let there = [
        tool("chart-depth", true),
        tool("ring-bell", false),
        capability("prompt", "chart-depth", true),
        capability("resource_template", "pilot-book", true),
    ];
    let world = world(3);
    for items in [&there[..], &[]] {
        searched(&world);
        shown(&world, items);
        assert_eq!(data(&list(&world)), Value::from(items.to_vec()));
    }
    searched(&world);
    shown(&world, &there);
    let args = ["airs", "gateway", "mcp-integrations", "list-capabilities"];
    let run = done(world.runner(&[&args[..], &["Buoy"]].concat()).run());
    let text = run.stdout_text().into_owned();
    assert!(
        text.contains("ring-bell") && text.contains("resource_template"),
        "{text}"
    );
    world.done();
}

/// The SDK can ask for no other page.
#[test]
fn a_list_that_the_service_cut_short_is_an_error_with_both_numbers() {
    let all: Vec<Value> = (0..100).map(|n| tool(&format!("tool-{n}"), true)).collect();
    let twice = [tool("ring-bell", true), tool("ring-bell", true)];
    let cases = [
        (answer(&all, 130, true), "100 of 130"),
        (answer(&all, 130, false), "100 of 130"),
        (answer(&all, 100, true), "100"),
        (answer(&twice, 2, false), "1 of 2"),
    ];
    for (there, numbers) in cases {
        for command in ["list-capabilities", "set-capabilities"] {
            let world = world(1);
            searched(&world);
            world.expect(Expect::get(at()), 200, there.clone());
            let run = if command == "set-capabilities" {
                set(&world, &json!([tool("tool-1", false)]), &["--force"])
            } else {
                list(&world)
            };
            let error = failure(&run, 1);
            assert!(error.contains(numbers), "{error}");
            assert!(error.contains("not complete"), "{error}");
            world.done();
        }
    }
}

/// A real tenant left totals out that the vendor documents, and the SDK cannot read such an answer.
#[test]
fn an_answer_without_a_total_is_explained() {
    let mut there = answer(&[tool("ring-bell", true)], 1, false);
    there.as_object_mut().unwrap().remove("total");
    let world = world(1);
    searched(&world);
    world.expect(Expect::get(at()), 200, there);
    let error = failure(&list(&world), 1);
    assert!(error.contains("how many capabilities"), "{error}");
    world.done();
}

/// The counts are the only sign that the service leaves some out.
#[test]
fn capabilities_that_are_only_counted_are_mentioned() {
    let mut there = answer(&[tool("ring-bell", true)], 1, false);
    there["counts"]["tools"] = json!({"total": 4, "enabled": 1});
    let world = world(1);
    searched(&world);
    world.expect(Expect::get(at()), 200, there);
    let run = list(&world);
    assert_eq!(data(&run).as_array().unwrap().len(), 1);
    assert!(
        run.stderr_text().contains("counts 4"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

/// Whoever runs the server chooses these texts.
#[test]
fn texts_of_a_foreign_server_are_escaped_and_lose_what_looks_like_a_secret() {
    let mut there = tool("ring\u{1b}[2Jbell", true);
    there["description"] = "Use s3cret8key9for0bells here".into();
    there["input_schema"] = json!({"properties": {"at": {
        "default": "https://ada:s3cret-bell-1@bells.example/x?token=s3cret-bell-2",
    }}});
    let world = world(2);
    searched(&world);
    shown(&world, &[there.clone()]);
    let as_json = list(&world);
    let listed = data(&as_json);
    assert_eq!(listed[0]["description"], "Use [redacted] here");
    searched(&world);
    shown(&world, &[there]);
    let args = ["airs", "gateway", "mcp-integrations", "list-capabilities"];
    let as_text = done(world.runner(&[&args[..], &["Buoy"]].concat()).run());
    assert!(!as_text.stdout_text().contains('\u{1b}'));
    for run in [&as_json, &as_text] {
        assert!(!run.stdout_text().contains("s3cret"));
        assert!(!run.stderr_text().contains("s3cret"));
    }
    world.done();
}

/// Otherwise the server could choose what `scm` does not show, and the list would no longer do as a file.
#[test]
fn a_schema_does_not_decide_what_is_hidden_elsewhere() {
    let mut chart = tool("chart-depth", true);
    chart["input_schema"] = json!({
        "examples": [{"token": "ring-bell", "api_key": "description"}],
        "at": "https://ring-bell:enabled@bells.example/?token=chart-depth",
    });
    let before = [chart, tool("ring-bell", true)];
    let mut after = before.clone();
    after[1]["enabled"] = false.into();
    let world = world(3);
    searched(&world);
    shown(&world, &before);
    let mut file = data(&list(&world));
    assert_eq!(file[1], before[1]);
    assert_eq!(
        file[0]["input_schema"]["examples"],
        json!([{"token": "[redacted]", "api_key": "[redacted]"}])
    );
    file[1]["enabled"] = false.into();
    let body = json!([{"name": "ring-bell", "type": "tool", "enabled": false}]);
    changed(&world, &before, body, &after);
    let run = set(&world, &file, &["--force"]);
    assert_eq!(data(&run)[1], after[1]);
    world.done();
}

/// The secrets of the integration, of which only the list that finds it says anything here.
#[test]
fn a_secret_of_the_integration_is_hidden_in_what_the_server_offers() {
    let item = json!({
        "id": uuid(1), "name": "Buoy", "slug": "buoy", "url": "https://tools.example/s/s3cret77/mcp",
        "auth_type": "headers", "transport": "http", "status": "active", "owner_id": uuid(901),
        "organisation_id": uuid(900), "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z", "type": "organisation", "workspaces_count": 0,
        "configurations": "{\"custom_headers\":{\"X-Tide\":\"s3cret-9\"}}", "object": "mcp-integration",
    });
    let find = |world: &World| {
        let path = path(1);
        let (path, _) = path.rsplit_once('/').unwrap();
        let answer = json!({"object": "list", "total": 1, "data": [item]});
        let query = Expect::get(path).query("current_page", "0");
        world.expect(query.query("page_size", "1000"), 200, answer);
    };
    let mut bell = tool("ring-bell", true);
    bell["description"] = "got s3cret-9 at /s/s3cret77/mcp".into();
    let mut after = bell.clone();
    after["enabled"] = false.into();
    let world = world(3);
    find(&world);
    shown(&world, &[bell.clone()]);
    let list = list(&world);
    find(&world);
    shown(&world, &[bell.clone()]);
    shown(&world, &[bell]);
    world.expect(Expect::put(at()).any_body(), 200, json!({"success": true}));
    shown(&world, &[after]);
    let row = json!([{"name": "ring-bell", "type": "tool", "enabled": false}]);
    let set = set(&world, &row, &["--force"]);
    for run in [&list, &set] {
        assert_eq!(
            data(run)[0]["description"],
            "got [redacted] at /s/[redacted]/mcp"
        );
    }
    world.done();
}

// Changes.

/// It may be there, and disabled: the counts are the only sign of it.
#[test]
fn one_that_is_only_counted_is_not_said_to_be_missing() {
    let mut there = answer(&[tool("chart-depth", true)], 1, false);
    there["counts"]["tools"] = json!({"total": 2, "enabled": 1});
    let world = world(2);
    searched(&world);
    world.expect(Expect::get(at()), 200, there.clone());
    let file = json!([{"type": "tool", "name": "ring-bell", "enabled": true}]);
    let error = failure(&set(&world, &file, &[]), 1);
    assert!(!error.contains("does not offer"), "{error}");
    assert!(error.contains("the tool ring-bell"), "{error}");
    assert!(
        error.contains("counts 2 capabilities and lists 1"),
        "{error}"
    );
    assert!(error.contains("nothing changed"), "{error}");
    searched(&world);
    world.expect(Expect::get(at()), 200, there);
    let file = json!([tool("chart-depth", false)]);
    let dry = set(&world, &file, &["--dry-run"]);
    data(&dry);
    let status = dry.stderr_text();
    assert!(
        status.contains("counts 2 capabilities and lists 1"),
        "{status}"
    );
    world.done();
}

/// The file is what the list showed, and only what is different goes to the service.
#[test]
fn an_edited_list_sends_only_what_changes() {
    let mut keyed = tool("chart-depth", true);
    keyed["description"] = "Use s3cret8key9for0depth here".into();
    let before = [
        keyed.clone(),
        tool("ring-bell", false),
        capability("resource_template", "pilot-book", true),
    ];
    let mut after = before.clone();
    after[1]["enabled"] = true.into();
    let world = world(3);
    searched(&world);
    shown(&world, &before);
    let mut file = data(&list(&world));
    file[1]["enabled"] = true.into();
    let body = json!([{"name": "ring-bell", "type": "tool", "enabled": true}]);
    changed(&world, &before, body, &after);
    let run = set(&world, &file, &[]);
    assert_eq!(data(&run)[1]["enabled"], true);
    assert!(run.stderr_text().contains("enable the tool ring-bell"));
    world.done();
}

/// Of one that is not in the file, nothing is said to the service.
#[test]
fn a_file_can_have_only_the_ones_to_change() {
    let before = [
        tool("chart-depth", true),
        capability("prompt", "chart-depth", true),
    ];
    let mut after = before.clone();
    after[1]["enabled"] = false.into();
    let row = json!({"name": "chart-depth", "type": "prompt", "enabled": false});
    let world = world(3);
    changed(&world, &before, json!([row]), &after);
    let run = set(&world, &json!([row]), &["--force"]);
    assert_eq!(data(&run), Value::from(after.to_vec()));
    searched(&world);
    shown(&world, &before);
    let dry = set(&world, &json!([row]), &["--dry-run"]);
    assert_eq!(data(&dry), Value::from(after.to_vec()));
    assert!(
        dry.stderr_text()
            .contains("would disable the prompt chart-depth")
    );
    world.done();
}

#[test]
fn only_disabling_needs_a_yes() {
    let before = [tool("ring-bell", true)];
    let world = world(1);
    searched(&world);
    shown(&world, &before);
    let error = failure(&set(&world, &json!([tool("ring-bell", false)]), &[]), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn what_is_so_already_sends_nothing() {
    let before = [tool("ring-bell", true), tool("chart-depth", false)];
    for file in [json!([tool("ring-bell", true)]), json!([])] {
        let world = world(1);
        searched(&world);
        shown(&world, &before);
        let run = set(&world, &file, &[]);
        assert_eq!(data(&run), Value::from(before.to_vec()));
        assert!(run.stderr_text().contains("nothing changed"));
        world.done();
    }
}

#[test]
fn what_cannot_be_changed_is_refused_with_a_reason() {
    let mut other_uri = capability("resource", "log", true);
    other_uri["uri"] = "tide://second".into();
    let mut first_uri = other_uri.clone();
    first_uri["uri"] = "tide://first".into();
    let before = [
        tool("ring-bell", true),
        capability("resource_template", "pilot-book", true),
        first_uri,
        other_uri,
    ];
    let row = |kind: &str, name: &str, enabled: Value| json!({"type": kind, "name": name, "enabled": enabled});
    for (entries, why) in [
        // Only the server can offer one more.
        (
            json!([row("tool", "sing", true.into())]),
            "the server does not offer the tool sing",
        ),
        (
            json!([row("resource_template", "pilot-book", false.into())]),
            "cannot be enabled or disabled",
        ),
        // A request has the name and not the address.
        (
            json!([row("resource", "log", false.into())]),
            "more than one",
        ),
        (json!([row("tool", "ring-bell", "no".into())]), "`enabled`"),
        (
            json!([
                row("tool", "ring-bell", false.into()),
                row("tool", "ring-bell", true.into())
            ]),
            "more than once",
        ),
        (
            json!([{"type": "tool", "name": "ring-bell", "enbled": false}]),
            "`enbled`",
        ),
    ] {
        let error = refused(&before, &entries);
        assert!(error.contains(why), "{entries}: {error}");
        assert!(error.contains("nothing changed"), "{error}");
    }
    // Two with one name can be there, and stay as they are.
    let world = world(1);
    searched(&world);
    shown(&world, &before);
    let run = set(&world, &Value::from(before.to_vec()), &[]);
    assert!(
        run.stderr_text().contains("nothing changed"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn a_file_without_names_is_refused_before_anything_is_sent() {
    let world = world(0);
    for file in [
        json!([{"type": "tool", "enabled": true}]),
        json!([{"name": "ring-bell"}]),
    ] {
        let error = failure(&set(&world, &file, &[]), 1);
        assert!(error.contains("`name` and its `type`"), "{error}");
    }
    failure(&run_with(&world, "set-capabilities", &[], ""), 2);
    world.done();
}

#[test]
fn a_change_that_the_service_did_not_make_is_an_error() {
    let before = [tool("ring-bell", true), tool("chart-depth", true)];
    let row = json!([{"name": "ring-bell", "type": "tool", "enabled": false}]);
    let gone = [tool("ring-bell", false)];
    let other = [tool("ring-bell", false), tool("chart-depth", false)];
    for (after, why) in [
        (&before[..], "`enabled` of the tool ring-bell is different"),
        (&gone, "the tool chart-depth is not there"),
        (&other, "`enabled` of the tool chart-depth is different"),
    ] {
        let world = world(2);
        changed(&world, &before, row.clone(), after);
        let error = failure(&set(&world, &row, &["--force"]), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
    // It can also say so itself.
    let world = world(2);
    searched(&world);
    shown(&world, &before);
    shown(&world, &before);
    world.expect(Expect::put(at()).any_body(), 200, json!({"success": false}));
    shown(&world, &before);
    let error = failure(&set(&world, &row, &["--force"]), 1);
    assert!(error.contains("the tool ring-bell is different"), "{error}");
    world.done();
}

#[test]
fn a_lost_answer_says_where_to_look() {
    let before = [tool("ring-bell", true)];
    let world = world(2);
    searched(&world);
    shown(&world, &before);
    shown(&world, &before);
    world.expect(Expect::put(at()).any_body(), 500, json!({}));
    let file = json!([tool("ring-bell", false)]);
    let error = failure(&set(&world, &file, &["--force"]), 1);
    assert!(
        error.contains("scm airs gateway mcp-integrations list-capabilities"),
        "{error}"
    );
    world.done();
}
