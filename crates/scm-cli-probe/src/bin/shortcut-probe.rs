//! Test-only program, never shipped: the `scm` entry point with a `tenant` and an `airs` domain that
//! have commands. No domain has any yet, so `tests/shortcut.rs` runs this one as `scm` and as `airs`.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_cli::output::{Column, Output};
use scm_cli::secret::Secret;
use scm_cli::{Error, Globals, flags};
use serde_json::json;

fn main() -> ExitCode {
    let resource = |name: &'static str| {
        Command::new(name)
            .about("A resource")
            .subcommand_required(true)
            .subcommand(Command::new("list").about("List").arg(flags::limit()))
            .subcommand(
                Command::new("get").about("Get").arg(flags::item()).arg(
                    Arg::new("secret-stdin")
                        .long("secret-stdin")
                        .action(ArgAction::SetTrue),
                ),
            )
    };
    let airs = Command::new("airs")
        .about("Prisma AIRS")
        .subcommand_required(true)
        .subcommand(
            Command::new("runtime")
                .about("Runtime")
                .subcommand_required(true)
                .subcommand(resource("profiles")),
        )
        .subcommand(resource("workspaces"));
    let root = scm_cli::command()
        .mut_subcommand("tenant", |_| resource("tenant"))
        .mut_subcommand("airs", |_| airs);
    scm_cli::run_with(root, std::env::args_os(), dispatch)
}

/// `list` shows what the command was given, and `get` fails. With `--secret-stdin`, the status and the
/// error of `get` quote the secret.
fn dispatch(matches: &ArgMatches) -> Result<(), Error> {
    let mut words = Vec::new();
    let mut leaf = matches;
    while let Some((name, inner)) = leaf.subcommand() {
        words.push(name);
        leaf = inner;
    }
    let globals = Globals::from_matches(leaf);
    let output = Output::new(&globals);
    output.status("working");
    match words.last() {
        Some(&"list") => output.list(
            &[
                Column::new("Command", "/command"),
                Column::new("Tenant", "/tenant"),
                Column::new("Limit", "/limit"),
            ],
            &[json!({
                "command": words.join(" "),
                "tenant": globals.tenant,
                "limit": leaf.get_one::<u64>("limit"),
            })],
        ),
        _ if leaf.get_flag("secret-stdin") => {
            let secret = Secret::from_stdin()?;
            output.status(&format!("looking with {}", secret.expose()));
            Err(Error::Operational(format!(
                "no item for {}",
                secret.expose()
            )))
        }
        _ => Err(Error::Operational("there is no such item".into())),
    }
}
