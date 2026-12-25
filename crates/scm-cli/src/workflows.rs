//! `scm workflows`: tasks of several steps.

mod commands;
mod deploy;
mod gateway_provider_onboard;
mod steps;
mod workspace_bootstrap;

use clap::{ArgMatches, Command};

use crate::cli::not_available;
use crate::error::Error;
use crate::shortcut::Program;
use crate::tenant::migrate;

pub(crate) fn command() -> Command {
    Command::new("workflows")
        .about("Tasks of several steps")
        .subcommand_required(true)
        .subcommands([
            workspace_bootstrap::command(),
            gateway_provider_onboard::command(),
            deploy::command(),
            migrate::command(),
        ])
}

/// `matches` is what clap made of the words after `scm`.
pub(crate) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    match matches.subcommand() {
        Some((gateway_provider_onboard::NAME, matches)) => {
            gateway_provider_onboard::run(program, matches)
        }
        Some((workspace_bootstrap::NAME, matches)) => workspace_bootstrap::run(program, matches),
        Some((deploy::NAME, matches)) => deploy::run(program, matches),
        Some((migrate::NAME, matches)) => migrate::run(program, matches),
        // Clap requires a command and reports its full name, never what was typed.
        other => {
            let name = other.map_or("", |(name, _)| name);
            Err(not_available(program, &format!("workflows {name}")))
        }
    }
}
