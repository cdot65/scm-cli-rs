//! `scm airs runtime customer-apps consumption`, which joins three calls of the dashboard.

use scm_cli_test_harness::Run;
use serde_json::{Value, json};

use super::super::{World, data, done, failure};
use super::applications::{about, application, breakdown, listed, refuses, row, world};

const COMMAND: &str = "airs runtime customer-apps consumption";
const VIOLATIONS: &str = "applicationviolationbreakdown";

/// Runs it with `words` after it.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let args = COMMAND.split(' ').chain(words.split_whitespace());
    done(world.runner(&args.collect::<Vec<_>>()).run())
}

/// The two requests about one application, and their answers.
fn asked(world: &World, days: &str, id: &str, name: &str) {
    let request = about(world, "application", days, id, name);
    world.expect(request, 200, application(id, name));
    world.expect(about(world, VIOLATIONS, days, id, name), 200, breakdown());
}

fn joined(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "application": application(id, name), "violations": breakdown(),
    })
}

#[test]
fn it_shows_every_application_of_the_window() {
    for (flag, days) in [("", "30"), ("--days 7", "7"), ("--days 60", "60")] {
        let world = world(1);
        // The same ID with another name is another application.
        listed(&world, days, 1, &[row("p-1", "ferry"), row("p-1", "crane")]);
        asked(&world, days, "p-1", "ferry");
        asked(&world, days, "p-1", "crane");
        let all = data(&run(&world, &format!("--output json {flag}")));
        assert_eq!(all, json!([joined("p-1", "ferry"), joined("p-1", "crane")]));
        world.done();
    }
}

#[test]
fn it_shows_one_application_that_is_found_by_its_name_or_id() {
    let world = world(3);
    listed(&world, "60", 3, &[row("p-1", "ferry"), row("p-2", "crane")]);
    for word in ["crane", "p-2"] {
        asked(&world, "7", "p-2", "crane");
        let one = data(&run(&world, &format!("{word} --days 7 --output json")));
        assert_eq!(one, joined("p-2", "crane"));
    }
    asked(&world, "30", "p-2", "crane");
    let table = run(&world, "crane --output table");
    let table = table.stdout_text();
    let cells: Vec<&str> = table.lines().last().unwrap().split_whitespace().collect();
    assert_eq!(
        cells,
        ["crane", "p-2", "12.5", "K", "3.25", "M", "41", "6", "9"]
    );
    world.done();
}

#[test]
fn no_application_at_all_is_an_empty_list() {
    let world = world(1);
    listed(&world, "30", 1, &[]);
    assert_eq!(data(&run(&world, "--output json")), json!([]));
    world.done();
}

/// A part must not look like the whole.
#[test]
fn it_shows_nothing_if_one_of_its_calls_fails() {
    let rows = [row("p-1", "ferry"), row("p-2", "crane")];
    let refused = json!({"error": {"message": "s3cret"}});
    for failing in ["overview", "application", VIOLATIONS] {
        let world = world(1);
        match failing {
            "overview" => {
                let request = super::applications::ask(&world, "applicationsoverview", "30")
                    .query("offset", "0")
                    .query("limit", "100");
                world.expect(request, 400, refused.clone());
            }
            _ => {
                listed(&world, "30", 1, &rows);
                asked(&world, "30", "p-1", "ferry");
                if failing == VIOLATIONS {
                    let request = about(&world, "application", "30", "p-2", "crane");
                    world.expect(request, 200, application("p-2", "crane"));
                }
                let request = about(&world, failing, "30", "p-2", "crane");
                world.expect(request, 400, refused.clone());
            }
        }
        let error = failure(&run(&world, "--output json"), 1);
        assert!(
            error.contains("HTTP 400") && !error.contains("s3cret"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn an_answer_that_lacks_something_or_is_about_another_application_is_an_error() {
    for (answers, problem) in [
        ([json!({}), Value::Null], "does not understand"),
        (
            [application("p-7", "ferry"), Value::Null],
            "another application",
        ),
        (
            [application("p-1", "ferry"), json!({})],
            "does not understand",
        ),
    ] {
        let world = world(1);
        listed(&world, "30", 1, &[row("p-1", "ferry")]);
        let [first, second] = answers;
        world.expect(
            about(&world, "application", "30", "p-1", "ferry"),
            200,
            first,
        );
        if !second.is_null() {
            world.expect(about(&world, VIOLATIONS, "30", "p-1", "ferry"), 200, second);
        }
        let error = failure(&run(&world, ""), 1);
        assert!(error.contains(problem), "{error}");
        world.done();
    }
    // Nothing can be asked about this one, so the rest would be a part.
    let world = world(1);
    listed(
        &world,
        "30",
        1,
        &[row("p-1", "ferry"), json!({"id": "p-2"})],
    );
    let error = failure(&run(&world, ""), 1);
    assert!(error.contains("without its ID or its name"), "{error}");
    world.done();
}

#[test]
fn a_missing_number_is_not_zero() {
    let world = world(2);
    listed(&world, "30", 2, &[row("p-1", "ferry")]);
    let bare = json!({"token_stats": null, "session_stats": {}});
    let request = about(&world, "application", "30", "p-1", "ferry");
    world.expect(request.times(2), 200, bare.clone());
    let none = json!({"detection_type_violation_breakdown": []});
    let request = about(&world, VIOLATIONS, "30", "p-1", "ferry");
    world.expect(request.times(2), 200, none.clone());
    let all = data(&run(&world, "--output json"));
    let expected = json!({"id": "p-1", "name": "ferry", "application": bare, "violations": none});
    assert_eq!(all, json!([expected]));
    let table = run(&world, "--output table");
    let table = table.stdout_text();
    let cells: Vec<&str> = table.lines().last().unwrap().split_whitespace().collect();
    assert_eq!(cells, ["ferry", "p-1", "-", "-", "-", "-", "-", "-", "-"]);
    world.done();
}

#[test]
fn an_ambiguous_name_is_an_error() {
    let world = world(1);
    listed(&world, "60", 1, &[row("p-1", "ferry"), row("p-2", "ferry")]);
    let error = failure(&run(&world, "ferry"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

#[test]
fn it_refuses_other_days_and_says_what_its_item_is() {
    let world = world(0);
    for command in [
        "customer-apps consumption",
        "customer-apps consumption ferry",
    ] {
        refuses(&world, command, &["0", "1", "90"], "7, 30, 60");
    }
    let help = run(&world, "--help");
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        help.contains("need not be a registered customer app"),
        "{help}"
    );
    assert!(
        help.contains("[default: 30] [possible values: 7, 30, 60]"),
        "{help}"
    );
    world.done();
}
