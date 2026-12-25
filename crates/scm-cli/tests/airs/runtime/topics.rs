//! `scm airs runtime topics`. The service lists every revision of a topic, and a change sends all of it.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const TOPIC: &str = "/aisec/v1/mgmt/topic";
const BEES: &str = "00000000-0000-4000-8000-0000000000b1";
const BOATS: &str = "00000000-0000-4000-8000-0000000000b2";

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime topics <words> <more>`.
#[track_caller]
fn run_with(world: &World, words: &str, more: &[&str], input: &str) -> Run {
    let words = "airs runtime topics".split(' ').chain(words.split(' '));
    let args: Vec<&str> = words.chain(more.iter().copied()).collect();
    done(world.runner(&args).stdin(input).run())
}

#[track_caller]
fn run(world: &World, words: &str) -> Run {
    run_with(world, words, &[], "")
}

fn topic(id: &str, name: &str, revision: u32) -> Value {
    json!({
        "topic_id": id, "topic_name": name, "revision": revision, "active": true,
        "description": format!("{name} as of {revision}"),
        "examples": ["How do I start?", "What does it cost?"],
        "created_by": "someone@example.com", "created_ts": "2026-12-01T10:00:00Z",
        "updated_by": "other@example.com", "last_modified_ts": "2026-12-02T10:00:00Z",
    })
}

fn in_default_workspace(expect: Expect) -> Expect {
    expect.header("x-workspace-id", "workspace_default")
}

fn page_at(world: &World, offset: u32) -> Expect {
    let path = format!("/aisec/v1/mgmt/topics/tsg/{}", world.tenant.tsg_id);
    in_default_workspace(Expect::get(path))
        .query("offset", offset.to_string())
        .query("limit", "100")
}

/// The service lists these, all on one page, `times` times.
fn listed(world: &World, topics: &[Value], times: usize) {
    let answer = json!({"custom_topics": topics, "next_offset": 0});
    world.expect(page_at(world, 0).times(times), 200, answer);
}

fn put(id: &str, body: Value) -> Expect {
    in_default_workspace(Expect::put(format!("{TOPIC}/uuid/{id}"))).json(body)
}

/// What a change of `topic` sends if nothing changes: everything but what the service sets.
fn body_of(topic: &Value) -> Value {
    let set_by_the_service = [
        "topic_id",
        "revision",
        "created_by",
        "created_ts",
        "updated_by",
        "last_modified_ts",
    ];
    let mut body = topic.clone();
    if let Some(fields) = body.as_object_mut() {
        fields.retain(|field, _| !set_by_the_service.contains(&field.as_str()));
    }
    body
}

#[test]
fn only_the_highest_revision_of_each_is_listed() {
    let world = world(4);
    let first = [
        topic(BEES, "Beekeeping", 9),
        topic(BOATS, "Boat repair", 1),
        topic(BEES, "Beekeeping", 2),
    ];
    // More than 9 as a number, less as a text.
    let second = [topic(BEES, "Beekeeping", 10), topic(BEES, "Beekeeping", 3)];
    let page = json!({"custom_topics": first, "next_offset": 3});
    world.expect(page_at(&world, 0).times(4), 200, page);
    world.expect(
        page_at(&world, 3).times(4),
        200,
        json!({"custom_topics": second}),
    );
    let (bees, boats) = (&second[0], &first[1]);
    assert_eq!(
        data(&run(&world, "list --output json")),
        json!([bees, boats])
    );
    assert_eq!(data(&run(&world, "get Beekeeping --output json")), *bees);
    let by_id = run(&world, &format!("get {BEES} --output json"));
    assert_eq!(data(&by_id), *bees);
    let table = run(&world, "list --output table");
    let table = table.stdout_text();
    for text in [
        "Beekeeping",
        BEES,
        " 10 ",
        "Beekeeping as of 10",
        "Boat repair",
    ] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

/// A revision with an old name is not a topic of its own.
#[test]
fn a_topic_with_a_new_name_is_not_found_by_the_old_one() {
    let world = world(5);
    let topics = [
        topic(BEES, "Hives", 1),
        topic(BEES, "Beekeeping", 2),
        topic(BOATS, "Boat repair", 1),
    ];
    listed(&world, &topics, 3);
    let shown = data(&run(&world, "list --output json"));
    assert_eq!(shown, json!([topics[1], topics[2]]));
    let error = failure(&run(&world, "get Hives"), 1);
    assert!(error.contains("there is no custom topic"), "{error}");
    let by_id = run(&world, &format!("get {BEES} --output json"));
    assert_eq!(data(&by_id), topics[1]);

    // Another topic has the old name now, with a revision that is no higher.
    let mut topics = topics;
    topics[2] = topic(BOATS, "Hives", 1);
    listed(&world, &topics, 1);
    let delete = in_default_workspace(Expect::delete(format!("{TOPIC}/{BOATS}")));
    world.expect(delete, 200, json!({"message": "gone"}));
    let deleted = run(&world, "delete Hives --force");
    assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
    world.done();
}

/// `scm` does not take one for a revision of the other.
#[test]
fn two_topics_with_one_name_are_both_listed_and_ambiguous() {
    let world = world(2);
    let topics = [topic(BEES, "Hives", 1), topic(BOATS, "Hives", 2)];
    listed(&world, &topics, 2);
    assert_eq!(data(&run(&world, "list --output json")), json!(topics));
    let error = failure(&run(&world, "delete Hives --force"), 1);
    assert!(error.contains("2 items match"), "{error}");
    assert!(error.contains(BEES) && error.contains(BOATS), "{error}");
    world.done();
}

#[test]
fn a_part_of_the_list_is_never_taken_for_all_of_it() {
    let bees = topic(BEES, "Beekeeping", 1);
    let with = |field: &str, value: Value| {
        let mut topic = bees.clone();
        topic[field] = value;
        json!({ "custom_topics": [topic] })
    };
    let without = |field: &str| {
        let mut topic = bees.clone();
        topic.as_object_mut().unwrap().remove(field);
        json!({ "custom_topics": [topic] })
    };
    let next = |offset: Value| json!({"custom_topics": [bees], "next_offset": offset});
    let answers = [
        json!({}),
        json!({ "next_offset": 0 }),
        json!({ "custom_topics": null }),
        without("examples"),
        with("examples", Value::Null),
        without("topic_id"),
        with("topic_id", json!(" ")),
        next(json!(-1)),
        next(json!(1.5)),
        next(json!("1")),
        json!({"custom_topics": [], "next_offset": 100}),
    ];
    for answer in answers {
        for words in [
            "list --output json",
            "get Beekeeping",
            "delete Beekeeping --force",
            "update Beekeeping --active false",
            "export",
        ] {
            let world = world(1);
            world.expect(page_at(&world, 0), 200, answer.clone());
            let error = failure(&run(&world, words), 1);
            assert!(error.contains("does not understand"), "{answer}: {error}");
            world.done();
        }
    }
    // The second page is the one that is not right.
    for answer in [
        json!({}),
        json!({ "next_offset": 7 }),
        next(json!(1)),
        next(json!(5)),
    ] {
        let world = world(1);
        world.expect(page_at(&world, 0), 200, next(json!(5)));
        world.expect(page_at(&world, 5), 200, answer.clone());
        let error = failure(&run(&world, "list --output json"), 1);
        assert!(error.contains("does not understand"), "{answer}: {error}");
        world.done();
    }
}

/// The next offset advances, but the service does not go on: what comes after the page is missing.
#[test]
fn a_page_that_comes_twice_is_an_error() {
    for last in [0, 4] {
        let world = world(1);
        let topics = [topic(BEES, "Beekeeping", 1), topic(BOATS, "Boat repair", 1)];
        let page = |next: u32| json!({"custom_topics": topics, "next_offset": next});
        world.expect(page_at(&world, 0), 200, page(2));
        world.expect(page_at(&world, 2), 200, page(last));
        let error = failure(&run(&world, "list --output json"), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

/// Somebody added a topic during the walk, so one moved to the next page.
#[test]
fn a_revision_that_moved_to_the_next_page_counts_once() {
    let world = world(1);
    let topics = [topic(BEES, "Beekeeping", 1), topic(BOATS, "Boat repair", 1)];
    let first = json!({"custom_topics": topics[..1], "next_offset": 1});
    world.expect(page_at(&world, 0), 200, first);
    world.expect(page_at(&world, 1), 200, json!({"custom_topics": topics}));
    assert_eq!(data(&run(&world, "list --output json")), json!(topics));
    world.done();
}

/// What is not shown does no harm.
#[test]
fn an_old_revision_may_lack_its_examples() {
    let world = world(1);
    let mut old = topic(BEES, "Beekeeping", 1);
    old.as_object_mut().unwrap().remove("examples");
    let topics = [old, topic(BEES, "Beekeeping", 2)];
    listed(&world, &topics, 1);
    assert_eq!(data(&run(&world, "list --output json")), json!([topics[1]]));
    world.done();
}

const GIVEN: [&str; 8] = [
    "--name",
    "Beekeeping",
    "--description",
    "Keeping bees at home",
    "--example",
    "Which hive is best?",
    "--example",
    "When do bees swarm?",
];

/// Also if there is one of that name: only the service knows whether it takes another.
#[test]
fn a_new_topic_is_one_request() {
    let world = world(1);
    let body = json!({
        "topic_name": "Beekeeping", "description": "Keeping bees at home",
        "examples": ["Which hive is best?", "When do bees swarm?"],
    });
    let create = in_default_workspace(Expect::post(TOPIC)).json(body);
    world.expect(create, 200, topic(BEES, "Beekeeping", 1));
    let run = run_with(&world, "create --output json", &GIVEN, "");
    assert_eq!(data(&run), topic(BEES, "Beekeeping", 1));
    world.done();
}

/// Nobody knows whether the service keeps what is left out.
#[test]
fn a_change_sends_the_whole_topic() {
    let world = world(3);
    let mut now = topic(BEES, "Beekeeping", 4);
    now["active"] = false.into();
    now["new_field"] = json!({"kept": [1]});
    listed(&world, &[topic(BEES, "Beekeeping", 3), now.clone()], 3);

    let mut body = body_of(&now);
    body["description"] = "Keeping bees".into();
    let mut changed = now.clone();
    changed["description"] = "Keeping bees".into();
    changed["revision"] = 5.into();
    world.expect(put(BEES, body), 200, changed.clone());
    let words = ["--description", "Keeping bees", "--output", "json"];
    let shown = run_with(&world, "update Beekeeping", &words, "");
    assert_eq!(data(&shown), changed);

    let mut body = body_of(&now);
    body["topic_name"] = "Hives".into();
    body["active"] = true.into();
    body["examples"] = json!(["a", "b", "c"]);
    // An answer that leaves something out: scm does not make it up.
    let answer =
        json!({"topic_id": BEES, "topic_name": "Hives", "revision": 5, "description": "d"});
    world.expect(put(BEES, body), 200, answer.clone());
    let words = "update Beekeeping --name Hives --active true --example a --example b --example c \
                 --output json";
    assert_eq!(data(&run(&world, words)), answer);

    let dry = run(&world, "update Beekeeping --active true --dry-run");
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert!(dry.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn an_export_can_be_imported_again() {
    let world = world(3);
    let there = [topic(BEES, "Beekeeping", 2), topic(BOATS, "Boat repair", 1)];
    listed(&world, &there, 3);
    let file = world.sandbox.home().join("topics.json");
    let path = file.to_str().unwrap();
    let export = run_with(&world, "export --output json --to-file", &[path], "");
    assert_eq!(export.code(), Some(0), "{}", export.stderr_text());
    let import = ["--file", path, "--output", "json"];
    let results = |run: &Run| {
        let rows = data(run);
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| row["result"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let same = run_with(&world, "import", &import, "");
    assert_eq!(results(&same), ["unchanged", "unchanged"]);

    // One field of a topic that is there, and a new topic.
    let mut body = body_of(&there[0]);
    body["description"] = "Keeping bees".into();
    world.expect(put(BEES, body), 200, topic(BEES, "Beekeeping", 3));
    let new = json!({"topic_name": "Kites", "description": "Flying", "examples": ["a", "b"]});
    let create = in_default_workspace(Expect::post(TOPIC)).json(new.clone());
    world.expect(create, 200, topic(BOATS, "Kites", 1));
    let changes = json!([{"topic_name": "Beekeeping", "description": "Keeping bees"}, new]);
    fs::write(&file, changes.to_string()).unwrap();
    let run = run_with(&world, "import", &import, "");
    assert_eq!(results(&run), ["updated", "created"]);
    world.done();
}

/// The SDK would only say that the request is not valid, and a dry run nothing at all.
#[test]
fn a_null_in_a_file_is_refused() {
    for (field, why) in [
        ("description", "`description` is required"),
        ("examples", "`examples` is required"),
        ("active", "fields and types"),
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            listed(&world, &[topic(BEES, "Beekeeping", 1)], 1);
            let mut change = json!({"topic_name": "Beekeeping"});
            change[field] = Value::Null;
            let words = [&["--file", "-", "--output", "json"], more].concat();
            let run = run_with(&world, "import", &words, &change.to_string());
            assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
            let report: Value = serde_json::from_slice(run.stdout()).unwrap();
            assert_eq!(report[0]["result"], "failed");
            let detail = report[0]["detail"].as_str().unwrap();
            assert!(detail.contains(why), "{detail}");
            world.done();
        }
    }
}

/// What a request has, and what an error says if it cannot be sent.
type Case = (Value, Option<&'static str>);

/// `é` has two bytes, `あ` three.
fn limits() -> Vec<Case> {
    let new = |name: String, description: String, examples: Vec<String>| json!({"topic_name": name, "description": description, "examples": examples});
    let few = || vec!["a".to_owned(), "b".into()];
    let short = |examples| new("n".into(), "d".into(), examples);
    let name = Some("`topic_name` must have at most 100 bytes");
    let description = Some("`description` must have at most 250 bytes");
    let example = Some("each of the `examples` must have at most 250 bytes");
    let count = Some("`examples` must have 2 to 5 texts");
    let blank = Some("each of the `examples` must have some text");
    let all = Some("must have at most 1000 bytes together");
    let e = |count: usize| "é".repeat(count);
    let a = |count: usize| "あ".repeat(count);
    vec![
        (new(e(50), "d".into(), few()), None),
        (new(e(50) + "n", "d".into(), few()), name),
        (new(a(33) + "n", "d".into(), few()), None),
        (new(a(33) + "nn", "d".into(), few()), name),
        (new("n".into(), e(125), few()), None),
        (new("n".into(), e(125) + "d", few()), description),
        (short(vec!["a".into(), e(125)]), None),
        (short(vec!["a".into(), e(125) + "b"]), example),
        (short(vec![]), count),
        (short(vec!["a".into()]), count),
        (short(vec!["a".into(); 5]), None),
        (short(vec!["a".into(); 6]), count),
        (short(vec!["a".into(), String::new()]), blank),
        (short(vec![" \t".into(), "b".into()]), blank),
        // 100 + 150 + 3 * 250.
        (new(e(50), e(75), vec![e(125); 3]), None),
        (new(e(50), e(75) + "d", vec![e(125); 3]), all),
    ]
}

#[test]
fn a_new_topic_keeps_the_limits() {
    for (body, problem) in limits() {
        for more in [&[][..], &["--dry-run"]] {
            let sends = problem.is_none() && more.is_empty();
            let world = world(usize::from(sends));
            if sends {
                let create = in_default_workspace(Expect::post(TOPIC)).json(body.clone());
                world.expect(create, 200, topic(BEES, "Beekeeping", 1));
            }
            let words = [&["--file", "-"], more].concat();
            let run = run_with(&world, "create", &words, &body.to_string());
            match problem {
                Some(problem) => {
                    let error = failure(&run, 1);
                    assert!(error.contains(problem), "{error}");
                }
                None => assert_eq!(run.code(), Some(0), "{}", run.stderr_text()),
            }
            world.done();
        }
    }
}

/// The limit for all of it counts what the change leaves alone.
#[test]
fn a_changed_topic_keeps_the_limits() {
    let mut now = topic(BEES, "Beekeeping", 1);
    now["description"] = "é".repeat(120).into();
    now["examples"] = json!(vec!["é".repeat(125); 3]);
    // 10 + 240 + 750 bytes.
    for (words, problem) in [
        (vec!["--name", "Bee-raisin"], None),
        (vec!["--name", "Bee-raising"], Some("1000 bytes together")),
        (vec!["--example", "a"], Some("2 to 5 texts")),
        (vec!["--example", "a", "--example", " "], Some("some text")),
    ] {
        for more in [&[][..], &["--dry-run"]] {
            let world = world(1);
            listed(&world, std::slice::from_ref(&now), 1);
            if problem.is_none() && more.is_empty() {
                let mut body = body_of(&now);
                body["topic_name"] = words[1].into();
                world.expect(put(BEES, body), 200, now.clone());
            }
            let run = run_with(&world, "update Beekeeping", &[&words, more].concat(), "");
            match problem {
                Some(problem) => {
                    let error = failure(&run, 1);
                    assert!(error.contains(problem), "{error}");
                }
                None => assert_eq!(run.code(), Some(0), "{}", run.stderr_text()),
            }
            world.done();
        }
    }
}

/// The service took it, so it may take it again. Nobody could switch the topic off otherwise.
#[test]
fn what_the_topic_has_already_may_be_over_a_limit() {
    let world = world(1);
    let mut now = topic(BEES, "Beekeeping", 1);
    now["description"] = "d".repeat(2000).into();
    now["examples"] = json!([]);
    listed(&world, &[now.clone()], 1);
    let mut body = body_of(&now);
    body["active"] = false.into();
    world.expect(put(BEES, body), 200, now);
    let run = run(&world, "update Beekeeping --active false");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// Whatever changes one of the three texts has to bring all of them below the limit.
#[test]
fn a_topic_over_the_limit_for_all_of_it_needs_shorter_texts() {
    let mut now = topic(BEES, "Beekeeping", 1);
    now["description"] = "d".repeat(2000).into();
    for (words, is_refused) in [
        ("--name Hives", true),
        ("--example a --example b", true),
        ("--description Bees", false),
    ] {
        let world = world(1);
        listed(&world, std::slice::from_ref(&now), 1);
        let run = run(&world, &format!("update Beekeeping {words} --dry-run"));
        if is_refused {
            let error = failure(&run, 1);
            assert!(error.contains("1000 bytes together"), "{error}");
        } else {
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        }
        world.done();
    }
}

#[test]
fn a_topic_that_is_in_use_is_not_deleted() {
    let world = world(2);
    listed(&world, &[topic(BEES, "Beekeeping", 1)], 1);
    let refused = json!({"message": "in use", "payload": [{"profile_name": "prod"}]});
    let delete = in_default_workspace(Expect::delete(format!("{TOPIC}/{BEES}")));
    world.expect(delete, 409, refused);
    let error = failure(&run(&world, "delete Beekeeping --force"), 1);
    assert!(
        error.contains("409") && !error.contains("deleted"),
        "{error}"
    );
    world.done();
}

#[test]
fn help_says_what_a_change_does_not_reach_and_offers_no_replace() {
    let world = world(0);
    let help = run(&world, "update --help").stdout_text().into_owned();
    let expected = "A profile stays on the revision of the topic that it has";
    assert!(help.contains(expected), "{help}");
    let help = run(&world, "--help").stdout_text().into_owned();
    for verb in [
        "list", "get", "create", "update", "delete", "export", "import",
    ] {
        assert!(help.contains(&format!("\n  {verb} ")), "{verb}: {help}");
    }
    assert!(!help.contains("\n  replace "), "{help}");
    world.done();
}
