//! `list-workspaces` and `set-workspaces` of `scm airs gateway integrations`: no workspace may lose its access
//! without a word.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const INTEGRATIONS: &str = "/ai_gw/admin/v2/integrations";
const PIER: &str = "00000000-0000-4000-8000-000000000001";
const PATH: &str = "/ai_gw/admin/v2/integrations/00000000-0000-4000-8000-000000000001/workspaces";
const SERVICE: &str = "/airs/workspace/v1/workspaces";
const GATEWAY: &str = "/ai_gw/v2/workspaces";

const LAB: &str = "5e000000-0000-4000-8000-00000000000a";
const QUAY: &str = "5e000000-0000-4000-8000-00000000000b";
const MOLE: &str = "5e000000-0000-4000-8000-00000000000c";
/// Name, UUID and slug of every workspace that the gateway lists.
const KNOWN: [(&str, &str, &str); 3] = [
    ("lab", LAB, "ws-lab-1"),
    ("quay", QUAY, "ws-quay-2"),
    ("mole", MOLE, "ws-mole-3"),
];

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps", "sase"], sign_ins))
}

/// The integration is found by its name.
fn found(world: &World) {
    let pier = json!({
        "id": PIER, "organisation_id": PIER, "name": "Pier", "slug": "pier", "owner_id": PIER,
        "status": "active", "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null,
        "description": null, "type": "organisation", "workspace_id": null, "tags": null,
        "ai_provider_id": PIER, "object": "integration",
    });
    let page = Expect::get(INTEGRATIONS)
        .query("current_page", "0")
        .query("page_size", "100");
    let answer = json!({"object": "list", "total": 1, "data": [pier]});
    world.expect(page, 200, answer);
}

fn binding(id: &str, enabled: bool) -> Value {
    json!({
        "id": id, "enabled": enabled, "usage_limits": null, "rate_limits": null, "status": "active",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "last_reset_at": null,
    })
}

/// With limits, as the service reports on them.
fn limited(id: &str, enabled: bool) -> Value {
    let mut binding = binding(id, enabled);
    binding["usage_limits"] = json!([{
        "type": "cost", "credit_limit": 40, "alert_threshold": 30, "periodic_reset": "monthly",
        "periodic_reset_days": null, "current_usage": 12.5, "last_reset_at": null,
    }]);
    binding["rate_limits"] = json!([{"type": "requests", "unit": "rpm", "value": 60}]);
    binding
}

/// What goes back of [`limited`].
fn limits() -> Value {
    json!({
        "usage_limits": [{
            "type": "cost", "credit_limit": 40, "alert_threshold": 30, "periodic_reset": "monthly",
        }],
        "rate_limits": [{"type": "requests", "unit": "rpm", "value": 60}],
    })
}

fn sent(id: &str, enabled: bool, limits: Value) -> Value {
    let mut sent = json!({"id": id, "enabled": enabled});
    for field in ["usage_limits", "rate_limits"] {
        if let Some(limit) = limits.get(field) {
            sent[field] = limit.clone();
        }
    }
    sent
}

fn none() -> Value {
    json!({"usage_limits": null, "rate_limits": null})
}

/// A real tenant sent no total, although the vendor documents one.
fn answer(bindings: &[Value], global: Value) -> Value {
    json!({
        "object": "list", "workspaces": bindings, "global_workspace_access": global,
    })
}

fn off() -> Value {
    json!({"enabled": false})
}

/// The two ways to say that nobody has set global access. A real tenant sent null.
fn never_set(bindings: &[Value]) -> [Value; 2] {
    let null = answer(bindings, Value::Null);
    let mut missing = null.clone();
    let fields = missing.as_object_mut();
    fields.map(|fields| fields.remove("global_workspace_access"));
    [null, missing]
}

fn shown(world: &World, answer: &Value) {
    world.expect(Expect::get(PATH), 200, answer.clone());
}

fn body(workspaces: &[Value], global: Value, override_existing: bool) -> Value {
    let mut body = json!({
        "override_existing_workspace_access": override_existing, "create_default_provider": false,
    });
    if !global.is_null() {
        body["global_workspace_access"] = global;
    }
    if !workspaces.is_empty() {
        body["workspaces"] = workspaces.into();
    }
    body
}

/// The change, after the second look at what is there.
fn changed(world: &World, before: &Value, body: Value, after: &Value) {
    shown(world, before);
    let receipt = json!({"success": true});
    world.expect(Expect::put(PATH).json(body), 200, receipt);
    shown(world, after);
}

fn listed(world: &World) {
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

/// What a name or a slug makes scm ask.
fn looked_up(world: &World, typed: &str) {
    let named = Expect::get(SERVICE)
        .query("exact_name", typed)
        .query("limit", "100")
        .query("offset", "0");
    let answer = json!({"workspaces": [], "total_count": 0, "limit": 100, "offset": 0});
    world.expect(named, 200, answer);
    listed(world);
}

#[track_caller]
fn run_with(world: &World, command: &str, words: &[&str], stdin: &str) -> Run {
    let start = ["airs", "gateway", "integrations", command, "Pier"];
    let args = [&start[..], words, &["--output", "json"]].concat();
    done(world.runner(&args).stdin(stdin).run())
}

#[track_caller]
fn set(world: &World, words: &[&str]) -> Run {
    run_with(world, "set-workspaces", words, "")
}

#[track_caller]
fn set_from(world: &World, file: &Value, words: &[&str]) -> Run {
    let words = [&["--file", "-"], words].concat();
    run_with(world, "set-workspaces", &words, &file.to_string())
}

/// Runs a command that has to stop before it changes anything.
#[track_caller]
fn refused(before: &Value, prepare: impl Fn(&World), words: &[&str], code: i32) -> String {
    let world = world(1);
    found(&world);
    shown(&world, before);
    prepare(&world);
    let error = failure(&set(&world, words), code);
    world.done();
    error
}

// The list.

#[test]
fn the_list_is_what_the_service_says() {
    let there = answer(
        &[limited(LAB, true), binding(QUAY, false)],
        json!({"enabled": true}),
    );
    let world = world(2);
    found(&world);
    shown(&world, &there);
    assert_eq!(data(&run_with(&world, "list-workspaces", &[], "")), there);
    found(&world);
    shown(&world, &there);
    let args = ["airs", "gateway", "integrations", "list-workspaces", "Pier"];
    let run = done(world.runner(&args).run());
    let text = run.stdout_text().into_owned();
    assert!(text.contains("Global access:"), "{text}");
    assert!(text.contains("Workspace ID:"), "{text}");
    assert!(text.contains(QUAY), "{text}");
    world.done();
}

#[test]
fn a_list_that_is_cut_is_an_error_with_both_numbers() {
    let cases = [
        (vec![binding(LAB, true)], 3, "(1 of 3)"),
        // One comes twice in the place of another.
        (vec![binding(LAB, true), binding(LAB, true)], 2, "(1 of 2)"),
        (vec![binding(LAB, true), binding(QUAY, true)], 1, "(2 of 1)"),
    ];
    for (bindings, total, numbers) in cases {
        for command in ["list-workspaces", "set-workspaces"] {
            let mut there = answer(&bindings, off());
            there["total"] = total.into();
            let world = world(1);
            found(&world);
            shown(&world, &there);
            let words = ["--global-access", "true"];
            let words = if command == "set-workspaces" {
                &words[..]
            } else {
                &[]
            };
            let error = failure(&run_with(&world, command, words, ""), 1);
            assert!(error.contains(numbers), "{error}");
            world.done();
        }
    }
}

/// Then a workspace that nobody sees can only lose its access through `--remove-others`.
#[test]
fn without_a_total_only_remove_others_says_that_there_may_be_more() {
    let there = answer(&[binding(LAB, true), binding(QUAY, true)], off());
    let mut counted = there.clone();
    counted["total"] = 2.into();
    let warning = "does not say how many workspaces there are";
    for (there, words, warns) in [
        (&there, &["--disable", LAB, "--dry-run"][..], false),
        (
            &there,
            &["--enable", LAB, "--remove-others", "--dry-run"],
            true,
        ),
        (
            &counted,
            &["--enable", LAB, "--remove-others", "--dry-run"],
            false,
        ),
    ] {
        let world = world(1);
        found(&world);
        shown(&world, there);
        if words.contains(&"--remove-others") {
            listed(&world);
        }
        let status = set(&world, words).stderr_text().into_owned();
        assert_eq!(status.contains(warning), warns, "{status}");
        world.done();
    }
}

/// A total that is there goes with the entries.
#[test]
fn a_total_that_is_there_is_shown_as_it_would_be() {
    let mut there = answer(&[binding(LAB, true), binding(QUAY, true)], off());
    there["total"] = 2.into();
    let world = world(1);
    found(&world);
    shown(&world, &there);
    listed(&world);
    let run = set(&world, &["--enable", LAB, "--remove-others", "--dry-run"]);
    assert_eq!(data(&run)["total"], 1);
    world.done();
}

// Global access that nobody has set.

/// That is not the same as off, and the list must not say so.
#[test]
fn the_list_says_that_global_access_is_not_set() {
    let set = [true, false].map(|on| answer(&[], json!({"enabled": on})));
    for (is_set, there) in [(false, never_set(&[])), (true, set)] {
        for there in there {
            let world = world(2);
            found(&world);
            shown(&world, &there);
            let run = run_with(&world, "list-workspaces", &[], "");
            assert_eq!(data(&run), there);
            let note = "global access is not set";
            let status = run.stderr_text();
            assert_eq!(status.contains(note), !is_set, "{there}: {status}");
            found(&world);
            shown(&world, &there);
            let args = ["airs", "gateway", "integrations", "list-workspaces", "Pier"];
            let run = done(world.runner(&args).run());
            let (text, status) = (run.stdout_text(), run.stderr_text());
            assert_eq!(run.code(), Some(0), "{status}");
            assert_eq!(status.contains(note), !is_set, "{there}: {status}");
            let says = text.contains("true") || text.contains("false");
            assert_eq!(says, is_set, "{there}: {text}");
            world.done();
        }
    }
}

/// Nobody has decided it, so the request does not either.
#[test]
fn global_access_that_was_never_set_stays_out_of_the_request() {
    let before = never_set(&[limited(LAB, false)]);
    let after = never_set(&[limited(LAB, true)]);
    for (before, after) in before.iter().zip(&after) {
        let world = world(3);
        found(&world);
        shown(&world, before);
        let run = set(&world, &["--enable", LAB, "--dry-run"]);
        assert_eq!(data(&run), *after);
        found(&world);
        shown(&world, before);
        let sent = body(&[sent(LAB, true, limits())], Value::Null, false);
        changed(&world, before, sent, after);
        let run = set(&world, &["--enable", LAB]);
        assert_eq!(data(&run), *after);
        assert!(!run.stderr_text().contains("global access"));
        world.done();
    }
}

#[test]
fn global_access_that_was_never_set_can_be_turned_on_and_off() {
    for before in never_set(&[binding(LAB, true)]) {
        for (typed, says) in [
            ("true", "turn on global access"),
            ("false", "set global access to off"),
        ] {
            let global = json!({"enabled": typed == "true"});
            let after = answer(&[binding(LAB, true)], global.clone());
            let file = json!({"global_workspace_access": global}).to_string();
            for (words, stdin) in [
                (["--global-access", typed], ""),
                (["--file", "-"], file.as_str()),
            ] {
                let world = world(2);
                found(&world);
                shown(&world, &before);
                let body = body(&[], global.clone(), false);
                changed(&world, &before, body, &after);
                let run = run_with(&world, "set-workspaces", &words, stdin);
                assert_eq!(data(&run), after);
                assert!(run.stderr_text().contains(says), "{}", run.stderr_text());
                world.done();
            }
        }
    }
}

#[test]
fn a_list_without_global_access_can_be_edited_and_sent() {
    for before in never_set(&[binding(LAB, false)]) {
        let world = world(4);
        found(&world);
        shown(&world, &before);
        let mut file = data(&run_with(&world, "list-workspaces", &[], ""));
        found(&world);
        shown(&world, &before);
        let run = set_from(&world, &file, &[]);
        assert_eq!(data(&run), before);
        assert!(run.stderr_text().contains("nothing changed"));
        file["workspaces"][0]["enabled"] = true.into();
        found(&world);
        shown(&world, &before);
        let sent = body(&[sent(LAB, true, none())], Value::Null, false);
        changed(&world, &before, sent, &file);
        assert_eq!(data(&set_from(&world, &file, &[])), file);
        world.done();
    }
}

/// The request would leave global access out, and the limits with it.
#[test]
fn limits_for_global_access_that_was_never_set_need_a_value() {
    for before in never_set(&[]) {
        let world = world(1);
        found(&world);
        shown(&world, &before);
        let file = json!({"global_workspace_access": {"rate_limits": limits()["rate_limits"]}});
        let error = failure(&set_from(&world, &file, &[]), 1);
        assert!(error.contains("global access"), "{error}");
        assert!(error.contains("`enabled`"), "{error}");
        assert!(error.contains("nothing changed"), "{error}");
        world.done();
    }
}

/// A real service left it unset if a request left it out. If another one does not: off gives access to nobody, and
/// anything else is more than was asked for.
#[test]
fn global_access_that_comes_by_itself_is_reported() {
    let mut limited = limits();
    limited["enabled"] = false.into();
    for before in never_set(&[]) {
        for (global, is_fault) in [
            (off(), false),
            (json!({"enabled": false, "usage_limits": null}), false),
            (json!({"enabled": true}), true),
            (limited.clone(), true),
        ] {
            let after = answer(&[binding(QUAY, true)], global);
            let world = world(2);
            found(&world);
            shown(&world, &before);
            let row = json!({"id": QUAY, "enabled": true});
            changed(&world, &before, body(&[row], Value::Null, false), &after);
            let run = set(&world, &["--enable", QUAY]);
            if is_fault {
                let error = failure(&run, 1);
                assert!(error.contains("the service took the change"), "{error}");
                assert!(error.contains("`global_workspace_access`"), "{error}");
            } else {
                assert_eq!(data(&run), after);
                let status = run.stderr_text();
                assert!(status.contains("off by itself"), "{status}");
            }
            world.done();
        }
    }
}

/// Before the request, it was somebody else.
#[test]
fn global_access_that_somebody_sets_in_the_meantime_stops_the_change() {
    for before in never_set(&[]) {
        for typed in [&["--enable", QUAY][..], &["--global-access", "true"]] {
            let world = world(2);
            found(&world);
            shown(&world, &before);
            shown(&world, &answer(&[], off()));
            let error = failure(&set(&world, typed), 1);
            assert!(error.contains("somebody else"), "{error}");
            assert!(error.contains("nothing changed"), "{error}");
            world.done();
        }
    }
}

// What a change keeps.

/// The others stay, and so does global access with all of its limits, which nobody named.
#[test]
fn enabling_one_workspace_sends_only_that_one_and_the_global_access_that_is_there() {
    let mut global = limits();
    global["enabled"] = true.into();
    let mut global_there = global.clone();
    global_there["usage_limits"][0]["current_usage"] = 3.into();
    let before = answer(&[limited(LAB, true)], global_there.clone());
    let after = answer(
        &[limited(LAB, true), binding(QUAY, true)],
        global_there.clone(),
    );
    for typed in ["quay", "ws-quay-2", QUAY] {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        if typed != QUAY {
            looked_up(&world, typed);
        }
        let row = json!({"id": QUAY, "enabled": true});
        changed(&world, &before, body(&[row], global.clone(), false), &after);
        let run = set(&world, &["--enable", typed]);
        assert_eq!(data(&run), after);
        let status = run.stderr_text();
        assert!(status.contains("without a default provider"), "{status}");
        world.done();
    }
}

/// Nobody says whether the service keeps what a changed workspace had, so it goes along.
#[test]
fn the_limits_of_a_workspace_go_back_with_it() {
    let before = answer(&[limited(LAB, false), limited(QUAY, true)], off());
    let after = answer(&[limited(LAB, true), limited(QUAY, true)], off());
    let world = world(2);
    found(&world);
    shown(&world, &before);
    let sent = body(&[sent(LAB, true, limits())], off(), false);
    changed(&world, &before, sent, &after);
    assert_eq!(data(&set(&world, &["--enable", LAB])), after);
    world.done();
}

#[test]
fn limits_that_cannot_go_back_stop_the_change() {
    let mut two = limited(LAB, false);
    two["rate_limits"] = json!([
        {"type": "requests", "unit": "rpm", "value": 60}, {"type": "tokens", "unit": "rpd", "value": 9},
    ]);
    let mut unknown = limited(LAB, false);
    unknown["usage_limits"][0]["grace"] = 5.into();
    let mut object = limited(LAB, false);
    object["usage_limits"] = json!({"credit_limit": 4});
    for (there, field) in [
        (two, "rate_limits"),
        (unknown, "usage_limits"),
        (object, "usage_limits"),
    ] {
        let error = refused(
            &answer(&[there], off()),
            |_| {},
            &["--enable", LAB, "--force"],
            1,
        );
        assert!(error.contains(field), "{error}");
        assert!(error.contains(LAB), "{error}");
        assert!(error.contains("nothing changed"), "{error}");
    }
    // The global ones go along with every change.
    let global = json!({"enabled": true, "usage_limits": [{"credit_limit": 1, "grace": 2}]});
    let error = refused(&answer(&[], global), |_| {}, &["--enable", LAB], 1);
    assert!(error.contains("global access"), "{error}");
}

#[test]
fn what_is_so_already_sends_nothing() {
    let there = answer(&[limited(LAB, true), binding(QUAY, false)], off());
    for words in [
        &["--enable", LAB][..],
        &["--disable", QUAY],
        &["--global-access", "false"],
        // There is no other.
        &["--enable", LAB, "--disable", QUAY, "--remove-others"],
    ] {
        let world = world(1);
        found(&world);
        shown(&world, &there);
        let run = set(&world, words);
        assert_eq!(data(&run), there);
        assert!(run.stderr_text().contains("nothing changed"));
        world.done();
    }
}

// What takes access away.

#[test]
fn each_way_to_take_access_away_needs_a_yes() {
    let before = answer(
        &[limited(LAB, true), binding(QUAY, true)],
        json!({"enabled": true}),
    );
    let mut lower = limited(LAB, true);
    lower["usage_limits"][0]["credit_limit"] = 1.into();
    let lower = json!({"workspaces": [lower]}).to_string();
    let global = json!({"global_workspace_access": {"rate_limits": limits()["rate_limits"]}});
    let global = global.to_string();
    let cases: [(&[&str], &str, bool); 5] = [
        (&["--disable", LAB], "", false),
        (&["--global-access", "false"], "", false),
        (&["--enable", LAB, "--remove-others"], "", true),
        (&["--file", "-"], &lower, false),
        (&["--file", "-"], &global, false),
    ];
    for (words, stdin, lists) in cases {
        let world = world(1);
        found(&world);
        shown(&world, &before);
        if lists {
            listed(&world);
        }
        let error = failure(&run_with(&world, "set-workspaces", words, stdin), 1);
        assert!(error.contains("--force"), "{words:?}: {error}");
        world.done();
    }
}

#[test]
fn a_workspace_that_is_disabled_keeps_its_limits() {
    let before = answer(&[limited(LAB, true), binding(QUAY, true)], off());
    let after = answer(&[limited(LAB, false), binding(QUAY, true)], off());
    let world = world(2);
    found(&world);
    shown(&world, &before);
    let sent = body(&[sent(LAB, false, limits())], off(), false);
    changed(&world, &before, sent, &after);
    assert_eq!(data(&set(&world, &["--disable", LAB, "--force"])), after);
    world.done();
}

#[test]
fn global_access_can_be_turned_off_and_keeps_its_limits() {
    let limit = limits();
    let global = |enabled: bool| json!({"enabled": enabled, "usage_limits": limit["usage_limits"], "rate_limits": null});
    let before = answer(&[binding(LAB, true)], global(true));
    let after = answer(&[binding(LAB, true)], global(false));
    let world = world(2);
    found(&world);
    shown(&world, &before);
    changed(&world, &before, body(&[], global(false), false), &after);
    let run = set(&world, &["--global-access", "false", "--force"]);
    assert_eq!(data(&run), after);
    world.done();
}

/// The service drops what is not in the request, so all that was named is in it, also what does not change.
#[test]
fn only_remove_others_drops_a_workspace_and_it_names_each() {
    let before = answer(
        &[limited(LAB, true), binding(QUAY, true), binding(MOLE, true)],
        off(),
    );
    let after = answer(&[limited(LAB, true), binding(QUAY, false)], off());
    let words = ["--enable", LAB, "--disable", QUAY, "--remove-others"];
    let world = world(3);
    found(&world);
    shown(&world, &before);
    listed(&world);
    let run = set(&world, &[&words[..], &["--dry-run"]].concat());
    assert_eq!(data(&run), after);
    let status = run.stderr_text();
    let gone = format!("remove the workspace mole (ID {MOLE})");
    assert!(status.contains(&gone), "{status}");
    assert!(!status.contains(LAB), "{status}");
    assert!(status.contains("nothing changed"), "{status}");
    found(&world);
    shown(&world, &before);
    listed(&world);
    let rows = [sent(LAB, true, limits()), sent(QUAY, false, none())];
    changed(&world, &before, body(&rows, off(), true), &after);
    let run = set(&world, &[&words[..], &["--force"]].concat());
    assert_eq!(data(&run), after);
    assert!(run.stderr_text().contains(&gone));
    world.done();
}

/// Without the names, the IDs are still there.
#[test]
fn names_that_the_gateway_does_not_tell_stop_nothing() {
    let before = answer(&[binding(LAB, true), binding(MOLE, true)], off());
    let world = world(1);
    found(&world);
    shown(&world, &before);
    world.expect(Expect::get(GATEWAY), 404, json!({}));
    let words = ["--enable", LAB, "--remove-others", "--dry-run"];
    let run = set(&world, &words);
    data(&run);
    let gone = format!("remove the workspace {MOLE}");
    assert!(run.stderr_text().contains(&gone));
    world.done();
}

#[test]
fn a_command_that_names_nothing_to_keep_or_change_is_a_usage_error() {
    for words in [
        &[][..],
        &["--remove-others"],
        &["--remove-others", "--global-access", "true"],
        &["--create-default-provider", "true"],
        &["--enable", ""],
        &["--file", "x", "--enable", LAB],
        &["--file", "x", "--global-access", "true"],
        &["--enable", LAB, "--default-provider-slug", "x"],
        &[
            "--enable",
            LAB,
            "--create-default-provider",
            "false",
            "--default-provider-slug",
            "x",
        ],
        &["--global-access", "perhaps"],
    ] {
        let world = world(0);
        let error = failure(&set(&world, words), 2);
        assert!(!error.contains("unknown command"), "{error}");
        world.done();
    }
}

#[test]
fn a_file_with_no_workspace_cannot_remove_the_others() {
    let world = world(0);
    let file = json!({"workspaces": []});
    let error = failure(&set_from(&world, &file, &["--remove-others"]), 1);
    assert!(error.contains("--remove-others"), "{error}");
    world.done();
}

// Which workspace is meant.

#[test]
fn a_workspace_can_be_named_only_once() {
    let there = answer(&[binding(LAB, true)], off());
    for (words, name) in [
        (["--enable", "quay", "--enable", QUAY], true),
        (["--enable", QUAY, "--disable", "quay"], true),
        (["--enable", LAB, "--enable", LAB], false),
    ] {
        let look = |world: &World| {
            if name {
                looked_up(world, "quay");
            }
        };
        let error = refused(&there, look, &words, 2);
        assert!(error.contains("more than once"), "{error}");
    }
    let world = world(1);
    found(&world);
    shown(&world, &there);
    let same = json!({"workspaces": [{"id": LAB, "enabled": false}, {"id": LAB, "enabled": true}]});
    let error = failure(&set_from(&world, &same, &["--force"]), 1);
    assert!(error.contains("more than once"), "{error}");
    world.done();
}

#[test]
fn a_workspace_that_is_not_there_stops_the_command() {
    let there = answer(&[binding(LAB, true)], off());
    let look = |world: &World| looked_up(world, "attic");
    let error = refused(&there, look, &["--enable", "attic"], 1);
    assert!(error.contains("there is no workspace"), "{error}");
    assert!(error.contains("only active workspaces"), "{error}");
    // Nobody should take that for access that is gone.
    let error = refused(&there, |_| {}, &["--disable", QUAY, "--force"], 1);
    assert!(error.contains("has no entry"), "{error}");
}

/// The vendor's documents have a slug as the ID of a workspace, and the requests take a UUID too.
#[test]
fn a_service_that_names_workspaces_by_their_slug_is_understood() {
    let before = answer(&[limited("ws-lab-1", false)], off());
    let after = answer(&[limited("ws-lab-1", true)], off());
    for typed in ["lab", LAB] {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        listed(&world);
        if typed == "lab" {
            looked_up(&world, typed);
        }
        shown(&world, &before);
        listed(&world);
        let sent = body(&[sent("ws-lab-1", true, limits())], off(), false);
        world.expect(Expect::put(PATH).json(sent), 200, json!({}));
        shown(&world, &after);
        listed(&world);
        assert_eq!(data(&set(&world, &["--enable", typed])), after);
        world.done();
    }
    // A new one has only its UUID until the service shows it.
    let before = answer(&[], off());
    let world = world(2);
    found(&world);
    shown(&world, &before);
    let row = json!({"id": LAB, "enabled": true});
    changed(
        &world,
        &before,
        body(&[row], off(), false),
        &answer(&[binding("ws-lab-1", true)], off()),
    );
    listed(&world);
    data(&set(&world, &["--enable", LAB]));
    world.done();
}

#[test]
fn a_slug_that_nobody_knows_could_be_the_workspace_that_is_meant() {
    let there = answer(&[limited("ws-old-9", true)], off());
    let error = refused(&there, listed, &["--enable", QUAY], 1);
    assert!(error.contains("ws-old-9"), "{error}");
}

// A file.

#[test]
fn the_list_can_be_edited_and_sent() {
    let there = answer(
        &[limited(LAB, true), binding(QUAY, false)],
        json!({"enabled": false, "usage_limits": null}),
    );
    let world = world(3);
    found(&world);
    shown(&world, &there);
    let mut file = data(&run_with(&world, "list-workspaces", &[], ""));
    found(&world);
    shown(&world, &there);
    let run = set_from(&world, &file, &[]);
    assert!(
        run.stderr_text().contains("nothing changed"),
        "{}",
        run.stderr_text()
    );
    assert_eq!(data(&run), there);
    file["workspaces"][1]["enabled"] = true.into();
    file["workspaces"][1]["rate_limits"] =
        json!([{"type": "tokens", "unit": "rpd", "value": 5000}]);
    file["global_workspace_access"]["enabled"] = true.into();
    found(&world);
    shown(&world, &there);
    let run = set_from(&world, &file, &["--dry-run"]);
    assert_eq!(data(&run), file);
    let status = run.stderr_text();
    assert!(
        status.contains(&format!("enable the workspace {QUAY}")),
        "{status}"
    );
    assert!(status.contains("5000"), "{status}");
    assert!(status.contains("turn on global access"), "{status}");
    world.done();
}

#[test]
fn a_file_can_change_and_take_away_limits() {
    let before = answer(&[limited(LAB, true)], off());
    let mut now = limited(LAB, true);
    now["usage_limits"][0]["credit_limit"] = 55.into();
    now["rate_limits"] = Value::Null;
    let after = answer(&[now], off());
    let file = json!({"workspaces": [{
        "id": LAB, "usage_limits": [{
            "type": "cost", "credit_limit": 55, "alert_threshold": 30, "periodic_reset": "monthly",
        }], "rate_limits": null,
    }]});
    let mut row = file["workspaces"][0].clone();
    row["enabled"] = true.into();
    let world = world(2);
    found(&world);
    shown(&world, &before);
    changed(&world, &before, body(&[row], off(), false), &after);
    assert_eq!(data(&set_from(&world, &file, &["--force"])), after);
    world.done();
}

/// It moves on by itself, so it counts only if the file says something else than the service.
#[test]
fn a_new_time_for_the_next_reset_is_a_change_that_is_checked() {
    let with = |reset: &str| {
        let mut limited = limited(LAB, true);
        limited["usage_limits"][0]["next_usage_reset_at"] = reset.into();
        limited
    };
    let (old, new) = ("2027-01-01T00:00:00Z", "2027-06-01T00:00:00Z");
    let global = |reset: &str| {
        let limits = with(reset)["usage_limits"].clone();
        json!({"enabled": false, "usage_limits": limits})
    };
    let sent_limits = |reset: &str| {
        let mut limits = limits();
        limits["usage_limits"][0]["next_usage_reset_at"] = reset.into();
        limits
    };
    let sent_global =
        |reset: &str| json!({"enabled": false, "usage_limits": sent_limits(reset)["usage_limits"]});
    let before = answer(&[with(old)], global(old));
    for (file, rows, global_row, after) in [
        (
            json!({"workspaces": [with(new)]}),
            vec![sent(LAB, true, sent_limits(new))],
            sent_global(old),
            answer(&[with(new)], global(old)),
        ),
        (
            json!({"global_workspace_access": global(new)}),
            vec![],
            sent_global(new),
            answer(&[with(old)], global(new)),
        ),
    ] {
        for (there, code) in [(&after, 0), (&before, 1)] {
            let world = world(2);
            found(&world);
            shown(&world, &before);
            let body = body(&rows, global_row.clone(), false);
            changed(&world, &before, body, there);
            let run = set_from(&world, &file, &["--force"]);
            let status = run.stderr_text();
            assert_eq!(run.code(), Some(code), "{status}");
            assert!(
                code == 1 || (status.contains(old) && status.contains(new)),
                "{status}"
            );
            assert!(code == 0 || status.contains("is different"), "{status}");
            world.done();
        }
    }
    // A file that does not have it asks for nothing.
    let world = world(1);
    found(&world);
    shown(&world, &before);
    let run = set_from(&world, &json!({"workspaces": [limited(LAB, true)]}), &[]);
    assert!(run.stderr_text().contains("nothing changed"));
    data(&run);
    world.done();
}

/// The service may add a field to a limit, and its name is all that says what it is.
#[test]
fn a_secret_in_a_limit_is_in_no_message() {
    for secret in ["s3cret-limit-1", "s3c"] {
        let mut there = limited(LAB, true);
        there["usage_limits"][0]["api_key"] = secret.into();
        let world = world(1);
        found(&world);
        shown(&world, &answer(&[there], off()));
        let file = json!({"workspaces": [{"id": LAB, "usage_limits": null}]});
        let run = set_from(&world, &file, &["--dry-run"]);
        data(&run);
        let status = run.stderr_text();
        assert!(status.contains("remove `usage_limits`"), "{status}");
        assert!(!status.contains(secret), "{status}");
        world.done();
    }
}

#[test]
fn a_file_that_scm_does_not_understand_is_refused() {
    let there = answer(&[binding(LAB, true)], off());
    for (file, sees_it, why) in [
        (json!([binding(LAB, true)]), false, "one item"),
        (json!({}), false, "`workspaces`"),
        (
            json!({"workspaces": [], "override_existing_workspace_access": true}),
            false,
            "`override_existing_workspace_access`",
        ),
        (json!({"workspaces": [{"enabled": true}]}), false, "`id`"),
        (
            json!({"workspaces": [{"id": LAB, "reset_usage": true}]}),
            true,
            "`reset_usage`",
        ),
        (json!({"workspaces": [{"id": QUAY}]}), true, "`enabled`"),
        (
            json!({"workspaces": [{"id": LAB, "enabled": "yes"}]}),
            true,
            "`enabled`",
        ),
        (
            json!({"workspaces": [{"id": LAB, "rate_limits": [{"type": "requests"}]}]}),
            true,
            "`rate_limits",
        ),
        (
            json!({"global_workspace_access": {"enabled": true, "grace": 1}}),
            true,
            "`grace`",
        ),
    ] {
        let world = world(usize::from(sees_it));
        if sees_it {
            found(&world);
            shown(&world, &there);
        }
        let error = failure(&set_from(&world, &file, &["--force"]), 1);
        assert!(error.contains(why), "{file}: {error}");
        world.done();
    }
}

#[test]
fn a_file_can_have_the_name_of_a_workspace() {
    let before = answer(&[], off());
    let world = world(1);
    found(&world);
    shown(&world, &before);
    looked_up(&world, "quay");
    let file = json!({"workspaces": [{"id": "quay", "enabled": true}]});
    let status = set_from(&world, &file, &["--dry-run"]);
    let status = status.stderr_text();
    assert!(
        status.contains(&format!("enable the workspace quay (ID {QUAY})")),
        "{status}"
    );
    world.done();
}

// The default provider.

#[test]
fn a_default_provider_is_made_only_if_somebody_asks_for_it() {
    let before = answer(&[binding(LAB, true)], off());
    let after = answer(&[binding(LAB, true), binding(QUAY, true)], off());
    // For one that is enabled already, the request is all that there is to do.
    for (id, there, limit) in [(QUAY, &after, json!({})), (LAB, &before, none())] {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        let mut wanted = body(&[sent(id, true, limit)], off(), false);
        wanted["create_default_provider"] = true.into();
        wanted["default_provider_slug"] = "pier-main".into();
        changed(&world, &before, wanted, there);
        let words = [
            "--enable",
            id,
            "--create-default-provider",
            "true",
            "--default-provider-slug",
            "pier-main",
        ];
        let run = set(&world, &words);
        assert_eq!(&data(&run), there);
        let status = run.stderr_text();
        assert!(status.contains("with a default provider"), "{status}");
        assert!(status.contains("does not show"), "{status}");
        world.done();
    }
    // Nothing of it changes, but it is sent again, so its limits have to fit.
    let mut two = limited(LAB, true);
    let limit = two["rate_limits"][0].clone();
    two["rate_limits"] = json!([limit, limit]);
    let words = [
        "--enable",
        LAB,
        "--create-default-provider",
        "true",
        "--dry-run",
    ];
    let error = refused(&answer(&[two], off()), |_| {}, &words, 1);
    assert!(error.contains("`rate_limits"), "{error}");
    let words = ["--disable", LAB, "--create-default-provider", "true"];
    let error = refused(&before, |_| {}, &words, 1);
    assert!(error.contains("default provider"), "{error}");
}

// What is there afterwards.

#[test]
fn a_change_that_did_something_else_is_an_error_that_names_it() {
    let before = answer(&[binding(LAB, true), limited(QUAY, true)], off());
    let new = || binding(MOLE, true);
    let mut poorer = limited(QUAY, true);
    poorer["usage_limits"] = Value::Null;
    let mut stray = binding(QUAY, true);
    stray["id"] = "5e000000-0000-4000-8000-00000000000d".into();
    let quay = || limited(QUAY, true);
    let lab = || binding(LAB, true);
    let cases = [
        (
            answer(&[quay(), new()], off()),
            format!("{LAB} is not there"),
        ),
        (
            answer(&[lab(), quay()], off()),
            format!("{MOLE} is not there"),
        ),
        (
            answer(&[lab(), poorer, new()], off()),
            format!("`usage_limits` of the workspace {QUAY}"),
        ),
        (
            answer(&[lab(), quay(), binding(MOLE, false)], off()),
            format!("`enabled` of the workspace {MOLE}"),
        ),
        (
            answer(&[lab(), quay(), new(), stray], off()),
            "00000000000d is there too".into(),
        ),
        (
            answer(&[lab(), quay(), new()], json!({"enabled": true})),
            "`global_workspace_access`".into(),
        ),
    ];
    for (after, why) in cases {
        let world = world(2);
        found(&world);
        shown(&world, &before);
        let row = json!({"id": MOLE, "enabled": true});
        changed(&world, &before, body(&[row], off(), false), &after);
        let error = failure(&set(&world, &["--enable", MOLE]), 1);
        assert!(error.contains(&why), "{why}: {error}");
        assert!(error.contains("the service took the change"), "{error}");
        assert!(error.contains("list-workspaces"), "{error}");
        world.done();
    }
}

#[test]
fn what_somebody_else_changed_in_the_meantime_stops_the_change() {
    let before = answer(&[binding(LAB, true)], off());
    let world = world(2);
    found(&world);
    shown(&world, &before);
    shown(
        &world,
        &answer(&[binding(LAB, true), binding(MOLE, true)], off()),
    );
    let error = failure(&set(&world, &["--enable", QUAY]), 1);
    assert!(error.contains("somebody else"), "{error}");
    assert!(error.contains(MOLE), "{error}");
    assert!(error.contains("nothing changed"), "{error}");
    world.done();
}

/// What the service only counts moves all the time.
#[test]
fn usage_that_goes_on_is_no_change() {
    let before = answer(&[limited(LAB, false)], off());
    let mut busy = limited(LAB, false);
    busy["usage_limits"][0]["current_usage"] = 13.into();
    busy["usage_limits"][0]["next_usage_reset_at"] = "2027-01-01T00:00:00Z".into();
    busy["last_updated_at"] = "2026-12-02T10:00:00Z".into();
    let after = answer(&[limited(LAB, true)], off());
    let world = world(2);
    found(&world);
    shown(&world, &before);
    let sent = body(&[sent(LAB, true, limits())], off(), false);
    changed(&world, &answer(&[busy], off()), sent, &after);
    data(&set(&world, &["--enable", LAB]));
    world.done();
}

#[test]
fn an_answer_that_is_lost_or_a_look_that_fails_says_what_is_known() {
    let before = answer(&[binding(LAB, true)], off());
    let row = json!({"id": QUAY, "enabled": true});
    let sent = body(&[row], off(), false);
    let lost = world(2);
    found(&lost);
    shown(&lost, &before);
    shown(&lost, &before);
    let put = Expect::put(PATH).json(sent.clone());
    lost.expect(put.clone(), 502, json!({}));
    let error = failure(&set(&lost, &["--enable", QUAY]), 1);
    assert!(error.contains("may already have acted"), "{error}");
    assert!(error.contains("list-workspaces"), "{error}");
    lost.done();

    let unseen = world(2);
    found(&unseen);
    shown(&unseen, &before);
    shown(&unseen, &before);
    unseen.expect(put, 200, json!({}));
    let look = Expect::get(PATH).bearer(&unseen.tenant.access_token);
    unseen.fixture.expect(look, Reply::json(404, json!({})));
    let error = failure(&set(&unseen, &["--enable", QUAY]), 1);
    assert!(error.contains("the service took the change"), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    unseen.done();
}
