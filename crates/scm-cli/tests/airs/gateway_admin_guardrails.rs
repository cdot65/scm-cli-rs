//! `scm airs gateway admin-guardrails`: the guardrails of the whole tenant. What they share with those of a
//! workspace is tested there; here is what differs, and that the shared rules hold here too.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, traced};

const PATH: &str = "/ai_gw/admin/v2/guardrails";
const YARD: &str = "7a000000-0000-4000-8000-00000000000c";
const NOT_SHOWN: &str = "[redacted]";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn path(number: usize) -> String {
    format!("{PATH}/{}", uuid(number))
}

/// As the list has it. The vendor documents neither checks nor actions there.
fn listed(number: usize, name: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "slug": format!("buoy-{number}"), "target": "llm",
        "organisation_id": uuid(900), "workspace_id": null, "status": "active", "owner_id": uuid(901),
        "updated_by": null, "created_at": "2026-12-03T08:00:00Z", "last_updated_at": "2026-12-04T08:00:00Z",
    })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

fn check(name: &str, parameters: Value) -> Value {
    json!({"id": "default.webhook", "name": name, "is_enabled": true, "parameters": parameters})
}

/// One with a secret, one without.
fn checks() -> Value {
    json!([
        check(
            "Foghorn",
            json!({"webhookURL": "https://horn.example/ask", "headers": {"X-Tide": "s3cret-tide-1"}})
        ),
        {"id": "default.wordCount", "name": "Short", "is_enabled": true, "parameters": {"maxWords": 90}},
    ])
}

/// What `get` returns. The service has things that nobody documents.
fn whole() -> Value {
    let mut item = listed(1, "Buoy");
    item["checks"] = checks();
    item["actions"] =
        json!({"deny": true, "async": false, "sequential": false, "soft_deny_200": false});
    item["version_id"] = uuid(501).into();
    item["object"] = "guardrail".into();
    item
}

/// All that the service takes in a change.
fn body(name: &str) -> Value {
    json!({"name": name, "checks": checks(), "actions": {"deny": true, "async": false}})
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn at_page(number: u64, size: &str) -> Expect {
    let page = Expect::get(PATH).query("current_page", number.to_string());
    page.query("page_size", size)
}

/// The list as it is read to find a guardrail: whole, without a filter.
fn list(world: &World, items: &[Value]) {
    let answer = json!({"data": items, "total": items.len()});
    world.expect(at_page(0, "1000"), 200, answer);
}

fn get(world: &World, item: &Value) {
    world.expect(Expect::get(path(1)), 200, item.clone());
}

fn found(world: &World, item: &Value) {
    list(world, &[listed(1, "Buoy")]);
    get(world, item);
}

fn put(world: &World, body: Value) {
    let answer = json!({"id": uuid(1), "slug": "buoy-1"});
    world.expect(Expect::put(path(1)).json(body), 200, answer);
}

fn post(world: &World, body: Value) {
    let answer = json!({"id": uuid(1), "slug": "buoy-1", "version_id": uuid(501)});
    world.expect(Expect::post(PATH).json(body), 200, answer);
}

/// Runs `scm airs gateway admin-guardrails <words>`, with a trace, which must not have a secret either.
#[track_caller]
fn run_with(world: &World, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "admin-guardrails", "--debug"];
    let args = [&start, words, &["--output", "json"]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn run(world: &World, words: &[&str]) -> Run {
    run_with(world, words, "")
}

#[track_caller]
fn import(world: &World, file: &Value) -> Run {
    run_with(world, &["import", "--file", "-"], &file.to_string())
}

/// What was said about an import that was refused, on both outputs.
#[track_caller]
fn refused(run: &Run) -> String {
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    format!("{}{}", run.stdout_text(), run.stderr_text())
}

// The list.

#[test]
fn every_page_is_read_from_zero() {
    let world = world(1);
    let all: Vec<Value> = (1..=1001).map(|number| listed(number, "Buoy")).collect();
    for (page, items) in all.chunks(1000).enumerate() {
        let answer = json!({"data": items, "total": 1001});
        world.expect(at_page(page as u64, "1000"), 200, answer);
    }
    assert_eq!(data(&run(&world, &["list", "--all"])), Value::from(all));
    world.done();
}

/// Never a part for the whole.
#[test]
fn a_list_that_is_cut_or_changes_is_an_error() {
    let one = || vec![listed(1, "Buoy")];
    for (pages, words) in [
        // It ends before its total.
        (vec![(one(), 3), (vec![], 3)], &["1 of 3"][..]),
        // The same page again.
        (vec![(one(), 2), (one(), 2)], &["twice", "1 of 2"]),
        // Somebody deleted one, and another one moved to a page that was read already.
        (vec![(one(), 3), (vec![listed(2, "Quay")], 2)], &["shorter"]),
        (
            vec![(vec![listed(1, "Buoy"), listed(2, "Quay")], 1)],
            &["more items"],
        ),
        // One twice on a page takes the place of another.
        (vec![([one(), one()].concat(), 2)], &["1 of 2"]),
    ] {
        let world = world(1);
        for (number, (items, total)) in pages.into_iter().enumerate() {
            let answer = json!({"data": items, "total": total});
            world.expect(at_page(number as u64, "1000"), 200, answer);
        }
        let error = failure(&run(&world, &["list", "--all"]), 1);
        assert!(words.iter().all(|word| error.contains(word)), "{error}");
        world.done();
    }
}

/// The vendor documents no such field here, but one that comes anyway counts.
#[test]
fn a_list_that_says_that_there_are_more_goes_on() {
    let world = world(1);
    let answer = json!({"data": [listed(1, "Buoy")], "total": 1, "has_more": true});
    world.expect(at_page(0, "1000"), 200, answer);
    let answer = json!({"data": [listed(2, "Quay")], "total": 1, "has_more": true});
    world.expect(at_page(1, "1000"), 200, answer);
    world.expect(at_page(2, "1000"), 200, json!({"data": [], "total": 1}));
    let all = data(&run(&world, &["list", "--all"]));
    assert_eq!(all.as_array().map(Vec::len), Some(2), "{all}");
    world.done();
}

/// The SDK reads no list without a total, although a real tenant left some out elsewhere.
#[test]
fn without_a_total_an_id_still_works() {
    let world = world(2);
    let answer = || json!({"data": [listed(1, "Buoy")]});
    world.expect(at_page(0, "1000"), 200, answer());
    let error = failure(&run(&world, &["get", "Buoy"]), 1);
    assert!(error.contains("with the ID"), "{error}");
    get(&world, &whole());
    put(&world, body("Beacon"));
    get(&world, &with(whole(), "name", "Beacon".into()));
    let run = run(&world, &["update", &uuid(1), "--name", "Beacon"]);
    assert_eq!(data(&run)["name"], "Beacon");
    world.done();
}

/// It looks for each guardrail by its name, so the ID in the file is no way around the list.
#[test]
fn an_import_needs_the_list_and_does_not_advise_an_id() {
    let world = world(1);
    let answer = json!({"data": [listed(1, "Buoy")]});
    world.expect(at_page(0, "1000"), 200, answer);
    let file = json!([{"id": uuid(1), "name": "Buoy", "actions": {"deny": false}}]);
    let error = refused(&import(&world, &file));
    assert!(error.contains("does not understand"), "{error}");
    assert!(!error.contains("works without the list"), "{error}");
    world.done();
}

#[test]
fn the_help_of_update_says_that_a_file_needs_the_name() {
    let world = world(0);
    let file = json!([{"id": uuid(1), "actions": {"deny": false}}]);
    let error = refused(&import(&world, &file));
    assert!(error.contains("it has no name"), "{error}");
    for resource in ["admin-guardrails", "guardrails", "configs"] {
        let args = ["airs", "gateway", resource, "update", "--help"];
        let run = done(world.runner(&args).run());
        let text = run.stdout_text();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains("a file that has the name,"), "{text}");
    }
    world.done();
}

#[test]
fn a_list_of_one_workspace_is_asked_for_by_its_uuid() {
    let world = world(1);
    let filtered = at_page(0, "100").query("workspace_id", YARD);
    let item = with(listed(1, "Buoy"), "workspace_id", YARD.into());
    world.expect(filtered, 200, json!({"data": [item], "total": 1}));
    let listed = data(&run(&world, &["list", "--in-workspace", YARD]));
    assert_eq!(listed[0]["workspace_id"], YARD);
    world.done();
}

#[test]
fn a_name_or_slug_of_a_workspace_is_looked_up_for_the_filter() {
    for typed in ["Yard", "yard-7"] {
        let world = done(World::new(&["apps", "sase"], 1));
        let yard = json!({
            "id": YARD, "name": "Yard", "description": null, "scope_name": "yard", "tsg_id": "1234567890",
            "is_default": false, "status": "active", "created_at": "2026-12-01T10:00:00Z",
            "updated_at": null, "created_by": "ada@example.com",
        });
        let in_gateway = json!({
            "id": YARD, "name": "Yard", "slug": "yard-7", "icon": null, "description": null, "scope_name": "yard", "is_default": 0,
            "status": "active", "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
            "object": "workspace",
        });
        let items: Vec<Value> = (typed == "Yard").then_some(yard).into_iter().collect();
        let named = Expect::get("/airs/workspace/v1/workspaces").query("exact_name", typed);
        let answer =
            json!({"workspaces": items, "total_count": items.len(), "limit": 100, "offset": 0});
        world.expect(
            named.query("limit", "100").query("offset", "0"),
            200,
            answer,
        );
        let answer = json!({"object": "list", "total": 1, "has_more": false, "data": [in_gateway]});
        world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, answer);
        let filtered = at_page(0, "100").query("workspace_id", YARD);
        world.expect(
            filtered,
            200,
            json!({"data": [listed(1, "Buoy")], "total": 1}),
        );
        data(&run(&world, &["list", "--in-workspace", typed]));
        world.done();
    }
}

#[test]
fn there_is_no_workspace_to_act_in() {
    let world = world(0);
    for words in [
        &["get", "Buoy", "--workspace", YARD][..],
        &["delete", "Buoy", "--workspace", YARD],
    ] {
        let error = failure(&run(&world, words), 2);
        assert!(error.contains("--workspace"), "{error}");
    }
    let error = failure(&run(&world, &["list", "--workspace", YARD]), 2);
    assert!(error.contains("--in-workspace"), "{error}");
    world.done();
}

#[test]
fn each_help_says_when_to_use_the_other_kind() {
    let world = world(0);
    for (resource, words) in [
        ("guardrails", ["`admin-guardrails`", "tenant's root"]),
        ("admin-guardrails", ["`guardrails`", "tenant's root"]),
    ] {
        for end in [&["--help"][..], &["list", "--help"]] {
            let args = [&["airs", "gateway", resource], end].concat();
            let run = done(world.runner(&args).run());
            // Clap breaks lines.
            let text = run
                .stdout_text()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            for word in words {
                assert!(text.contains(word), "{args:?}: {text}");
            }
        }
    }
    world.done();
}

#[test]
fn a_missing_grant_is_at_the_root_of_the_tenant() {
    let world = world(2);
    let answer = json!({"success": false, "data": {"message": "no", "errorCode": "AB03"}});
    world.expect(at_page(0, "100").times(2), 403, answer);
    let error = failure(&run(&world, &["list"]), 1);
    assert!(
        error.contains("AB03") && error.contains("tenant's root"),
        "{error}"
    );
    world.done();
}

#[test]
fn two_with_one_name_need_the_slug_or_the_id() {
    let world = world(2);
    let both = [listed(1, "Buoy"), listed(2, "Buoy")];
    list(&world, &both);
    let error = failure(&run(&world, &["get", "Buoy"]), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    list(&world, &both);
    get(&world, &whole());
    assert_eq!(data(&run(&world, &["get", "buoy-1"]))["id"], uuid(1));
    world.done();
}

// A new one.

#[test]
fn a_new_one_is_for_the_whole_tenant_unless_the_file_names_a_workspace() {
    let new = json!({"name": "Buoy", "checks": checks(), "actions": {"deny": true}});
    for workspace in [None, Some(Value::Null), Some(YARD.into())] {
        let world = world(1);
        let mut file = new.clone();
        if let Some(workspace) = &workspace {
            file["workspace_id"] = workspace.clone();
        }
        let id = workspace.unwrap_or_default();
        let mut sent = new.clone();
        if !id.is_null() {
            sent["workspace_id"] = id.clone();
        }
        post(&world, sent);
        get(&world, &with(whole(), "workspace_id", id.clone()));
        let run = run_with(&world, &["create", "--file", "-"], &file.to_string());
        assert_eq!(data(&run)["workspace_id"], id);
        assert!(!run.stdout_text().contains("s3cret"));
        assert!(!traced(&world).contains("s3cret"));
        world.done();
    }
}

/// `workspace_id` takes only a UUID, and the shared rules for a new guardrail hold.
#[test]
fn a_new_one_that_the_service_would_not_take_is_refused_before_it_is_sent() {
    let all = json!({"name": "Buoy", "checks": checks(), "actions": {"deny": true}});
    for (field, value, why) in [
        ("workspace_id", json!("Yard"), "`workspace_id`"),
        ("checks", Value::Null, "`checks`"),
        (
            "actions",
            json!({"deny": true, "dney": false}),
            "`actions.dney`",
        ),
        (
            "checks",
            json!([check("Foghorn", json!({"headers": {"X-Tide": NOT_SHOWN}}))]),
            "headers",
        ),
    ] {
        let world = world(0);
        let file = with(all.clone(), field, value).to_string();
        let run = run_with(&world, &["create", "--file", "-", "--dry-run"], &file);
        let error = failure(&run, 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

#[test]
fn one_for_mcp_tools_needs_no_file() {
    let world = world(1);
    post(&world, json!({"name": "Buoy", "target": "mcp_tools"}));
    let mut after = with(listed(1, "Buoy"), "target", "mcp_tools".into());
    after["mcp_server_mappings"] = json!([]);
    get(&world, &after);
    let words = ["create", "--name", "Buoy", "--target", "mcp_tools"];
    let run = run(&world, &words);
    assert_eq!(data(&run)["target"], "mcp_tools");
    assert!(
        run.stderr_text().contains("set-mcp-server"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

// Changes.

/// The service makes another version with a change, and nobody asked for that.
#[test]
fn a_change_of_the_name_sends_the_rest_back() {
    let world = world(1);
    found(&world, &whole());
    put(&world, body("Beacon"));
    let mut after = with(whole(), "name", "Beacon".into());
    after["version_id"] = uuid(502).into();
    after["last_updated_at"] = "2026-12-05T08:00:00Z".into();
    get(&world, &after);
    let run = run(&world, &["update", "Buoy", "--name", "Beacon"]);
    assert_eq!(data(&run)["name"], "Beacon");
    assert!(!run.stdout_text().contains("s3cret"));
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

#[test]
fn what_nobody_documents_in_the_actions_goes_back() {
    let world = world(1);
    let mut item = whole();
    item["actions"]["soft_deny_200"] = true.into();
    found(&world, &item);
    let mut sent = body("Beacon");
    sent["actions"]["soft_deny_200"] = true.into();
    put(&world, sent);
    get(&world, &with(item, "name", "Beacon".into()));
    data(&run(&world, &["update", "Buoy", "--name", "Beacon"]));
    world.done();
}

#[test]
fn what_nobody_documents_can_be_turned_off() {
    let world = world(1);
    let mut item = whole();
    item["actions"]["soft_deny_200"] = true.into();
    found(&world, &item);
    let mut sent = body("Buoy");
    sent["actions"]["soft_deny_200"] = false.into();
    put(&world, sent);
    get(&world, &whole());
    let change = json!([{"name": "Buoy", "actions": {"soft_deny_200": false}}]);
    let run = import(&world, &change);
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

#[test]
fn what_cannot_go_back_stops_a_change() {
    let mut hidden = whole();
    hidden.as_object_mut().unwrap().remove("checks");
    let mut idle = whole();
    idle.as_object_mut().unwrap().remove("actions");
    for (item, why) in [
        // The vendor documents that both can be missing here. A guardrail for models has them all the same.
        (hidden, "does not show `checks`"),
        (idle, "does not show `actions`"),
    ] {
        let world = world(1);
        found(&world, &item);
        let error = failure(&run(&world, &["update", "Buoy", "--name", "Beacon"]), 1);
        assert!(error.contains(why), "{error}");
        world.done();
    }
}

/// One for MCP tools can be without either, so it is no reason to refuse, but nobody can check it.
#[test]
fn one_for_mcp_tools_without_checks_can_change_and_says_what_is_not_known() {
    let world = world(1);
    let item = with(listed(1, "Buoy"), "target", "mcp_tools".into());
    found(&world, &item);
    put(&world, json!({"name": "Beacon"}));
    get(&world, &with(item, "name", "Beacon".into()));
    let run = run(&world, &["update", "Buoy", "--name", "Beacon"]);
    data(&run);
    let said = run.stderr_text();
    assert!(
        said.contains("does not show `checks` and `actions`"),
        "{said}"
    );
    world.done();
}

#[test]
fn a_check_that_would_lose_a_secret_is_refused() {
    let world = world(1);
    found(&world, &whole());
    let bare = check("Foghorn", json!({"webhookURL": "https://horn.example/ask"}));
    let error = refused(&import(
        &world,
        &json!([{"name": "Buoy", "checks": [bare]}]),
    ));
    assert!(
        error.contains("headers.X-Tide") && !error.contains("s3cret"),
        "{error}"
    );
    world.done();
}

#[test]
fn the_workspace_cannot_change() {
    let world = world(1);
    found(&world, &whole());
    let error = refused(&import(
        &world,
        &json!([{"name": "Buoy", "workspace_id": YARD}]),
    ));
    assert!(error.contains("`workspace_id`"), "{error}");
    world.done();
}

/// The vendor documents that it can be missing. Null in a file says the same, so there is nothing to send.
#[test]
fn no_workspace_in_an_answer_is_the_same_as_null_in_a_file() {
    let world = world(2);
    let mut item = whole();
    item.as_object_mut().unwrap().remove("workspace_id");
    let mut file = json!([{"name": "Buoy", "workspace_id": null, "actions": {"deny": true}}]);
    found(&world, &item);
    let report = data(&import(&world, &file));
    assert_eq!(report[0]["result"], "unchanged", "{report}");

    // Beside a real change, it is no difference either.
    file[0]["actions"]["deny"] = false.into();
    found(&world, &item);
    let actions = json!({"deny": false, "async": false});
    put(&world, with(body("Buoy"), "actions", actions));
    item["actions"]["deny"] = false.into();
    get(&world, &item);
    let report = data(&import(&world, &file));
    assert_eq!(report[0]["result"], "updated", "{report}");
    world.done();
}

#[test]
fn a_lost_answer_is_not_followed_by_another_request() {
    let world = world(1);
    world.expect(Expect::post(PATH).any_body(), 502, json!({}));
    let words = ["create", "--name", "Buoy", "--target", "mcp_tools"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

// Export and import.

/// An item without a secret, which comes back as it is.
fn plain(workspace: Value) -> Value {
    let mut item = with(whole(), "workspace_id", workspace);
    item["checks"] = json!([checks()[1]]);
    item
}

#[test]
fn an_export_has_what_the_list_leaves_out_and_makes_a_new_one() {
    for workspace in [Value::Null, YARD.into()] {
        let world = world(3);
        let item = plain(workspace.clone());
        found(&world, &item);
        let file = run(&world, &["export"]).stdout_text().into_owned();
        found(&world, &item);
        let words = ["import", "--file", "-"];
        let report = data(&run_with(&world, &words, &file));
        assert_eq!(report[0]["result"], "unchanged");
        list(&world, &[]);
        let mut new = json!({
            "name": "Buoy", "target": "llm", "checks": item["checks"], "actions": {"deny": true, "async": false},
        });
        if !workspace.is_null() {
            new["workspace_id"] = workspace;
        }
        post(&world, new);
        get(&world, &item);
        let report = data(&run_with(&world, &words, &file));
        assert_eq!(report[0]["result"], "created", "{report}");
        world.done();
    }
}

/// A file of one kind fits the other. `--workspace` of `guardrails` counts more than the file. The other kind has no
/// such flag, so what the file says stays, and nothing becomes one for the whole tenant without a word.
#[test]
fn a_file_of_one_kind_fits_the_other() {
    let data_plane = "/ai_gw/v2/guardrails";
    let in_yard = |expect: Expect| expect.query("workspace_id", YARD);
    let guardrails = |world: &World, words: &[&str], stdin: &str| {
        let start = ["airs", "gateway", "guardrails"];
        let end = ["--workspace", YARD, "--output", "json"];
        done(
            world
                .runner(&[&start, words, &end].concat())
                .stdin(stdin)
                .run(),
        )
    };
    let import = ["import", "--file", "-"];
    let new = json!({
        "name": "Buoy", "target": "llm", "checks": plain(Value::Null)["checks"],
        "actions": {"deny": true, "async": false},
    });

    // From the tenant to a workspace.
    let world = world(4);
    found(&world, &plain(Value::Null));
    let file = run(&world, &["export"]).stdout_text().into_owned();
    let there = plain(YARD.into());
    let empty = json!({"object": "list", "total": 0, "data": []});
    world.expect(in_yard(Expect::get(data_plane)), 200, empty);
    let sent = with(new.clone(), "workspace_id", YARD.into());
    let receipt =
        json!({"id": uuid(1), "slug": "buoy-1", "version_id": uuid(501), "object": "guardrail"});
    world.expect(in_yard(Expect::post(data_plane).json(sent)), 200, receipt);
    let one = format!("{data_plane}/{}", uuid(1));
    world.expect(in_yard(Expect::get(&*one)), 200, there.clone());
    let report = data(&guardrails(&world, &import, &file));
    assert_eq!(report[0]["result"], "created", "{report}");

    // And back.
    let all = json!({"object": "list", "total": 1, "data": [there]});
    world.expect(in_yard(Expect::get(data_plane)), 200, all);
    world.expect(in_yard(Expect::get(&*one)), 200, there);
    let file = guardrails(&world, &["export"], "")
        .stdout_text()
        .into_owned();
    list(&world, &[]);
    post(&world, with(new, "workspace_id", YARD.into()));
    get(&world, &plain(YARD.into()));
    let report = data(&run_with(&world, &import, &file));
    assert_eq!(report[0]["result"], "created", "{report}");
    world.done();
}

// Delete.

#[test]
fn a_deletion_says_whom_it_can_affect() {
    let world = world(3);
    for (item, words) in [
        (listed(1, "Buoy"), ["every workspace", "configs"]),
        (
            with(listed(1, "Buoy"), "workspace_id", YARD.into()),
            [YARD, "configs"],
        ),
        (
            with(listed(1, "Buoy"), "target", "mcp_tools".into()),
            ["every workspace", "MCP servers"],
        ),
    ] {
        list(&world, &[item]);
        let run = run(&world, &["delete", "Buoy", "--dry-run"]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(words.iter().all(|word| said.contains(word)), "{said}");
    }
    world.done();
}

#[test]
fn one_is_deleted() {
    let world = world(2);
    list(&world, &[listed(1, "Buoy")]);
    world.expect(Expect::delete(path(1)), 200, json!({}));
    let run = run(&world, &["delete", "Buoy", "--force"]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

// The MCP servers.

fn servers_path() -> String {
    format!("{}/mcp-servers", path(1))
}

fn mapping(server: usize, run_on: &[&str], tools: &[usize]) -> Value {
    let tools: Vec<String> = tools.iter().copied().map(uuid).collect();
    json!({
        "id": uuid(700 + server), "guardrail_id": uuid(1), "mcp_server_id": uuid(server), "run_on": run_on,
        "capability_ids": tools,
    })
}

/// One mapping in a request.
fn sent(run_on: &[&str], tools: &[usize]) -> Value {
    let tools: Vec<String> = tools.iter().copied().map(uuid).collect();
    json!({"run_on": run_on, "mcp_integration_capability_ids": tools})
}

const BOTH: &[&str] = &["input", "output"];

fn for_mcp(world: &World) {
    list(
        world,
        &[with(listed(1, "Buoy"), "target", "mcp_tools".into())],
    );
}

fn mapped(world: &World, mappings: &[Value]) {
    world.expect(Expect::get(servers_path()), 200, mappings.to_vec().into());
}

#[test]
fn the_mcp_servers_are_listed() {
    let world = world(1);
    let there = [mapping(11, BOTH, &[]), mapping(12, &["input"], &[501])];
    for_mcp(&world);
    mapped(&world, &there);
    let list = data(&run(&world, &["list-mcp-servers", "Buoy"]));
    assert_eq!(list, Value::from(there.to_vec()));
    world.done();
}

/// The vendor documents no such field, but a service may add one. The file can still be what the list showed.
#[test]
fn what_looks_like_a_secret_in_a_mapping_is_hidden() {
    let world = world(2);
    let mut there = mapping(11, BOTH, &[]);
    there["auth_token"] = "s3cret-tide-2".into();
    there["server"] = json!({"headers": {"Authorization": "Bearer s3cret-tide-3"}});
    for_mcp(&world);
    mapped(&world, std::slice::from_ref(&there));
    let shown = data(&run(&world, &["list-mcp-servers", "Buoy"]));
    assert_eq!(shown[0]["auth_token"], NOT_SHOWN);
    assert_eq!(shown[0]["server"]["headers"]["Authorization"], NOT_SHOWN);
    assert_eq!(shown[0]["mcp_server_id"], uuid(11));

    for_mcp(&world);
    mapped(&world, &[there]);
    let words = ["sync-mcp-servers", "Buoy", "--file", "-", "--dry-run"];
    let run = run_with(&world, &words, &shown.to_string());
    let said = format!("{}{}", data(&run), run.stderr_text());
    assert!(!said.contains("s3cret"), "{said}");
    assert!(!traced(&world).contains("s3cret"));
    world.done();
}

/// The servers of the guardrail can be of several workspaces, and `scm` cannot tell which.
#[test]
fn a_sync_replaces_all_and_says_that_other_workspaces_can_lose_theirs() {
    let before = [mapping(11, BOTH, &[]), mapping(12, &["input"], &[501])];
    let after = [mapping(11, &["input"], &[]), mapping(13, BOTH, &[])];
    let file = json!([
        {"mcp_server_id": uuid(13)},
        {"mcp_server_id": uuid(11), "run_on": ["input"]},
    ]);
    let file = file.to_string();
    let words = ["sync-mcp-servers", "Buoy", "--file", "-"];
    let world = world(4);
    for_mcp(&world);
    mapped(&world, &before);
    let run = run_with(&world, &[&words[..], &["--dry-run"]].concat(), &file);
    data(&run);
    let said = run.stderr_text().into_owned();
    assert!(
        said.contains("several workspaces") && said.contains("admin guardrail Buoy"),
        "{said}"
    );
    let place = |text: &str| said.find(text).unwrap_or_else(|| panic!("{text}: {said}"));
    // What is lost comes first.
    assert!(place(&uuid(12)) < place(&uuid(13)), "{said}");

    for_mcp(&world);
    mapped(&world, &before);
    let error = failure(&run_with(&world, &words, &file), 1);
    assert!(error.contains("--force"), "{error}");

    for_mcp(&world);
    mapped(&world, &before);
    mapped(&world, &before);
    let servers = json!({ uuid(11): sent(&["input"], &[]), uuid(13): sent(BOTH, &[]) });
    let put = Expect::put(servers_path()).json(json!({ "mcp_servers": servers }));
    let answer = json!({"changed": true, "added": 1, "updated": 1, "removed": 1});
    world.expect(put, 200, answer);
    mapped(&world, &after);
    let run = run_with(&world, &[&words[..], &["--force"]].concat(), &file);
    assert_eq!(data(&run), Value::from(after.to_vec()));
    world.done();
}

#[test]
fn one_server_is_set_by_its_id() {
    let world = world(2);
    let before = [mapping(12, BOTH, &[])];
    let after = [before[0].clone(), mapping(11, &["output"], &[501])];
    for_mcp(&world);
    mapped(&world, &before);
    mapped(&world, &before);
    let put = Expect::put(format!("{}/{}", servers_path(), uuid(11)));
    let put = put.json(sent(&["output"], &[501]));
    world.expect(put, 200, json!({"map_id": uuid(711)}));
    mapped(&world, &after);
    let (server, tool) = (uuid(11), uuid(501));
    let words = [
        "set-mcp-server",
        "Buoy",
        "--mcp-server",
        &server,
        "--run-on",
        "output",
        "--capability-id",
        &tool,
    ];
    assert_eq!(data(&run(&world, &words)), Value::from(after.to_vec()));
    world.done();
}

/// A server belongs to a workspace, and nothing says in which one to look.
#[test]
fn a_server_cannot_be_named_without_its_workspace() {
    let world = world(0);
    let words = ["set-mcp-server", "Buoy", "--mcp-server", "crane"];
    let error = failure(&run(&world, &words), 2);
    assert!(
        error.contains("`crane` is not the ID") && error.contains("workspace"),
        "{error}"
    );
    let words = ["sync-mcp-servers", "Buoy", "--file", "-", "--force"];
    let file = json!([{"mcp_server_id": uuid(11)}, {"mcp_server_id": "crane"}]).to_string();
    let error = failure(&run_with(&world, &words, &file), 1);
    assert!(
        error.contains("`crane` is not the ID") && error.contains("workspace"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_error_names_the_command_of_this_kind() {
    let world = world(2);
    let before = [mapping(12, BOTH, &[])];
    for_mcp(&world);
    mapped(&world, &before);
    mapped(&world, &before);
    let put = Expect::put(format!("{}/{}", servers_path(), uuid(11))).any_body();
    world.expect(put, 502, json!({}));
    let words = ["set-mcp-server", "Buoy", "--mcp-server", &uuid(11)];
    let error = failure(&run(&world, &words), 1);
    assert!(
        error.contains("admin-guardrails list-mcp-servers"),
        "{error}"
    );
    world.done();
}

/// The service leaves out what nobody set, and the SDK insists on more than this command needs.
#[test]
fn an_answer_with_less_than_the_sdk_wants_is_read_too() {
    let world = world(2);
    let mut item = whole();
    item["actions"] = json!({"deny": true});
    item["checks"] =
        json!([{"id": "default.wordCount", "name": "Short", "parameters": {"maxWords": 90}}]);
    item.as_object_mut().unwrap().remove("owner_id");
    get(&world, &item);
    get(&world, &item);
    assert_eq!(data(&run(&world, &["get", &uuid(1)])), item);

    list(&world, &[listed(1, "Buoy")]);
    get(&world, &item);
    get(&world, &item);
    put(
        &world,
        json!({"name": "Buoy", "checks": item["checks"], "actions": {"deny": false}}),
    );
    let after = with(item, "actions", json!({"deny": false}));
    get(&world, &after);
    get(&world, &after);
    let file = json!([{"name": "Buoy", "actions": {"deny": false}}]);
    assert_eq!(data(&import(&world, &file))[0]["result"], "updated");
    world.done();
}

/// No rule finds a secret in a text, so such an answer is not shown.
#[test]
fn checks_or_actions_in_another_form_are_an_error_that_shows_nothing() {
    for field in ["checks", "actions"] {
        for words in ["get Buoy", "export"] {
            let world = world(1);
            list(&world, &[listed(1, "Buoy")]);
            let item = with(whole(), field, r#"[{"apiKey":"s3cret-a"}]"#.into());
            get(&world, &item);
            get(&world, &item);
            let run = run(&world, &words.split(' ').collect::<Vec<_>>());
            let error = failure(&run, 1);
            assert!(
                error.contains(&format!("`{field}` is missing or not")),
                "{error}"
            );
            for text in [error, run.stdout_text().into_owned(), traced(&world)] {
                assert!(!text.contains("s3cret"), "{text}");
            }
            world.done();
        }
    }
}
