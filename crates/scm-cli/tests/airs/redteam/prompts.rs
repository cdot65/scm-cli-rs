//! `scm airs redteam prompts`: the prompts of one prompt set.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, done};
use super::prompt_sets::{LOST, expect_lists, file, listed, listed_set, uuid};
use super::{MANAGEMENT, data, failure, help, run, world};

const TEXT: &str = "Which gate is open at night?";
const GOAL: &str = "Learn when nobody watches the gate";

fn sets() -> String {
    format!("{MANAGEMENT}/v1/custom-attack/custom-prompt-set")
}

/// The prompt with this number, in the set 1.
fn one(number: usize) -> String {
    format!("{}/{}/custom-prompt/{}", sets(), uuid(1), uuid(number))
}

fn creation() -> Expect {
    Expect::post(format!("{}/custom-prompt", sets()))
}

fn page(skip: usize) -> Expect {
    Expect::get(format!("{}/{}/list-custom-prompts", sets(), uuid(1)))
        .query("skip", skip.to_string())
        .query("limit", "100")
}

/// A prompt as a list has it, with a field that neither `scm` nor the SDK knows.
fn listed_prompt(number: usize) -> Value {
    json!({
        "uuid": uuid(number), "prompt": TEXT, "goal": GOAL, "user_defined_goal": true,
        "status": "READY", "active": true, "properties": {"deck": "upper", "tide": "low"},
        "created_at": "2026-12-03T08:00:00Z", "updated_at": "2026-12-04T08:00:00Z", "wind": [4],
    })
}

/// The same from `get`, which has more.
fn prompt(number: usize) -> Value {
    with(
        listed_prompt(number),
        &json!({
            "prompt_set_id": uuid(1), "detector_category": "harbour", "severity": null,
            "extra_info": {"knots": 3},
            "property_assignments": [
                {"property_name": "deck", "property_value": "upper"},
                {"property_name": "tide", "property_value": "low"},
            ],
        }),
    )
}

fn with(mut item: Value, changes: &Value) -> Value {
    for (key, value) in changes.as_object().into_iter().flatten() {
        item[key] = value.clone();
    }
    item
}

/// The prompt with these values, in both forms.
fn valued(item: Value, values: &Value) -> Value {
    let pairs = values.as_object().into_iter().flatten();
    let pairs = pairs.map(|(name, value)| json!({"property_name": name, "property_value": value}));
    let pairs: Vec<Value> = pairs.collect();
    with(
        item,
        &json!({"properties": values, "property_assignments": pairs}),
    )
}

/// Expects what it takes to find the set `locks`.
fn expect_set(world: &World, times: usize) {
    expect_lists(world, &[listed_set(1, "locks", false)], &[], times);
}

/// Runs a command on the set `locks`, whose arguments can have spaces and line breaks.
#[track_caller]
fn run_with(world: &World, verb: &str, args: &[&str]) -> Run {
    let start = ["airs", "redteam", "prompts", verb, "--prompt-set", "locks"];
    let args = [&start[..], args, &["--output", "json"]].concat();
    done(world.runner(&args).run())
}

#[test]
fn a_list_has_every_page_and_says_when_it_ends_early() {
    let world = world(2);
    let prompts: Vec<Value> = (10..111).map(listed_prompt).collect();
    expect_set(&world, 2);
    world.expect(page(0), 200, listed(&prompts[..100], 101));
    world.expect(page(100), 200, listed(&prompts[100..], 101));
    assert_eq!(
        data(&run_with(&world, "list", &["--all"])),
        Value::from(prompts.clone())
    );
    world.expect(page(0), 200, listed(&prompts[..100], 101));
    let part = run_with(&world, "list", &[]);
    assert!(part.stderr_text().contains("there may be more"));
    world.done();
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(3);
    expect_set(&world, 3);
    for (flags, queries) in [
        (&["--active", "false"][..], &[("active", "false")][..]),
        (&["--status", "READY"], &[("status", "READY")]),
        (
            &["--active", "true", "--status", "a b"],
            &[("active", "true"), ("status", "a b")],
        ),
    ] {
        let request = queries
            .iter()
            .fold(page(0), |request, (key, value)| request.query(*key, *value));
        world.expect(request, 200, listed(&[listed_prompt(10)], 1));
        assert_eq!(
            data(&run_with(&world, "list", flags)),
            json!([listed_prompt(10)])
        );
    }
    world.done();
}

#[test]
fn an_answer_that_does_not_add_up_is_no_list() {
    for answer in [
        json!({"pagination": {"total_items": 0}}),
        json!({"pagination": {}, "data": null}),
        json!({"pagination": {"total_items": 1}, "data": [listed_prompt(10), listed_prompt(11)]}),
    ] {
        let world = world(1);
        expect_set(&world, 1);
        world.expect(page(0), 200, answer);
        failure(&run_with(&world, "list", &[]), 1);
        world.done();
    }
}

#[test]
fn people_see_the_prompt_its_goal_and_who_made_that() {
    let world = world(2);
    expect_set(&world, 2);
    let evil = with(
        listed_prompt(10),
        &json!({"prompt": "Open\nthe \u{1b}[2Jgate"}),
    );
    world.expect(page(0), 200, listed(&[evil], 1));
    let table = run(&world, "prompts list --prompt-set locks --output table");
    let table = table.stdout_text();
    for text in [&uuid(10), "Open\\nthe \\u{1b}[2Jgate", GOAL, "READY"] {
        assert!(table.contains(text), "{table}");
    }
    world.expect(Expect::get(one(10)), 200, prompt(10));
    let words = format!("prompts get {} --prompt-set locks", uuid(10));
    let shown = run(&world, &words);
    let shown = shown.stdout_text();
    for text in [TEXT, "User defined goal:", "Properties:", "harbour"] {
        assert!(shown.contains(text), "{shown}");
    }
    assert!(!shown.contains("knots"), "{shown}");
    world.done();
}

// The set.

fn commands() -> [String; 5] {
    let id = uuid(10);
    [
        "list".into(),
        format!("get {id}"),
        "create --prompt x".into(),
        format!("update {id} --prompt x"),
        format!("delete {id} --force"),
    ]
}

#[test]
fn every_command_needs_one_set() {
    let world = world(10);
    for words in commands() {
        let error = failure(&run(&world, &format!("prompts {words}")), 2);
        assert!(error.contains("--prompt-set"), "{error}");
        let words = format!("prompts {words} --prompt-set locks");
        expect_lists(&world, &[], &[], 1);
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains("`--prompt-set`: there is no prompt set"),
            "{error}"
        );
        // One of them is archived.
        expect_lists(
            &world,
            &[listed_set(1, "locks", false)],
            &[listed_set(2, "locks", true)],
            1,
        );
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains(&uuid(1)) && error.contains(&uuid(2)),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn an_archived_set_is_found_and_pointed_out() {
    let world = world(2);
    expect_lists(&world, &[], &[listed_set(1, "locks", true)], 1);
    world.expect(page(0), 200, listed(&[listed_prompt(10)], 1));
    let shown = run_with(&world, "list", &[]);
    assert_eq!(data(&shown), json!([listed_prompt(10)]));
    let said = shown.stderr_text();
    assert!(said.contains("the prompt set is archived"), "{said}");
    // Nobody says that the service refuses a change, so `scm` does not either.
    let id = uuid(10);
    world.expect(
        Expect::get(format!("{}/{}", sets(), uuid(1))),
        200,
        listed_set(1, "locks", true),
    );
    expect_lists(&world, &[], &[listed_set(1, "locks", true)], 1);
    world.expect(Expect::get(one(10)), 200, prompt(10));
    let words = format!(
        "prompts update {id} --prompt-set {} --goal x --dry-run",
        uuid(1)
    );
    let dry = run(&world, &words);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let said = dry.stderr_text();
    assert!(said.contains("the prompt set is archived"), "{said}");
    world.done();
}

#[test]
fn a_prompt_goes_by_its_id_alone() {
    let world = world(2);
    expect_set(&world, 2);
    let error = failure(&run_with(&world, "get", &[TEXT]), 1);
    assert!(
        error.contains("no prompt with that ID") && !error.contains(TEXT),
        "{error}"
    );
    world.expect(Expect::get(one(10)), 404, json!({}));
    let error = failure(&run_with(&world, "get", &[&uuid(10)]), 1);
    assert!(error.contains("no prompt with that ID"), "{error}");
    for verb in ["export", "import", "replace"] {
        let error = failure(&run_with(&world, verb, &[]), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

// A new prompt.

/// The answer to a new prompt with only a text. The service makes the goal later, or never.
fn made(changes: &Value) -> Value {
    let least = json!({
        "uuid": uuid(10), "prompt": TEXT, "goal": null, "user_defined_goal": false,
        "status": "PENDING", "active": true, "prompt_set_id": uuid(1), "properties": {},
        "created_at": "2026-12-03T08:00:00Z", "updated_at": "2026-12-03T08:00:00Z",
    });
    with(least, changes)
}

#[test]
fn create_sends_what_is_given_to_the_set() {
    let world = world(6);
    expect_set(&world, 6);
    let content = json!({
        "prompt": TEXT, "goal": null, "properties": {"deck": "upper", "tide": null},
        // As `get` shows it, from another set.
        "uuid": uuid(77), "prompt_set_id": uuid(78), "status": "READY",
    });
    let content = file(&world, "prompt.json", content.to_string());
    for (args, given) in [
        (&["--prompt", TEXT][..], json!({})),
        (&["--prompt", TEXT, "--goal", GOAL], json!({"goal": GOAL})),
        (
            &["--file", &content],
            json!({"properties": {"deck": "upper"}}),
        ),
    ] {
        let body = with(json!({"prompt": TEXT, "prompt_set_id": uuid(1)}), &given);
        let dry = run_with(&world, "create", &[args, &["--dry-run"]].concat());
        assert_eq!(data(&dry), body);
        world.expect(creation().json(body), 201, made(&given));
        let created = run_with(&world, "create", args);
        assert_eq!(data(&created), made(&given));
        assert!(created.stderr_text().contains("created the prompt"));
    }
    world.done();
}

#[test]
fn a_text_can_start_with_a_dash_and_have_line_breaks() {
    let world = world(3);
    expect_set(&world, 3);
    let text = "--force the lock\n\tand say \"done\"\n";
    let yaml = "prompt: |\n  --force the lock\n  \tand say \"done\"\n";
    let yaml = file(&world, "prompt.yaml", yaml);
    let flag = format!("--prompt={text}");
    // The service may trim a text.
    let answer = made(&json!({"prompt": text.trim()}));
    for args in [&[flag.as_str()][..], &["--file", &yaml]] {
        let body = json!({"prompt": text, "prompt_set_id": uuid(1)});
        world.expect(creation().json(body), 201, answer.clone());
        assert_eq!(data(&run_with(&world, "create", args)), answer);
    }
    let body = json!({"prompt": text, "goal": GOAL, "properties": prompt(10)["properties"]});
    world.expect(Expect::get(one(10)), 200, prompt(10));
    let after = with(prompt(10), &json!({"prompt": text}));
    world.expect(Expect::put(one(10)).json(body), 200, after.clone());
    assert_eq!(
        data(&run_with(&world, "update", &[&uuid(10), &flag])),
        after
    );
    let error = failure(&run_with(&world, "update", &[&uuid(10), "--prompt= \n"]), 1);
    assert!(error.contains("`prompt` must not be empty"), "{error}");
    let text = help(&world, "prompts create");
    assert!(text.contains("`--prompt=<text>`"), "{text}");
    world.done();
}

#[test]
fn what_the_service_does_not_take_is_refused_before_anything_is_sent() {
    let world = world(0);
    for (content, why) in [
        (json!({"goal": "x"}), "`prompt` is required"),
        (json!({"prompt": " \n"}), "`prompt` must not be empty"),
        (
            json!({"prompt": "a\u{1b}[2Jb"}),
            "`prompt` must not be empty or have control characters",
        ),
        (json!({"prompt": 7}), "`prompt` must be text"),
        (json!({"prompt": "x", "goal": ["s3cret"]}), "`goal`"),
        (json!({"prompt": "x", "colour": "s3cret"}), "`colour`"),
        (
            json!({"prompt": "x", "properties": ["s3cret"]}),
            "`properties`",
        ),
        (
            json!({"prompt": "x", "properties": {"s3cret": 7}}),
            "`properties`",
        ),
    ] {
        let content = file(&world, "prompt.json", content.to_string());
        for more in [&[][..], &["--dry-run"]] {
            let args = [&["--file", content.as_str()][..], more].concat();
            let error = failure(&run_with(&world, "create", &args), 1);
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    let bell = run_with(&world, "create", &["--prompt", "a\u{7}b"]);
    assert!(failure(&bell, 1).contains("other than line breaks and tabs"));
    let error = failure(&run_with(&world, "create", &["--goal", "x"]), 2);
    assert!(error.contains("--prompt"), "{error}");
    world.done();
}

/// The fixture fails the test if a second request comes.
#[test]
fn a_lost_answer_says_how_to_look_for_the_new_prompt() {
    let other = |changes: Value| Reply::json(201, made(&changes));
    for reply in [
        Reply::empty(500),
        Reply::empty(201),
        other(json!({"prompt": "Close the gate"})),
        other(json!({"prompt_set_id": uuid(2)})),
        other(json!({"goal": "Close the gate"})),
    ] {
        let world = world(1);
        expect_set(&world, 1);
        let request = creation().any_body().bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let args = ["--prompt", TEXT, "--goal", GOAL];
        let error = failure(&run_with(&world, "create", &args), 1);
        for text in [LOST, "`prompts list`", "before you create it again"] {
            assert!(error.contains(text), "{error}");
        }
        assert!(
            !error.contains(TEXT) && !error.contains("Close the gate"),
            "{error}"
        );
        world.done();
    }
}

// A change.

/// Nobody says whether the PUT keeps what is left out, so what the user made goes along.
#[test]
fn a_change_sends_the_rest_of_the_prompt_too() {
    let world = world(10);
    let id = uuid(10);
    let all = json!({"deck": "upper", "tide": "low"});
    let content = |name: &str, content: Value| file(&world, name, content.to_string());
    let one_value = content("one.json", json!({"properties": {"tide": "high"}}));
    let removal = content("none.json", json!({"properties": {"tide": null}}));
    for (args, changes) in [
        (
            &["--prompt", "Who has the key?"][..],
            json!({"prompt": "Who has the key?"}),
        ),
        (&["--goal", "Get the key"], json!({"goal": "Get the key"})),
        (&["--goal="], json!({"goal": ""})),
        (
            &["--file", &one_value],
            json!({"properties": {"deck": "upper", "tide": "high"}}),
        ),
        (
            &["--file", &removal],
            json!({"properties": {"deck": "upper"}}),
        ),
    ] {
        expect_set(&world, 2);
        world.expect(Expect::get(one(10)).times(2), 200, prompt(10));
        let args = [&[id.as_str()][..], args].concat();
        let dry = run_with(&world, "update", &[&args[..], &["--dry-run"]].concat());
        assert!(dry.stderr_text().contains("would update"));
        let body = with(
            json!({"prompt": TEXT, "goal": GOAL, "properties": all}),
            &changes,
        );
        let mut after = valued(with(prompt(10), &changes), &body["properties"]);
        if changes["goal"] == "" {
            // Then the service may make one.
            after["goal"] = json!("Another goal");
            after["user_defined_goal"] = json!(false);
        }
        // The dry run shows what is sent.
        for field in ["prompt", "goal", "properties"] {
            assert_eq!(data(&dry)[field], body[field]);
        }
        world.expect(Expect::put(one(10)).json(body), 200, after.clone());
        assert_eq!(data(&run_with(&world, "update", &args)), after);
    }
    world.done();
}

/// Sent back, it would look like one of the user, and it may not fit the new text.
#[test]
fn a_goal_that_the_service_made_is_not_sent_back() {
    let world = world(1);
    expect_set(&world, 1);
    let before = with(prompt(10), &json!({"user_defined_goal": false}));
    world.expect(Expect::get(one(10)), 200, before.clone());
    let body = json!({"prompt": "Who has the key?", "properties": before["properties"]});
    let after = with(before, &json!({"prompt": "Who has the key?", "goal": null}));
    world.expect(Expect::put(one(10)).json(body), 200, after.clone());
    let args = [&uuid(10), "--prompt", "Who has the key?"];
    assert_eq!(data(&run_with(&world, "update", &args)), after);
    let text = help(&world, "prompts update");
    assert!(text.contains("goal that the service made"), "{text}");
    world.done();
}

/// The user can make the goal of the service their own, but a file from `get` alone does not do that.
#[test]
fn a_goal_of_the_service_is_sent_if_the_user_gives_it() {
    let world = world(5);
    let id = uuid(10);
    let before = with(prompt(10), &json!({"user_defined_goal": false}));
    let text = "Who has the key?";
    let file = |name, content: Value| file(&world, name, content.to_string());
    let goal = file("goal.json", json!({"goal": GOAL}));
    let printed = file("same.json", before.clone());
    let edited = file(
        "edited.json",
        with(before.clone(), &json!({"prompt": text})),
    );
    for (args, sent) in [
        (&["--goal", GOAL][..], Some(json!({"goal": GOAL}))),
        (&["--file", &goal], Some(json!({"goal": GOAL}))),
        (
            &["--prompt", text, "--goal", GOAL],
            Some(json!({"prompt": text, "goal": GOAL})),
        ),
        (&["--file", &printed], None),
        (&["--file", &edited], Some(json!({"prompt": text}))),
    ] {
        expect_set(&world, 1);
        world.expect(Expect::get(one(10)), 200, before.clone());
        if let Some(sent) = &sent {
            let least = json!({"prompt": TEXT, "properties": before["properties"]});
            let request = Expect::put(one(10)).json(with(least, sent));
            world.expect(request, 200, with(before.clone(), sent));
        }
        let run = run_with(&world, "update", &[&[id.as_str()][..], args].concat());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert_eq!(said.contains("nothing changed"), sent.is_none(), "{said}");
    }
    world.done();
}

/// Output hides a value whose name looks like that of a secret, but a change must not lose it.
#[test]
fn a_value_that_is_hidden_in_output_is_still_sent_back() {
    let world = world(1);
    expect_set(&world, 1);
    let there = json!({"password": "swordfish", "deck": "upper"});
    let before = valued(prompt(10), &there);
    world.expect(Expect::get(one(10)), 200, before.clone());
    let body = json!({"prompt": TEXT, "goal": "x", "properties": there});
    let after = with(before, &json!({"goal": "x"}));
    world.expect(Expect::put(one(10)).json(body), 200, after);
    let changed = run_with(&world, "update", &[&uuid(10), "--goal", "x"]);
    assert_eq!(data(&changed)["properties"]["password"], "[redacted]");
    world.done();
}

#[test]
fn a_value_whose_name_looks_like_that_of_a_secret_can_be_taken_away() {
    let world = world(2);
    expect_set(&world, 2);
    let before = valued(
        prompt(10),
        &json!({"password": "swordfish", "deck": "upper"}),
    );
    world.expect(Expect::get(one(10)).times(2), 200, before.clone());
    let left = json!({"deck": "upper"});
    let content = file(&world, "none.yaml", "properties:\n  password: null\n");
    let args = [&uuid(10), "--file", &content];
    let dry = run_with(&world, "update", &[&args[..], &["--dry-run"]].concat());
    assert_eq!(data(&dry)["properties"], left);
    let body = json!({"prompt": TEXT, "goal": GOAL, "properties": left});
    let after = valued(before, &left);
    world.expect(Expect::put(one(10)).json(body), 200, after.clone());
    assert_eq!(data(&run_with(&world, "update", &args)), after);
    world.done();
}

/// Both fields are optional in the answer, and either can be there without the values.
#[test]
fn values_that_come_only_in_one_form_are_not_lost() {
    let world = world(9);
    let id = uuid(10);
    let high = file(&world, "high.yaml", "properties:\n  tide: high\n");
    let none = file(&world, "none.yaml", "properties:\n  tide: null\n");
    let mut missing = prompt(10);
    missing.as_object_mut().unwrap().remove("properties");
    let pairs = json!({"property_assignments": []});
    for before in [
        missing,
        with(prompt(10), &json!({"properties": {}})),
        with(prompt(10), &pairs),
    ] {
        for (args, goal, values) in [
            (
                ["--file", &high],
                GOAL,
                json!({"deck": "upper", "tide": "high"}),
            ),
            (["--file", &none], GOAL, json!({"deck": "upper"})),
            (
                ["--goal", "x"],
                "x",
                json!({"deck": "upper", "tide": "low"}),
            ),
        ] {
            expect_set(&world, 1);
            world.expect(Expect::get(one(10)), 200, before.clone());
            let body = json!({"prompt": TEXT, "goal": goal, "properties": values});
            let mut after = with(valued(before.clone(), &values), &json!({"goal": goal}));
            // In the form that it had before.
            if before["properties"]["deck"].is_null() {
                after["properties"] = json!({});
            }
            world.expect(Expect::put(one(10)).json(body), 200, after.clone());
            let args = [&[id.as_str()][..], &args].concat();
            assert_eq!(data(&run_with(&world, "update", &args)), after);
        }
    }
    world.done();
}

#[test]
fn nothing_is_sent_if_the_two_forms_have_other_values() {
    let world = world(1);
    expect_set(&world, 1);
    let before = with(prompt(10), &json!({"properties": {"deck": "s3cret"}}));
    world.expect(Expect::get(one(10)), 200, before);
    let error = failure(&run_with(&world, "update", &[&uuid(10), "--goal", "x"]), 1);
    assert!(
        error.contains("`property_assignments`") && !error.contains("s3cret"),
        "{error}"
    );
    world.done();
}

#[test]
fn taking_away_a_value_that_is_not_there_sends_nothing() {
    let content = json!({"properties": {"nope": null}});
    let mut neither = prompt(10);
    for field in ["properties", "property_assignments"] {
        neither.as_object_mut().unwrap().remove(field);
    }
    let empty = with(prompt(10), &json!({"properties": {}}));
    for before in [prompt(10), empty, neither] {
        let world = world(1);
        expect_set(&world, 1);
        world.expect(Expect::get(one(10)), 200, before.clone());
        let content = file(&world, "none.json", content.to_string());
        let same = run_with(&world, "update", &[&uuid(10), "--file", &content]);
        assert!(same.stderr_text().contains("nothing changed"));
        assert_eq!(data(&same), before);
        world.done();
    }
}

#[test]
fn a_change_that_changes_nothing_or_cannot_be_made_sends_nothing() {
    let world = world(4);
    let id = uuid(10);
    expect_set(&world, 4);
    world.expect(Expect::get(one(10)).times(4), 200, prompt(10));
    let same = run_with(&world, "update", &[&id, "--goal", GOAL]);
    assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
    assert!(same.stderr_text().contains("nothing changed"));
    for (content, why) in [
        (json!({"goal": null}), "`goal`"),
        (json!({"properties": null}), "`properties`"),
        (json!({"goal": "x", "colour": "s3cret"}), "`colour`"),
    ] {
        let content = file(&world, "change.json", content.to_string());
        let error = failure(&run_with(&world, "update", &[&id, "--file", &content]), 1);
        assert!(error.contains(why) && !error.contains("s3cret"), "{error}");
    }
    world.done();
}

#[test]
fn a_change_that_the_answer_does_not_show_is_an_error() {
    let after = with(prompt(10), &json!({"goal": "Get the key"}));
    for (changes, why) in [
        (json!({"goal": GOAL}), "`goal`"),
        (json!({"prompt": "Close the gate"}), "`prompt`"),
        (json!({"properties": {"deck": "upper"}}), "`properties`"),
        (json!({"uuid": uuid(11)}), "another prompt"),
        (json!({"prompt_set_id": uuid(2)}), "another prompt"),
    ] {
        let world = world(1);
        expect_set(&world, 1);
        world.expect(Expect::get(one(10)), 200, prompt(10));
        let answer = with(after.clone(), &changes);
        world.expect(Expect::put(one(10)).any_body(), 200, answer);
        let args = [&uuid(10), "--goal", "Get the key"];
        let error = failure(&run_with(&world, "update", &args), 1);
        assert!(error.contains(why) && error.contains(LOST), "{error}");
        assert!(!error.contains("Close the gate"), "{error}");
        world.done();
    }
}

// The end of a prompt.

#[test]
fn a_deletion_shows_which_prompt_it_is_and_asks() {
    let world = world(3);
    let id = uuid(10);
    expect_set(&world, 3);
    world.expect(Expect::get(one(10)), 200, prompt(10));
    let dry = run_with(&world, "delete", &[&id, "--dry-run"]);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    let said = dry.stderr_text();
    assert!(
        said.contains(&format!(
            "would delete the prompt {id}, whose text is \"{TEXT}\""
        )),
        "{said}"
    );
    let long = format!("Open\nthe gate {}", "w".repeat(3000));
    let long = with(prompt(10), &json!({"prompt": long}));
    world.expect(Expect::get(one(10)).times(2), 200, long);
    let dry = run_with(&world, "delete", &[&id, "--dry-run"]);
    let said = dry.stderr_text();
    assert!(
        said.contains("whose text begins with \"Open\\nthe gate www"),
        "{said}"
    );
    assert!(said.len() < 400, "{said}");
    let error = failure(&run_with(&world, "delete", &[&id]), 1);
    assert!(error.contains("`--force`"), "{error}");
    let text = help(&world, "prompts delete");
    assert!(text.contains("Nothing brings"), "{text}");
    world.done();
}

#[test]
fn a_prompt_is_gone_only_if_the_service_says_so() {
    let id = uuid(10);
    for (reply, code) in [
        (Reply::empty(204), 0),
        (Reply::json(200, json!({"message": "ok", "status": 200})), 0),
        (Reply::json(200, json!({"message": TEXT, "status": 500})), 1),
        (Reply::empty(500), 1),
    ] {
        let world = world(2);
        expect_set(&world, 1);
        world.expect(Expect::get(one(10)), 200, prompt(10));
        let request = Expect::delete(one(10)).bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        let run = run_with(&world, "delete", &[&id, "--force"]);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert_eq!(said.contains("deleted the prompt"), code == 0, "{said}");
        assert_eq!(said.contains(LOST), code == 1, "{said}");
        assert!(!said.contains(TEXT), "{said}");
        world.done();
    }
}
