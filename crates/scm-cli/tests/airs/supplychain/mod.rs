//! `scm airs supplychain`: one module for each resource, and one for those of AgentGuard.

mod agentguard;
mod group_members;
mod groups;
mod install;
mod model_groups;
mod model_rule_instances;
mod model_scan_labels;
mod model_scan_parts;
mod model_scans;
mod model_versions;
mod models;
mod overrides;
mod pypi_auth;
mod rule_instances;
mod rules;
mod scan;
mod skill_scan_parts;
mod skill_scans;
mod skills;
mod workspace;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure, hides, interrupted, path};

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs supplychain <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs supplychain {words}");
    let args: Vec<&str> = words.split(' ').collect();
    done(world.runner(&args).run())
}

/// The help of a command as one line.
#[track_caller]
fn help(world: &World, words: &str) -> String {
    let run = run(world, format!("{words} --help").trim_start());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let help = run.stdout_text();
    help.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn uuid(number: usize) -> String {
    format!("7c0d0000-0000-4000-8000-{number:012}")
}

/// A SHA-256 fingerprint.
fn print(number: usize) -> String {
    format!("{number:064x}")
}

/// A request for a page of the list at `path`.
fn page(path: &str, skip: usize) -> Expect {
    Expect::get(path)
        .query("skip", skip.to_string())
        .query("limit", "100")
}

/// The answer to it, with the list under `name`.
fn listed(name: &str, items: &[Value], total: impl Into<Value>) -> Value {
    json!({"pagination": {"total_items": total.into()}, name: items})
}

/// The help of the area sorts its commands, and the help of each kind of group names the other.
#[test]
fn help_says_what_is_for_models_and_what_for_skills() {
    let world = world(0);
    let area = help(&world, "");
    for text in [
        "For models: `models`,",
        "For skills: `scan`,",
        "For both: `rules`,",
        "AgentGuard: the commands whose names start with `agentguard-`",
    ] {
        assert!(area.contains(text), "{text}: {area}");
    }
    let groups = help(&world, "groups");
    assert!(
        groups.contains("a security group, in `model-groups`"),
        "{groups}"
    );
    let models = help(&world, "model-groups");
    assert!(
        models.contains("a supply chain group, in `groups`"),
        "{models}"
    );
    world.done();
}

#[test]
fn what_is_still_to_come_is_an_unknown_command() {
    let world = world(0);
    let error = failure(&run(&world, "custom-rules list"), 2);
    assert!(error.contains("unknown command"), "{error}");
    world.done();
}
