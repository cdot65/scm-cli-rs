//! `list-entities` and `reset-entity` of `scm airs gateway usage-limits`: who has used how much of a budget.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::gateway_mcp_servers::{in_reef, uuid, world};
use super::gateway_usage_limits::{path, run, searched};
use super::{World, data, failure, traced};

const RESET: [&str; 4] = ["reset-entity", "Ferry budget", "--entity", "e-2"];

/// With the fields of a real answer, most of which the vendor does not document.
fn entity(number: usize, usage: Value) -> Value {
    json!({
        "id": format!("e-{number}"), "value_key": format!("metadata.crew:ada{number}@example.com"),
        "current_usage": usage, "status": "active", "is_threshold_alerts_sent": 1, "is_exhausted_alerts_sent": 0,
        "last_used_at": "2026-12-02T10:00:00Z", "object": "usage-limit-entity",
    })
}

fn page(number: usize) -> Expect {
    let page = Expect::get(format!("{}/entities", path(1)));
    let page = page.query("current_page", number.to_string());
    in_reef(page.query("page_size", "100"))
}

fn entities(world: &World, items: &[Value]) {
    let answer = json!({"object": "list", "total": items.len(), "data": items});
    world.expect(page(0), 200, answer);
}

fn two() -> [Value; 2] {
    [entity(1, 4.into()), entity(2, 12.5.into())]
}

fn reset(world: &World, status: u16) {
    let put = in_reef(Expect::put(format!("{}/entities/e-2/reset", path(1))));
    world.expect(put, status, json!({}));
}

#[test]
fn the_entities_come_from_all_pages_without_a_total() {
    let world = world(2);
    searched(&world);
    let query = |number| {
        let page = page(number).query("status", "exhausted");
        page.query("search", "ada")
    };
    let first: Vec<Value> = (0..100).map(|number| entity(number, 1.into())).collect();
    world.expect(query(0), 200, json!({"data": first}));
    world.expect(query(1), 200, json!({"data": [entity(100, 1.into())]}));
    world.expect(query(2), 200, json!({"data": []}));
    let words = ["list-entities", "Ferry budget", "--all"];
    let filters = ["--status", "exhausted", "--search", "ada"];
    let shown = data(&run(&world, &[&words[..], &filters].concat()));
    assert_eq!(shown.as_array().map(Vec::len), Some(101));
    assert_eq!(shown[100]["value_key"], "metadata.crew:ada100@example.com");
    searched(&world);
    entities(&world, &[]);
    assert_eq!(data(&run(&world, &words)), json!([]));
    world.done();
}

#[test]
fn a_cut_list_is_an_error_and_a_limit_is_not() {
    let world = world(2);
    searched(&world);
    world.expect(page(0), 200, json!({"total": 3, "data": two()}));
    world.expect(page(1), 200, json!({"total": 3, "data": []}));
    let words = ["list-entities", "Ferry budget"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("2 of 3"), "{error}");
    searched(&world);
    let short = in_reef(
        Expect::get(format!("{}/entities", path(1)))
            .query("current_page", "0")
            .query("page_size", "1"),
    );
    let answer = json!({"total": 3, "data": [entity(1, 4.into())]});
    world.expect(short, 200, answer);
    let run = run(&world, &[&words[..], &["--limit", "1"]].concat());
    assert_eq!(data(&run).as_array().map(Vec::len), Some(1));
    assert!(
        run.stderr_text().contains("`--all`"),
        "{}",
        run.stderr_text()
    );
    world.done();
}

#[test]
fn an_unknown_field_of_an_entity_is_hidden() {
    let world = world(1);
    searched(&world);
    let mut one = entity(1, 4.0.into());
    one["status"] = "exhausted".into();
    let known = one.clone();
    one["berth"] = "s3cret-tide-1".into();
    one["quay"] = Value::Null;
    entities(&world, &[one]);
    let run = run(&world, &["list-entities", "Ferry budget"]);
    let shown = data(&run);
    assert_eq!(shown[0]["berth"], "[redacted]");
    for (field, value) in known.as_object().into_iter().flatten() {
        assert_eq!(&shown[0][field], value, "{field}");
    }
    assert_eq!(shown[0]["quay"], Value::Null);
    assert!(!run.stdout_text().contains("s3cret"));
    world.done();
}

/// Who it is can be private, and the ID says enough.
#[test]
fn a_reset_names_what_it_resets_and_changes_nothing_in_a_dry_run() {
    let world = world(2);
    searched(&world);
    entities(&world, &two());
    let dry = run(&world, &[&RESET[..], &["--dry-run"]].concat());
    let shown = data(&dry);
    assert_eq!(shown["id"], "e-2");
    assert_eq!(shown["value_key"], "[hidden]");
    let text = dry.stderr_text();
    for part in [
        "e-2",
        "12.5 of 12.5",
        "Ferry budget",
        &uuid(1),
        "dry run: would reset the usage",
        "; nothing changed",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("ada"), "{text}");
    searched(&world);
    entities(&world, &two());
    let error = failure(&run(&world, &RESET), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn a_reset_is_followed_by_a_look() {
    for after in [
        vec![entity(1, 4.into()), entity(2, 0.into())],
        // It has used a little since then.
        vec![entity(1, 4.into()), entity(2, 0.25.into())],
        // The service may forget it with its usage.
        vec![entity(1, 4.into())],
    ] {
        let world = world(2);
        searched(&world);
        entities(&world, &two());
        reset(&world, 200);
        entities(&world, &after);
        let run = run(&world, &[&RESET[..], &["--force"]].concat());
        let shown = data(&run);
        assert!(!run.stdout_text().contains("ada"), "{shown}");
        let text = run.stderr_text();
        assert!(text.contains("reset the usage of the entity e-2"), "{text}");
        assert!(!text.contains("ada"), "{text}");
        if after.len() == 2 {
            assert_eq!(shown["current_usage"], after[1]["current_usage"]);
        } else {
            assert_eq!(shown["id"], "e-2");
            assert!(text.contains("no longer in the list"), "{text}");
        }
        assert!(!traced(&world).contains("ada"));
        world.done();
    }
}

#[test]
fn a_reset_that_did_not_work_is_an_error() {
    let world = world(2);
    searched(&world);
    entities(&world, &two());
    reset(&world, 200);
    entities(&world, &two());
    let error = failure(&run(&world, &[&RESET[..], &["--force"]].concat()), 1);
    for part in [
        "e-2",
        "12.5",
        "`scm airs gateway usage-limits list-entities`",
    ] {
        assert!(error.contains(part), "{part}: {error}");
    }
    world.done();
}

/// Another reset would forget what was used in the meantime.
#[test]
fn a_lost_answer_asks_for_a_look_first() {
    for (status, may_have_acted) in [(500, true), (400, false)] {
        let world = world(2);
        searched(&world);
        entities(&world, &two());
        reset(&world, status);
        let error = failure(&run(&world, &[&RESET[..], &["--force"]].concat()), 1);
        assert_eq!(
            error.contains("may already have acted"),
            may_have_acted,
            "{error}"
        );
        assert_eq!(error.contains("list-entities"), may_have_acted, "{error}");
        world.done();
    }
}

#[test]
fn an_entity_that_is_not_there_is_an_error() {
    let world = world(1);
    searched(&world);
    entities(&world, &two());
    let words = ["reset-entity", "Ferry budget", "--entity", "e-9", "--force"];
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`list-entities`"), "{error}");
    world.done();
}

/// The vendor's documents promise none of its fields.
#[test]
fn an_entity_without_usage_can_still_be_reset() {
    let world = world(2);
    let mut one = entity(2, Value::Null);
    if let Some(fields) = one.as_object_mut() {
        fields.remove("current_usage");
    }
    searched(&world);
    entities(&world, &[one.clone()]);
    reset(&world, 200);
    entities(&world, &[one]);
    let run = run(&world, &[&RESET[..], &["--force"]].concat());
    data(&run);
    let text = run.stderr_text();
    assert!(text.contains("does not say how much"), "{text}");
    world.done();
}

#[test]
fn a_reset_needs_an_entity() {
    let world = world(0);
    let error = failure(&run(&world, &["reset-entity", "Ferry budget"]), 2);
    assert!(error.contains("--entity"), "{error}");
    for id in ["", "..", " "] {
        let words = ["reset-entity", "Ferry budget", "--entity", id];
        failure(&run(&world, &words), 2);
    }
    world.done();
}
