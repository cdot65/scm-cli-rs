//! `objects schedules`: a schedule is of one of three kinds, two of which are in the same object, and comes from a file.

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use crate::{DOMAINS, NOT_LIVE, World, data, done, failure, id, page, sent, texas};

const PATH: &str = "/config/objects/v1/schedules";

fn kinds() -> [Value; 3] {
    [
        json!({"non_recurring": ["2026/08/01@10:00-2026/12/31@23:59"]}),
        json!({"recurring": {"daily": ["10:00-23:59"]}}),
        json!({"recurring": {"weekly": {"monday": ["08:00-12:00", "13:00-17:00"], "friday": ["08:00-12:00"]}}}),
    ]
}

fn schedule(kind: &Value) -> Value {
    json!({
        "id": id(1), "name": "hours", "folder": "Texas", "schedule_type": kind, "not_known_to_scm": [1],
    })
}

#[test]
fn both_domains_create_and_change_a_schedule_from_a_file() {
    let world = done(World::new(2 * 6));
    for domain in DOMAINS {
        let run = |words: &str, stdin: &str| {
            world.run_with(
                &format!("{domain} objects schedules {words} --output json"),
                stdin,
            )
        };
        let [once, daily, _] = kinds().map(|kind| schedule(&kind));
        world.expect(Expect::post(PATH).json(sent(&once)), once.clone());
        let created = run("create --file -", &once.to_string());
        assert_eq!(data(&created), once, "{domain}");
        assert!(created.stderr_text().ends_with(NOT_LIVE), "{domain}");

        world.expect(
            texas(PATH, "100", "0"),
            page(0, std::slice::from_ref(&once), 1),
        );
        assert_eq!(
            data(&run("list --folder Texas", "")),
            json!([once]),
            "{domain}"
        );

        let one = format!("{PATH}/{}", id(1));
        world.expect(Expect::get(&one), once.clone());
        assert_eq!(data(&run(&format!("get {}", id(1)), "")), once, "{domain}");

        world.expect(Expect::get(&one), once.clone());
        world.expect(Expect::put(&one).json(sent(&daily)), daily.clone());
        let replaced = run(&format!("replace {} --file -", id(1)), &daily.to_string());
        assert_eq!(data(&replaced), daily, "{domain}");

        world.expect_empty(Expect::delete(&one));
        world.expect(Expect::get(&one), daily);
        let deleted = run(&format!("delete {} --force", id(1)), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    }
    world.done();
}

#[test]
fn an_import_of_another_kind_leaves_nothing_of_the_old_one() {
    let world = done(World::new(3 * 3));
    let one = format!("{PATH}/{}", id(1));
    for old in kinds() {
        for new in kinds() {
            let (there, changed) = (schedule(&old), schedule(&new));
            world.expect(
                texas(PATH, "200", "0"),
                page(0, std::slice::from_ref(&there), 1),
            );
            if old != new {
                world.expect(Expect::get(&one), there);
                world.expect(Expect::put(&one).json(sent(&changed)), changed);
            }
            let file = json!({"name": "hours", "folder": "Texas", "schedule_type": new});
            let import = "firewalls objects schedules import --file - --output json";
            let run = world.run_with(import, &file.to_string());
            let expected = if old == new { "unchanged" } else { "updated" };
            assert_eq!(data(&run)[0]["result"], expected, "{old} to {new}");
        }
    }
    world.done();
}

/// Null takes a field out, and the schedule would be left without times.
#[test]
fn an_import_cannot_take_the_only_kind_out() {
    let world = done(World::new(3 * 2));
    for old in kinds() {
        let mut none = old.clone();
        for kind in none.as_object_mut().unwrap().values_mut() {
            *kind = Value::Null;
        }
        for more in ["", " --dry-run"] {
            world.expect(texas(PATH, "200", "0"), page(0, &[schedule(&old)], 1));
            let file = json!({"name": "hours", "folder": "Texas", "schedule_type": none});
            let import = format!("firewalls objects schedules import --file - --output json{more}");
            let run = world.run_with(&import, &file.to_string());
            assert_eq!(run.code(), Some(1), "{old}{more}");
            assert!(
                run.stdout_text()
                    .contains("exactly one of `schedule_type.non_recurring`"),
                "{old}{more}: {}",
                run.stdout_text()
            );
        }
    }
    world.done();
}

#[test]
fn a_schedule_needs_a_file_with_exactly_one_kind() {
    let world = done(World::new(0));
    let create = "firewalls objects schedules create --folder Texas";
    let error = failure(&world.run(create), 2);
    assert!(error.contains("--file"), "{error}");
    let [once, daily, weekly] = kinds();
    let mut both = daily.clone();
    both["non_recurring"] = once["non_recurring"].clone();
    let mut two = daily;
    two["recurring"]["weekly"] = weekly["recurring"]["weekly"].clone();
    for (kind, expected) in [
        (
            json!({}),
            "exactly one of `schedule_type.non_recurring`, `schedule_type.recurring`",
        ),
        (
            both,
            "exactly one of `schedule_type.non_recurring`, `schedule_type.recurring`",
        ),
        (
            two,
            "one of `schedule_type.recurring.daily`, `schedule_type.recurring.weekly`",
        ),
        (
            json!({"recurring": "daily"}),
            "exactly one of `schedule_type.recurring.daily`, `schedule_type.recurring.weekly`",
        ),
        (
            json!({"recurring": {}}),
            "exactly one of `schedule_type.recurring.daily`, `schedule_type.recurring.weekly`",
        ),
    ] {
        let file = json!({"name": "hours", "schedule_type": kind}).to_string();
        let error = failure(&world.run_with(&format!("{create} --file -"), &file), 1);
        assert!(error.contains(expected), "{kind}: {error}");
    }
    world.done();
}

/// Of both groups, one of which is inside the other.
#[test]
fn a_kind_that_scm_does_not_know_is_refused_unless_the_service_has_it() {
    let world = done(World::new(2 * 3 * 2 * 2 + 2 * 4));
    let one = || Expect::get(format!("{PATH}/{}", id(1)));
    let list = |item: &Value| {
        world.expect(
            texas(PATH, "200", "0"),
            page(0, std::slice::from_ref(item), 1),
        )
    };
    let run = |words: &str, file: &Value| {
        let words = format!("firewalls objects schedules {words} --file - --output json");
        world.run_with(&words, &file.to_string())
    };
    let replace = format!("replace {}", id(1));
    for (unknown, refused) in [
        (
            json!({"lunar": ["full"]}),
            "`schedule_type.lunar` is not known; it needs exactly one of `schedule_type.non_recurring`",
        ),
        (
            json!({"recurring": {"monthly": ["1"]}}),
            "`schedule_type.recurring.monthly` is not known; it needs exactly one of \
             `schedule_type.recurring.daily`",
        ),
    ] {
        let later = schedule(&unknown);
        for more in ["", " --dry-run"] {
            let error = failure(&run(&format!("create{more}"), &later), 1);
            assert!(error.contains(refused), "{more}: {error}");
            for old in kinds() {
                let there = schedule(&old);
                world.expect(one(), there.clone());
                let error = failure(&run(&format!("{replace}{more}"), &later), 1);
                assert!(error.contains(refused), "{old}{more}: {error}");
                list(&there);
                let import = run(&format!("import{more}"), &later);
                assert_eq!(import.code(), Some(1), "{old}{more}");
                let report = import.stdout_text();
                assert!(report.contains(refused), "{old}{more}: {report}");
            }
        }

        // It can be sent back, and another kind takes its place.
        for kind in [unknown.clone(), kinds()[1].clone()] {
            let mut changed = schedule(&kind);
            changed["not_known_to_scm"] = json!([2]);
            for verb in [replace.as_str(), "import"] {
                if verb == "import" {
                    list(&later);
                }
                world.expect(one(), later.clone());
                world.expect(
                    Expect::put(format!("{PATH}/{}", id(1))).json(sent(&changed)),
                    changed.clone(),
                );
                let run = run(verb, &changed);
                assert_eq!(run.code(), Some(0), "{verb} {kind}: {}", run.stderr_text());
            }
        }
    }
    world.done();
}
