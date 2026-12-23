//! `list-capabilities` and `set-capabilities` of `scm airs gateway mcp-servers`, as far as they are not like those of
//! `mcp-integrations`.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::gateway_mcp_servers::{
    in_reef, list, listed, looked_at, looked_at_alone, looked_up, path, run, run_with, searched,
    uuid, world,
};
use super::{World, data, failure};

fn at() -> String {
    format!("{}/capabilities", path(1))
}

/// With fields that no document has.
fn tool(name: &str, enabled: bool, in_integration: bool) -> Value {
    json!({
        "name": name, "type": "tool", "title": null, "description": format!("About {name}"), "icons": null,
        "enabled": enabled, "integration_enabled": in_integration, "input_schema": null, "berth": null,
    })
}

/// Pages are numbered from one here.
fn page(world: &World, number: &str, answer: Value) {
    if number == "1" {
        looked_at(world, json!({"X-Tide": "s3cret-tide-2"}));
    }
    let page = Expect::get(at()).query("page", number);
    world.expect(in_reef(page.query("page_size", "500")), 200, answer);
}

fn shown(world: &World, items: &[Value]) {
    let answer = json!({"data": items, "total": items.len(), "has_more": false});
    page(world, "1", answer);
}

const LIST: [&str; 2] = ["list-capabilities", "Tiller"];
const SET: [&str; 5] = ["set-capabilities", "Tiller", "--file", "-", "--force"];

#[test]
fn all_pages_from_the_first_are_one_list() {
    let all = [
        tool("chart-depth", true, true),
        tool("ring-bell", false, true),
        tool("drop-anchor", true, true),
    ];
    let world = world(3);
    searched(&world);
    page(
        &world,
        "1",
        json!({"data": all[..2], "total": 3, "has_more": true}),
    );
    page(
        &world,
        "2",
        json!({"data": all[2..], "total": 3, "has_more": false}),
    );
    assert_eq!(data(&run(&world, &LIST)), json!(all));
    // Only `has_more` says that there are more.
    searched(&world);
    page(&world, "1", json!({"data": all[..2], "has_more": true}));
    page(&world, "2", json!({"data": all[2..], "has_more": false}));
    assert_eq!(data(&run(&world, &LIST)), json!(all));
    // Nothing says it.
    searched(&world);
    page(&world, "1", json!({"data": all}));
    page(&world, "2", json!({"data": []}));
    assert_eq!(data(&run(&world, &LIST)), json!(all));
    world.done();
}

/// The server outside gets the secrets of the integration, and can put them into its texts.
#[test]
fn a_description_shows_no_secret_of_the_integration() {
    for (headers, set) in [
        (json!({"X-Tide": "s3cret-tide-2"}), false),
        (json!({"Authorization": "Bearer s3cret-tide-2"}), false),
        (json!({"Authorization": "Bearer s3cret-tide-2"}), true),
    ] {
        let world = world(1);
        searched(&world);
        looked_at(&world, headers);
        let mut bell = tool("ring-bell", true, true);
        bell["description"] = "token s3cret-tide-2 is used".into();
        let first = Expect::get(at())
            .query("page", "1")
            .query("page_size", "500");
        let answer = json!({"data": [bell], "total": 1, "has_more": false});
        world.expect(in_reef(first), 200, answer);
        let run = if set {
            let words = ["set-capabilities", "Tiller", "--file", "-", "--dry-run"];
            let file = json!([{"type": "tool", "name": "ring-bell", "enabled": false}]);
            run_with(&world, &words, &file.to_string())
        } else {
            run(&world, &LIST)
        };
        assert_eq!(data(&run)[0]["description"], "token [redacted] is used");
        assert!(!run.stderr_text().contains("s3cret"));
        world.done();
    }
}

/// Who may use a server need not have access to the integration, so that look may fail.
#[test]
fn an_integration_that_the_server_does_not_show_is_looked_up() {
    for (status, shown) in [
        (200, "token [redacted] is used"),
        (403, "token s3cret-tide-2 is used"),
    ] {
        // The SDK signs in again after each refusal.
        let world = world(if status == 200 { 1 } else { 3 });
        searched(&world);
        looked_up(&world, status, "https://tools.example/mcp");
        let mut bell = tool("ring-bell", true, true);
        bell["description"] = "token s3cret-tide-2 is used".into();
        let first = Expect::get(at())
            .query("page", "1")
            .query("page_size", "500");
        let answer = json!({"data": [bell], "total": 1, "has_more": false});
        world.expect(in_reef(first), 200, answer);
        assert_eq!(data(&run(&world, &LIST))[0]["description"], shown);
        world.done();
    }
}

/// A server that is found by its ID need not say what the address is, and the list says it to whoever may not read the
/// integration.
#[test]
fn a_key_in_the_address_of_the_integration_is_hidden_however_the_server_is_found() {
    const URL: &str = "https://tools.example/hook/tide8key9/mcp";
    let id = uuid(1);
    for (item, status, sign_ins) in [(&*id, 200, 1), ("Tiller", 200, 1), ("Tiller", 403, 3)] {
        let world = world(sign_ins);
        if item == id {
            // The search by the ID, which looks at the list for the name too.
            looked_at_alone(&world);
        }
        let mut listed = listed(1, "Tiller", "tiller");
        listed["mcp_integration_url"] = URL.into();
        list(&world, &[listed]);
        looked_up(&world, status, URL);
        let mut bell = tool("ring-bell", true, true);
        bell["description"] = "POST to /hook/tide8key9/mcp".into();
        let first = Expect::get(at())
            .query("page", "1")
            .query("page_size", "500");
        let answer = json!({"data": [bell], "total": 1, "has_more": false});
        world.expect(in_reef(first), 200, answer);
        let shown = data(&run(&world, &["list-capabilities", item]));
        assert_eq!(shown[0]["description"], "POST to /hook/[redacted]/mcp");
        world.done();
    }
}

#[test]
fn a_list_that_is_not_whole_is_an_error() {
    let bell = tool("ring-bell", true, true);
    let depth = tool("chart-depth", true, true);
    let cases = [
        // A page that is cut.
        vec![
            json!({"data": [bell], "total": 2}),
            json!({"data": [], "total": 2}),
        ],
        // A total that gets smaller.
        vec![
            json!({"data": [bell], "total": 3}),
            json!({"data": [depth], "total": 2}),
        ],
        // One that comes twice in the place of another.
        vec![
            json!({"data": [bell], "total": 2}),
            json!({"data": [bell], "total": 2}),
        ],
        vec![json!({"data": [bell, bell], "total": 2})],
        // One that came again after somebody changed it.
        vec![
            json!({"data": [bell], "has_more": true}),
            json!({"data": [tool("ring-bell", false, true)], "has_more": false}),
        ],
    ];
    for pages in cases {
        let world = world(1);
        searched(&world);
        for (number, answer) in pages.iter().enumerate() {
            page(&world, &(number + 1).to_string(), answer.clone());
        }
        let file = json!([tool("ring-bell", false, true)]).to_string();
        let error = failure(&run_with(&world, &SET, &file), 1);
        assert!(error.contains("nothing changed"), "{error}");
        world.done();
    }
}

#[test]
fn only_what_changes_is_sent() {
    let before = [
        tool("chart-depth", true, true),
        tool("ring-bell", true, true),
    ];
    let mut after = before.clone();
    after[1]["enabled"] = false.into();
    let world = world(3);
    searched(&world);
    shown(&world, &before);
    let mut file = data(&run(&world, &LIST));
    searched(&world);
    shown(&world, &before);
    let same = run_with(&world, &SET, &file.to_string());
    assert_eq!(data(&same), json!(before));
    assert!(same.stderr_text().contains("nothing changed"));
    file[1]["enabled"] = false.into();
    searched(&world);
    shown(&world, &before);
    let error = failure(&run_with(&world, &SET[..4], &file.to_string()), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();

    let world = self::world(2);
    searched(&world);
    shown(&world, &before);
    shown(&world, &before);
    let rows = json!([{"name": "ring-bell", "type": "tool", "enabled": false}]);
    let put = Expect::put(at()).json(json!({ "capabilities": rows }));
    world.expect(in_reef(put), 200, json!({"success": true}));
    shown(&world, &after);
    let run = run_with(&world, &SET, &file.to_string());
    assert_eq!(data(&run), json!(after));
    world.done();
}

/// Nobody says whether the gateway then lets it through.
#[test]
fn one_that_is_off_in_the_integration_gets_a_message() {
    let world = world(1);
    searched(&world);
    shown(&world, &[tool("ring-bell", false, false)]);
    let file = json!([{"type": "tool", "name": "ring-bell", "enabled": true}]).to_string();
    let words = ["set-capabilities", "Tiller", "--file", "-", "--dry-run"];
    let dry = run_with(&world, &words, &file);
    assert_eq!(data(&dry)[0]["enabled"], true);
    let status = dry.stderr_text();
    for part in [
        "tool ring-bell",
        "disabled in the MCP integration",
        "mcp-integrations set-capabilities",
    ] {
        assert!(status.contains(part), "{part}: {status}");
    }
    world.done();
}
