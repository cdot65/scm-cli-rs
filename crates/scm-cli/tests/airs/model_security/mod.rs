//! `scm airs model-security`: one module for each resource.

mod artifact_overrides;
mod artifact_scan_parts;
mod artifact_scans;
mod artifacts;
mod groups;
mod model_versions;
mod models;
mod pypi_auth;
mod rule_instances;
mod rules;
mod scan_labels;
mod scan_parts;
mod scans;
mod supply_chain_group_members;
mod supply_chain_groups;
mod supply_chain_rule_instances;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

/// Only `apps`: a request to another endpoint would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs model-security <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs model-security {words}");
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

#[test]
fn what_is_still_to_come_is_an_unknown_command() {
    let world = world(0);
    for words in ["install", "custom-rules list"] {
        let error = failure(&run(&world, words), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
