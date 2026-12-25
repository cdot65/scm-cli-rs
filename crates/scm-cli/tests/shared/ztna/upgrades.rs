//! `schedule-upgrade`, `show-upgrade` and `cancel-upgrade` of connectors and of connector groups. The requests for a plan
//! have no region, because neither the vendor nor the SDK has one there.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{ACTIVE, API, LAST, asks, in_region, page};
use crate::{World, data, failure};

const KINDS: [(&str, &str); 2] = [
    ("connectors", "connector"),
    ("connector-groups", "connector group"),
];
/// So far away that no test gets there.
const DOWNLOAD: &str = "2199-03-01T01:00:00+02:00";
const UPGRADE: &str = "2199-03-02T00:00:00Z";

fn plan(method: fn(String) -> Expect, kind: &str) -> Expect {
    method(format!("{API}/{kind}/x1/scheduled-upgrade"))
}

fn status(kind: &str) -> Expect {
    in_region(Expect::get(format!(
        "{API}/{kind}/x1/scheduled-upgrade-status"
    )))
}

fn old_plan() -> Value {
    json!({"image_id": "6.1.0", "scheduled_upgrade": "2198-01-01T00:00:00Z"})
}

impl World {
    fn finds(&self, kind: &str) {
        let items = [json!({"oid": "x1", "name": "pier"})];
        self.expect(asks(kind, "100", "0"), page(&items, 1));
    }

    /// Finds the item and what is planned for it, which is asked for `times` times.
    fn finds_plan(&self, kind: &str, planned: Option<Value>, times: usize) {
        self.finds(kind);
        let get = plan(Expect::get, kind).times(times);
        match planned {
            Some(planned) => self.expect(get, planned),
            None => self.expect_status(get, 404, json!({})),
        }
    }

    fn upgrade(&self, kind: &str, words: &str) -> Run {
        self.run(&format!("sase ztna {kind} {words}"))
    }
}

#[test]
fn an_upgrade_with_both_times_does_not_ask_and_says_when() {
    let when = "with the download at 2199-03-01T01:00:00+02:00 (2199-02-28T23:00:00Z in UTC) and the upgrade at \
                2199-03-02T00:00:00Z";
    for (kind, one) in KINDS {
        let world = World::ztna(3);
        let body = json!({
            "image_id": "6.2.0", "scheduled_download": "2199-02-28T23:00:00Z", "scheduled_upgrade": UPGRADE,
        });
        let words = format!(
            "schedule-upgrade pier --image 6.2.0 --download-at {DOWNLOAD} --upgrade-at {UPGRADE}"
        );
        let what = format!("upgrade the {one} pier (ID x1) to the image 6.2.0, {when}");
        world.finds_plan(kind, None, 2);
        world.expect_nothing(plan(Expect::post, kind).json(body), 201);
        let run = world.upgrade(kind, &words);
        assert_eq!(run.code(), Some(0), "{run:?}");
        assert_eq!(
            run.stderr_text(),
            format!(
                "about to {what}\nrequested to {what}; `{kind} show-upgrade` shows what is planned and how far it is\n{LAST}"
            )
        );
        world.finds_plan(kind, None, 1);
        let dry = world.upgrade(kind, &format!("{words} --dry-run"));
        assert_eq!(
            dry.stderr_text(),
            format!("dry run: would {what}; nothing changed\n{LAST}")
        );
        world.done();
    }
}

#[test]
fn an_upgrade_without_a_time_asks_first() {
    for (kind, one) in KINDS {
        for (flags, when) in [
            ("", "at once, the download too"),
            (
                " --upgrade-at 2199-03-02T00:00:00Z",
                "with the download at once and the upgrade at 2199-03-02T00:00:00Z",
            ),
        ] {
            let world = World::ztna(4);
            let words = format!("schedule-upgrade x1 --image 6.2.0{flags}");
            // There is no terminal.
            world.finds_plan(kind, None, 1);
            let error = failure(&world.upgrade(kind, &words), 1);
            assert!(error.contains("use `--force`"), "{error}");

            world.finds_plan(kind, None, 1);
            let dry = world.upgrade(kind, &format!("{words} --dry-run"));
            assert_eq!(
                dry.stderr_text(),
                format!(
                    "dry run: would upgrade the {one} pier (ID x1) to the image 6.2.0, {when}; nobody has tried what \
                     happens to its open sessions; nothing changed\n{LAST}"
                )
            );

            let mut body = json!({"image_id": "6.2.0"});
            if !flags.is_empty() {
                body["scheduled_upgrade"] = json!(UPGRADE);
            }
            world.finds_plan(kind, None, 2);
            world.expect_nothing(plan(Expect::post, kind).json(body), 201);
            let run = world.upgrade(kind, &format!("{words} --force"));
            assert_eq!(run.code(), Some(0), "{run:?}");
            world.done();
        }
    }
}

#[test]
fn a_plan_that_is_there_is_replaced_as_a_whole() {
    for (kind, _) in KINDS {
        let world = World::ztna(2);
        world.finds_plan(kind, Some(old_plan()), 2);
        world.expect_nothing(
            plan(Expect::put, kind).json(json!({"image_id": "6.2.0"})),
            200,
        );
        let run = world.upgrade(kind, "schedule-upgrade pier --image 6.2.0 --force");
        assert!(
            run.stderr_text().contains(
                "in the place of the plan for the image 6.1.0 with the upgrade at 2198-01-01T00:00:00Z"
            ),
            "{run:?}"
        );
        world.done();
    }
}

/// The new plan has none of it, so the message is all that is left of it.
#[test]
fn the_drain_timeout_of_the_old_plan_is_named() {
    let kind = "connector-groups";
    for (rolling, drain, says) in [
        (
            true,
            600,
            ", as a rolling upgrade, with a drain timeout of 600 s",
        ),
        (false, 600, ", with a drain timeout of 600 s"),
        (true, 0, ", as a rolling upgrade"),
    ] {
        let mut old = old_plan();
        old["rolling_upgrade"] = json!(rolling);
        old["drain_timeout"] = json!(drain);
        let world = World::ztna(2);
        let says = format!(
            "the image 6.1.0 with the upgrade at 2198-01-01T00:00:00Z{says}; nothing changed"
        );
        for words in [
            format!(
                "schedule-upgrade pier --image 6.2.0 --download-at {DOWNLOAD} --upgrade-at {UPGRADE}"
            ),
            "cancel-upgrade pier".to_owned(),
        ] {
            world.finds_plan(kind, Some(old.clone()), 1);
            let run = world.upgrade(kind, &format!("{words} --dry-run"));
            assert!(run.stderr_text().contains(&says), "{says}: {run:?}");
        }
        world.done();
    }
}

#[test]
fn a_rolling_upgrade_is_only_for_a_group() {
    let world = World::ztna(2);
    let kind = "connector-groups";
    let body = json!({"image_id": "6.2.0", "rolling_upgrade": true, "drain_timeout": 60});
    world.finds_plan(kind, None, 2);
    world.expect_nothing(plan(Expect::post, kind).json(body), 201);
    let words = "schedule-upgrade pier --image 6.2.0 --rolling --drain-timeout 60 --force";
    let run = world.upgrade(kind, words);
    assert!(
        run.stderr_text().contains(
            "at once, the download too, as a rolling upgrade that drains each for up to 60 s"
        ),
        "{run:?}"
    );
    failure(&world.upgrade("connectors", words), 2);
    failure(
        &world.upgrade(
            kind,
            "schedule-upgrade pier --image 6.2.0 --drain-timeout 60",
        ),
        2,
    );
    world.done();
}

#[test]
fn times_that_cannot_be_are_refused_before_a_request() {
    let world = World::ztna(0);
    for (flags, says) in [
        (format!("--download-at {DOWNLOAD}"), "--upgrade-at"),
        (
            format!("--download-at {UPGRADE} --upgrade-at {UPGRADE}"),
            "`--upgrade-at` has to be after `--download-at`",
        ),
        (
            "--upgrade-at 2020-01-01T00:00:00Z".to_owned(),
            "`--upgrade-at` is over; leave it out to upgrade at once",
        ),
        (
            format!("--download-at 2020-01-01T00:00:00Z --upgrade-at {UPGRADE}"),
            "`--download-at` is over; leave it out to download at once",
        ),
        // In UTC it would be in the year 10000.
        (
            "--upgrade-at 9999-12-31T23:00:00-05:00".to_owned(),
            "a time is too far away",
        ),
        (
            "--upgrade-at 9999-12-31T23:00:00-05:00 --dry-run".to_owned(),
            "a time is too far away",
        ),
        // Without its zone, a time means something else on another machine.
        (
            "--upgrade-at 2199-01-01T00:00:00".to_owned(),
            "with its offset from UTC",
        ),
    ] {
        for (kind, _) in KINDS {
            let words = format!("schedule-upgrade pier --image 6.2.0 --force {flags}");
            let error = failure(&world.upgrade(kind, &words), 2);
            assert!(error.contains(says), "{flags}: {error}");
        }
    }
    failure(
        &world.upgrade("connectors", "schedule-upgrade pier --force"),
        2,
    );
    world.done();
}

#[test]
fn a_lost_answer_is_not_repeated_and_says_how_to_look() {
    for (kind, _) in KINDS {
        let look = format!(
            "may already have acted on it; look with `{kind} show-upgrade` before you try again"
        );
        let world = World::ztna(4);
        world.finds_plan(kind, None, 2);
        let post = plan(Expect::post, kind).json(json!({"image_id": "6.2.0"}));
        world.expect_status(post, 503, json!({}));
        let words = "schedule-upgrade pier --image 6.2.0 --force";
        let error = failure(&world.upgrade(kind, words), 1);
        assert!(error.contains(&look), "{error}");

        world.finds_plan(kind, Some(old_plan()), 2);
        world.expect_status(plan(Expect::delete, kind), 503, json!({}));
        let error = failure(&world.upgrade(kind, "cancel-upgrade pier --force"), 1);
        assert!(error.contains(&look), "{error}");
        world.done();

        // Before that nothing was sent.
        let world = World::ztna(1);
        world.finds(kind);
        world.expect_status(plan(Expect::get, kind), 400, json!({}));
        let error = failure(&world.upgrade(kind, words), 1);
        assert!(error.contains("; nothing changed"), "{error}");
        world.done();
    }
}

#[test]
fn cancel_upgrade_asks_and_is_only_requested() {
    for (kind, one) in KINDS {
        let world = World::ztna(5);
        let what = format!(
            "cancel the upgrade of the {one} pier (ID x1) to the image 6.1.0 with the upgrade at 2198-01-01T00:00:00Z"
        );
        world.finds_plan(kind, Some(old_plan()), 1);
        let error = failure(&world.upgrade(kind, "cancel-upgrade pier"), 1);
        assert!(error.contains("use `--force`"), "{error}");

        world.finds_plan(kind, Some(old_plan()), 1);
        let dry = world.upgrade(kind, "cancel-upgrade pier --dry-run");
        assert_eq!(
            dry.stderr_text(),
            format!("dry run: would {what}; nothing changed\n{LAST}")
        );

        world.finds_plan(kind, Some(old_plan()), 2);
        world.expect_nothing(plan(Expect::delete, kind), 202);
        let run = world.upgrade(kind, "cancel-upgrade pier --force");
        assert_eq!(
            run.stderr_text(),
            format!(
                "requested to {what}; `{kind} show-upgrade` shows what is planned and how far it is\n{LAST}"
            )
        );

        world.finds_plan(kind, None, 1);
        let error = failure(&world.upgrade(kind, "cancel-upgrade pier --force"), 1);
        assert!(
            error.contains(&format!(
                "the {one} pier (ID x1) has no planned upgrade; nothing changed"
            )),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn show_upgrade_has_the_plan_and_how_far_it_is() {
    for (kind, _) in KINDS {
        let world = World::ztna(4);
        let state = if kind == "connectors" {
            json!({"upgrade_state": "downloading", "download_percent": 40, "token_active": ACTIVE})
        } else {
            json!({"upgrade_status": "downloading", "data": [{"connector_name": "east", "token_active": ACTIVE}]})
        };
        for format in ["json", "table"] {
            world.finds_plan(kind, Some(old_plan()), 1);
            world.expect(status(kind), state.clone());
            let run = world.upgrade(kind, &format!("show-upgrade pier --output {format}"));
            assert!(!run.stdout_text().contains(ACTIVE), "{run:?}");
            for text in ["6.1.0", "downloading"] {
                assert!(run.stdout_text().contains(text), "{text}: {run:?}");
            }
            // It changes nothing, so there is nothing to push.
            assert!(!run.stderr_text().contains("push"), "{run:?}");
            if format == "json" {
                assert_eq!(data(&run)["plan"], old_plan());
            }
        }

        world.finds_plan(kind, None, 1);
        world.expect_status(status(kind), 404, json!({}));
        let run = world.upgrade(kind, "show-upgrade pier --output json");
        assert_eq!(data(&run), json!({"plan": null, "status": null}));
        assert!(
            run.stderr_text().contains("the service knows no upgrade"),
            "{run:?}"
        );

        world.finds_plan(kind, None, 1);
        world.expect_status(status(kind), 424, json!({}));
        let error = failure(&world.upgrade(kind, "show-upgrade pier"), 1);
        assert!(!error.contains("may already have acted"), "{error}");
        world.done();
    }
}

/// Nobody was told that this plan goes away.
#[test]
fn a_plan_that_changed_in_the_meantime_is_left_alone() {
    for (kind, _) in KINDS {
        for words in [
            "schedule-upgrade pier --image 6.2.0 --force",
            "cancel-upgrade pier --force",
        ] {
            let world = World::ztna(2);
            world.finds_plan(kind, Some(old_plan()), 1);
            let other = json!({"image_id": "6.3.0"});
            world.expect(plan(Expect::get, kind), other);
            let error = failure(&world.upgrade(kind, words), 1);
            assert!(
                error.contains("nothing changed: somebody changed the plan in the meantime"),
                "{error}"
            );
            world.done();
        }
    }
}
