//! `scm airs redteam`: one module for each resource.

mod adapters;
mod categories;
mod channels;
mod devices;
mod eula;
mod instances;
mod languages;
mod prompt_sets;
mod prompts;
mod properties;
mod registry_credentials;
mod scan;
mod scans;
mod targets;
mod targets_changes;

use scm_cli_test_harness::{Expect, Run};
use serde_json::json;

use super::{World, data, done, failure};

/// The planes of the API, all on the host of the endpoint `apps`.
const MANAGEMENT: &str = "/ai-red-teaming/mgmt-plane";
const DATA: &str = "/ai-red-teaming/data-plane";
const BROKER: &str = "/ai-red-teaming/data-plane/network-broker";

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs redteam <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs redteam {words}");
    let args: Vec<&str> = words.split(' ').collect();
    done(world.runner(&args).run())
}

/// The help of a command as one line.
#[track_caller]
fn help(world: &World, words: &str) -> String {
    let run = run(world, &format!("{words} --help"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = run.stdout_text();
    help.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn each_plane_has_its_path_on_the_one_host() {
    let world = world(5);
    let languages =
        json!({"multilingual_enabled": true, "supported_job_types": [], "languages": []});
    for (words, path, answer) in [
        (
            "channels list",
            format!("{BROKER}/v1/channels"),
            json!({"data": []}),
        ),
        (
            "categories list",
            format!("{DATA}/v1/categories"),
            json!([]),
        ),
        (
            "scans list",
            format!("{DATA}/v1/scan"),
            json!({"pagination": {"total_items": 0}, "data": []}),
        ),
        (
            "languages list",
            format!("{DATA}/v1/languages"),
            languages.clone(),
        ),
        (
            "languages list --plane management",
            format!("{MANAGEMENT}/v1/languages"),
            languages,
        ),
    ] {
        let mut expect = Expect::get(path);
        if words.starts_with("channels") || words.starts_with("scans") {
            expect = expect.query("skip", "0").query("limit", "100");
        }
        world.expect(expect, 200, answer);
        assert_eq!(
            data(&run(&world, &format!("{words} --output json"))),
            json!([])
        );
    }
    // Nobody knows yet how the service wants a workspace to be named, so no request names one.
    for request in world.fixture.requests() {
        let headers = request.header_names();
        assert!(!headers.iter().any(|name| name == "x-workspace-id"));
    }
    world.done();
}

#[test]
fn what_is_still_to_come_is_an_unknown_command() {
    let world = world(0);
    for words in ["targets probe", "targets validate-auth"] {
        let error = failure(&run(&world, words), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    for words in [
        "channels list",
        "categories list",
        "languages list",
        "scans list",
    ] {
        assert!(!help(&world, words).contains("--workspace"));
        let error = failure(&run(&world, &format!("{words} --workspace lab")), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    world.done();
}

/// Without a verb these are old wordings, which `tests/usage.rs` covers, but not their help.
#[test]
fn a_resource_with_the_name_of_an_old_command_has_its_help() {
    let world = world(0);
    for name in ["categories", "languages"] {
        for flag in ["--help", "-h"] {
            let run = run(&world, &format!("{name} {flag}"));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(run.stdout_text().contains("\n  list  List "));
        }
    }
    world.done();
}
