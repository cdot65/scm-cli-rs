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
pub(super) mod workspace;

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

/// The page on the site names the commands for skills in its table, and beside `--workspace` the others that have it.
#[test]
fn the_page_says_which_commands_have_the_flag_for_a_workspace() {
    let page = super::old_commands::read("docs-site/docs/supplychain.md");
    let codes = |start: &str| -> Vec<&str> {
        let text = page.split(start).nth(1);
        let text = text.unwrap_or_else(|| panic!("the page does not say {start}"));
        let text = text.split(['\n', '.']).next().unwrap_or_default();
        text.split('`').skip(1).step_by(2).collect()
    };
    let mut on_page = codes("| AI model security, for skills |");
    on_page.extend(codes("Only the commands for skills"));
    on_page.retain(|code| *code != "--workspace");
    on_page.sort_unstable();

    let world = world(0);
    let area = run(&world, "--help");
    let area = area.stdout_text();
    let commands = area.split("Commands:\n").nth(1).unwrap_or_default();
    let commands = commands.lines().take_while(|line| !line.is_empty());
    let mut with_flag: Vec<&str> = commands
        .filter_map(|line| line.split_whitespace().next())
        .filter(|command| {
            let verb = match *command {
                "scan" | "install" | "pypi-auth" => "",
                "agentguard-stats" => " get",
                _ => " list",
            };
            help(&world, &format!("{command}{verb}")).contains("--workspace <")
        })
        .collect();
    with_flag.sort_unstable();
    assert_eq!(on_page, with_flag);
    world.done();
}

#[test]
fn what_is_still_to_come_is_an_unknown_command() {
    let world = world(0);
    let error = failure(&run(&world, "custom-rules list"), 2);
    assert!(error.contains("unknown command"), "{error}");
    world.done();
}
