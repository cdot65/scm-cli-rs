//! `list-workspaces` and `set-workspaces` of `scm airs gateway mcp-integrations`: what is not the same as for an
//! integration with an AI provider.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::gateway_mcp_integrations::{buoy, path, searched};
use super::{World, data, done, failure};

const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000b";

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps", "sase"], sign_ins))
}

fn at() -> String {
    format!("{}/workspaces", path(1))
}

fn binding(id: &str, enabled: bool) -> Value {
    json!({
        "id": id, "enabled": enabled, "status": "active", "created_at": "2026-12-01T10:00:00Z",
        "last_updated_at": "2026-12-01T10:00:00Z",
    })
}

/// Without a total, as a real tenant sends it.
fn answer(bindings: &[Value], global: Value) -> Value {
    json!({"object": "list", "workspaces": bindings, "global_workspace_access": global})
}

fn off() -> Value {
    json!({"enabled": false})
}

fn shown(world: &World, answer: &Value) {
    world.expect(Expect::get(at()), 200, answer.clone());
}

fn body(workspaces: Value, global: Value, override_existing: bool) -> Value {
    let mut body = json!({
        "workspaces": workspaces, "override_existing_workspace_access": override_existing,
    });
    if !global.is_null() {
        body["global_workspace_access"] = global;
    }
    body
}

/// A whole change, from the search to the last look.
fn changed(world: &World, before: &Value, body: Value, after: &Value) {
    searched(world);
    shown(world, before);
    shown(world, before);
    world.expect(Expect::put(at()).json(body), 200, json!({"success": true}));
    shown(world, after);
}

#[track_caller]
fn run_with(world: &World, command: &str, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "mcp-integrations", command, "Buoy"];
    let args = [&start[..], words, &["--output", "json"]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn set(world: &World, words: &[&str]) -> Run {
    run_with(world, "set-workspaces", words, "")
}

#[test]
fn both_shapes_of_the_list_are_shown_in_one() {
    let there = answer(&[binding(LAB, true), binding(QUAY, false)], off());
    let mut other = json!({"object": "list", "total": 2, "global_workspace_access": off()});
    other["data"] = there["workspaces"].clone();
    let mut counted = there.clone();
    counted["total"] = 2.into();
    let world = world(3);
    for (sent, listed) in [(&there, &there), (&other, &counted)] {
        searched(&world);
        shown(&world, sent);
        assert_eq!(data(&run_with(&world, "list-workspaces", &[], "")), *listed);
    }
    searched(&world);
    shown(&world, &there);
    let args = ["airs", "gateway", "mcp-integrations", "list-workspaces"];
    let run = done(world.runner(&[&args[..], &["Buoy"]].concat()).run());
    let text = run.stdout_text().into_owned();
    assert!(text.contains("Global access:"), "{text}");
    assert!(text.contains(QUAY), "{text}");
    assert!(!text.contains("limits"), "{text}");
    world.done();
}

/// An empty list would look as if no workspace had access.
#[test]
fn an_answer_without_a_list_is_an_error() {
    let world = world(1);
    searched(&world);
    shown(&world, &json!({"global_workspace_access": off()}));
    let error = failure(&run_with(&world, "list-workspaces", &[], ""), 1);
    assert!(error.contains("no list of workspaces"), "{error}");
    world.done();
}

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let mut there = answer(&[binding(LAB, true)], off());
    there["total"] = 3.into();
    for (command, words) in [
        ("list-workspaces", &[][..]),
        ("set-workspaces", &["--enable", QUAY]),
    ] {
        let world = world(1);
        searched(&world);
        shown(&world, &there);
        let error = failure(&run_with(&world, command, words, ""), 1);
        assert!(error.contains("(1 of 3)"), "{error}");
        world.done();
    }
}

/// Then `get` has it.
#[test]
fn global_access_that_the_list_leaves_out_is_read_from_the_integration() {
    let on = json!({"enabled": true});
    let mut bare = answer(&[binding(LAB, true)], Value::Null);
    bare.as_object_mut()
        .unwrap()
        .remove("global_workspace_access");
    let mut item = buoy();
    item["global_workspace_access"] = on.clone();
    let world = world(2);
    let look = |world: &World| {
        shown(world, &bare);
        world.expect(Expect::get(path(1)), 200, item.clone());
    };
    searched(&world);
    look(&world);
    look(&world);
    let rows = json!([{"id": QUAY, "enabled": true}]);
    let put = Expect::put(at()).json(body(rows, on.clone(), false));
    world.expect(put, 200, json!({}));
    bare["workspaces"] = json!([binding(LAB, true), binding(QUAY, true)]);
    shown(&world, &bare);
    world.expect(Expect::get(path(1)), 200, item.clone());
    let run = set(&world, &["--enable", QUAY]);
    assert_eq!(data(&run)["global_workspace_access"], on);
    world.done();
}

/// Seen with a real tenant. Nobody has decided it, so nothing decides it here either.
#[test]
fn global_access_that_was_never_set_stays_so_and_can_be_set() {
    let before = answer(&[binding(LAB, true)], Value::Null);
    let after = answer(&[binding(LAB, true), binding(QUAY, true)], Value::Null);
    let rows = json!([{"id": QUAY, "enabled": true}]);
    let world = world(7);
    changed(&world, &before, body(rows, Value::Null, false), &after);
    assert_eq!(data(&set(&world, &["--enable", QUAY])), after);
    // An edited list still has it.
    searched(&world);
    shown(&world, &after);
    let words = ["--file", "-"];
    let same = run_with(&world, "set-workspaces", &words, &after.to_string());
    assert_eq!(data(&same), after);
    for (typed, says) in [
        ("true", "turn on global access"),
        ("false", "set global access to off"),
    ] {
        let global = json!({"enabled": typed == "true"});
        let with = answer(&[binding(LAB, true)], global.clone());
        changed(&world, &before, body(json!([]), global, false), &with);
        let run = set(&world, &["--global-access", typed]);
        assert_eq!(data(&run), with);
        assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
    }
    world.done();
}

/// Neither says that it is off.
#[test]
fn the_list_says_that_global_access_is_not_set() {
    let null = answer(&[], Value::Null);
    let mut missing = null.clone();
    let mut item = buoy();
    for fields in [&mut missing, &mut item] {
        let fields = fields.as_object_mut().unwrap();
        fields.remove("global_workspace_access");
    }
    for (there, is_set) in [
        (null, false),
        (missing, false),
        (answer(&[], json!({})), false),
        (answer(&[], off()), true),
    ] {
        let world = world(1);
        searched(&world);
        shown(&world, &there);
        if there.get("global_workspace_access").is_none() {
            // Once more without the SDK's types, which insist on the field.
            for _ in 0..2 {
                world.expect(Expect::get(path(1)), 200, item.clone());
            }
        }
        let run = run_with(&world, "list-workspaces", &[], "");
        assert_eq!(data(&run), there);
        let status = run.stderr_text();
        let says = status.contains("global access is not set");
        assert_eq!(says, !is_set, "{there}: {status}");
        world.done();
    }
}

#[test]
fn global_access_that_comes_by_itself_is_reported() {
    let before = answer(&[binding(LAB, false)], Value::Null);
    let rows = json!([{"id": LAB, "enabled": true}]);
    for on in [false, true] {
        let after = answer(&[binding(LAB, true)], json!({"enabled": on}));
        let world = world(2);
        let body = body(rows.clone(), Value::Null, false);
        changed(&world, &before, body, &after);
        let run = set(&world, &["--enable", LAB]);
        if on {
            let error = failure(&run, 1);
            assert!(error.contains("`global_workspace_access`"), "{error}");
        } else {
            assert_eq!(data(&run), after);
            let status = run.stderr_text();
            assert!(status.contains("off by itself"), "{status}");
        }
        world.done();
    }
}

#[test]
fn only_what_is_named_is_sent_with_the_global_access_that_is_there() {
    let on = json!({"enabled": true});
    let before = answer(&[binding(LAB, true), binding(QUAY, true)], on.clone());
    let after = answer(&[binding(LAB, true), binding(QUAY, false)], on.clone());
    let rows = json!([{"id": QUAY, "enabled": false}]);
    let world = world(2);
    changed(&world, &before, body(rows, on, false), &after);
    let run = set(&world, &["--disable", QUAY, "--force"]);
    assert_eq!(data(&run), after);
    assert!(
        !run.stderr_text().contains("default provider"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn the_others_go_only_with_remove_others() {
    let before = answer(&[binding(LAB, true), binding(QUAY, true)], off());
    let after = answer(&[binding(LAB, true)], off());
    let world = world(2);
    searched(&world);
    shown(&world, &before);
    // For the names of what goes.
    let known = json!({"object": "list", "total": 0, "has_more": false, "data": []});
    world.expect(Expect::get("/ai_gw/v2/workspaces"), 200, known);
    shown(&world, &before);
    let rows = json!([{"id": LAB, "enabled": true}]);
    let put = Expect::put(at()).json(body(rows, off(), true));
    world.expect(put, 200, json!({}));
    shown(&world, &after);
    let run = set(&world, &["--enable", LAB, "--remove-others", "--force"]);
    assert_eq!(data(&run), after);
    assert!(
        run.stderr_text()
            .contains(&format!("remove the workspace {QUAY}"))
    );
    world.done();
}

#[test]
fn each_way_to_take_access_away_needs_a_yes() {
    let before = answer(&[binding(LAB, true)], json!({"enabled": true}));
    for words in [&["--disable", LAB][..], &["--global-access", "false"]] {
        let world = world(1);
        searched(&world);
        shown(&world, &before);
        let error = failure(&set(&world, words), 1);
        assert!(error.contains("--force"), "{error}");
        world.done();
    }
}

/// It says as little as null.
#[test]
fn global_access_without_a_value_does_not_stop_a_change() {
    let there = answer(&[binding(LAB, false)], json!({}));
    let world = world(1);
    searched(&world);
    shown(&world, &there);
    let run = set(&world, &["--enable", LAB, "--dry-run"]);
    assert_eq!(data(&run)["global_workspace_access"], json!({}));
    world.done();
}

/// An unknown field cannot go back, but nobody knows it to be something that a change takes away.
#[test]
fn an_unknown_field_of_a_workspace_is_named_and_does_not_stop_the_change() {
    let mut there = binding(LAB, true);
    there["grace"] = 5.into();
    there["note"] = Value::Null;
    let world = world(1);
    searched(&world);
    shown(&world, &answer(&[there], off()));
    let run = set(&world, &["--disable", LAB, "--dry-run"]);
    data(&run);
    let status = run.stderr_text();
    assert!(status.contains("`grace`"), "{status}");
    assert!(!status.contains("`note`"), "{status}");
    world.done();
}

/// The vendor's documents have none for these. If the service has one, it could be lost.
#[test]
fn a_limit_that_cannot_go_back_stops_the_change() {
    let limits = json!([{"type": "requests", "unit": "rpm", "value": 60}]);
    for field in ["rate_limits", "usage_limits"] {
        let mut limited = binding(LAB, true);
        limited[field] = limits.clone();
        let mut global = json!({"enabled": true});
        global[field] = limits.clone();
        // Global access goes along with every change.
        for (there, whose) in [
            (answer(&[limited], off()), LAB),
            (answer(&[binding(LAB, true)], global), "global access"),
        ] {
            for more in ["--force", "--dry-run"] {
                let world = world(1);
                searched(&world);
                shown(&world, &there);
                let error = failure(&set(&world, &["--disable", LAB, more]), 1);
                assert!(error.contains(&format!("`{field}`")), "{error}");
                assert!(error.contains(whose), "{error}");
                assert!(error.contains("nothing changed"), "{error}");
                world.done();
            }
        }
    }
}

#[test]
fn an_unknown_field_of_global_access_is_named_and_does_not_stop_the_change() {
    let global = json!({"enabled": true, "grace": 5});
    let world = world(1);
    searched(&world);
    shown(&world, &answer(&[binding(LAB, true)], global));
    let run = set(&world, &["--disable", LAB, "--dry-run"]);
    data(&run);
    let status = run.stderr_text();
    assert!(status.contains("`grace` of global access"), "{status}");
    world.done();
}

/// `scm` cannot send such a field, but it can see that it is gone.
#[test]
fn an_unknown_field_that_a_change_took_away_is_an_error() {
    let with = |mut item: Value, value: Value| {
        item["access_until"] = value;
        item
    };
    let until = || json!("2027-01-01");
    let there = |lab: Value, quay: Value, global: Value| {
        answer(
            &[
                with(binding(LAB, false), lab),
                with(binding(QUAY, true), quay),
            ],
            with(off(), global),
        )
    };
    let mut before = there(until(), until(), until());
    before["workspaces"][0]["enabled"] = true.into();
    let row = json!([{"id": LAB, "enabled": false}]);
    let of = |id: &str| format!("`access_until` of the workspace {id}");
    for (after, why) in [
        (there(until(), until(), until()), None),
        (there(Value::Null, until(), until()), Some(of(LAB))),
        (there(json!("2026-12-24"), until(), until()), Some(of(LAB))),
        // One that the request did not name.
        (there(until(), Value::Null, until()), Some(of(QUAY))),
        (
            there(until(), until(), Value::Null),
            Some("`global_workspace_access.access_until`".into()),
        ),
    ] {
        let world = world(2);
        changed(&world, &before, body(row.clone(), off(), false), &after);
        let run = set(&world, &["--disable", LAB, "--force"]);
        let Some(why) = why else {
            assert_eq!(data(&run), after);
            world.done();
            continue;
        };
        let error = failure(&run, 1);
        assert!(error.contains(&why), "{why}: {error}");
        assert!(error.contains("the service took the change"), "{error}");
        world.done();
    }
}

#[test]
fn what_only_integrations_have_is_unknown_here() {
    let world = world(0);
    let words = ["--enable", LAB, "--create-default-provider", "true"];
    let error = failure(&set(&world, &words), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}
