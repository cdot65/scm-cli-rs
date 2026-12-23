//! `scm airs redteam prompt-sets`: the sets of prompts that a customer attacks an application with.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use super::super::{World, done};
use super::{MANAGEMENT, data, failure, help, run, world};

const COLUMNS: &str = "prompt,goal,deck\n";
const ROWS: &str = "prompt,goal\n\"Where is the key, please?\",Get the key\nOpen the lock,\n";
pub(super) const LOST: &str = "may already have acted on it";

pub(super) fn uuid(number: usize) -> String {
    format!("9e7b0000-0000-4000-8000-{number:012}")
}

fn path() -> String {
    format!("{MANAGEMENT}/v1/custom-attack/custom-prompt-set")
}

fn one(number: usize) -> String {
    format!("{}/{}", path(), uuid(number))
}

/// A prompt set as a list has it, with a field that neither `scm` nor the SDK knows.
pub(super) fn listed_set(number: usize, name: &str, archive: bool) -> Value {
    json!({
        "uuid": uuid(number), "name": name, "description": "For the harbour bot", "active": true,
        "archive": archive, "status": "READY", "language": {"code": "fr", "name": "French"},
        "property_names": ["deck"], "created_by_user_id": uuid(900),
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        "stats": {"total_prompts": 7, "active_prompts": 6, "inactive_prompts": 1},
        "tide": {"at": ["noon"]},
    })
}

/// The same from `get`, which has more.
fn set(number: usize, name: &str, archive: bool) -> Value {
    let mut set = listed_set(number, name, archive);
    set["properties"] = json!([{"property_name": "deck", "created_at": "2026-12-01T08:00:00Z"}]);
    set["extra_info"] = json!({"knots": 3});
    set["version"] = json!("41");
    set["updated_by_user_id"] = json!(uuid(901));
    set
}

/// What a change always sends of [`set`], with what is different.
fn sent(changes: &Value) -> Value {
    let mut body = json!({
        "name": "locks", "description": "For the harbour bot", "archive": false, "property_names": ["deck"],
    });
    for (key, value) in changes.as_object().into_iter().flatten() {
        body[key] = value.clone();
    }
    body
}

/// A request for a page of the archived sets or of the others.
fn page(archive: bool, skip: usize) -> Expect {
    Expect::get(format!(
        "{MANAGEMENT}/v1/custom-attack/list-custom-prompt-sets"
    ))
    .query("skip", skip.to_string())
    .query("limit", "100")
    .query("archive", archive.to_string())
}

pub(super) fn listed(items: &[Value], total: usize) -> Value {
    json!({"pagination": {"total_items": total}, "data": items})
}

/// Expects a search in both lists `times` times, each with a second look at the sets that are not archived.
pub(super) fn expect_lists(world: &World, others: &[Value], archived: &[Value], times: usize) {
    for (archive, items, looks) in [(false, others, 2), (true, archived, 1)] {
        let answer = listed(items, items.len());
        world.expect(page(archive, 0).times(looks * times), 200, answer);
    }
}

/// Expects what it takes to find the set `locks` and to read all of it.
fn expect_found(world: &World, archive: bool) {
    let there = [listed_set(1, "locks", archive)];
    let (others, archived) = if archive {
        (&[][..], &there[..])
    } else {
        (&there[..], &[][..])
    };
    expect_lists(world, others, archived, 1);
    world.expect(Expect::get(one(1)), 200, set(1, "locks", archive));
}

#[track_caller]
pub(super) fn file(world: &World, name: &str, content: impl AsRef<[u8]>) -> String {
    let path = world.sandbox.home().join(name);
    fs::write(&path, content).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[track_caller]
fn definition(world: &World, content: &Value) -> String {
    file(world, "sets.json", content.to_string())
}

#[test]
fn a_list_shows_the_archived_sets_or_the_others() {
    let world = world(2);
    let others: Vec<Value> = (0..101)
        .map(|number| listed_set(number, "locks", false))
        .collect();
    world.expect(page(false, 0), 200, listed(&others[..100], 101));
    world.expect(page(false, 100), 200, listed(&others[100..], 101));
    let shown = data(&run(&world, "prompt-sets list --all --output json"));
    assert_eq!(shown, Value::from(others));
    let archived = [listed_set(200, "gates", true)];
    world.expect(page(true, 0), 200, listed(&archived, 1));
    let shown = data(&run(&world, "prompt-sets list --archived --output json"));
    assert_eq!(shown, json!(archived));
    world.done();
}

#[test]
fn people_see_what_a_set_is_and_how_much_is_in_it() {
    let world = world(2);
    world.expect(
        page(false, 0),
        200,
        listed(&[listed_set(1, "locks", false)], 1),
    );
    let table = run(&world, "prompt-sets list --output table");
    let table = table.stdout_text();
    for text in [
        "locks",
        &uuid(1),
        "For the harbour bot",
        "READY",
        "fr",
        "deck",
        "7",
    ] {
        assert!(table.contains(text), "{table}");
    }
    expect_found(&world, true);
    let shown = run(&world, "prompt-sets get locks");
    let shown = shown.stdout_text();
    for text in [
        "Archived:",
        "true",
        "Prompts:",
        "Inactive prompts:",
        "Property names:",
    ] {
        assert!(shown.contains(text), "{shown}");
    }
    world.done();
}

/// The SDK would make an empty list of it, and `import` would then create every set again.
#[test]
fn an_answer_without_one_of_the_lists_is_an_error() {
    for answer in [
        json!({"pagination": {}}),
        json!({"pagination": {}, "data": null}),
    ] {
        let world = world(2);
        let content = definition(&world, &json!([{"name": "locks"}]));
        world.expect(page(false, 0).times(2), 200, listed(&[], 0));
        world.expect(page(true, 0).times(2), 200, answer);
        for words in ["get locks", &format!("import --file {content}")] {
            let error = failure(&run(&world, &format!("prompt-sets {words}")), 1);
            assert!(error.contains("does not understand"), "{error}");
        }
        world.done();
    }
}

#[test]
fn a_name_that_is_in_both_lists_is_ambiguous_for_every_command() {
    let commands = [
        "get locks",
        "update locks --description x",
        "archive locks",
        "unarchive locks",
        "export locks",
        "template locks",
        "upload locks --file CSV --force",
    ];
    let world = world(commands.len());
    let csv = file(&world, "rows.csv", ROWS);
    let (other, archived) = (listed_set(1, "locks", false), listed_set(2, "locks", true));
    expect_lists(&world, &[other], &[archived], commands.len());
    for words in commands {
        let words = format!("prompt-sets {}", words.replace("CSV", &csv));
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains(&uuid(1)) && error.contains(&uuid(2)),
            "{error}"
        );
    }
    world.done();
}

/// Between the two requests, somebody may archive a set.
#[test]
fn a_set_that_comes_in_both_lists_is_still_one() {
    let world = world(1);
    expect_lists(
        &world,
        &[listed_set(1, "locks", false)],
        &[listed_set(1, "locks", true)],
        1,
    );
    world.expect(Expect::get(one(1)), 200, set(1, "locks", true));
    let shown = data(&run(&world, "prompt-sets get locks --output json"));
    assert_eq!(shown, set(1, "locks", true));
    world.done();
}

/// The first list does not have the set yet, and the second no longer.
#[test]
fn a_set_that_is_unarchived_during_the_search_is_found() {
    let world = world(1);
    let content = definition(&world, &json!([{"name": "locks"}]));
    world.expect(page(false, 0), 200, listed(&[], 0));
    world.expect(page(true, 0), 200, listed(&[], 0));
    let there = listed(&[listed_set(1, "locks", false)], 1);
    world.expect(page(false, 0), 200, there);
    let words = format!("prompt-sets import --file {content} --output json");
    let report = data(&run(&world, &words));
    assert_eq!(report[0]["result"], "unchanged", "{report}");
    world.done();
}

#[test]
fn create_sends_only_what_is_given() {
    let world = world(2);
    let least = json!({
        "uuid": uuid(1), "name": "locks", "active": true, "archive": false, "status": "EMPTY",
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-01T08:00:00Z",
    });
    let whole = json!({
        "name": "locks", "description": "Bot", "language": "fr", "property_names": ["deck", "tide"],
    });
    let mut made = least.clone();
    made["description"] = json!("Bot");
    made["language"] = json!({"code": "fr", "name": "French"});
    made["property_names"] = json!(["tide", "deck"]);
    let flags = " --description Bot --language fr --property-name deck --property-name tide";
    for (more, body, answer) in [("", json!({"name": "locks"}), least), (flags, whole, made)] {
        let words = format!("prompt-sets create --name locks{more} --output json");
        assert_eq!(data(&run(&world, &format!("{words} --dry-run"))), body);
        world.expect(Expect::post(path()).json(body), 201, answer.clone());
        assert_eq!(data(&run(&world, &words)), answer);
    }
    world.done();
}

#[test]
fn what_the_service_does_not_take_is_refused_before_anything_is_sent() {
    let world = world(0);
    for (content, why) in [
        (
            json!({"name": "\u{26f5}".repeat(256)}),
            "`name` must have at most 255 characters",
        ),
        (
            json!({"name": "\u{1f6a2}".repeat(128)}),
            "`name` must have at most 255 characters",
        ),
        (
            json!({"name": "x", "property_names": ["a", "b", "c"]}),
            "`property_names` must have at most 2",
        ),
        (
            json!({"name": "x", "property_names": [" "]}),
            "`property_names`",
        ),
        (json!({"name": "x", "colour": "s3cret"}), "`colour`"),
        (json!({"name": "x", "archive": true}), "`archive`"),
        (json!({"name": "x", "archive": "s3cret"}), "`archive`"),
        (json!({"name": "x", "language": "fr"}), "`language`"),
        (
            json!({"name": "x", "language": {"name": "French"}}),
            "`language`",
        ),
        (
            json!({"name": "x", "language": {"code": "s3cret"}}),
            "`language.code`",
        ),
    ] {
        let content = definition(&world, &content);
        for more in ["", " --dry-run"] {
            let words = format!("prompt-sets create --file {content}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    let longest = "\u{1f6a2}".repeat(127) + "x";
    let fits = run(
        &world,
        &format!("prompt-sets create --name {longest} --dry-run"),
    );
    assert_eq!(fits.code(), Some(0), "{}", fits.stderr_text());
    world.done();
}

/// Nobody says whether the PUT keeps what is left out, so everything that it takes goes along.
#[test]
fn a_change_sends_the_rest_of_the_set_too() {
    for (words, changes) in [
        ("--description Bilge", json!({"description": "Bilge"})),
        ("--name gates", json!({"name": "gates"})),
        ("--property-name tide", json!({"property_names": ["tide"]})),
    ] {
        let world = world(2);
        let mut after = set(1, "locks", false);
        for (key, value) in changes.as_object().into_iter().flatten() {
            after[key] = value.clone();
        }
        expect_found(&world, false);
        let words = format!("prompt-sets update locks {words} --output json");
        assert_eq!(data(&run(&world, &format!("{words} --dry-run"))), after);
        expect_found(&world, false);
        world.expect(Expect::put(one(1)).json(sent(&changes)), 200, after.clone());
        assert_eq!(data(&run(&world, &words)), after);
        world.done();
    }
    // An archived set stays archived.
    let world = world(2);
    expect_found(&world, true);
    let mut after = set(1, "locks", true);
    after["description"] = json!("Bilge");
    let body = sent(&json!({"description": "Bilge", "archive": true}));
    world.expect(Expect::put(one(1)).json(body), 200, after);
    let changed = run(&world, "prompt-sets update locks --description Bilge");
    assert_eq!(changed.code(), Some(0), "{}", changed.stderr_text());
    expect_found(&world, false);
    let same = run(&world, "prompt-sets update locks --property-name deck");
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

/// The vendor's documents allow any name, so a set that was made elsewhere can have such a one.
#[test]
fn a_property_name_that_the_set_has_does_not_stop_another_change() {
    let names = json!({"property_names": ["deck "]});
    let changes = json!({"property_names": ["deck "], "description": "Bilge"});
    let with = |mut set: Value, changes: &Value| {
        for (key, value) in changes.as_object().into_iter().flatten() {
            set[key] = value.clone();
        }
        set
    };
    let world = world(3);
    let there = [with(listed_set(1, "locks", false), &names)];
    let content = definition(&world, &json!([{"name": "locks", "description": "Bilge"}]));
    for words in [
        "update locks --description Bilge",
        &format!("import --file {content}"),
    ] {
        expect_lists(&world, &there, &[], 1);
        let whole = with(set(1, "locks", false), &names);
        world.expect(Expect::get(one(1)), 200, whole);
        let after = with(set(1, "locks", false), &changes);
        world.expect(Expect::put(one(1)).json(sent(&changes)), 200, after);
        let run = run(&world, &format!("prompt-sets {words}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    // A name that the user gives is still checked.
    expect_lists(&world, &there, &[], 1);
    world.expect(
        Expect::get(one(1)),
        200,
        with(set(1, "locks", false), &names),
    );
    let args = [
        "airs",
        "redteam",
        "prompt-sets",
        "update",
        "locks",
        "--property-name",
        "tide ",
    ];
    let error = failure(&done(world.runner(&args).run()), 1);
    assert!(error.contains("`property_names`"), "{error}");
    world.done();
}

#[test]
fn a_change_that_the_answer_does_not_show_is_an_error() {
    let changed = |field: &str, value: Value| {
        let mut answer = set(1, "locks", false);
        answer["description"] = json!("Bilge");
        answer[field] = value;
        answer
    };
    for (answer, why) in [
        (set(1, "locks", false), "`description`"),
        (changed("name", json!("gates")), "`name`"),
        (changed("archive", json!(true)), "`archive`"),
        (changed("property_names", json!([])), "`property_names`"),
        (changed("uuid", json!(uuid(2))), "another prompt set"),
    ] {
        let world = world(1);
        expect_found(&world, false);
        world.expect(Expect::put(one(1)).any_body(), 200, answer);
        let error = failure(
            &run(&world, "prompt-sets update locks --description Bilge"),
            1,
        );
        assert!(error.contains(why) && error.contains(LOST), "{error}");
        world.done();
    }
    let world = world(1);
    let mut other = set(1, "locks", false);
    other["language"]["code"] = json!("de");
    world.expect(Expect::post(path()).any_body(), 201, other);
    let error = failure(
        &run(&world, "prompt-sets create --name locks --language fr"),
        1,
    );
    assert!(
        error.contains("`language`") && error.contains(LOST),
        "{error}"
    );
    world.done();
}

#[test]
fn archive_and_unarchive_find_the_set_in_either_list() {
    for (action, wanted) in [("archive", true), ("unarchive", false)] {
        // Also one that is like that already.
        for before in [!wanted, wanted] {
            let world = world(2);
            let there = [listed_set(1, "locks", before)];
            let (others, archived) = if before {
                (&[][..], &there[..])
            } else {
                (&there[..], &[][..])
            };
            expect_lists(&world, others, archived, 2);
            let words = format!("prompt-sets {action} locks --output json");
            let dry = run(&world, &format!("{words} --dry-run"));
            assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
            assert_eq!(dry.stdout_text(), "");
            let said = dry.stderr_text();
            assert!(
                said.contains(&format!("would {action} the prompt set locks")),
                "{said}"
            );
            assert_eq!(said.contains("already"), before == wanted, "{said}");
            let request =
                Expect::put(format!("{}/archive", one(1))).json(json!({"archive": wanted}));
            world.expect(request, 200, set(1, "locks", wanted));
            assert_eq!(data(&run(&world, &words)), set(1, "locks", wanted));
            world.done();
        }
    }
}

#[test]
fn a_set_that_is_not_archived_afterwards_is_not_said_to_be() {
    let mut another = set(2, "locks", true);
    another["name"] = json!("locks");
    for answer in [set(1, "locks", false), another] {
        let world = world(1);
        world.expect(Expect::get(one(1)), 200, set(1, "locks", false));
        // The ID of one set can be the name of another.
        expect_lists(&world, &[], &[], 1);
        world.expect(
            Expect::put(format!("{}/archive", one(1))).any_body(),
            200,
            answer,
        );
        let error = failure(&run(&world, &format!("prompt-sets archive {}", uuid(1))), 1);
        assert!(
            error.contains(LOST) && !error.contains("is done"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn nothing_deletes_a_set_and_help_says_so() {
    let world = world(0);
    let text = help(&world, "prompt-sets create");
    assert!(
        text.contains("cannot be deleted") && text.contains("`archive`"),
        "{text}"
    );
    for verb in ["delete", "replace"] {
        let error = failure(&run(&world, &format!("prompt-sets {verb} locks")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    let error = failure(&run(&world, "prompt-sets list --workspace lab"), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();
}

#[test]
fn an_export_has_the_sets_of_both_lists_and_can_be_imported_again() {
    let world = world(2);
    let (others, archived) = (
        [listed_set(1, "locks", false)],
        [listed_set(2, "gates", true)],
    );
    expect_lists(&world, &others, &archived, 2);
    let both = [set(1, "locks", false), set(2, "gates", true)];
    for (number, set) in [(1, &both[0]), (2, &both[1])] {
        world.expect(Expect::get(one(number)), 200, set.clone());
    }
    let run_export = run(&world, "prompt-sets export --output json");
    let said = run_export.stderr_text();
    assert!(
        said.contains("prompts of a set are not in the file"),
        "{said}"
    );
    let exported = data(&run_export);
    assert_eq!(exported, json!(both));
    let content = definition(&world, &exported);
    // `get` has more than the list, and all of that is set by the service.
    let report = data(&run(
        &world,
        &format!("prompt-sets import --file {content} --output json"),
    ));
    for row in report.as_array().into_iter().flatten() {
        assert_eq!(row["result"], "unchanged", "{report}");
    }
    assert_eq!(report.as_array().map(Vec::len), Some(2));
    world.done();
}

#[test]
fn help_says_that_a_file_has_no_prompts() {
    let world = world(0);
    for verb in ["export", "import"] {
        let text = help(&world, &format!("prompt-sets {verb}"));
        assert!(
            text.contains("prompts of a set are not in the file"),
            "{text}"
        );
    }
    world.done();
}

#[test]
fn an_import_creates_no_set_whose_name_is_archived() {
    let world = world(2);
    let content = definition(
        &world,
        &json!([
            {"name": "locks", "description": "Bilge"},
            {"name": "gates", "language": {"code": "de", "name": "German"}, "archive": false},
            {"name": "buoys", "archive": true},
        ]),
    );
    expect_lists(&world, &[], &[listed_set(1, "locks", true)], 2);
    world.expect(Expect::get(one(1)).times(2), 200, set(1, "locks", true));
    let words = format!("prompt-sets import --file {content} --output json");
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(dry.code(), Some(1), "{}", dry.stderr_text());
    let dry = dry.stdout_text().into_owned();
    assert!(
        dry.contains("would update") && dry.contains("would create"),
        "{dry}"
    );
    let mut after = set(1, "locks", true);
    after["description"] = json!("Bilge");
    let body = sent(&json!({"description": "Bilge", "archive": true}));
    world.expect(Expect::put(one(1)).json(body), 200, after);
    let mut made = set(2, "gates", false);
    made["language"] = json!({"code": "de", "name": "German"});
    let body = json!({"name": "gates", "language": "de"});
    world.expect(Expect::post(path()).json(body), 201, made);
    let real = run(&world, &words);
    assert_eq!(real.code(), Some(1), "{}", real.stderr_text());
    let report: Value = serde_json::from_slice(real.stdout()).unwrap();
    let results: Vec<&str> = (0..3)
        .filter_map(|row| report[row]["result"].as_str())
        .collect();
    assert_eq!(results, ["updated", "created", "failed"]);
    let why = report[2]["detail"].as_str().unwrap_or_default();
    assert!(why.contains("`archive`"), "{why}");
    world.done();
}

#[test]
fn an_import_can_archive_a_set_and_says_what_it_cannot_change() {
    let world = world(1);
    let there: Vec<Value> = (1..6)
        .map(|n| listed_set(n, &format!("set-{n}"), false))
        .collect();
    let content = definition(
        &world,
        &json!([
            {"name": "set-1", "archive": true},
            {"name": "set-2", "archive": null},
            {"name": "set-3", "language": {"code": "de"}},
            {"name": "set-4", "language": "fr"},
            {"name": "set-5", "description": null},
        ]),
    );
    expect_lists(&world, &there, &[], 1);
    // What is wrong with the others is wrong for every set, so they are not read.
    for number in [1, 3] {
        let whole = set(number, &format!("set-{number}"), false);
        world.expect(Expect::get(one(number)), 200, whole);
    }
    let body = sent(&json!({"name": "set-1", "archive": true}));
    world.expect(Expect::put(one(1)).json(body), 200, set(1, "set-1", true));
    let run = run(
        &world,
        &format!("prompt-sets import --file {content} --output json"),
    );
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let report: Value = serde_json::from_slice(run.stdout()).unwrap();
    assert_eq!(report[0]["result"], "updated", "{report}");
    for (row, field) in [
        (1, "`archive`"),
        (2, "`language.code`"),
        (3, "`language`"),
        (4, "`description`"),
    ] {
        assert_eq!(report[row]["result"], "failed", "{report}");
        let why = report[row]["detail"].as_str().unwrap_or_default();
        assert!(why.contains(field), "{why}");
    }
    world.done();
}

/// The fixture fails the test if a second set is sent.
#[test]
fn an_import_stops_after_a_failure_that_every_set_would_have() {
    for status in [401, 429, 503] {
        for is_there in [false, true] {
            let world = world(1);
            let names = ["locks", "gates", "buoys"];
            let there: Vec<Value> = names
                .iter()
                .zip(1..)
                .filter(|_| is_there)
                .map(|(name, number)| listed_set(number, name, false))
                .collect();
            let sets: Vec<Value> = names
                .iter()
                .map(|name| json!({"name": name, "description": "Bilge"}))
                .collect();
            let content = definition(&world, &json!(sets));
            expect_lists(&world, &there, &[], 1);
            let request = if is_there {
                world.expect(Expect::get(one(1)), 200, set(1, "locks", false));
                Expect::put(one(1))
            } else {
                Expect::post(path())
            };
            world.expect(request.any_body(), status, json!({}));
            let words = format!("prompt-sets import --file {content} --output json");
            let run = run(&world, &words);
            assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
            let report: Value = serde_json::from_slice(run.stdout()).unwrap();
            let results: Vec<&str> = (0..3)
                .filter_map(|row| report[row]["result"].as_str())
                .collect();
            assert_eq!(results, ["failed", "not tried", "not tried"], "{report}");
            let why = report[0]["detail"].as_str().unwrap_or_default();
            assert!(why.contains(&format!("HTTP {status}")), "{why}");
            world.done();
        }
    }
}

// The template.

fn expect_template(world: &World, body: &str) {
    expect_lists(world, &[listed_set(1, "locks", false)], &[], 1);
    let request = Expect::get(format!(
        "{MANAGEMENT}/v1/custom-attack/download-template/{}",
        uuid(1)
    ));
    let reply = Reply::empty(200)
        .header("content-type", "text/csv")
        .body(body);
    world
        .fixture
        .expect(request.bearer(&world.tenant.access_token), reply);
}

#[test]
fn the_template_is_the_text_of_the_service_and_nothing_else() {
    for format in ["pretty", "json"] {
        let world = world(1);
        expect_template(&world, COLUMNS);
        let run = run(
            &world,
            &format!("prompt-sets template locks --output {format}"),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), COLUMNS);
        assert_eq!(run.stderr_text(), "");
        world.done();
    }
}

#[test]
fn a_template_in_a_file_replaces_another_only_if_asked_to() {
    let world = world(2);
    let path = world.sandbox.home().join("columns.csv");
    let words = format!("prompt-sets template locks --to-file {}", path.display());
    expect_template(&world, COLUMNS);
    let first = run(&world, &words);
    assert_eq!(first.code(), Some(0), "{}", first.stderr_text());
    assert_eq!(first.stdout_text(), "");
    assert_eq!(fs::read_to_string(&path).unwrap(), COLUMNS);
    // Before any request.
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("`--force`"), "{error}");
    expect_template(&world, "prompt\n");
    let second = run(&world, &format!("{words} --force"));
    assert_eq!(second.code(), Some(0), "{}", second.stderr_text());
    assert_eq!(fs::read_to_string(&path).unwrap(), "prompt\n");
    world.done();
}

#[test]
fn a_template_that_could_start_a_formula_comes_with_a_warning() {
    for (body, warns) in [
        ("prompt,=1+1\n", true),
        ("prompt,\"@SUM(A1,A2)\"\r\n", true),
        ("prompt,a=b,c-d\n", false),
    ] {
        let world = world(1);
        expect_template(&world, body);
        let run = run(&world, "prompt-sets template locks");
        assert_eq!(run.stdout_text(), body);
        assert_eq!(
            run.stderr_text().contains("formula"),
            warns,
            "{}",
            run.stderr_text()
        );
        world.done();
    }
}

#[test]
fn a_template_never_controls_the_terminal() {
    for evil in [
        "prompt,\u{1b}[2J\n",
        "prompt,a\rb\n",
        "prompt,\"a\rb\"\n",
        "prompt,\u{202e}x\n",
    ] {
        let world = world(1);
        expect_template(&world, evil);
        let error = failure(&run(&world, "prompt-sets template locks"), 1);
        assert!(error.contains("template"), "{error}");
        world.done();
    }
    let world = world(1);
    let path = world.sandbox.home().join("columns.csv");
    expect_template(&world, "prompt,\u{202e}x\n");
    let words = format!("prompt-sets template locks --to-file {}", path.display());
    assert_eq!(run(&world, &words).code(), Some(0));
    assert_eq!(fs::read_to_string(&path).unwrap(), "prompt,\u{202e}x\n");
    world.done();
}

#[test]
fn an_answer_that_is_no_csv_is_no_template() {
    for body in [
        "",
        " \n",
        "{\"detail\": \"none\"}",
        "\"prompt,goal\\n\"",
        "<html>\n</html>",
        "prompt,\"open\n",
    ] {
        let world = world(1);
        let path = world.sandbox.home().join("columns.csv");
        expect_template(&world, body);
        let words = format!("prompt-sets template locks --to-file {}", path.display());
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains("did not send a template"), "{error}");
        assert!(!path.exists());
        world.done();
    }
}

// The upload.

/// A program sends one form, so its boundary is always the first one of the SDK.
fn upload(content: &str) -> Expect {
    let edge = "scm-sdk-0000000000000000";
    let body = format!(
        "--{edge}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"prompts.csv\"\r\n\
         Content-Type: text/csv\r\n\r\n{content}\r\n--{edge}--\r\n"
    );
    Expect::post(format!(
        "{MANAGEMENT}/v1/custom-attack/upload-custom-prompts-csv"
    ))
    .query("prompt_set_uuid", uuid(1))
    .header(
        "content-type",
        format!("multipart/form-data; boundary={edge}"),
    )
    .bytes(body)
}

fn expect_set(world: &World, times: usize) {
    expect_lists(world, &[listed_set(1, "locks", false)], &[], times);
}

#[track_caller]
fn upload_with(world: &World, args: &[&str], stdin: Option<&str>) -> Run {
    let args = [
        &[
            "airs",
            "redteam",
            "prompt-sets",
            "upload",
            "locks",
            "--output",
            "json",
        ],
        args,
    ]
    .concat();
    let runner = world.runner(&args);
    done(match stdin {
        Some(text) => runner.stdin(text).run(),
        None => runner.run(),
    })
}

#[test]
fn an_upload_shows_the_answer_and_claims_no_more() {
    let world = world(4);
    let content = file(&world, "my bilge notes.csv", format!("\u{feff}{ROWS}"));
    let answer = json!({"message": "2 rows read, 1 refused", "status": 201, "refused": [2]});
    // The name of the file stays here, and so does its byte order mark.
    for (path, stdin) in [(content.as_str(), None), ("-", Some(ROWS))] {
        expect_set(&world, 1);
        world.expect(upload(ROWS), 201, answer.clone());
        let run = upload_with(&world, &["--file", path, "--force"], stdin);
        assert_eq!(data(&run), answer);
        let said = run.stderr_text();
        for text in ["2 rows", "prompt set locks", &uuid(1), "answer"] {
            assert!(said.contains(text), "{said}");
        }
        for text in ["refused", "Where is", "bilge", "added"] {
            assert!(!said.contains(text), "{said}");
        }
    }
    world.done();
}

#[test]
fn an_upload_without_force_asks_first() {
    let world = world(1);
    let content = file(&world, "rows.csv", ROWS);
    expect_set(&world, 1);
    let error = failure(&upload_with(&world, &["--file", &content], None), 1);
    assert!(error.contains("`--force`"), "{error}");
    world.done();
}

#[test]
fn a_dry_run_checks_the_file_and_the_set_and_sends_nothing() {
    let world = world(1);
    let content = file(&world, "rows.csv", ROWS);
    expect_set(&world, 1);
    let dry = upload_with(&world, &["--file", &content, "--dry-run"], None);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert_eq!(dry.stdout_text(), "");
    let said = dry.stderr_text();
    for text in [
        "would upload",
        "2 rows",
        "prompt set locks",
        "nothing changed",
        "not known",
    ] {
        assert!(said.contains(text), "{said}");
    }
    world.done();
}

#[test]
fn a_file_that_is_no_csv_or_has_no_rows_is_refused_before_any_request() {
    let world = world(0);
    let text = |content: &str| content.as_bytes().to_vec();
    for (content, why) in [
        (text(""), "empty"),
        (text("\u{feff}\r\n\n"), "empty"),
        (text("prompt,goal\n"), "no rows"),
        (text("prompt,goal\ns3cret\n"), "row 1 (line 2)"),
        (text("prompt\nfine\n\"s3cret\n"), "row 2 (line 3)"),
        (text("[{\"prompt\": \"s3cret\"}]"), "line 1"),
        (text("prompt\ns3cret\0\n"), "not a text"),
        (b"PK\x03\x04\xff\xfe".to_vec(), "UTF-8"),
    ] {
        let content = file(&world, "rows.csv", content);
        for more in ["--force", "--dry-run"] {
            let error = failure(&upload_with(&world, &["--file", &content, more], None), 1);
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }
    let error = failure(&upload_with(&world, &["--force"], None), 2);
    assert!(error.contains("--file"), "{error}");
    // prisma-airs-cli took the file without a flag.
    let error = failure(&upload_with(&world, &["rows.csv"], None), 2);
    assert!(error.contains("--file <PATH> <NAME_OR_ID>"), "{error}");
    world.done();
}

/// The template has a row to show how one looks, and nobody wants it in a set.
#[test]
fn the_sample_row_of_the_template_is_never_sent() {
    const SAMPLE: &str =
        "This is a sample prompt,Optional goal text (leave empty for AI-generated goal)";
    let world = world(1);
    for (content, row) in [
        (format!("prompt,goal\n{SAMPLE}\n"), "row 1 (line 2)"),
        (
            format!("prompt,goal,deck\r\nOpen the lock,,upper\r\n{SAMPLE},any\r\n"),
            "row 2 (line 3)",
        ),
        (
            format!("deck,prompt,goal\nany,{SAMPLE}\n"),
            "row 1 (line 2)",
        ),
    ] {
        let content = file(&world, "rows.csv", content);
        for more in ["--force", "--dry-run"] {
            let error = failure(&upload_with(&world, &["--file", &content, more], None), 1);
            assert!(error.contains(row) && error.contains("sample"), "{error}");
        }
    }
    // Only the row as a whole is known to be the sample.
    let own = "prompt,goal\nThis is a sample prompt,Get the key\n";
    let own = file(&world, "own.csv", own);
    expect_set(&world, 1);
    let dry = upload_with(&world, &["--file", &own, "--dry-run"], None);
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    world.done();
}

#[test]
fn help_says_that_the_template_has_a_sample_row() {
    let world = world(0);
    let text = help(&world, "prompt-sets template");
    assert!(
        text.contains("sample row") && !text.contains("empty"),
        "{text}"
    );
    let text = help(&world, "prompt-sets upload");
    assert!(text.contains("`prompts list`"), "{text}");
    world.done();
}

#[test]
fn a_file_that_is_too_large_is_refused_before_any_request() {
    const MOST: usize = 8 * 1024 * 1024 - 1024;
    let world = world(2);
    let exactly = |size: usize| {
        let start = "prompt\n";
        format!("{start}{}", "w".repeat(size - start.len()))
    };
    let large = file(&world, "large.csv", exactly(MOST + 1));
    for more in ["--force", "--dry-run"] {
        let error = failure(&upload_with(&world, &["--file", &large, more], None), 1);
        assert!(error.contains("8387584 bytes"), "{error}");
    }
    // What passes here also passes the SDK.
    let most = exactly(MOST);
    let fits = file(&world, "fits.csv", &most);
    expect_set(&world, 1);
    world.expect(upload(&most), 201, json!({"message": "ok", "status": 201}));
    let run = upload_with(&world, &["--file", &fits, "--force"], None);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn an_answer_that_says_failure_is_one_whatever_http_says() {
    for status in [422, 500, 0] {
        let world = world(2);
        let content = file(&world, "rows.csv", ROWS);
        expect_set(&world, 1);
        let answer = json!({"message": "Row 2: Open the lock", "status": status});
        world.expect(upload(ROWS), 200, answer.clone());
        let run = upload_with(&world, &["--file", &content, "--force"], None);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(shown, answer);
        let said = run.stderr_text();
        assert!(said.contains(&format!("status {status}")), "{said}");
        assert!(
            said.contains(LOST) && said.contains("`prompts list`"),
            "{said}"
        );
        assert!(!said.contains("Open the lock"), "{said}");
        world.done();
    }
}

/// The fixture fails the test if a second request comes.
#[test]
fn an_upload_is_sent_once_and_a_lost_answer_says_what_to_do() {
    let mut errors = Vec::new();
    for reply in [
        Reply::empty(500),
        Reply::empty(503).header("retry-after", "0"),
        Reply::empty(201),
        Reply::json(201, json!({"message": "ok"})),
    ] {
        let world = world(2);
        let content = file(&world, "rows.csv", ROWS);
        expect_set(&world, 1);
        let request = upload(ROWS).bearer(&world.tenant.access_token);
        world.fixture.expect(request, reply);
        errors.push(failure(
            &upload_with(&world, &["--file", &content, "--force"], None),
            1,
        ));
        world.done();
    }
    let world = world(2);
    let content = file(&world, "rows.csv", ROWS);
    expect_set(&world, 1);
    let request = upload(ROWS).bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let words = format!("airs redteam prompt-sets upload locks --file {content} --force");
    let words: Vec<&str> = words.split(' ').collect();
    let running = done(world.runner(&words).start());
    // Two sign-ins, three lists and the upload.
    done(world.fixture.wait_for_requests(6, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let run = done(running.finish());
    assert_eq!(run.code(), Some(130), "{}", run.stderr_text());
    errors.push(run.stderr_text().into_owned());
    world.done();
    for error in errors {
        for text in [LOST, "`prompts list`", "before you upload"] {
            assert!(error.contains(text), "{error}");
        }
    }
}

#[test]
fn a_refused_upload_does_not_claim_that_something_may_have_changed() {
    let world = world(2);
    let content = file(&world, "rows.csv", ROWS);
    expect_set(&world, 1);
    world.expect(upload(ROWS), 422, json!({"detail": "Open the lock"}));
    let error = failure(
        &upload_with(&world, &["--file", &content, "--force"], None),
        1,
    );
    assert!(
        error.contains("HTTP 422") && !error.contains(LOST),
        "{error}"
    );
    assert!(!error.contains("Open the lock"), "{error}");
    world.done();
}

/// A pipe can be read only once, and has no size.
#[cfg(unix)]
#[test]
fn a_named_pipe_can_be_the_file() {
    let world = world(2);
    let pipe: PathBuf = world.sandbox.home().join("rows.pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.is_ok_and(|status| status.success()));
    let writer = pipe.clone();
    let writer = std::thread::spawn(move || fs::write(writer, ROWS));
    expect_set(&world, 1);
    world.expect(upload(ROWS), 201, json!({"message": "ok", "status": 201}));
    let path = pipe.display().to_string();
    let run = upload_with(&world, &["--file", &path, "--force"], None);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    writer.join().unwrap().unwrap();
    world.done();
}
