//! `scm airs runtime topics revert`: takes a topic out of a profile and deletes it, in two steps. Wherever it
//! stops, it has to say what has changed and what has not.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};
use super::topic_apply::{
    DIRECTIONS, THEN, TOPIC, after, before, guardrail, has_profiles, has_topic, lighthouses, named,
    newer, older, part, put, run, tides, world,
};

const REVERT: [&str; 7] = [
    "revert",
    "Lighthouses",
    "--profile",
    "harbour",
    "--force",
    "--output",
    "json",
];
const ANOTHER: &str = "d2000000-0000-4000-8000-0000000000b1";
const EARLIER: &str = "d2000000-0000-4000-8000-0000000000a3";

fn deletion() -> Expect {
    Expect::delete(format!("/aisec/v1/mgmt/topic/{TOPIC}"))
        .header("x-workspace-id", "workspace_default")
}

/// A policy with the topic beside another one, and the same without it.
fn both() -> (Value, Value) {
    let of = |topics: Value| {
        let lists = json!([{"action": "block", "topic": topics}]);
        older(&part(&guardrail("allow", lists)))
    };
    (of(json!([lighthouses(4), tides()])), of(json!([tides()])))
}

/// Expects what `revert` looks at before the question.
fn settles(world: &World, latest: &[Value], all: &[Value]) {
    has_topic(world);
    has_profiles(world, true, latest);
    has_profiles(world, true, latest);
    has_profiles(world, false, all);
}

/// Up to the change of the profile, which gets this reply.
fn changes(world: &World, reply: Reply) {
    let (has, gets) = both();
    let now = [before(&has)];
    settles(world, &now, &now);
    has_profiles(world, true, &now);
    let put = put(&gets).bearer(&world.tenant.access_token);
    world.fixture.expect(put, reply);
}

fn changed() -> Reply {
    Reply::json(200, after(&both().1))
}

/// The report, whatever the exit code is: what became of the profile and of the topic.
#[track_caller]
fn results(run: &Run) -> [Value; 2] {
    let report: Value = serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()));
    ["profile_result", "topic_result"].map(|field| report[field].clone())
}

#[test]
fn it_takes_the_topic_out_and_then_deletes_it() {
    let world = world(2);
    changes(&world, changed());
    world.expect(deletion(), 200, json!({"message": "ok"}));
    let run = run(&world, &REVERT);
    assert_eq!(
        data(&run),
        json!({
            "topic": "Lighthouses", "topic_id": TOPIC, "topic_result": "deleted", "directions": [],
            "profile": "harbour", "profile_id": THEN, "profile_revision": 8,
            "previous_profile_revision": 7, "profile_result": "changed",
        })
    );
    let status = run.stderr_text();
    for text in [
        "in the default workspace",
        "revision 8",
        THEN,
        "deleted the custom topic Lighthouses",
        "`dlp_tenant_id`",
    ] {
        assert!(status.contains(text), "{text}: {status}");
    }
    let methods: Vec<_> = world
        .fixture
        .requests()
        .iter()
        .map(|r| r.method().to_owned())
        .collect();
    assert_eq!(methods[methods.len() - 2..], ["PUT", "DELETE"]);
    world.done();
}

/// The topic cannot be deleted while one direction has it, so it leaves all of them.
#[test]
fn it_leaves_every_direction_and_nothing_else_changes() {
    let guard = |topics: Value, more: Value| {
        let lists = json!([{"later-list": 1, "action": "allow", "topic": topics}, {"action": "block", "topic": more}]);
        part(&guardrail("block", lists))
    };
    let has = guard(json!([tides(), lighthouses(2)]), json!([lighthouses(5)]));
    let gets = guard(json!([tides()]), json!(null));
    let without = guard(json!([tides()]), json!(null));
    for direction in DIRECTIONS {
        let world = world(2);
        let of = |part| newer(direction, part, &without);
        let now = [before(&of(&has))];
        settles(&world, &now, &now);
        has_profiles(&world, true, &now);
        world.expect(put(&of(&gets)), 200, after(&of(&gets)));
        world.expect(deletion(), 200, json!({}));
        let shown = data(&run(&world, &REVERT));
        assert_eq!(shown["directions"], json!([direction]));
        world.done();
    }
    let world = world(2);
    let now = [before(&newer("prompt", &has, &has))];
    let then = newer("prompt", &gets, &gets);
    settles(&world, &now, &now);
    has_profiles(&world, true, &now);
    world.expect(put(&then), 200, after(&then));
    world.expect(deletion(), 200, json!({}));
    let shown = data(&run(&world, &REVERT));
    let mut directions: Vec<_> = shown["directions"].as_array().unwrap().iter().collect();
    directions.sort_by_key(|direction| direction.as_str());
    assert_eq!(directions, DIRECTIONS);
    world.done();
}

/// An action `block` without any topic could block everything.
#[test]
fn the_last_topic_leaves_a_guardrail_that_blocks_nothing() {
    let of = |action, topics: Value| {
        older(&part(&guardrail(
            action,
            json!([{"action": "allow", "topic": topics}]),
        )))
    };
    let world = world(2);
    let now = [before(&of("block", json!([lighthouses(5)])))];
    let then = of("allow", json!(null));
    settles(&world, &now, &now);
    has_profiles(&world, true, &now);
    world.expect(put(&then), 200, after(&then));
    world.expect(deletion(), 200, json!({}));
    let run = run(&world, &REVERT);
    data(&run);
    let status = run.stderr_text();
    let says = "their action becomes `allow`";
    assert!(status.contains(says), "{status}");
    world.done();
}

/// If only topics to block are left, each text is about one of them or about none, and both are blocked.
#[test]
fn a_guardrail_that_may_block_every_text_is_pointed_out() {
    let of = |action: &str, allow: Value, block: Value| {
        let lists =
            json!([{"action": "allow", "topic": allow}, {"action": "block", "topic": block}]);
        older(&part(&guardrail(action, lists)))
    };
    let (own, other) = (json!([lighthouses(5)]), json!([tides()]));
    let both = json!([lighthouses(5), tides()]);
    let none = Value::Null;
    for (has, is_said) in [
        (of("block", own.clone(), other.clone()), true),
        (of("allow", own.clone(), other.clone()), false),
        // Another topic to allow is left.
        (of("block", both.clone(), none.clone()), false),
        // It was so before.
        (of("block", none, both), false),
    ] {
        let world = world(1);
        let now = [before(&has)];
        settles(&world, &now, &now);
        let mut words = REVERT.to_vec();
        words[4] = "--dry-run";
        let run = run(&world, &words);
        data(&run);
        let status = run.stderr_text();
        let says = "may then block every text";
        assert_eq!(status.contains(says), is_said, "{status}");
        world.done();
    }

    // The action stays, and with `--force` it is said before the change.
    let world = world(2);
    let now = [before(&of("block", own, other.clone()))];
    let then = of("block", Value::Null, other);
    settles(&world, &now, &now);
    has_profiles(&world, true, &now);
    world.expect(put(&then), 200, after(&then));
    world.expect(deletion(), 200, json!({}));
    let run = run(&world, &REVERT);
    data(&run);
    let status = run.stderr_text();
    let said = status.find("may then block every text").expect("said");
    let done = status.find("the profile now has").expect("done");
    assert!(said < done, "{status}");
    world.done();
}

#[test]
fn a_change_by_somebody_else_in_between_is_pointed_out() {
    for (revision, is_odd) in [(9, true), (8, false)] {
        let world = world(2);
        let mut then = after(&both().1);
        then["revision"] = revision.into();
        changes(&world, Reply::json(200, then));
        world.expect(deletion(), 200, json!({}));
        let run = run(&world, &REVERT);
        data(&run);
        let status = run.stderr_text();
        assert_eq!(status.contains("somebody else"), is_odd, "{status}");
        world.done();
    }
}

/// `apply` refuses such a policy, but `revert` takes the topic out of all of it.
#[test]
fn each_direction_is_reported_once() {
    let lists = json!([{"action": "block", "topic": [lighthouses(5), tides()]}]);
    let part = part(&guardrail("allow", lists));
    let mut policy = newer("prompt", &part, &part);
    let entry = policy["ai-security-profiles"][0].clone();
    policy["ai-security-profiles"] = json!([entry, entry]);
    let world = world(1);
    let now = [before(&policy)];
    settles(&world, &now, &now);
    let mut words = REVERT.to_vec();
    words[4] = "--dry-run";
    let shown = data(&run(&world, &words));
    assert_eq!(shown["directions"], json!(DIRECTIONS));
    world.done();
}

/// The usual end: the revision before the change still has the topic.
#[test]
fn a_topic_that_the_service_keeps_is_an_error_that_says_what_changed_and_what_to_do() {
    let world = world(2);
    changes(&world, changed());
    world.expect(
        deletion(),
        409,
        json!({"message": "made-up free text", "payload": []}),
    );
    let run = run(&world, &REVERT);
    assert_eq!(run.code(), Some(1));
    assert_eq!(results(&run), ["changed", "failed"]);
    let error = run.stderr_text();
    for text in [
        "in the default workspace",
        "the security profile harbour was changed and no longer has the topic",
        "revision 8",
        "is still there",
        "HTTP 409",
        "revision 7 of the profile",
        "`scm airs runtime profiles prune`",
        "`scm airs runtime topics delete`",
    ] {
        assert!(error.contains(text), "{text}: {error}");
    }
    assert!(!error.contains("made-up"), "{error}");
    assert!(!error.contains("nothing"), "{error}");
    world.done();
}

#[test]
fn a_failed_deletion_does_not_hide_the_change_of_the_profile() {
    let lost = "it is not known whether the topic was deleted";
    for (reply, result, says) in [
        (
            Reply::json(403, json!({})),
            "failed",
            "the topic was not deleted",
        ),
        (Reply::json(500, json!({})), "not known", lost),
        // Nobody knows how far the request came.
        (Reply::json(408, json!({})), "not known", lost),
        (
            Reply::json(200, json!({})).body("cut off"),
            "not known",
            lost,
        ),
        // Somebody else may have deleted it.
        (Reply::json(404, json!({})), "failed", "HTTP 404"),
    ] {
        let world = world(2);
        changes(&world, changed());
        let request = deletion().bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let run = run(&world, &REVERT);
        assert_eq!(run.code(), Some(1));
        assert_eq!(results(&run), ["changed", result]);
        let error = run.stderr_text();
        for text in [
            says,
            "was changed and no longer has the topic",
            "in the default workspace",
        ] {
            assert!(error.contains(text), "{text}: {error}");
        }
        assert!(!error.contains("nothing"), "{error}");
        world.done();
    }
}

/// Nothing is deleted if the profile may still have the topic.
#[test]
fn a_lost_answer_to_the_change_ends_it_before_the_deletion() {
    let not_known = "it is not known whether the security profile harbour was changed";
    for (reply, result, says) in [
        (Reply::json(502, json!({})), "not known", not_known),
        (Reply::json(408, json!({})), "not known", not_known),
        (
            Reply::json(200, json!({})).body("cut off"),
            "not known",
            not_known,
        ),
        (
            Reply::json(200, after(&both().0)),
            "not known",
            "the answer of the service still has the topic",
        ),
    ] {
        let world = world(2);
        changes(&world, reply);
        let run = run(&world, &REVERT);
        assert_eq!(run.code(), Some(1));
        assert_eq!(results(&run), [result, "not tried"]);
        let error = run.stderr_text();
        for text in [
            says,
            "the topic was not deleted",
            "in the default workspace",
        ] {
            assert!(error.contains(text), "{text}: {error}");
        }
        world.done();
    }
}

#[test]
fn a_refused_change_changes_nothing() {
    let world = world(2);
    changes(&world, Reply::json(400, json!({})));
    let error = failure(&run(&world, &REVERT), 1);
    for text in [
        "nothing was changed",
        "HTTP 400",
        "in the default workspace",
    ] {
        assert!(error.contains(text), "{text}: {error}");
    }
    world.done();
}

#[test]
fn a_profile_that_changed_while_the_question_was_open_is_left_alone() {
    let (has, gets) = both();
    let mut active = before(&has);
    active["active"] = false.into();
    for now in [vec![after(&has)], vec![after(&gets)], vec![active], vec![]] {
        let world = world(2);
        let first = [before(&has)];
        settles(&world, &first, &first);
        has_profiles(&world, true, &now);
        let error = failure(&run(&world, &REVERT), 1);
        assert!(error.contains("nothing was changed"), "{error}");
        assert!(error.contains("in the default workspace"), "{error}");
        world.done();
    }
}

#[test]
fn ctrl_c_says_how_far_it_came() {
    for (is_at_the_profile, expected, says) in [
        (
            true,
            ["not known", "not tried"],
            "it is not known whether the security profile",
        ),
        (
            false,
            ["changed", "not known"],
            "it is not known whether the topic was deleted",
        ),
    ] {
        let world = world(2);
        // Two for signing in, and five lists, before the change of the profile.
        let count = if is_at_the_profile {
            changes(&world, Reply::stall());
            8
        } else {
            changes(&world, changed());
            let request = deletion().bearer(&world.tenant.access_token);
            world.fixture.expect(request, Reply::stall());
            9
        };
        let args = [&["airs", "runtime", "topics"][..], &REVERT].concat();
        let running = done(world.runner(&args).start());
        done(
            world
                .fixture
                .wait_for_requests(count, Duration::from_secs(20)),
        );
        done(running.signal(Signal::Interrupt));
        let run = done(running.finish());
        assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
        assert_eq!(results(&run), expected);
        let error = run.stderr_text();
        assert!(error.contains(says), "{error}");
        world.done();
    }
}

#[test]
fn a_dry_run_says_who_still_has_the_topic() {
    let (has, gets) = both();
    let latest = [
        before(&has),
        named(ANOTHER, "pier", 2, &has),
        named(THEN, "lagoon", 3, &gets),
    ];
    let mut all = latest.to_vec();
    all.extend([
        named(EARLIER, "harbour", 6, &has),
        named("d2000000-0000-4000-8000-0000000000a2", "harbour", 5, &gets),
        named("d2000000-0000-4000-8000-0000000000b0", "pier", 1, &has),
    ]);
    let world = world(1);
    settles(&world, &latest, &all);
    let mut words = REVERT.to_vec();
    words[4] = "--dry-run";
    let run = run(&world, &words);
    data(&run);
    assert_eq!(results(&run), ["would change", "would delete"]);
    let status = run.stderr_text();
    for text in [
        "dry run: would take the custom topic Lighthouses",
        "harbour",
        "in the default workspace",
        "will most likely refuse",
        "revision 7 of the profile",
        "2 older revisions of profiles",
        "the security profile pier",
        "nothing changed",
    ] {
        assert!(status.contains(text), "{text}: {status}");
    }
    assert!(!status.contains("lagoon"), "{status}");
    world.done();
}

/// With `--force` there is no question, but who still has the topic is said before anything changes.
#[test]
fn other_profiles_are_named_before_the_change_and_in_the_error() {
    let (has, _) = both();
    let world = world(2);
    let latest = [before(&has), named(ANOTHER, "pier", 2, &has)];
    settles(&world, &latest, &latest);
    has_profiles(&world, true, &latest);
    let put = put(&both().1).bearer(&world.tenant.access_token);
    world.fixture.expect(put, changed());
    world.expect(deletion(), 409, json!({}));
    let run = run(&world, &REVERT);
    let shown = run.stderr_text();
    let said = shown
        .find("the security profile pier")
        .expect("said before");
    let error = shown.find("error:").expect("an error");
    assert!(said < error, "{shown}");
    assert!(
        shown[error..].contains("the security profile pier"),
        "{shown}"
    );
    world.done();
}

#[test]
fn a_topic_that_is_not_in_the_profile_is_not_deleted() {
    let twin = json!({"topic_name": "Lighthouses", "topic_id": ANOTHER, "revision": 5});
    let lists = json!([{"action": "block", "topic": [twin]}]);
    for policy in [
        both().1,
        older(&part(&guardrail("allow", lists))),
        json!({}),
    ] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&policy)]);
        let error = failure(&run(&world, &REVERT), 1);
        for text in [
            "does not have the topic",
            "nothing was changed",
            "topics delete",
        ] {
            assert!(error.contains(text), "{text}: {error}");
        }
        let has_twin = policy.to_string().contains(ANOTHER);
        assert_eq!(error.contains(ANOTHER), has_twin, "{error}");
        world.done();
    }
}

#[test]
fn without_a_terminal_it_needs_force() {
    let world = world(1);
    let now = [before(&both().0)];
    settles(&world, &now, &now);
    let error = failure(
        &run(&world, &["revert", "Lighthouses", "--profile", "harbour"]),
        1,
    );
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn a_list_that_cannot_be_read_changes_nothing() {
    let world = world(1);
    let now = [before(&both().0)];
    has_topic(&world);
    has_profiles(&world, true, &now);
    let list = Expect::get(format!(
        "/aisec/v1/mgmt/profiles/tsg/{}",
        world.tenant.tsg_id
    ))
    .query("offset", "0")
    .query("limit", "100")
    .query("latest", "true");
    world.expect(list, 200, json!({}));
    failure(&run(&world, &REVERT), 1);
    world.done();
}

#[test]
fn help_says_that_the_deletion_often_fails() {
    let world = world(0);
    let help = run(&world, &["revert", "--help"]);
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for text in [
        "profiles prune",
        "HTTP 409",
        "exit code is 1",
        "--force",
        "--dry-run",
        "every direction",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    world.done();
}
