//! `scm airs runtime topics apply`: puts one topic in a profile, and nothing else about the profile may change.
//! The fixture fails each test in which a request comes that is not expected, or a body that is not the same.

use std::slice::from_ref;

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

pub(super) const TOPIC: &str = "d2000000-0000-4000-8000-000000000001";
pub(super) const OTHER: &str = "d2000000-0000-4000-8000-000000000002";
const TWIN: &str = "d2000000-0000-4000-8000-000000000003";
const NOW: &str = "d2000000-0000-4000-8000-0000000000a7";
pub(super) const THEN: &str = "d2000000-0000-4000-8000-0000000000a8";
pub(super) const DIRECTIONS: [&str; 4] = ["prompt", "response", "tool-call", "tool-response"];

/// Only `apps`: a request to the endpoint `sase` would leave this machine.
pub(super) fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime topics <words>`.
#[track_caller]
pub(super) fn run(world: &World, words: &[&str]) -> Run {
    let args = [&["airs", "runtime", "topics"], words].concat();
    done(world.runner(&args).run())
}

fn list(world: &World, what: &str) -> Expect {
    Expect::get(format!("/aisec/v1/mgmt/{what}/tsg/{}", world.tenant.tsg_id))
        .header("x-workspace-id", "workspace_default")
        .query("offset", "0")
        .query("limit", "100")
}

/// Expects a look at the topics. Lighthouses has revision 5.
pub(super) fn has_topic(world: &World) {
    let topic = json!({
        "topic_id": TOPIC, "topic_name": "Lighthouses", "revision": 5, "active": true,
        "description": "Lamps for ships", "examples": ["How far does it shine?", "Who lit it?"],
    });
    let answer = json!({"custom_topics": [topic]});
    world.expect(list(world, "topics"), 200, answer);
}

pub(super) fn has_profiles(world: &World, latest: bool, profiles: &[Value]) {
    let list = list(world, "profiles").query("latest", latest.to_string());
    world.expect(list, 200, json!({"ai_profiles": profiles}));
}

pub(super) fn named(id: &str, name: &str, revision: u32, policy: &Value) -> Value {
    json!({
        "profile_id": id, "profile_name": name, "revision": revision, "active": true, "policy": policy,
        "csp_id": "3", "tsg_id": "1234567890", "created_by": "mo", "updated_by": "mo",
        "last_modified_ts": "2026-11-02T06:00:00Z", "later_field": {"kept": [null, 1.5]},
    })
}

/// The profile harbour before a change, and after one.
pub(super) fn before(policy: &Value) -> Value {
    named(NOW, "harbour", 7, policy)
}

pub(super) fn after(policy: &Value) -> Value {
    named(THEN, "harbour", 8, policy)
}

/// The change of harbour to one with this policy.
pub(super) fn put(policy: &Value) -> Expect {
    Expect::put(format!("/aisec/v1/mgmt/profile/uuid/{NOW}"))
        .header("x-workspace-id", "workspace_default")
        .json(json!({
            "profile_name": "harbour", "active": true, "policy": policy,
            "later_field": {"kept": [null, 1.5]},
        }))
}

pub(super) fn entry(id: &str, name: &str, revision: u32) -> Value {
    json!({"topic_name": name, "topic_id": id, "revision": revision})
}

pub(super) fn lighthouses(revision: u32) -> Value {
    entry(TOPIC, "Lighthouses", revision)
}

pub(super) fn tides() -> Value {
    json!({"topic_name": "Tides", "topic_id": OTHER, "revision": 2, "severity": "low", "later": [3, 1]})
}

pub(super) fn guardrail(action: &str, lists: Value) -> Value {
    json!({
        "later-rule": {"a": null}, "name": "topic-guardrails", "action": action, "severity": "high",
        "options": [{"later": true}], "topic-list": lists,
    })
}

/// A part of a policy: other checks around the guardrail for topics, and fields that nobody knows.
pub(super) fn part(guardrail: &Value) -> Value {
    json!({
        "later-setting": [2, "b"],
        "data-protection": {"database-security": null},
        "model-protection": [
            {"name": "toxic-content", "action": "high:block, moderate:allow"},
            guardrail,
            {"name": "prompt-injection", "action": "block"},
        ],
    })
}

/// A policy in the older layout.
pub(super) fn older(part: &Value) -> Value {
    json!({
        "ai-security-profiles": [{"model-type": "default", "model-configuration": part, "later-entry": 1}],
        "dlp-data-profiles": [], "later-policy": "kept",
    })
}

/// One in the newer layout, in which each direction has the same part but `direction`, which has `part`.
pub(super) fn newer(direction: &str, part: &Value, elsewhere: &Value) -> Value {
    let mut parts = json!({"later-direction": {}});
    for name in DIRECTIONS {
        parts[name] = if name == direction { part } else { elsewhere }.clone();
    }
    json!({
        "ai-security-profiles": [{
            "model-type": "default", "content-type-mode": "per_content_type", "later-entry": 1,
            "content-type-configurations": parts,
            "model-configuration": {"latency": {"max-inline-latency": 9}},
        }],
        "later-policy": "kept",
    })
}

const APPLY: [&str; 6] = [
    "apply",
    "Lighthouses",
    "--profile",
    "harbour",
    "--output",
    "json",
];

fn apply<'a>(intent: &'a str, more: &[&'a str]) -> Vec<&'a str> {
    [&APPLY[..], &["--intent", intent], more].concat()
}

#[test]
fn everything_else_in_the_profile_is_sent_as_it_was() {
    let has = guardrail(
        "allow",
        json!([{"action": "allow", "topic": null, "later-list": "x"}, {"action": "block", "topic": [tides()]}]),
    );
    let gets = guardrail(
        "allow",
        json!([
            {"action": "allow", "topic": null, "later-list": "x"},
            {"action": "block", "topic": [tides(), lighthouses(5)]},
        ]),
    );
    let (has, gets) = (part(&has), part(&gets));
    let mut cases = vec![(None, older(&has), older(&gets))];
    for direction in DIRECTIONS {
        let of = |part| newer(direction, part, &has);
        cases.push((Some(direction), of(&has), of(&gets)));
    }
    for (direction, has, gets) in cases {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&has)]);
        world.expect(put(&gets), 200, after(&gets));
        let direction_flag = direction.map(|direction| ["--direction", direction]);
        let run = run(
            &world,
            &apply("block", direction_flag.as_ref().map_or(&[], |f| f)),
        );
        assert_eq!(
            data(&run),
            json!({
                "topic": "Lighthouses", "topic_id": TOPIC, "topic_revision": 5, "intent": "block",
                "direction": direction, "profile": "harbour", "profile_id": THEN, "profile_revision": 8,
                "previous_profile_revision": 7, "profile_result": "changed",
            })
        );
        let status = run.stderr_text();
        for text in [
            "harbour",
            "the default workspace",
            "revision 7",
            "revision 8",
            THEN,
            "`dlp_tenant_id`",
        ] {
            assert!(status.contains(text), "{text}: {status}");
        }
        world.done();
    }
}

/// What the profile has for topics, and what it has after the topic was put in the list `intent`.
#[test]
fn the_topic_is_there_once_in_its_list_with_the_latest_revision() {
    let block = |topics: Value| json!({"action": "block", "topic": topics});
    let allow = |topics: Value| json!({"action": "allow", "topic": topics});
    let marked = |revision| {
        let mut entry = lighthouses(revision);
        entry["severity"] = "critical".into();
        entry
    };
    for (what, intent, has, gets) in [
        (
            "an earlier revision",
            "block",
            guardrail("allow", json!([block(json!([marked(3), tides()]))])),
            guardrail("allow", json!([block(json!([marked(5), tides()]))])),
        ),
        (
            "an earlier name",
            "block",
            guardrail(
                "allow",
                json!([block(json!([entry(&TOPIC.to_uppercase(), "Lamps", 3)]))]),
            ),
            guardrail(
                "allow",
                json!([block(json!([entry(
                    &TOPIC.to_uppercase(),
                    "Lighthouses",
                    5
                )]))]),
            ),
        ),
        (
            "in the other list, beside another topic",
            "allow",
            guardrail(
                "block",
                json!([block(json!([marked(5), tides()])), allow(json!(null))]),
            ),
            guardrail(
                "block",
                json!([block(json!([tides()])), allow(json!([marked(5)]))]),
            ),
        ),
        (
            "in the other list, and there is none for this one",
            "block",
            guardrail("block", json!([allow(json!([tides(), marked(5)]))])),
            guardrail(
                "block",
                json!([allow(json!([tides()])), block(json!([marked(5)]))]),
            ),
        ),
        (
            "in both lists",
            "block",
            guardrail(
                "allow",
                json!([
                    allow(json!([marked(4)])),
                    block(json!([tides(), lighthouses(2)]))
                ]),
            ),
            guardrail(
                "allow",
                json!([allow(json!(null)), block(json!([tides(), lighthouses(5)]))]),
            ),
        ),
        (
            "twice in one list",
            "block",
            guardrail(
                "allow",
                json!([block(json!([lighthouses(5), tides(), marked(5)]))]),
            ),
            guardrail("allow", json!([block(json!([lighthouses(5), tides()]))])),
        ),
        // Without another topic, the action of the guardrail is about this one.
        (
            "alone in the other list",
            "allow",
            guardrail("allow", json!([block(json!([marked(4)]))])),
            guardrail(
                "block",
                json!([block(json!(null)), allow(json!([marked(5)]))]),
            ),
        ),
        (
            "no topic at all",
            "block",
            guardrail("block", json!([allow(json!([])), block(json!(null))])),
            guardrail(
                "allow",
                json!([allow(json!([])), block(json!([lighthouses(5)]))]),
            ),
        ),
    ] {
        let world = world(1);
        has_topic(&world);
        let (has, gets) = (older(&part(&has)), older(&part(&gets)));
        has_profiles(&world, true, &[before(&has)]);
        world.expect(put(&gets), 200, after(&gets));
        let run = run(&world, &apply(intent, &[]));
        assert_eq!(run.code(), Some(0), "{what}: {}", run.stderr_text());
        world.done();
    }
}

/// A part without a guardrail for topics gets one, whose action is the opposite of the intent.
#[test]
fn a_part_without_a_guardrail_for_topics_gets_one() {
    for (intent, action) in [("block", "allow"), ("allow", "block")] {
        let new = json!({
            "name": "topic-guardrails", "action": action, "options": [],
            "topic-list": [{"action": intent, "topic": [lighthouses(5)]}],
        });
        let other = json!({"name": "prompt-injection", "action": "block"});
        for (has, gets) in [
            (json!({}), json!({"model-protection": [new]})),
            (
                json!({"model-protection": [other]}),
                json!({"model-protection": [other, new]}),
            ),
        ] {
            let of = |part| newer("tool-call", part, &json!({"later": 1}));
            let world = world(1);
            has_topic(&world);
            has_profiles(&world, true, &[before(&of(&has))]);
            world.expect(put(&of(&gets)), 200, after(&of(&gets)));
            let run = run(&world, &apply(intent, &["--direction", "tool-call"]));
            data(&run);
            // It decides about every other text, so it is said.
            let says = "the topic guardrails there get the action `block`";
            let status = run.stderr_text();
            assert_eq!(status.contains(says), action == "block", "{status}");
            world.done();
        }
    }
}

/// The action of the guardrail counts for the other topics too, so it stays, and `scm` says so.
#[test]
fn an_action_that_does_not_fit_the_intent_is_pointed_out() {
    let lists = |more: Option<Value>| {
        let mut lists = vec![json!({"action": "block", "topic": [tides()]})];
        lists.extend(more.map(|topic| json!({"action": "allow", "topic": [topic]})));
        older(&part(&guardrail("allow", lists.into())))
    };
    let (has, gets) = (lists(None), lists(Some(lighthouses(5))));
    let world = world(1);
    has_topic(&world);
    has_profiles(&world, true, &[before(&has)]);
    world.expect(put(&gets), 200, after(&gets));
    let run = run(&world, &apply("allow", &[]));
    data(&run);
    let status = run.stderr_text();
    let says = "the topic guardrails there keep the action `allow`";
    assert!(status.contains(says), "{status}");
    world.done();
}

#[test]
fn nothing_is_sent_if_the_topic_is_there_already() {
    for (action, intent) in [("allow", "block"), ("block", "allow"), ("allow", "allow")] {
        let world = world(1);
        has_topic(&world);
        let lists = json!([{"action": intent, "topic": [lighthouses(5)]}]);
        let policy = older(&part(&guardrail(action, lists)));
        has_profiles(&world, true, &[before(&policy)]);
        let run = run(&world, &apply(intent, &[]));
        let shown = data(&run);
        assert_eq!(shown["profile_result"], "unchanged");
        assert_eq!(shown["profile_id"], NOW);
        assert_eq!(shown["profile_revision"], 7);
        let status = run.stderr_text();
        assert!(status.contains("in the default workspace"), "{status}");
        assert!(status.contains("nothing changed"), "{status}");
        world.done();
    }
}

#[test]
fn a_dry_run_says_what_would_change_and_sends_nothing() {
    let world = world(1);
    has_topic(&world);
    let lists = json!([{"action": "allow", "topic": [lighthouses(3)]}]);
    let policy = older(&part(&guardrail("block", lists)));
    has_profiles(&world, true, &[before(&policy)]);
    let run = run(&world, &apply("block", &["--dry-run"]));
    let shown = data(&run);
    assert_eq!(shown["profile_result"], "would change");
    assert_eq!(shown["profile_revision"], 7);
    assert_eq!(shown["previous_profile_revision"], Value::Null);
    let status = run.stderr_text();
    for text in [
        "dry run: would put the custom topic Lighthouses",
        "revision 5",
        "the list `block` of the security profile harbour",
        "in the default workspace",
        "the profile has revision 3 of the topic in the list `allow`",
        "nothing changed",
        "`dlp_tenant_id`",
    ] {
        assert!(status.contains(text), "{text}: {status}");
    }
    world.done();
}

#[test]
fn what_the_policy_does_not_say_is_refused_with_the_reason() {
    let block = |topics: Value| guardrail("allow", json!([{"action": "block", "topic": topics}]));
    let has = part(&block(json!([tides()])));
    let new = |direction| newer(direction, &has, &json!({}));
    let old = older(&has);
    let mut two = old.clone();
    two["ai-security-profiles"] =
        json!([{"model-configuration": has}, {"model-configuration": has}]);
    let mut both = new("prompt");
    both["ai-security-profiles"][0]["model-configuration"] = has.clone();
    let mut absent = new("prompt");
    absent["ai-security-profiles"][0]["content-type-configurations"] = json!({"prompt": has});
    let mut mode = new("prompt");
    mode["ai-security-profiles"][0]["content-type-mode"] = "later-mode".into();
    let mut twice = has.clone();
    twice["model-protection"][0] = block(json!([entry(TWIN, "Buoys", 1)]));
    let twin = older(&part(&block(json!([entry(TWIN, "Lighthouses", 1)]))));
    let prompt = &["--direction", "prompt"][..];
    for (policy, flags, says) in [
        (new("prompt"), &[][..], "`--direction`"),
        (old, prompt, "leave out `--direction`"),
        (json!({"ai-security-profiles": []}), &[], "no entry"),
        (json!({}), &[], "no entry"),
        (two, &[], "more than one entry"),
        (
            json!({"ai-security-profiles": [{"model-type": "default"}]}),
            &[],
            "neither",
        ),
        (both, prompt, "both layouts"),
        (absent, &["--direction", "response"], "has no `response`"),
        (mode, prompt, "`content-type-mode`"),
        (older(&twice), &[], "more than one place"),
        (
            twin,
            &[],
            "another topic of the same name there, with the ID d2000000-0000-4000-8000-000000000003",
        ),
    ] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&policy)]);
        let run = run(&world, &apply("block", &[flags, &["--dry-run"]].concat()));
        let error = failure(&run, 1);
        assert!(error.contains(says), "{says}: {error}");
        assert!(error.contains("in the default workspace"), "{error}");
        world.done();
    }
}

#[test]
fn a_mask_is_not_sent_back_and_a_secret_is_not_shown() {
    let policy = |secret: &str, topics: Value| {
        let mut policy = older(&part(&guardrail(
            "allow",
            json!([{"action": "block", "topic": topics}]),
        )));
        policy["ai-security-profiles"][0]["model-configuration"]["webhook_token"] = secret.into();
        policy
    };
    let masked = world(1);
    has_topic(&masked);
    has_profiles(
        &masked,
        true,
        &[before(&policy("wh-****71", json!([tides()])))],
    );
    let error = failure(&run(&masked, &apply("block", &["--dry-run"])), 1);
    assert!(error.contains("webhook_token"), "{error}");
    masked.done();

    let world = world(1);
    has_topic(&world);
    let secret = "made-up-hook-7731";
    has_profiles(&world, true, &[before(&policy(secret, json!([tides()])))]);
    let gets = policy(secret, json!([tides(), lighthouses(5)]));
    world.expect(put(&gets), 200, after(&gets));
    let run = run(&world, &apply("block", &["--debug"]));
    data(&run);
    assert!(!run.stderr_text().contains(secret));
    world.done();
}

/// The schema of the SDK is stricter for a change than for a list.
#[test]
fn a_dry_run_refuses_what_the_sdk_would_not_send() {
    let world = world(1);
    let topic = json!({
        "topic_id": TOPIC, "topic_name": "Lighthouses", "revision": 5.5, "active": true,
        "description": "Lamps for ships", "examples": ["a", "b"],
    });
    world.expect(
        list(&world, "topics"),
        200,
        json!({"custom_topics": [topic]}),
    );
    let policy = older(&part(&guardrail("allow", json!([]))));
    has_profiles(&world, true, &[before(&policy)]);
    let error = failure(&run(&world, &apply("block", &["--dry-run"])), 1);
    assert!(error.contains("revision"), "{error}");
    world.done();
}

fn simple() -> (Value, Value) {
    let of = |topics: Value| {
        let lists = json!([{"action": "block", "topic": topics}]);
        older(&part(&guardrail("allow", lists)))
    };
    (of(json!([tides()])), of(json!([tides(), lighthouses(5)])))
}

/// The service has no way to make a change only if nobody else made one.
#[test]
fn a_change_by_somebody_else_in_between_is_pointed_out() {
    let (has, gets) = simple();
    for (now, is_odd) in [(json!(9), true), (json!(8), false), (json!(null), false)] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&has)]);
        let mut then = after(&gets);
        if now.is_null() {
            then.as_object_mut().map(|fields| fields.remove("revision"));
        } else {
            then["revision"] = now;
        }
        world.expect(put(&gets), 200, then);
        let run = run(&world, &apply("block", &[]));
        assert_eq!(run.code(), Some(0));
        let status = run.stderr_text();
        assert_eq!(status.contains("somebody else"), is_odd, "{status}");
        world.done();
    }
}

#[test]
fn an_error_says_whether_the_profile_was_changed() {
    let (has, gets) = simple();
    let not_known = "it is not known whether the security profile harbour was changed";
    for (reply, says) in [
        (
            Reply::json(400, json!({})),
            "the security profile harbour was not changed",
        ),
        (Reply::json(500, json!({})), not_known),
        // Nobody knows how far the request came.
        (Reply::json(408, json!({})), not_known),
        (Reply::json(200, json!({})).body("cut off"), not_known),
        (
            Reply::json(200, after(&has)),
            "the answer of the service does not have the topic",
        ),
    ] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&has)]);
        let put = put(&gets).bearer(&world.tenant.access_token);
        world.fixture.expect(put, reply);
        let error = failure(&run(&world, &apply("block", &[])), 1);
        assert!(error.contains(says), "{says}: {error}");
        assert!(error.contains("in the default workspace"), "{error}");
        world.done();
    }
}

/// The topic was in the profile before, so that it is somewhere in the answer says nothing.
#[test]
fn an_answer_with_the_topic_in_another_place_is_an_error() {
    let of = |allow: Value, block: Value| {
        let lists =
            json!([{"action": "allow", "topic": allow}, {"action": "block", "topic": block}]);
        part(&guardrail("allow", lists))
    };
    let without = of(json!([tides()]), json!(null));
    let gets = of(json!([tides()]), json!([lighthouses(5)]));
    let in_response = |part| newer("response", part, &without);
    for (what, has, answer) in [
        (
            "an earlier revision",
            in_response(&of(json!([tides()]), json!([lighthouses(3)]))),
            in_response(&of(json!([tides()]), json!([lighthouses(3)]))),
        ),
        (
            "the other list",
            in_response(&of(json!([tides(), lighthouses(5)]), json!(null))),
            in_response(&of(json!([tides(), lighthouses(5)]), json!(null))),
        ),
        (
            "both lists",
            in_response(&of(json!([tides(), lighthouses(5)]), json!(null))),
            in_response(&of(
                json!([tides(), lighthouses(5)]),
                json!([lighthouses(5)]),
            )),
        ),
        (
            "another direction",
            in_response(&without),
            newer("prompt", &gets, &without),
        ),
    ] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &[before(&has)]);
        world.expect(put(&in_response(&gets)), 200, after(&answer));
        let run = run(&world, &apply("block", &["--direction", "response"]));
        let error = failure(&run, 1);
        for text in [
            "the service took the change",
            "the answer of the service does not have the topic",
            "revision 5",
            "the list `block` for `response`",
            "in the default workspace",
        ] {
            assert!(error.contains(text), "{what}: {text}: {error}");
        }
        world.done();
    }
}

/// The action decides about every other text, so a change of it is said in both directions.
#[test]
fn a_new_action_of_the_guardrail_is_said_before_the_change() {
    for (intent, old, new, then) in [
        ("block", "block", "allow", "are then allowed"),
        ("allow", "allow", "block", "are then blocked"),
    ] {
        let elsewhere = json!([{"action": new, "topic": [lighthouses(5)]}]);
        for lists in [json!([]), elsewhere] {
            let world = world(1);
            has_topic(&world);
            let policy = older(&part(&guardrail(old, lists)));
            has_profiles(&world, true, &[before(&policy)]);
            let run = run(&world, &apply(intent, &["--dry-run"]));
            data(&run);
            let status = run.stderr_text();
            let says = format!("get the action `{new}` in place of the action `{old}`");
            for text in [&says[..], then] {
                assert!(status.contains(text), "{text}: {status}");
            }
            world.done();
        }
    }
}

#[test]
fn a_topic_or_profile_that_is_missing_or_there_twice_is_an_error() {
    let (has, _) = simple();
    let first = before(&has);
    let mut second = after(&has);
    second["revision"] = 2.into();
    for (profiles, says) in [
        (vec![], "`--profile`: there is no security profile"),
        (vec![first.clone(), second], "`--profile`: 2 items match"),
    ] {
        let world = world(1);
        has_topic(&world);
        has_profiles(&world, true, &profiles);
        let error = failure(&run(&world, &apply("block", &[])), 1);
        assert!(error.contains(says), "{error}");
        world.done();
    }
    let topics = [TOPIC, TWIN].map(|id| {
        json!({
            "topic_id": id, "topic_name": "Lighthouses", "revision": 5, "active": true,
            "description": "d", "examples": ["a", "b"],
        })
    });
    for (topics, says) in [
        (&topics[..], "2 items match"),
        (&[], "there is no custom topic"),
    ] {
        let world = world(1);
        world.expect(
            list(&world, "topics"),
            200,
            json!({"custom_topics": topics}),
        );
        let error = failure(&run(&world, &apply("block", &[])), 1);
        assert!(error.contains(says), "{error}");
        world.done();
    }
}

#[test]
fn people_see_a_line_for_each_field_and_the_old_layout_has_no_direction() {
    let (has, gets) = simple();
    let world = world(1);
    has_topic(&world);
    has_profiles(&world, true, from_ref(&before(&has)));
    world.expect(put(&gets), 200, after(&gets));
    let words = [
        "apply",
        TOPIC,
        "--profile",
        NOW,
        "--intent",
        "block",
        "--output",
        "table",
    ];
    let run = run(&world, &words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = run.stdout_text();
    for part in ["Intent", "Profile ID", THEN, "Previous profile revision"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    world.done();
}

#[test]
fn it_needs_an_intent_that_it_knows() {
    let world = world(0);
    for words in [
        &["apply", "Lighthouses", "--profile", "harbour"][..],
        &[
            "apply",
            "Lighthouses",
            "--profile",
            "harbour",
            "--intent",
            "watch",
        ],
        &["apply", "Lighthouses", "--intent", "block"],
    ] {
        failure(&run(&world, words), 2);
    }
    let help = run(&world, &["apply", "--help"]);
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(help.contains("the last change wins"), "{help}");
    assert!(!help.contains("--force"), "{help}");
    world.done();
}
