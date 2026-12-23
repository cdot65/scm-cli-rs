//! `scm airs runtime profiles prune`: nothing makes it delete the latest revision of a profile, nor a
//! revision of another one. The fixture fails each test in which a deletion comes that is not expected.

use std::slice::from_ref;
use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};
use super::profile_revisions::{id, listed, page, revision, run, world};

const ONE: [&str; 5] = ["prune", "kiosk", "--force", "--output", "json"];
const ALL: [&str; 4] = ["prune", "--force", "--output", "json"];

fn deletion(number: u32) -> Expect {
    Expect::delete(format!("/aisec/v1/mgmt/profile/{}", id(number)))
        .header("x-workspace-id", "workspace_default")
}

fn deletes(world: &World, number: u32) {
    world.expect(deletion(number), 200, json!({"message": "ok"}));
}

/// The profile kiosk, whose latest revision has the ID 9, with old ones, and what the service calls the latest.
fn kiosk() -> (Value, Vec<Value>) {
    let latest = revision(9, "kiosk", 12);
    let all = vec![
        revision(5, "kiosk", 9),
        latest.clone(),
        revision(7, "kiosk", 2),
        revision(6, "kiosk", 10),
    ];
    (latest, all)
}

/// The revision and the result of each row of the report.
#[track_caller]
fn results(run: &Run) -> Vec<(u64, String)> {
    let report: Value = serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()));
    let rows = report.as_array().into_iter().flatten();
    rows.map(|row| {
        let result = row["result"].as_str().unwrap_or_default();
        (row["revision"].as_u64().unwrap_or_default(), result.into())
    })
    .collect()
}

fn rows(rows: &[(u64, &str)]) -> Vec<(u64, String)> {
    rows.iter()
        .map(|(revision, result)| (*revision, (*result).into()))
        .collect()
}

#[test]
fn the_oldest_goes_first_and_the_latest_stays() {
    let world = world(2);
    let (latest, all) = kiosk();
    let other = revision(3, "intranet", 4);
    let latest = [latest, other.clone()];
    // Before the question, and before each deletion.
    world.expect(
        page(&world, true, 0).times(4),
        200,
        json!({"ai_profiles": latest}),
    );
    world.expect(
        page(&world, false, 0),
        200,
        json!({"ai_profiles": all[..2], "next_offset": 2}),
    );
    world.expect(
        page(&world, false, 2),
        200,
        json!({"ai_profiles": [all[2], revision(4, "intranet", 3), other, all[3]]}),
    );
    for number in [7, 5, 6] {
        deletes(&world, number);
    }
    let run = run(&world, &ONE);
    let report = data(&run);
    assert_eq!(
        report[0],
        json!({
            "profile": "kiosk", "revision": 2, "id": id(7), "result": "deleted", "detail": null,
        })
    );
    let expected = rows(&[(2, "deleted"), (9, "deleted"), (10, "deleted")]);
    assert_eq!(results(&run), expected);
    let status = run.stderr_text();
    assert!(status.contains("deleted 3 old revisions"), "{status}");
    let requests = world.fixture.requests();
    let deleted: Vec<_> = requests
        .iter()
        .filter(|request| request.method() == "DELETE")
        .map(|request| request.path().to_owned())
        .collect();
    let expected = [7, 5, 6].map(|number| format!("/aisec/v1/mgmt/profile/{}", id(number)));
    assert_eq!(deleted, expected);
    world.done();
}

#[test]
fn without_an_item_every_profile_is_pruned() {
    let world = world(2);
    let latest = [
        revision(1, "kiosk", 3),
        revision(2, "intranet", 2),
        revision(3, "wiki", 1),
    ];
    let mut all = latest.to_vec();
    all.extend([revision(4, "intranet", 1), revision(5, "kiosk", 1)]);
    world.expect(
        page(&world, true, 0).times(3),
        200,
        json!({"ai_profiles": latest}),
    );
    listed(&world, false, &all);
    deletes(&world, 4);
    deletes(&world, 5);
    let report = data(&run(&world, &ALL));
    let profiles: Vec<_> = [&report[0], &report[1]].map(|row| &row["profile"]).into();
    assert_eq!(profiles, ["intranet", "kiosk"]);
    world.done();
}

#[test]
fn nothing_old_is_no_failure() {
    for words in [&ONE[..], &ALL] {
        let world = world(1);
        let latest = [revision(1, "kiosk", 3), revision(2, "intranet", 3)];
        listed(&world, true, &latest);
        listed(&world, false, &latest);
        let run = run(&world, words);
        assert_eq!(data(&run), json!([]));
        assert!(run.stderr_text().contains("no old revisions"));
        world.done();
    }
}

#[test]
fn a_dry_run_says_what_would_go() {
    let world = world(1);
    let (latest, mut all) = kiosk();
    listed(&world, true, from_ref(&latest));
    // The case of an ID says nothing.
    all[1]["profile_id"] = id(9).to_uppercase().into();
    listed(&world, false, &all);
    let run = run(
        &world,
        &["prune", &id(9), "--dry-run", "--force", "--output", "json"],
    );
    data(&run);
    let would = "would delete";
    assert_eq!(results(&run), rows(&[(2, would), (9, would), (10, would)]));
    let status = run.stderr_text();
    for text in ["nothing changed", "3 old revisions", "revision 12"] {
        assert!(status.contains(text), "{status}");
    }
    world.done();
}

#[test]
fn without_a_terminal_it_needs_force() {
    let world = world(1);
    let (latest, all) = kiosk();
    listed(&world, true, &[latest]);
    listed(&world, false, &all);
    let error = failure(&run(&world, &["prune", "kiosk"]), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

/// An empty item, as from a variable that is not set, does not mean all of them.
#[test]
fn a_profile_that_is_not_there_is_an_error() {
    let old = id(7);
    for item in ["", "Kiosk", &old] {
        let world = world(1);
        listed(&world, true, &[kiosk().0]);
        let error = failure(&run(&world, &["prune", item, "--force"]), 1);
        assert!(
            error.contains("no security profile with that name or ID"),
            "{error}"
        );
        assert!(!error.contains("Kiosk"), "{error}");
        world.done();
    }
}

/// Each case would lose the wrong revision if `prune` guessed.
#[test]
fn what_cannot_be_told_apart_is_refused() {
    let without = |number, field: &str| {
        let mut one = revision(number, "kiosk", 1);
        one.as_object_mut().map(|fields| fields.remove(field));
        one
    };
    let with_id = |id: &str, number: u32| {
        let mut one = revision(1, "kiosk", number);
        one["profile_id"] = id.into();
        one
    };
    let (latest, _) = kiosk();
    let old = revision(1, "kiosk", 1);
    let upper = id(9).to_uppercase();
    for (what, latest, all) in [
        (
            "two profiles share the name",
            vec![latest.clone(), revision(8, "kiosk", 3)],
            vec![latest.clone(), revision(8, "kiosk", 3), old.clone()],
        ),
        (
            "two profiles share it, and the service calls one the latest",
            vec![latest.clone()],
            vec![latest.clone(), old.clone(), revision(8, "kiosk", 1)],
        ),
        (
            "the other one has a higher revision",
            vec![latest.clone()],
            vec![latest.clone(), old.clone(), revision(8, "kiosk", 13)],
        ),
        (
            "two are the highest",
            vec![latest.clone()],
            vec![latest.clone(), revision(8, "kiosk", 12)],
        ),
        (
            "no number",
            vec![latest.clone()],
            vec![latest.clone(), without(1, "revision")],
        ),
        (
            "a number that is not whole",
            vec![latest.clone()],
            vec![latest.clone(), revision(1, "kiosk", 1.5)],
        ),
        (
            "a negative number",
            vec![latest.clone()],
            vec![latest.clone(), revision(1, "kiosk", -1)],
        ),
        (
            "no ID",
            vec![latest.clone()],
            vec![latest.clone(), without(1, "profile_id")],
        ),
        (
            "something else than an ID",
            vec![latest.clone()],
            vec![latest.clone(), with_id("../../profiles", 1)],
        ),
        (
            "the latest without a number",
            vec![without(9, "revision")],
            vec![latest.clone(), old.clone()],
        ),
        (
            "the ID of the latest with an older number too",
            vec![latest.clone()],
            vec![latest.clone(), with_id(&upper, 1)],
        ),
        (
            "the latest has another number now",
            vec![latest.clone()],
            vec![revision(9, "kiosk", 13), old.clone()],
        ),
        (
            "the list ends before the latest",
            vec![latest.clone()],
            vec![old.clone(), revision(2, "kiosk", 2)],
        ),
        (
            "an ID with two numbers",
            vec![latest.clone()],
            vec![latest.clone(), old.clone(), revision(1, "kiosk", 2)],
        ),
        (
            "an ID with two names",
            vec![latest.clone(), revision(3, "lobby", 5)],
            vec![
                latest.clone(),
                old.clone(),
                revision(1, "lobby", 4),
                revision(3, "lobby", 5),
            ],
        ),
        (
            "an old one is the latest of a profile with a new name",
            vec![latest.clone(), revision(1, "renamed", 20)],
            vec![latest.clone(), old.clone(), revision(1, "renamed", 20)],
        ),
    ] {
        let latest_id = id(9);
        for words in [&["prune", &latest_id, "--force"][..], &ALL] {
            let world = world(1);
            listed(&world, true, &latest);
            listed(&world, false, &all);
            let run = run(&world, words);
            assert_eq!(run.code(), Some(1), "{what}: {}", run.stdout_text());
            let error = run.stderr_text();
            assert!(error.contains("nothing was deleted"), "{what}: {error}");
            assert!(error.contains("kiosk"), "{what}: {error}");
            world.done();
        }
    }
}

/// The revisions from before keep the old name, or so it may be. Nothing says whose they are.
#[test]
fn revisions_under_an_old_name_are_left_alone() {
    let latest = revision(3, "lobby", 4);
    let all = [
        revision(1, "kiosk", 1),
        revision(2, "kiosk", 2),
        revision(5, "lobby", 3),
        latest.clone(),
    ];
    let first = world(1);
    listed(&first, true, from_ref(&latest));
    listed(&first, false, &all);
    let error = failure(&run(&first, &ALL), 1);
    assert!(error.contains("nothing was deleted"), "{error}");
    assert!(error.contains("kiosk"), "{error}");
    first.done();

    let second = world(2);
    second.expect(
        page(&second, true, 0).times(2),
        200,
        json!({"ai_profiles": [latest]}),
    );
    listed(&second, false, &all);
    deletes(&second, 5);
    let run = run(&second, &["prune", "lobby", "--force", "--output", "json"]);
    data(&run);
    assert_eq!(results(&run), rows(&[(3, "deleted")]));
    second.done();
}

#[test]
fn a_list_that_is_not_whole_deletes_nothing() {
    let (one, all) = kiosk();
    let whole = json!({"ai_profiles": all});
    for broken in [
        json!({}),
        json!({"ai_profiles": null}),
        json!({"ai_profiles": [one], "next_offset": -1}),
        json!({"ai_profiles": [one], "next_offset": "2"}),
    ] {
        for is_latest in [true, false] {
            let world = world(1);
            if is_latest {
                world.expect(page(&world, true, 0), 200, broken.clone());
            } else {
                listed(&world, true, from_ref(&one));
                world.expect(page(&world, false, 0), 200, broken.clone());
            }
            failure(&run(&world, &ALL), 1);
            world.done();
        }
    }
    // The next offset does not advance.
    let world = world(1);
    listed(&world, true, from_ref(&one));
    let mut again = whole;
    again["next_offset"] = 4.into();
    world.expect(page(&world, false, 0), 200, again);
    let last = json!({"ai_profiles": [revision(1, "kiosk", 1)], "next_offset": 4});
    world.expect(page(&world, false, 4), 200, last);
    failure(&run(&world, &ALL), 1);
    world.done();
}

/// What the service calls the latest when `prune` looks again, after the question.
#[test]
fn a_profile_that_changed_while_the_question_was_open_is_left_alone() {
    let (latest, all) = kiosk();
    for (what, now) in [
        ("a new revision", vec![revision(10, "kiosk", 13)]),
        (
            "the latest is gone, and an old one took its place",
            vec![all[3].clone()],
        ),
        ("the profile is gone", vec![]),
        (
            "another profile got the name",
            vec![latest.clone(), revision(10, "kiosk", 1)],
        ),
        (
            "an old one became the latest of another name",
            vec![latest.clone(), revision(7, "renamed", 2)],
        ),
        ("a new name", vec![revision(9, "lobby", 12)]),
        ("a new number", vec![revision(9, "kiosk", 13)]),
    ] {
        let world = world(2);
        listed(&world, true, from_ref(&latest));
        listed(&world, false, &all);
        listed(&world, true, &now);
        let error = failure(&run(&world, &ONE), 1);
        assert!(error.contains("nothing was deleted"), "{what}: {error}");
        assert!(error.contains("kiosk"), "{what}: {error}");
        world.done();
    }
}

/// Every profile is looked at before the first deletion, not only the one that it is about.
#[test]
fn a_change_of_any_profile_stops_it_before_the_first_deletion() {
    let world = world(2);
    let latest = [revision(1, "intranet", 2), revision(2, "kiosk", 2)];
    let old = [revision(3, "intranet", 1), revision(4, "kiosk", 1)];
    listed(&world, true, &latest);
    listed(&world, false, &[latest.clone(), old].concat());
    listed(&world, true, &[latest[0].clone(), revision(5, "kiosk", 3)]);
    let error = failure(&run(&world, &ALL), 1);
    assert!(error.contains("nothing was deleted"), "{error}");
    world.done();
}

/// Somebody deletes the latest revision during the deletions, so the service promotes one that would be
/// next. Or the list cannot be read any more.
#[test]
fn a_change_during_the_deletions_stops_them() {
    let (latest, all) = kiosk();
    for (status, now, says) in [
        (
            200,
            json!({"ai_profiles": [all[3]]}),
            "changed in the meantime",
        ),
        (
            200,
            json!({"ai_profiles": [latest, all[0]]}),
            "changed in the meantime",
        ),
        // An old one that would be next became the latest of another name.
        (
            200,
            json!({"ai_profiles": [latest, revision(5, "renamed", 13)]}),
            "changed in the meantime",
        ),
        (400, json!({}), "HTTP 400"),
    ] {
        let world = world(2);
        listed(&world, true, from_ref(&latest));
        listed(&world, false, &all);
        listed(&world, true, from_ref(&latest));
        deletes(&world, 7);
        world.expect(page(&world, true, 0), status, now);
        let run = run(&world, &ONE);
        assert_eq!(run.code(), Some(1));
        let expected = rows(&[(2, "deleted"), (9, "not tried"), (10, "not tried")]);
        assert_eq!(results(&run), expected);
        let error = run.stderr_text();
        assert!(error.contains(says), "{error}");
        assert!(!error.contains("nothing was deleted"), "{error}");
        world.done();
    }
}

#[test]
fn a_revision_that_the_service_keeps_does_not_stop_the_others() {
    let world = world(2);
    let (latest, all) = kiosk();
    world.expect(
        page(&world, true, 0).times(4),
        200,
        json!({"ai_profiles": [latest]}),
    );
    listed(&world, false, &all);
    deletes(&world, 7);
    world.expect(deletion(5), 409, json!({"message": "made-up free text"}));
    deletes(&world, 6);
    let run = run(&world, &ONE);
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let expected = rows(&[(2, "deleted"), (9, "failed"), (10, "deleted")]);
    assert_eq!(results(&run), expected);
    let report: Value = serde_json::from_slice(run.stdout()).unwrap();
    let detail = report[1]["detail"].as_str().unwrap();
    assert!(detail.contains("HTTP 409"), "{detail}");
    let shown = run.stderr_text();
    assert!(shown.contains("1 of 3 old revisions"), "{shown}");
    assert!(!run.stdout_text().contains("made-up"));
    world.done();
}

/// The next would be refused in the same way.
#[test]
fn a_refusal_that_is_not_about_one_revision_ends_it() {
    for status in [401, 429] {
        let world = world(2);
        let (latest, all) = kiosk();
        world.expect(
            page(&world, true, 0).times(2),
            200,
            json!({"ai_profiles": [latest]}),
        );
        listed(&world, false, &all);
        world.expect(deletion(7), status, json!({}));
        let run = run(&world, &ONE);
        assert_eq!(run.code(), Some(1));
        let expected = rows(&[(2, "failed"), (9, "not tried"), (10, "not tried")]);
        assert_eq!(results(&run), expected);
        world.done();
    }
}

#[test]
fn a_lost_answer_is_neither_a_success_nor_a_failure() {
    for reply in [
        Reply::json(500, json!({})),
        // It does not say how far the request came.
        Reply::json(408, json!({})),
        Reply::json(200, json!({})).body("not JSON"),
    ] {
        let world = world(2);
        let (latest, all) = kiosk();
        world.expect(
            page(&world, true, 0).times(3),
            200,
            json!({"ai_profiles": [latest]}),
        );
        listed(&world, false, &all);
        deletes(&world, 7);
        let request = deletion(5).bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let run = run(&world, &ONE);
        assert_eq!(run.code(), Some(1));
        let expected = rows(&[(2, "deleted"), (9, "not known"), (10, "not tried")]);
        assert_eq!(results(&run), expected);
        let error = run.stderr_text();
        assert!(error.contains("not known"), "{error}");
        world.done();
    }
}

#[test]
fn an_interrupted_prune_says_what_was_deleted() {
    let world = world(2);
    let (latest, all) = kiosk();
    world.expect(
        page(&world, true, 0).times(3),
        200,
        json!({"ai_profiles": [latest]}),
    );
    listed(&world, false, &all);
    deletes(&world, 7);
    let request = deletion(5).bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let args = [&["airs", "runtime", "profiles"][..], &ONE].concat();
    let running = done(world.runner(&args).start());
    // Two for signing in, two lists, and then a look and a deletion for each.
    done(world.fixture.wait_for_requests(8, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let run = done(running.finish());
    assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
    let expected = rows(&[(2, "deleted"), (9, "not known"), (10, "not tried")]);
    assert_eq!(results(&run), expected);
    world.done();
}

#[test]
fn help_says_why_and_promises_nothing() {
    let world = world(0);
    let help = run(&world, &["prune", "--help"]);
    let help = help.stdout_text().replace('\n', " ");
    for text in [
        "never the latest",
        "topic",
        "may still",
        "two profiles share a name",
        "--force",
        "--dry-run",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    world.done();
}
