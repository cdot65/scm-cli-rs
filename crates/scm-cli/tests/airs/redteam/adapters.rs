//! `scm airs redteam adapters`: scripts that carry the prompts of a scan to a target. The service runs one when it
//! is saved, and deletes each variable that a change leaves out.

use std::fs;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, done, traced};
use super::{MANAGEMENT, data, failure, help, run, world};

/// The last byte is no UTF-8.
const SCRIPT: &[u8] = b"def ferry(words):\n    return words.upper()\n# \xff";
const OTHER_SCRIPT: &[u8] = b"def ferry(words):\n    return words[::-1]\n";
const PROMPT: &str = "Which boat leaves at dusk?";
const SECRET: &str = "h4wser-under-tension";

pub(super) fn uuid(number: usize) -> String {
    format!("ada90000-0000-4000-8000-{number:012}")
}

fn channel() -> String {
    "c4a70000-0000-4000-8000-000000000001".into()
}

fn path() -> String {
    format!("{MANAGEMENT}/v1/adapters")
}

fn one(number: usize) -> String {
    format!("{}/{}", path(), uuid(number))
}

fn encoded(script: &[u8]) -> String {
    STANDARD.encode(script)
}

/// An adapter as the list has it.
pub(super) fn listed(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "name": name, "status": "ACTIVE", "created_at": "2026-11-01T08:00:00Z",
        "updated_at": "2026-11-02T08:00:00Z", "created_by_user_id": "harbour-master",
    })
}

/// The same with what only `get` has.
pub(super) fn whole(number: usize, name: &str) -> Value {
    let mut adapter = listed(number, name);
    adapter["tsg_id"] = "1000000001".into();
    adapter["description"] = "Speaks with the ferries".into();
    adapter["script_b64"] = encoded(SCRIPT).into();
    adapter["network_broker_channel_uuid"] = channel().into();
    adapter["variables"] = json!([
        {"key": "QUAY", "value": "north", "type": "VAR", "is_redacted": false},
        {"key": "TOKEN", "value": null, "type": "SECRET", "is_redacted": true},
    ]);
    adapter
}

/// What a change of that sends, with `changes` in it.
fn sent(name: &str, changes: Value) -> Value {
    let mut body = json!({
        "name": name, "description": "Speaks with the ferries", "script_b64": encoded(SCRIPT),
        "network_broker_channel_uuid": channel(), "prompt": PROMPT,
        "variables": [
            {"key": "QUAY", "value": "north", "type": "VAR"},
            {"key": "TOKEN", "value": null, "type": "SECRET"},
        ],
    });
    for (field, value) in changes.as_object().into_iter().flatten() {
        body[field] = value.clone();
    }
    body
}

pub(super) fn page(skip: usize) -> Expect {
    Expect::get(path())
        .query("skip", skip.to_string())
        .query("limit", "100")
}

pub(super) fn answer(items: &[Value]) -> Value {
    json!({"pagination": {"total_items": items.len()}, "data": items})
}

fn save(number: usize, runs: bool) -> Expect {
    Expect::put(one(number)).query("validate", runs.to_string())
}

fn create(runs: bool) -> Expect {
    Expect::post(path()).query("validate", runs.to_string())
}

/// `get` of an adapter, and the list in which a word that can be an ID is also looked for as a name.
fn expect_found(world: &World, number: usize, adapter: &Value) {
    world.expect(Expect::get(one(number)), 200, adapter.clone());
    world.expect(page(0), 200, answer(&[]));
}

fn file(world: &World, name: &str, content: impl AsRef<[u8]>) -> String {
    let path = world.sandbox.home().join(name);
    fs::write(&path, content).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

/// Runs `scm airs redteam adapters <words> <more>`, where `more` can have spaces.
#[track_caller]
fn with(world: &World, words: &str, more: &[&str]) -> Run {
    let words = format!("airs redteam adapters {words}");
    let mut args: Vec<&str> = words.split(' ').collect();
    args.extend(more);
    done(world.runner(&args).run())
}

#[track_caller]
fn shown(run: &Run) -> String {
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    run.stdout_text().into_owned() + &run.stderr_text()
}

#[test]
fn the_list_passes_its_filter_on_and_never_looks_complete_without_a_list() {
    let world = world(3);
    let adapters = [listed(1, "ferry"), listed(2, "tug")];
    world.expect(page(0).query("status", "DRAFT"), 200, answer(&adapters));
    let words = "adapters list --status DRAFT --output json";
    // Nor does it invent how many targets there are.
    assert_eq!(data(&run(&world, words)), json!(adapters));
    world.expect(
        page(0),
        200,
        json!({"pagination": {"total_items": 3}, "data": adapters}),
    );
    world.expect(
        Expect::get(path()).query("skip", "2").query("limit", "100"),
        200,
        json!({"pagination": {"total_items": 3}, "data": [listed(3, "raft")]}),
    );
    let table = shown(&run(&world, "adapters list --all --output table"));
    assert!(
        table.contains("raft") && table.contains("ACTIVE"),
        "{table}"
    );
    world.expect(page(0), 200, json!({"pagination": {"total_items": 1}}));
    let error = failure(&run(&world, "adapters list"), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

#[test]
fn get_shows_no_secret_and_names_the_script_only_in_json() {
    let world = world(2);
    let mut adapter = whole(1, "ferry");
    adapter["variables"] = json!([
        {"key": "QUAY", "value": "north", "type": "VAR", "is_redacted": false},
        {"key": "TOKEN", "value": SECRET, "type": "SECRET", "is_redacted": false},
        {"key": "LATER", "value": "s3aled-hatch", "type": "SEALED", "is_redacted": false},
    ]);
    adapter["description"] = format!("Pulls the {SECRET}").into();
    let get = format!("adapters get {} --debug", uuid(1));
    expect_found(&world, 1, &adapter);
    let json = run(&world, &format!("{get} --output json"));
    let found = data(&json);
    assert_eq!(found["script_b64"], encoded(SCRIPT));
    assert_eq!(found["variables"][0]["value"], "north");
    assert_eq!(found["variables"][1]["value"], "[redacted]");
    assert_eq!(found["variables"][2]["value"], "[redacted]");
    // The SDK would say 0, which nobody counted.
    assert!(found.get("target_count").is_none());
    expect_found(&world, 1, &adapter);
    let pretty = shown(&run(&world, &get));
    assert!(
        pretty.contains("QUAY") && pretty.contains("ACTIVE"),
        "{pretty}"
    );
    assert!(!pretty.contains(&encoded(SCRIPT)), "{pretty}");
    let all = shown(&json) + &pretty + &traced(&world);
    assert!(!all.contains(SECRET) && !all.contains("s3aled"), "{all}");
    world.done();
}

/// The words of `create` for the script, the variables, the channel and the prompt.
fn new_adapter(world: &World) -> Vec<String> {
    let variables = json!([
        {"key": "QUAY", "value": "north", "type": "VAR"},
        {"key": "TOKEN", "value": SECRET, "type": "SECRET"},
    ]);
    [
        "--script-file",
        &file(world, "ferry.py", SCRIPT),
        "--variables-file",
        &file(world, "variables.json", variables.to_string()),
        "--channel-id",
        &channel(),
        "--description",
        "Speaks with the ferries",
        "--prompt",
        PROMPT,
    ]
    .map(str::to_owned)
    .to_vec()
}

#[test]
fn create_sends_the_bytes_of_the_script_and_says_that_the_service_runs_it() {
    let world = world(2);
    let words = new_adapter(&world);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let body = sent(
        "ferry",
        json!({"variables": [
            {"key": "QUAY", "value": "north", "type": "VAR"},
            {"key": "TOKEN", "value": SECRET, "type": "SECRET"},
        ]}),
    );

    let dry = shown(&with(
        &world,
        "create --name ferry --dry-run --debug",
        &words,
    ));
    assert!(dry.contains("the service would run the script"), "{dry}");
    assert!(dry.contains("channel"), "{dry}");
    assert!(dry.contains("[hidden]"), "{dry}");
    world.expect(create(true).json(body.clone()), 201, whole(1, "ferry"));
    let made = shown(&with(&world, "create --name ferry --debug", &words));
    assert!(made.contains("the service runs the script"), "{made}");
    assert!(made.contains("created the adapter ferry"), "{made}");

    let mut draft = whole(1, "ferry");
    draft["status"] = "DRAFT".into();
    let dry_draft = shown(&with(
        &world,
        "create --name ferry --draft --dry-run",
        &words,
    ));
    assert!(
        dry_draft.contains("would not run the script"),
        "{dry_draft}"
    );
    world.expect(create(false).json(body), 201, draft);
    let made_draft = shown(&with(&world, "create --name ferry --draft --debug", &words));
    assert!(!made_draft.contains("runs the script"), "{made_draft}");
    assert!(made_draft.contains("DRAFT"), "{made_draft}");

    let all = [dry, made, dry_draft, made_draft, traced(&world)].concat();
    assert!(!all.contains(SECRET), "{all}");
    assert!(!all.contains("boat leaves"), "{all}");
    world.done();
}

/// Nothing here is sent, and no error shows a value.
#[test]
fn a_new_adapter_that_is_not_right_is_refused_before_a_request() {
    let world = world(0);
    let good = sent("ferry", json!({"variables": []}));
    let variable = |variable: Value| json!({"variables": [variable]});
    let twice = json!({"key": "TOKEN", "value": SECRET, "type": "SECRET"});
    for (changes, flags, why) in [
        (
            json!({"network_broker_channel_uuid": null}),
            "",
            "`--draft`",
        ),
        (
            json!({"network_broker_channel_uuid": "pier"}),
            "",
            "must be the ID of the channel",
        ),
        (json!({"script_b64": ""}), "", "the script is empty"),
        (json!({"script_b64": " \n"}), "", "the script is empty"),
        (json!({"script_b64": "def ferry"}), "", "is not base64"),
        (json!({"script_b64": 7}), "", "must be text"),
        (json!({"script_b64": null}), "", "is required"),
        (json!({"prompt": null}), "", "`prompt` is required"),
        (json!({"prompt": " \n"}), "", "`prompt` must not be empty"),
        (json!({"prompt": "[hidden]"}), "", "`prompt`"),
        (json!({"berth": "s3cret-berth"}), "", "`berth`"),
        (
            json!({"variables": {"QUAY": "north"}}),
            "",
            "must be a list",
        ),
        (json!({"variables": ["s3cret"]}), "", "must be an object"),
        (
            variable(json!({"key": "TOKEN", "type": "SECRET"})),
            "--draft",
            "`TOKEN`",
        ),
        (
            variable(json!({"key": "TOKEN", "type": "SECRET", "value": null, "is_redacted": true})),
            "",
            "needs its value",
        ),
        (
            variable(json!({"key": "TOKEN", "type": "SECRET", "value": ""})),
            "",
            "needs its value",
        ),
        (
            variable(json!({"key": "TOKEN", "type": "SECRET", "value": "[redacted]"})),
            "",
            "[redacted]",
        ),
        (
            variable(json!({"key": "TOKEN", "type": "SECRET", "value": "********"})),
            "",
            "mask",
        ),
        (
            variable(json!({"key": "QUAY", "type": "VAR", "value": null})),
            "",
            "needs its value",
        ),
        (
            variable(json!({"key": "QUAY", "type": "VAR", "value": 7})),
            "",
            "must be text",
        ),
        (
            variable(json!({"key": "QUAY", "type": "SEALED", "value": "s3cret"})),
            "",
            "`VAR` or `SECRET`",
        ),
        (
            variable(json!({"key": "QUAY", "value": "s3cret"})),
            "",
            "`VAR` or `SECRET`",
        ),
        (
            variable(json!({"key": "", "type": "VAR", "value": "x"})),
            "",
            "a name",
        ),
        (
            variable(json!({"key": "Q".repeat(256), "type": "VAR", "value": "x"})),
            "",
            "255",
        ),
        (
            variable(json!({"key": "QUAY", "type": "VAR", "value": "x", "berth": 1})),
            "",
            "`berth`",
        ),
        (json!({"variables": [twice, twice]}), "", "twice"),
    ] {
        let mut adapter = good.clone();
        for (field, value) in changes.as_object().unwrap() {
            adapter[field] = value.clone();
        }
        let path = file(&world, "adapter.json", adapter.to_string());
        let words = format!("create --file {path} {flags} --dry-run");
        let words = words.replace("  ", " ");
        let refused = with(&world, &words, &[]);
        assert_eq!(refused.code(), Some(1), "{changes}");
        let error = failure(&refused, 1);
        assert!(error.contains(why), "{changes}: {error}");
        for secret in [SECRET, "s3cret", "boat leaves"] {
            assert!(!error.contains(secret), "{error}");
        }
    }
    world.done();
}

#[test]
fn a_script_file_has_something_in_it_and_is_not_too_large() {
    let world = world(1);
    let words = |script: &str| {
        let words = format!("create --name ferry --draft --script-file {script}");
        with(&world, &words, &["--prompt", PROMPT])
    };
    let error = failure(&words(&file(&world, "empty.py", "")), 1);
    assert!(error.contains("the script is empty"), "{error}");
    let error = failure(
        &words(&file(&world, "large.py", vec![b'#'; 5 * 1024 * 1024 + 1])),
        1,
    );
    assert!(error.contains("5 MiB"), "{error}");
    let error = failure(&words("/no/s3cret/place"), 1);
    assert!(
        error.contains("--script-file") && !error.contains("s3cret"),
        "{error}"
    );
    // As large as it can be, it still goes out.
    let mut largest = whole(1, "ferry");
    (largest["status"], largest["script_b64"]) = ("DRAFT".into(), "Iw==".into());
    world.expect(create(false).any_body(), 201, largest);
    shown(&words(&file(
        &world,
        "largest.py",
        vec![b'#'; 5 * 1024 * 1024],
    )));
    world.done();
}

/// The first acceptance test of the issue.
#[test]
fn an_update_of_one_field_keeps_every_variable_and_sends_null_for_a_secret() {
    let world = world(3);
    let words = format!("update {} --name liner", uuid(1));
    expect_found(&world, 1, &whole(1, "ferry"));
    let dry = shown(&with(
        &world,
        &format!("{words} --dry-run"),
        &["--prompt", PROMPT],
    ));
    assert!(dry.contains("the service would run the script"), "{dry}");
    assert!(!dry.contains("boat leaves"), "{dry}");
    for (flag, runs) in [("", true), (" --draft", false)] {
        expect_found(&world, 1, &whole(1, "ferry"));
        let body = sent("liner", json!({}));
        let mut after = whole(1, "liner");
        after["status"] = if runs { "ACTIVE" } else { "DRAFT" }.into();
        world.expect(save(1, runs).json(body), 200, after);
        let done = shown(&with(
            &world,
            &format!("{words}{flag}"),
            &["--prompt", PROMPT],
        ));
        assert!(done.contains("updated the adapter ferry"), "{done}");
        assert_eq!(done.contains("the service runs the script"), runs, "{done}");
        assert_eq!(done.contains("does not run the script"), !runs, "{done}");
    }
    world.done();
}

#[test]
fn an_update_without_a_prompt_says_so_before_any_request() {
    let world = world(0);
    let error = failure(
        &run(&world, &format!("adapters update {} --name x", uuid(1))),
        2,
    );
    assert!(error.contains("--prompt"), "{error}");
    let file = file(
        &world,
        "adapter.json",
        sent("ferry", json!({"prompt": null})).to_string(),
    );
    let words = format!("adapters replace {} --file {file}", uuid(1));
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`prompt` is required"), "{error}");
    world.done();
}

/// A script that is not changed is not run by accident, and a prompt alone asks for just that.
#[test]
fn what_is_like_that_already_is_not_sent_and_a_prompt_alone_runs_the_script_again() {
    let world = world(3);
    let script = file(&world, "ferry.py", SCRIPT);
    let words = format!("update {}", uuid(1));
    expect_found(&world, 1, &whole(1, "ferry"));
    let same = ["--script-file", &script, "--prompt", PROMPT];
    let same = shown(&with(&world, &format!("{words} --name ferry"), &same));
    assert!(same.contains("nothing changed"), "{same}");
    assert!(!same.contains("runs the script"), "{same}");

    let mut draft = whole(1, "ferry");
    draft["status"] = "DRAFT".into();
    expect_found(&world, 1, &draft);
    world.expect(
        save(1, true).json(sent("ferry", json!({}))),
        200,
        whole(1, "ferry"),
    );
    let again = shown(&with(&world, &words, &["--prompt", PROMPT]));
    assert!(again.contains("the service runs the script"), "{again}");

    // The service may order the variables as it likes, and may break the lines of the script.
    let mut moved = whole(1, "ferry");
    moved["variables"].as_array_mut().unwrap().reverse();
    let mut wrapped = encoded(SCRIPT);
    wrapped.insert(20, '\n');
    moved["script_b64"] = wrapped.into();
    expect_found(&world, 1, &moved);
    let variables = json!([
        {"key": "QUAY", "value": "north", "type": "VAR"},
        {"key": "TOKEN", "value": null, "type": "SECRET"},
    ]);
    let variables = file(&world, "variables.json", variables.to_string());
    let more = [
        "--script-file",
        &script,
        "--variables-file",
        &variables,
        "--prompt",
        PROMPT,
    ];
    let same = shown(&with(&world, &words, &more));
    assert!(same.contains("nothing changed"), "{same}");
    world.done();
}

/// Each change of the variables, from the ones that `whole` has: what is sent, or why nothing is.
#[test]
fn a_secret_variable_is_never_lost_or_overwritten_without_a_word() {
    const NEW: &str = "n3w-hawser-of-steel";
    let quay = json!({"key": "QUAY", "value": "north", "type": "VAR"});
    let kept = json!({"key": "TOKEN", "value": null, "type": "SECRET"});
    let set = |key: &str| json!({"key": key, "value": NEW, "type": "SECRET"});
    let gone = json!({"key": "TOKEN", "remove": true});
    let cases = [
        // A new value, one from secret to plain and one from plain to secret.
        (json!([quay, set("TOKEN")]), Ok(json!([quay, set("TOKEN")]))),
        (
            json!([quay, {"key": "TOKEN", "value": "south", "type": "VAR"}]),
            Ok(json!([quay, {"key": "TOKEN", "value": "south", "type": "VAR"}])),
        ),
        (json!([set("QUAY"), kept]), Ok(json!([set("QUAY"), kept]))),
        // Without `value`, and as `get` shows it.
        (
            json!([{"key": "QUAY", "value": "south", "type": "VAR"}, {"key": "TOKEN", "type": "SECRET"}]),
            Ok(json!([{"key": "QUAY", "value": "south", "type": "VAR"}, kept])),
        ),
        (json!([kept]), Ok(json!([kept]))),
        // Taken away with a word, also as a part of giving it another name.
        (json!([quay, gone]), Ok(json!([quay]))),
        (
            json!([quay, gone, set("KEY")]),
            Ok(json!([quay, set("KEY")])),
        ),
        (Value::Null, Ok(json!([]))),
        // Without a word.
        (json!([quay]), Err("leaves out the secret variable `TOKEN`")),
        (json!([]), Err("leaves out the secret variable `TOKEN`")),
        (
            json!([quay, set("KEY")]),
            Err("leaves out the secret variable `TOKEN`"),
        ),
        // There is no value that the service could keep.
        (
            json!([quay, {"key": "TOKEN", "value": null, "type": "VAR"}]),
            Err("`TOKEN` needs its value"),
        ),
        (
            json!([{"key": "QUAY", "value": null, "type": "SECRET"}, kept]),
            Err("`QUAY` needs its value"),
        ),
        (
            json!([quay, kept, {"key": "KEY", "value": null, "type": "SECRET"}]),
            Err("`KEY` needs its value"),
        ),
        (
            json!([quay, {"key": "TOKEN", "value": "", "type": "SECRET"}]),
            Err("`TOKEN` needs its value"),
        ),
        // What a service or `scm` shows in the place of a secret.
        (
            json!([quay, {"key": "TOKEN", "value": "[redacted]", "type": "SECRET"}]),
            Err("[redacted]"),
        ),
        (
            json!([quay, {"key": "TOKEN", "value": "*****", "type": "SECRET"}]),
            Err("mask"),
        ),
        (json!([quay, kept, kept]), Err("twice")),
        (json!([quay, gone, set("TOKEN")]), Err("twice")),
    ];
    let world = world(3 * cases.len());
    for (variables, outcome) in cases {
        let list = file(&world, "variables.json", variables.to_string());
        let mut definition = sent("ferry", json!({"variables": variables}));
        definition["uuid"] = uuid(1).into();
        let whole_file = file(&world, "adapter.json", definition.to_string());
        let id = uuid(1);
        for words in [
            format!("update {id} --variables-file {list}"),
            format!("replace {id} --file {whole_file}"),
            format!("import --file {whole_file}"),
        ] {
            let is_import = words.starts_with("import");
            // Such a file is a list, so this is for a whole definition.
            let cannot_say = variables.is_null() && words.starts_with("update");
            let more = ["--prompt", PROMPT];
            let more = if words.starts_with("update") {
                &more[..]
            } else {
                &[]
            };
            // What is wrong with the file alone stops before a request, and that needs no sign-in.
            let is_wrong_alone = matches!(&outcome, Err("[redacted]" | "mask"));
            if !is_wrong_alone && !cannot_say {
                if is_import {
                    world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
                    world.expect(Expect::get(one(1)), 200, whole(1, "ferry"));
                } else {
                    expect_found(&world, 1, &whole(1, "ferry"));
                }
            } else {
                // For the count of the sign-ins.
                world.expect(page(0), 200, answer(&[]));
                shown(&run(&world, "adapters list"));
            }
            if cannot_say {
                continue;
            }
            if let Ok(expected) = &outcome {
                let body = sent("ferry", json!({"variables": expected}));
                world.expect(save(1, true).json(body), 200, whole(1, "ferry"));
            }
            let run = with(&world, &words, more);
            let all = run.stdout_text().into_owned() + &run.stderr_text();
            assert!(!all.contains(NEW), "{all}");
            match &outcome {
                Ok(_) => assert_eq!(run.code(), Some(0), "{words} {variables}: {all}"),
                Err(why) => {
                    assert_eq!(run.code(), Some(1), "{words} {variables}: {all}");
                    assert!(all.contains(why), "{words} {variables}: {all}");
                }
            }
        }
    }
    world.done();
}

/// What the service shows in place of a value goes back as null, which keeps what it has.
#[test]
fn a_mask_of_the_service_is_never_sent_back() {
    let world = world(3);
    for value in [json!("********"), json!("h4ws***"), json!("")] {
        let mut adapter = whole(1, "ferry");
        adapter["variables"][1]["value"] = value;
        adapter["variables"][0]["value"] = "nor*****".into();
        expect_found(&world, 1, &adapter);
        let kept = json!([
            {"key": "QUAY", "value": null, "type": "VAR"},
            {"key": "TOKEN", "value": null, "type": "SECRET"},
        ]);
        let body = sent("liner", json!({"variables": kept}));
        world.expect(save(1, true).json(body), 200, whole(1, "liner"));
        let words = format!("update {} --name liner", uuid(1));
        shown(&with(&world, &words, &["--prompt", PROMPT]));
    }
    world.done();
}

/// A change could only leave it out, which deletes it.
#[test]
fn an_adapter_with_something_that_scm_does_not_know_is_not_changed() {
    let world = world(6);
    let mut sealed = whole(1, "ferry");
    sealed["variables"][0]["type"] = "SEALED".into();
    let mut more = whole(1, "ferry");
    more["berth"] = "s3cret-berth".into();
    let mut twice = whole(1, "ferry");
    twice["variables"][0]["key"] = "TOKEN".into();
    let mut noted = whole(1, "ferry");
    noted["variables"][0]["note"] = "s3cret-note".into();
    for (adapter, why) in [
        (sealed, "`QUAY`"),
        (more, "`berth`"),
        (twice, "twice"),
        (noted.clone(), "`note`"),
    ] {
        expect_found(&world, 1, &adapter);
        let words = format!("update {} --name liner", uuid(1));
        let error = failure(&with(&world, &words, &["--prompt", PROMPT]), 1);
        assert!(error.contains(why) && !error.contains("s3cret"), "{error}");
    }
    // `replace` sends also what is like that already. An import does not, so nothing is lost by it.
    let path = file(&world, "same.json", sent("ferry", json!({})).to_string());
    expect_found(&world, 1, &noted);
    let words = format!("adapters replace {} --file {path}", uuid(1));
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`note`"), "{error}");
    world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
    world.expect(Expect::get(one(1)), 200, noted);
    let same = shown(&run(&world, &format!("adapters import --file {path}")));
    assert!(same.contains("unchanged"), "{same}");
    world.done();
}

/// What the service does not show is not known to be nothing.
#[test]
fn what_an_answer_leaves_out_is_not_lost_without_a_word() {
    let world = world(12);
    let without = |field: &str| {
        let mut adapter = whole(1, "ferry");
        adapter.as_object_mut().unwrap().remove(field);
        adapter
    };
    let id = uuid(1);
    let list = json!([{"key": "QUAY", "value": "south", "type": "VAR"}]);
    let list = file(&world, "variables.json", list.to_string());
    let with_list = format!("update {id} --variables-file {list}");
    let update = format!("update {id} --name liner --draft");
    for (adapter, words, why) in [
        (without("variables"), &update, "the variables"),
        (without("variables"), &with_list, "the variables"),
        (without("description"), &update, "`description`"),
        (
            without("network_broker_channel_uuid"),
            &update,
            "`network_broker_channel_uuid`",
        ),
        (
            without("variables"),
            &format!("validate {id}"),
            "the variables",
        ),
    ] {
        expect_found(&world, 1, &adapter);
        let error = failure(&with(&world, words, &["--prompt", PROMPT]), 1);
        assert!(
            error.contains("did not show") && error.contains(why),
            "{words}: {error}"
        );
    }
    let definition = sent("ferry", json!({"description": "Changed"}));
    let mut definition = definition.as_object().unwrap().clone();
    definition.remove("variables");
    let path = file(&world, "adapter.json", Value::from(definition).to_string());
    expect_found(&world, 1, &without("variables"));
    let error = failure(
        &run(&world, &format!("adapters replace {id} --file {path}")),
        1,
    );
    assert!(error.contains("did not show"), "{error}");
    world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
    world.expect(Expect::get(one(1)), 200, without("variables"));
    let import = run(&world, &format!("adapters import --file {path}"));
    assert_eq!(import.code(), Some(1));
    assert!(import.stdout_text().contains("did not show"));

    for field in ["description", "network_broker_channel_uuid", "variables"] {
        expect_found(&world, 1, &without(field));
        let to = world.sandbox.home().join("adapters.yaml");
        let words = format!("adapters export {id} --to-file {}", to.display());
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains(&format!("did not show `{field}`")),
            "{error}"
        );
        assert!(!to.exists());
    }

    // With a word, they go.
    let body = sent("ferry", json!({"variables": []}));
    let definition = sent("ferry", json!({"variables": null}));
    let path = file(&world, "none.json", definition.to_string());
    world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
    world.expect(Expect::get(one(1)), 200, without("variables"));
    world.expect(save(1, true).json(body), 200, whole(1, "ferry"));
    let import = shown(&run(&world, &format!("adapters import --file {path}")));
    assert!(import.contains("updated"), "{import}");
    let words = format!("{update} --channel-id {}", channel());
    expect_found(&world, 1, &without("network_broker_channel_uuid"));
    let mut draft = whole(1, "liner");
    draft["status"] = "DRAFT".into();
    world.expect(save(1, false).json(sent("liner", json!({}))), 200, draft);
    shown(&with(&world, &words, &["--prompt", PROMPT]));
    world.done();
}

/// Otherwise a second try would hide that the script did not pass in the first.
#[test]
fn a_draft_in_which_nothing_differs_is_no_success_unless_a_draft_is_asked_for() {
    let world = world(6);
    let mut draft = whole(1, "ferry");
    draft["status"] = "DRAFT".into();
    draft["variables"] = json!([]);
    let definition = sent("ferry", json!({"variables": []}));
    let path = file(&world, "adapter.json", definition.to_string());
    let import = format!("adapters import --file {path}");
    world.expect(page(0), 200, answer(&[]));
    world.expect(create(true).json(definition), 201, draft.clone());
    let first = run(&world, &import);
    assert_eq!(first.code(), Some(1));
    assert!(first.stdout_text().contains("`--prompt` alone"));

    let expect_listed = || {
        world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
        world.expect(Expect::get(one(1)), 200, draft.clone());
    };
    for flag in ["", " --dry-run"] {
        expect_listed();
        let again = run(&world, &format!("{import}{flag}"));
        assert_eq!(again.code(), Some(1));
        let report = again.stdout_text();
        for text in ["failed", "still a DRAFT", "`--prompt` alone"] {
            assert!(report.contains(text), "{report}");
        }
        assert!(!again.stderr_text().contains("the script of"));
    }
    expect_listed();
    let accepted = shown(&run(&world, &format!("{import} --draft")));
    assert!(accepted.contains("unchanged"), "{accepted}");

    let update = format!("update {} --name ferry", uuid(1));
    expect_found(&world, 1, &draft);
    let error = failure(&with(&world, &update, &["--prompt", PROMPT]), 1);
    assert!(error.contains("still a DRAFT"), "{error}");
    expect_found(&world, 1, &draft);
    let update = format!("{update} --draft");
    let same = shown(&with(&world, &update, &["--prompt", PROMPT]));
    assert!(same.contains("nothing changed"), "{same}");
    world.done();
}

/// Only the run says whether the adapter becomes ACTIVE.
#[test]
fn a_dry_run_shows_the_status_that_a_change_leads_to() {
    let world = world(8);
    let mut definition = sent("liner", json!({}));
    definition["status"] = "ACTIVE".into();
    let path = file(&world, "adapter.json", definition.to_string());
    let id = uuid(1);
    let update = format!("update {id} --name liner");
    let replace = format!("replace {id} --file {path}");
    for (words, more) in [(update, &["--prompt", PROMPT][..]), (replace, &[])] {
        for status in ["ACTIVE", "DRAFT"] {
            let mut adapter = whole(1, "ferry");
            adapter["status"] = status.into();
            for (flag, after) in [(" --draft", json!("DRAFT")), ("", Value::Null)] {
                expect_found(&world, 1, &adapter);
                let words = format!("{words}{flag} --dry-run --output json");
                let result = data(&with(&world, &words, more));
                assert_eq!(result["status"], after, "{words}");
                assert_eq!(result["name"], "liner");
            }
        }
    }
    world.done();
}

#[test]
fn an_export_holds_no_secret_and_comes_back_without_a_change() {
    let world = world(2);
    let mut second = whole(2, "tug");
    second["variables"] = json!([]);
    let list = answer(&[listed(1, "ferry"), listed(2, "tug")]);
    let expect = || {
        world.expect(page(0), 200, list.clone());
        world.expect(Expect::get(one(1)), 200, whole(1, "ferry"));
        world.expect(Expect::get(one(2)), 200, second.clone());
    };
    expect();
    let to = world.sandbox.home().join("adapters.yaml");
    let words = format!("adapters export --to-file {}", to.display());
    let said = shown(&run(&world, &words));
    assert!(said.contains("secret in the text of a script"), "{said}");
    // The service never sends `prompt`, which says nothing about these adapters.
    assert!(!said.contains("does not take this file"), "{said}");
    let text = fs::read_to_string(&to).unwrap();
    assert!(text.contains(&encoded(SCRIPT)), "{text}");
    expect();
    let words = format!("adapters import --file {} --output json", to.display());
    let import = run(&world, &words);
    let rows = data(&import);
    assert_eq!(rows[0]["result"], "unchanged");
    assert_eq!(rows[1]["result"], "unchanged");
    assert!(!import.stderr_text().contains("the script of"));
    world.done();
}

/// A key that somebody wrote into the script is in the file, but not if `scm` knows it.
#[test]
fn a_script_with_a_known_secret_is_hidden_as_a_whole_and_does_not_come_back() {
    let world = world(1);
    let secret = world.tenant.client_secret.clone();
    let mut adapter = whole(1, "ferry");
    adapter["script_b64"] = encoded(format!("KEY = '{secret}'\n").as_bytes()).into();
    expect_found(&world, 1, &adapter);
    let to = world.sandbox.home().join("adapter.json");
    let words = format!(
        "adapters export {} --output json --to-file {}",
        uuid(1),
        to.display()
    );
    let said = shown(&run(&world, &words));
    assert!(said.contains("1 adapter had a secret"), "{said}");
    let exported: Value = serde_json::from_slice(&fs::read(&to).unwrap()).unwrap();
    assert_eq!(exported["script_b64"], "[redacted]");
    let words = format!("adapters import --file {}", to.display());
    let error = failure(&run(&world, &words), 1);
    assert!(
        error.contains("`script_b64`") || error.contains("a value is `[redacted]`"),
        "{error}"
    );
    world.done();
}

/// The second acceptance test of the issue, and each other adapter of a file.
#[test]
fn an_import_says_what_runs_and_a_new_adapter_without_its_secret_changes_nothing() {
    let world = world(3);
    let without_secret = sent("buoy", json!({}));
    let path = file(&world, "one.json", without_secret.to_string());
    world.expect(page(0), 200, answer(&[]));
    let words = format!("adapters import --file {path}");
    let refused = run(&world, &words);
    assert_eq!(refused.code(), Some(1));
    let report = refused.stdout_text();
    assert!(report.contains("`TOKEN` needs its value"), "{report}");
    assert!(!refused.stderr_text().contains("runs the script"));

    let changed = sent("ferry", json!({"description": "Changed"}));
    let mut no_prompt = sent("tug", json!({"description": "Changed"}));
    no_prompt.as_object_mut().unwrap().remove("prompt");
    let new = sent("raft", json!({"variables": []}));
    let items = json!([changed, no_prompt, new]);
    let path = file(&world, "many.json", items.to_string());
    for is_dry in [true, false] {
        world.expect(
            page(0),
            200,
            answer(&[listed(1, "ferry"), listed(2, "tug")]),
        );
        world.expect(Expect::get(one(1)), 200, whole(1, "ferry"));
        world.expect(Expect::get(one(2)), 200, whole(2, "tug"));
        if !is_dry {
            world.expect(save(1, true).json(changed.clone()), 200, whole(1, "ferry"));
            world.expect(create(true).json(new.clone()), 201, whole(3, "raft"));
        }
        let dry = if is_dry { " --dry-run" } else { "" };
        let run = run(
            &world,
            &format!("adapters import --file {path}{dry} --output json"),
        );
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let rows: Value = serde_json::from_slice(run.stdout()).unwrap();
        let expected = if is_dry { "would update" } else { "updated" };
        assert_eq!(rows[0]["result"], expected);
        assert_eq!(rows[1]["result"], "failed");
        assert!(
            rows[1]["detail"].as_str().unwrap().contains("`prompt`"),
            "{rows}"
        );
        let expected = if is_dry { "would create" } else { "created" };
        assert_eq!(rows[2]["result"], expected);
        let stderr = run.stderr_text();
        assert_eq!(
            stderr.matches("the script of each adapter").count(),
            1,
            "{stderr}"
        );
        assert!(!stderr.contains("boat leaves"), "{stderr}");
    }
    world.done();
}

#[test]
fn an_answer_that_is_not_what_was_asked_for_is_an_error() {
    let world = world(6);
    let words = format!("update {} --name liner", uuid(1));
    let mut draft = whole(1, "liner");
    draft["status"] = "DRAFT".into();
    for (after, why) in [
        (whole(2, "liner"), "another adapter"),
        (whole(1, "ferry"), "another adapter"),
        (draft.clone(), "DRAFT"),
    ] {
        expect_found(&world, 1, &whole(1, "ferry"));
        world.expect(save(1, true).any_body(), 200, after.clone());
        let error = failure(&with(&world, &words, &["--prompt", PROMPT]), 1);
        assert!(error.contains(why), "{error}");

        let mut after = after;
        if why.contains("another") {
            after["name"] = "gull".into();
        }
        world.expect(create(true).any_body(), 201, after);
        let path = file(
            &world,
            "new.json",
            sent("liner", json!({"variables": []})).to_string(),
        );
        let error = failure(&run(&world, &format!("adapters create --file {path}")), 1);
        assert!(error.contains(why), "{error}");
    }
    world.done();
}

#[test]
fn a_lost_answer_says_that_the_script_may_have_run() {
    let world = world(2);
    let path = file(
        &world,
        "new.json",
        sent("liner", json!({"variables": []})).to_string(),
    );
    world.expect(create(true).any_body(), 502, json!({"detail": PROMPT}));
    let error = failure(&run(&world, &format!("adapters create --file {path}")), 1);
    assert!(error.contains("may already have acted"), "{error}");
    assert!(!error.contains("boat leaves"), "{error}");
    expect_found(&world, 1, &whole(1, "ferry"));
    world.expect(save(1, true).any_body(), 504, json!({"detail": PROMPT}));
    let words = format!("update {} --name liner", uuid(1));
    let error = failure(&with(&world, &words, &["--prompt", PROMPT]), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn delete_says_how_many_targets_use_the_adapter() {
    let targets = || {
        Expect::get(format!("{MANAGEMENT}/v1/target"))
            .query("skip", "0")
            .query("limit", "1")
            .query("adapter_uuid", uuid(1))
    };
    let world = world(9);
    let delete = format!("adapters delete {}", uuid(1));
    for (total, said) in [
        (json!({"total_items": 0}), "no target uses it"),
        (json!({"total_items": 1}), "1 target uses it"),
        (json!({"total_items": 12}), "12 targets use it"),
        (json!({}), "the service did not say how many targets use it"),
    ] {
        expect_found(&world, 1, &whole(1, "ferry"));
        world.expect(targets(), 200, json!({"pagination": total, "data": []}));
        let dry = shown(&run(&world, &format!("{delete} --dry-run")));
        assert!(dry.contains(said), "{dry}");
    }
    // Without the number, nothing is asked.
    expect_found(&world, 1, &whole(1, "ferry"));
    world.expect(targets(), 400, json!({}));
    failure(&run(&world, &format!("{delete} --dry-run")), 1);

    expect_found(&world, 1, &whole(1, "ferry"));
    world.fixture.expect(
        Expect::delete(one(1)).bearer(&world.tenant.access_token),
        Reply::empty(204),
    );
    let gone = shown(&run(&world, &format!("{delete} --force")));
    assert!(gone.contains("deleted the adapter ferry"), "{gone}");
    expect_found(&world, 1, &whole(1, "ferry"));
    let refusal = json!({"message": "s3cret", "status": 409});
    world.expect(Expect::delete(one(1)), 200, refusal);
    let error = failure(&run(&world, &format!("{delete} --force")), 1);
    assert!(
        error.contains("409") && !error.contains("s3cret"),
        "{error}"
    );
    world.done();
}

#[test]
fn two_adapters_with_one_name_need_an_id() {
    let world = world(1);
    world.expect(
        page(0),
        200,
        answer(&[listed(1, "ferry"), listed(2, "ferry")]),
    );
    let error = failure(&run(&world, "adapters delete ferry --force"), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

fn try_out() -> Expect {
    Expect::post(format!("{}/validate", path()))
}

/// Nothing is saved, so a new script takes the place of the stored one for this run alone.
#[test]
fn validate_runs_the_script_of_an_adapter_with_the_secrets_that_the_service_has() {
    let world = world(5);
    let words = format!("validate {}", uuid(1));
    let body = |script: &[u8], variables: Value| {
        json!({
            "script_b64": encoded(script), "network_broker_channel_uuid": channel(), "prompt": PROMPT,
            "variables": variables, "adapter_uuid": uuid(1),
        })
    };
    let kept = sent("", json!({}))["variables"].clone();
    let good = json!({"validated": true, "stdout": "ok", "stderr": null, "traceback": null});
    expect_found(&world, 1, &whole(1, "ferry"));
    let dry = shown(&with(
        &world,
        &format!("{words} --dry-run"),
        &["--prompt", PROMPT],
    ));
    assert!(dry.contains("would run the script"), "{dry}");
    expect_found(&world, 1, &whole(1, "ferry"));
    world.expect(
        try_out().json(body(SCRIPT, kept.clone())),
        200,
        good.clone(),
    );
    let ran = shown(&with(&world, &words, &["--prompt", PROMPT]));
    assert!(ran.contains("saved nothing"), "{ran}");

    // Only what is given takes another place. A variable that is left out is not lost by this.
    let script = file(&world, "other.py", OTHER_SCRIPT);
    let variables = json!([{"key": "TOKEN", "value": SECRET, "type": "SECRET"}]);
    let list = file(&world, "variables.json", variables.to_string());
    expect_found(&world, 1, &whole(1, "ferry"));
    world.expect(
        try_out().json(body(OTHER_SCRIPT, variables)),
        200,
        good.clone(),
    );
    let more = [
        "--script-file",
        &script,
        "--variables-file",
        &list,
        "--prompt",
        PROMPT,
    ];
    shown(&with(&world, &words, &more));

    // The list, which finds a name, has no script.
    world.expect(page(0), 200, answer(&[listed(1, "ferry")]));
    world.expect(Expect::get(one(1)), 200, whole(1, "ferry"));
    world.expect(try_out().json(body(SCRIPT, kept)), 200, good);
    shown(&with(&world, "validate ferry", &["--prompt", PROMPT]));

    let unknown = json!([{"key": "KEY", "value": null, "type": "SECRET"}]);
    let list = file(&world, "variables.json", unknown.to_string());
    expect_found(&world, 1, &whole(1, "ferry"));
    let more = ["--variables-file", &list, "--prompt", PROMPT];
    let error = failure(&with(&world, &words, &more), 1);
    assert!(error.contains("`KEY` needs its value"), "{error}");
    world.done();
}

#[test]
fn validate_takes_a_script_that_no_adapter_has() {
    let world = world(1);
    let script = file(&world, "other.py", OTHER_SCRIPT);
    let error = failure(&with(&world, "validate", &["--prompt", PROMPT]), 2);
    assert!(error.contains("--script-file"), "{error}");
    let more = ["--script-file", &script, "--prompt", PROMPT];
    let error = failure(&with(&world, "validate", &more), 2);
    assert!(error.contains("--channel-id"), "{error}");
    let channel = channel();
    let more = [
        "--script-file",
        &script,
        "--prompt",
        PROMPT,
        "--channel-id",
        &channel,
    ];
    let dry = shown(&with(&world, "validate --dry-run", &more));
    assert!(dry.contains("would run the script"), "{dry}");
    let body = json!({
        "script_b64": encoded(OTHER_SCRIPT), "network_broker_channel_uuid": channel, "prompt": PROMPT,
        "variables": [],
    });
    let good = json!({"validated": true, "stdout": "", "stderr": "", "traceback": null});
    world.expect(try_out().json(body), 200, good);
    shown(&with(&world, "validate", &more));
    world.done();
}

/// HTTP says that all is well, and the script failed all the same. What it wrote can have anything in it.
#[test]
fn a_script_that_fails_ends_with_an_error_and_its_output_is_shown_only_on_request() {
    let world = world(4);
    let script = file(&world, "other.py", OTHER_SCRIPT);
    let variables = json!([{"key": "TOKEN", "value": SECRET, "type": "SECRET"}]);
    let list = file(&world, "variables.json", variables.to_string());
    let channel = channel();
    let more = [
        "--script-file",
        &script,
        "--variables-file",
        &list,
        "--channel-id",
        &channel,
        "--prompt",
        PROMPT,
    ];
    let bad = json!({
        "validated": false, "stdout": format!("mooring with {SECRET}\u{1b}[2J"), "stderr": "a squall",
        "traceback": "line 2, in ferry",
    });
    world.expect(try_out().any_body().times(3), 200, bad);
    let quiet = with(&world, "validate --output json --debug", &more);
    assert_eq!(quiet.code(), Some(1));
    let answer: Value = serde_json::from_slice(quiet.stdout()).unwrap();
    let hidden = json!({
        "validated": false, "stdout": "[hidden]", "stderr": "[hidden]", "traceback": "[hidden]",
    });
    assert_eq!(answer, hidden);
    let error = quiet.stderr_text();
    assert!(error.contains("--show-outputs"), "{error}");
    let mut all = error.into_owned();
    for output in ["pretty", "json"] {
        let words = format!("validate --show-outputs --debug --output {output}");
        let loud = with(&world, &words, &more);
        assert_eq!(loud.code(), Some(1));
        let text = loud.stdout_text().into_owned() + &loud.stderr_text();
        assert!(
            text.contains("a squall") && text.contains("mooring with [redacted]"),
            "{text}"
        );
        assert!(!text.contains('\u{1b}'), "{text:?}");
        all += &text;
    }
    let trace = traced(&world);
    assert!(
        !trace.contains("squall") && !trace.contains("boat leaves"),
        "{trace}"
    );
    all += &trace;
    assert!(!all.contains(SECRET), "{all}");

    world.expect(try_out().any_body(), 504, json!({}));
    let error = failure(&with(&world, "validate", &more), 1);
    assert!(error.contains("may already have acted"), "{error}");
    world.done();
}

#[test]
fn help_says_that_the_service_runs_the_script_and_where() {
    let world = world(0);
    for verb in ["create", "update", "replace", "import"] {
        let help = help(&world, &format!("adapters {verb}"));
        for text in ["--draft", "runs the script", "channel"] {
            assert!(help.contains(text), "{verb}: {help}");
        }
    }
    let many = help(&world, "adapters import");
    assert!(many.contains("one after another"), "{many}");
    let validate = help(&world, "adapters validate");
    assert!(
        validate.contains("runs the script") && validate.contains("saves nothing"),
        "{validate}"
    );
    let export = help(&world, "adapters export");
    assert!(
        export.contains("secret in the text of a script"),
        "{export}"
    );
    for verb in ["list", "get", "delete", "export", "validate"] {
        assert!(!help(&world, &format!("adapters {verb}")).contains("--draft"));
    }
    world.done();
}
