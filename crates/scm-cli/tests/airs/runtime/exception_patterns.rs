//! `scm airs runtime exception-patterns`, which can only be created.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const PATH: &str = "/aisec/v1/mgmt/exceptionpattern";
const GIVEN: [&str; 6] = [
    "--label",
    "Test card",
    "--pattern",
    "made-up card text",
    "--match-type",
    "exact",
];

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs runtime exception-patterns create <words>`.
#[track_caller]
fn create(world: &World, words: &[&str]) -> Run {
    let args = ["airs", "runtime", "exception-patterns", "create"];
    let args = [&args, words].concat();
    done(world.runner(&args).run())
}

fn created() -> Value {
    json!({
        "pattern_id": "p-1", "label": "Test card", "pattern": "made-up card text", "match_type": "exact",
        "description": null, "created_by": "someone", "created_ts": "2026-12-01T10:00:00Z",
    })
}

#[test]
fn it_is_created_in_the_default_workspace() {
    let world = world(2);
    let body = json!({"label": "Test card", "pattern": "made-up card text", "match_type": "exact"});
    let post = |body| {
        Expect::post(PATH)
            .header("x-workspace-id", "workspace_default")
            .json(body)
    };
    world.expect(post(body), 200, created());
    let run = create(&world, &[&GIVEN[..], &["--output", "json"]].concat());
    assert_eq!(data(&run), created());
    let status = run.stderr_text();
    assert!(status.contains("created the exception pattern"), "{status}");

    // Every field, and another match type than the one that is known.
    let body = json!({
        "label": "Test card", "pattern": "made-up card text", "match_type": "other",
        "description": "Not a secret", "performed_by": "someone@example.com",
    });
    world.expect(post(body), 200, created());
    let mut words = GIVEN;
    words[5] = "other";
    let more = [
        "--description",
        "Not a secret",
        "--performed-by",
        "someone@example.com",
    ];
    let shown = create(&world, &[&words[..], &more].concat());
    assert_eq!(shown.code(), Some(0), "{}", shown.stderr_text());
    assert!(shown.stdout_text().contains("p-1"));
    world.done();
}

/// No other command could tell whether there is a pattern, or its ID.
#[test]
fn an_answer_that_names_no_pattern_is_an_error() {
    let answers = [
        json!({}),
        json!({"error": "no"}),
        json!({"pattern_id": " ", "label": "Test card"}),
    ];
    for answer in answers {
        let world = world(1);
        let body =
            json!({"label": "Test card", "pattern": "made-up card text", "match_type": "exact"});
        world.expect(Expect::post(PATH).json(body), 200, answer);
        let error = failure(&create(&world, &GIVEN), 1);
        let expected = "the service sent no ID for the exception pattern; \
                        the service may already have acted on it";
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("created"), "{error}");
        world.done();
    }
}

#[test]
fn a_blank_value_is_refused_before_anything_is_sent() {
    let world = world(0);
    for (flag, field) in [
        ("--label", "label"),
        ("--pattern", "pattern"),
        ("--match-type", "match_type"),
        ("--performed-by", "performed_by"),
    ] {
        for blank in ["", " ", "\t"] {
            let mut words = [&GIVEN[..], &["--performed-by", "me"]].concat();
            let place = words.iter().position(|word| *word == flag).unwrap();
            words[place + 1] = blank;
            for more in [&[][..], &["--dry-run"]] {
                let error = failure(&create(&world, &[&words, more].concat()), 1);
                assert!(error.contains(&format!("`{field}`")), "{error}");
            }
        }
    }
    let file = world.sandbox.home().join("pattern.yaml");
    fs::write(
        &file,
        "{label: a, pattern: b, match_type: exact, performed_by: ' '}",
    )
    .unwrap();
    let words = ["--dry-run", "--file", file.to_str().unwrap()];
    let error = failure(&create(&world, &words), 1);
    assert!(error.contains("`performed_by`"), "{error}");
    world.done();
}

#[test]
fn a_dry_run_sends_nothing_and_shows_the_pattern() {
    let world = world(0);
    let more = ["--dry-run", "--output", "json"];
    let run = create(&world, &[&GIVEN[..], &more].concat());
    assert_eq!(data(&run)["pattern"], "made-up card text");
    assert!(run.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn help_says_that_it_stays_and_offers_nothing_else() {
    let world = world(0);
    let help = create(&world, &["--help"]);
    let help = help.stdout_text().into_owned();
    assert!(help.contains("can neither list nor delete"), "{help}");
    assert!(!help.contains("--workspace"), "{help}");
    let help = done(
        world
            .runner(&["airs", "runtime", "exception-patterns", "--help"])
            .run(),
    );
    let help = help.stdout_text().into_owned();
    assert!(help.contains("\n  create "), "{help}");
    for verb in ["list", "get", "update", "delete", "export", "import"] {
        assert!(!help.contains(&format!("\n  {verb} ")), "{help}");
    }
    world.done();
}
