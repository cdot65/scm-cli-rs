//! `list-mcp-servers`, `sync-mcp-servers` and `set-mcp-server` of `scm airs gateway guardrails`.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const GUARDRAILS: &str = "/ai_gw/v2/guardrails";
const SERVERS: &str = "/ai_gw/v2/mcp-servers";
const PATH: &str = "/ai_gw/v2/guardrails/00000000-0000-4000-8000-000000000001/mcp-servers";
const LOCK: &str = "00000000-0000-4000-8000-000000000001";
const WEB: &str = "5e000000-0000-4000-8000-00000000000b";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn in_web(expect: Expect) -> Expect {
    expect.query("workspace_id", WEB)
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn found_with(world: &World, target: &str) {
    let lock = json!({
        "id": LOCK, "name": "Lock", "slug": "lock-2f", "target": target, "organisation_id": uuid(900),
        "status": "active", "owner_id": uuid(901), "updated_by": null, "workspace_id": WEB,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-02T10:00:00Z", "object": "guardrail",
    });
    let answer = json!({"object": "list", "total": 1, "data": [lock]});
    world.expect(in_web(Expect::get(GUARDRAILS)), 200, answer);
}

fn found(world: &World) {
    found_with(world, "mcp_tools");
}

/// What the service has for the server with this number.
fn mapping(server: usize, run_on: &[&str], tools: &[usize]) -> Value {
    let tools: Vec<String> = tools.iter().copied().map(uuid).collect();
    json!({
        "id": uuid(700 + server), "guardrail_id": LOCK, "mcp_server_id": uuid(server), "run_on": run_on,
        "capability_ids": tools,
    })
}

const BOTH: &[&str] = &["input", "output"];

/// It has no total, and the vendor documents none.
fn shown(world: &World, mappings: &[Value]) {
    world.expect(in_web(Expect::get(PATH)), 200, mappings.to_vec().into());
}

fn server(number: usize, name: &str, slug: &str) -> Value {
    json!({"id": uuid(number), "name": name, "slug": slug, "workspace_id": WEB, "status": "active"})
}

/// The search for a server by its name. Without a total, only an empty page says that there are no more.
fn servers(world: &World, servers: &[Value], has_total: bool) {
    let page = |number: &str| {
        let page = Expect::get(SERVERS).query("current_page", number);
        in_web(page.query("page_size", "100"))
    };
    let mut answer = json!({"object": "list", "data": servers});
    if has_total {
        answer["total"] = servers.len().into();
    }
    world.expect(page("0"), 200, answer);
    if !has_total {
        world.expect(page("1"), 200, json!({"object": "list", "data": []}));
    }
}

/// One mapping in a request, which has another name for the tools than an answer.
fn sent(run_on: &[&str], tools: &[usize]) -> Value {
    let tools: Vec<String> = tools.iter().copied().map(uuid).collect();
    json!({"run_on": run_on, "mcp_integration_capability_ids": tools})
}

fn synced(world: &World, before: &[Value], servers: Value, after: &[Value]) {
    shown(world, before);
    let answer = json!({"changed": true, "added": 1, "updated": 1, "removed": 1});
    let put = Expect::put(PATH).json(json!({ "mcp_servers": servers }));
    world.expect(in_web(put), 200, answer);
    shown(world, after);
}

fn set(world: &World, before: &[Value], server: usize, body: Value, after: &[Value]) {
    shown(world, before);
    let put = Expect::put(format!("{PATH}/{}", uuid(server))).json(body);
    world.expect(in_web(put), 200, json!({"map_id": uuid(700 + server)}));
    shown(world, after);
}

#[track_caller]
fn run_with(world: &World, command: &str, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "guardrails", command, "Lock"];
    let end = ["--workspace", WEB, "--output", "json"];
    let args = [&start[..], words, &end].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn sync(world: &World, file: &Value, words: &[&str]) -> Run {
    let words = [&["--file", "-"], words].concat();
    run_with(world, "sync-mcp-servers", &words, &file.to_string())
}

// The list.

#[test]
fn what_looks_like_a_secret_in_a_mapping_is_hidden() {
    let world = world(1);
    let mut there = mapping(11, BOTH, &[]);
    there["auth_token"] = "s3cret-tide-2".into();
    found(&world);
    shown(&world, &[there]);
    let list = data(&run_with(&world, "list-mcp-servers", &[], ""));
    assert_eq!(list[0]["auth_token"], "[redacted]");
    assert_eq!(list[0]["mcp_server_id"], uuid(11));
    world.done();
}

#[test]
fn the_list_is_what_the_service_says() {
    let there = [mapping(11, BOTH, &[]), mapping(12, &["input"], &[501, 502])];
    let world = world(3);
    for mappings in [&there[..], &[]] {
        found(&world);
        shown(&world, mappings);
        let list = data(&run_with(&world, "list-mcp-servers", &[], ""));
        assert_eq!(list, Value::from(mappings.to_vec()));
    }
    found(&world);
    shown(&world, &there);
    let args = [
        "airs",
        "gateway",
        "guardrails",
        "list-mcp-servers",
        "Lock",
        "--workspace",
        WEB,
    ];
    let run = done(world.runner(&args).run());
    let text = run.stdout_text().into_owned();
    assert!(
        text.contains(&uuid(12)) && text.contains(&uuid(502)),
        "{text}"
    );
    world.done();
}

/// The service has none for it, so nothing more is asked.
#[test]
fn a_guardrail_for_models_has_no_servers() {
    let id = uuid(11);
    for (command, words) in [
        ("list-mcp-servers", &[][..]),
        ("sync-mcp-servers", &["--file", "-", "--force"]),
        ("set-mcp-server", &["--mcp-server", &id]),
    ] {
        let world = world(1);
        found_with(&world, "llm");
        let error = failure(&run_with(&world, command, words, "[]"), 1);
        assert!(error.contains("mcp_tools"), "{error}");
        world.done();
    }
}

#[test]
fn a_server_that_comes_twice_is_an_error() {
    let world = world(1);
    found(&world);
    shown(&world, &[mapping(11, BOTH, &[]), mapping(11, BOTH, &[])]);
    let error = failure(&run_with(&world, "list-mcp-servers", &[], ""), 1);
    assert!(error.contains("twice"), "{error}");
    world.done();
}

// All of them.

#[test]
fn an_edited_list_replaces_the_mappings() {
    let before = [
        mapping(11, BOTH, &[]),
        mapping(12, &["input"], &[501]),
        mapping(13, BOTH, &[]),
    ];
    let after = [
        mapping(11, BOTH, &[]),
        mapping(12, BOTH, &[501]),
        mapping(14, BOTH, &[]),
    ];
    // A field that is not there stays, and a new one gets the vendor's default.
    let file = json!([
        before[0],
        {"mcp_server_id": uuid(12), "run_on": ["output", "input"]},
        {"mcp_server_id": "Crane"},
    ]);
    let world = world(4);
    let settled = || {
        found(&world);
        shown(&world, &before);
        servers(
            &world,
            &[server(13, "Winch", "winch"), server(14, "Crane", "crane")],
            false,
        );
        servers(
            &world,
            &[server(13, "Winch", "winch"), server(14, "Crane", "crane")],
            true,
        );
    };
    settled();
    let run = sync(&world, &file, &["--dry-run"]);
    let list = data(&run);
    assert_eq!(list.as_array().map(Vec::len), Some(3), "{list}");
    let status = run.stderr_text();
    for part in ["Winch", "Crane", &uuid(12), "how many", "nothing changed"] {
        assert!(status.contains(part), "{part}: {status}");
    }
    assert!(!status.contains(&uuid(11)), "{status}");
    settled();
    let error = failure(&sync(&world, &file, &[]), 1);
    assert!(error.contains("--force"), "{error}");
    settled();
    let mappings = json!({
        uuid(11): sent(BOTH, &[]),
        uuid(12): sent(&["output", "input"], &[501]),
        uuid(14): sent(BOTH, &[]),
    });
    synced(&world, &before, mappings, &after);
    assert_eq!(
        data(&sync(&world, &file, &["--force"])),
        Value::from(after.to_vec())
    );
    world.done();
}

/// The names are only to help. What goes is known by its ID.
#[test]
fn a_server_whose_name_cannot_be_read_is_named_by_its_id() {
    let world = world(2);
    let before = [mapping(11, BOTH, &[]), mapping(13, BOTH, &[])];
    found(&world);
    shown(&world, &before);
    // The SDK signs in again and tries once more.
    let page = Expect::get(SERVERS).query("current_page", "0");
    let page = page.query("page_size", "100").times(2);
    world.expect(in_web(page), 403, json!({}));
    let run = sync(&world, &json!([before[0]]), &["--dry-run"]);
    data(&run);
    let status = run.stderr_text();
    assert!(
        status.contains(&format!("remove the MCP server {}", uuid(13))),
        "{status}"
    );
    world.done();
}

#[test]
fn an_empty_list_removes_all_after_a_question() {
    let world = world(3);
    let before = [mapping(13, BOTH, &[])];
    for force in [&[][..], &["--force"]] {
        found(&world);
        shown(&world, &before);
        servers(&world, &[server(13, "Winch", "winch")], true);
        if force.is_empty() {
            let error = failure(&sync(&world, &json!([]), force), 1);
            assert!(error.contains("--force"), "{error}");
        } else {
            synced(&world, &before, json!({}), &[]);
            assert_eq!(data(&sync(&world, &json!([]), force)), json!([]));
        }
    }
    world.done();
}

#[test]
fn what_is_like_that_already_sends_nothing() {
    let there = [mapping(11, BOTH, &[501, 502])];
    let world = world(2);
    found(&world);
    shown(&world, &there);
    let file = json!([{"mcp_server_id": uuid(11), "run_on": ["output", "input"],
                       "capability_ids": [uuid(502), uuid(501)]}]);
    let run = sync(&world, &file, &[]);
    assert_eq!(data(&run), Value::from(there.to_vec()));
    assert!(
        run.stderr_text().contains("nothing changed"),
        "{}",
        run.stderr_text()
    );
    found(&world);
    shown(&world, &there);
    let server = uuid(11);
    let words = [
        "--mcp-server",
        &server,
        "--run-on",
        "input",
        "--run-on",
        "output",
    ];
    data(&run_with(&world, "set-mcp-server", &words, ""));
    world.done();
}

#[test]
fn a_file_that_scm_does_not_understand_is_refused() {
    let one = uuid(11);
    for (file, sees_it, why) in [
        (json!(null), false, "file"),
        (json!({"data": []}), false, "`mcp_server_id`"),
        (json!([{"run_on": ["input"]}]), false, "`mcp_server_id`"),
        (
            json!([{"mcp_server_id": one}, {"mcp_server_id": one}]),
            true,
            "more than once",
        ),
        (
            json!([{"mcp_server_id": one, "colour": "red"}]),
            true,
            "`colour`",
        ),
        (
            json!([{"mcp_server_id": one, "run_on": []}]),
            true,
            "run_on",
        ),
        (
            json!([{"mcp_server_id": one, "run_on": ["sideways"]}]),
            true,
            "run_on",
        ),
        (
            json!([{"mcp_server_id": one, "capability_ids": ["crane"]}]),
            true,
            "capability_ids",
        ),
        (
            json!([{"mcp_server_id": one, "capability_ids": null}]),
            true,
            "capability_ids",
        ),
    ] {
        let world = world(usize::from(sees_it));
        if sees_it {
            found(&world);
            shown(&world, &[mapping(11, BOTH, &[501])]);
        }
        let error = failure(&sync(&world, &file, &["--force"]), 1);
        assert!(error.contains(why), "{file}: {error}");
        world.done();
    }
}

#[test]
fn a_name_and_an_id_can_mean_the_same_server() {
    let world = world(1);
    found(&world);
    shown(&world, &[mapping(11, BOTH, &[])]);
    servers(&world, &[server(11, "Crane", "crane")], true);
    let file = json!([{"mcp_server_id": uuid(11)}, {"mcp_server_id": "crane"}]);
    let error = failure(&sync(&world, &file, &["--force"]), 1);
    assert!(error.contains("more than once"), "{error}");
    world.done();
}

// One of them.

#[test]
fn a_new_server_is_checked_whole_and_the_others_stay() {
    let before = [mapping(12, &["input"], &[501])];
    let after = [before[0].clone(), mapping(11, BOTH, &[])];
    for has_total in [true, false] {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        let all = [server(11, "Crane", "crane"), server(12, "Winch", "winch")];
        servers(&world, &all, has_total);
        set(&world, &before, 11, sent(BOTH, &[]), &after);
        let words = ["--mcp-server", "Crane"];
        let run = run_with(&world, "set-mcp-server", &words, "");
        assert_eq!(data(&run), Value::from(after.to_vec()));
        world.done();
    }
}

/// Fewer tools or one direction less are a loss. More are none.
#[test]
fn what_no_flag_names_stays_and_less_is_asked_for() {
    let server = uuid(11);
    let (one, two) = (uuid(501), uuid(502));
    for (before, words, after, asks) in [
        (
            mapping(11, &["input"], &[501]),
            &["--run-on", "input", "--run-on", "output"][..],
            (BOTH, &[501][..]),
            false,
        ),
        (
            mapping(11, BOTH, &[501]),
            &["--run-on", "input"],
            (&["input"][..], &[501]),
            true,
        ),
        (
            mapping(11, BOTH, &[501]),
            &["--capability-id", &one, "--capability-id", &two],
            (BOTH, &[501, 502]),
            false,
        ),
        (
            mapping(11, BOTH, &[]),
            &["--capability-id", &one],
            (BOTH, &[501]),
            true,
        ),
        (
            mapping(11, BOTH, &[501]),
            &["--all-capabilities"],
            (BOTH, &[]),
            false,
        ),
    ] {
        let words = [&["--mcp-server", &*server], words].concat();
        let there = [before];
        let world = world(2 + usize::from(asks));
        if asks {
            found(&world);
            shown(&world, &there);
            let error = failure(&run_with(&world, "set-mcp-server", &words, ""), 1);
            assert!(error.contains("--force"), "{words:?}: {error}");
        }
        found(&world);
        shown(&world, &there);
        let now = [mapping(11, after.0, after.1)];
        set(&world, &there, 11, sent(after.0, after.1), &now);
        let words = [&words[..], &["--force"][..usize::from(asks)]].concat();
        let run = run_with(&world, "set-mcp-server", &words, "");
        assert_eq!(data(&run), Value::from(now.to_vec()));
        world.done();
    }
}

#[test]
fn a_wrong_flag_sends_nothing() {
    let id = uuid(11);
    for words in [
        &[][..],
        &["--mcp-server", ""],
        &["--mcp-server", &id, "--run-on", "sideways"],
        &["--mcp-server", &id, "--capability-id", "crane"],
        &[
            "--mcp-server",
            &id,
            "--capability-id",
            &id,
            "--all-capabilities",
        ],
    ] {
        let world = world(0);
        let error = failure(&run_with(&world, "set-mcp-server", words, ""), 2);
        assert!(!error.contains("unknown command"), "{error}");
        assert!(!error.contains("unrecognized"), "{error}");
        world.done();
    }
}

// What can go wrong.

#[test]
fn somebody_elses_change_in_the_meantime_stops_it() {
    let world = world(2);
    found(&world);
    shown(&world, &[mapping(12, BOTH, &[])]);
    shown(&world, &[mapping(12, BOTH, &[]), mapping(13, BOTH, &[])]);
    let words = ["--mcp-server", &uuid(11)];
    let error = failure(&run_with(&world, "set-mcp-server", &words, ""), 1);
    assert!(error.contains("changed the guardrail"), "{error}");
    assert!(error.contains(&uuid(13)), "{error}");
    world.done();
}

#[test]
fn a_change_that_did_something_else_or_whose_answer_is_lost_is_an_error() {
    let before = [mapping(12, BOTH, &[])];
    let words = ["--mcp-server", &uuid(11)];
    let world = world(4);
    found(&world);
    shown(&world, &before);
    set(
        &world,
        &before,
        11,
        sent(BOTH, &[]),
        &[mapping(11, &["input"], &[])],
    );
    let error = failure(&run_with(&world, "set-mcp-server", &words, ""), 1);
    for part in ["the service took the change", "`run_on`", &uuid(12)] {
        assert!(error.contains(part), "{error}");
    }
    found(&world);
    shown(&world, &before);
    shown(&world, &before);
    let put = Expect::put(format!("{PATH}/{}", uuid(11))).any_body();
    world.expect(in_web(put), 502, json!({}));
    let error = failure(&run_with(&world, "set-mcp-server", &words, ""), 1);
    assert!(
        error.contains("may already have acted") && error.contains("guardrails list-mcp-servers"),
        "{error}"
    );
    world.done();
}
