//! The `scm` command line as a library (docs/DESIGN.md).
//!
//! [`command`] is the whole command tree and [`run`] runs it. The rest is what commands are built
//! from: [`flags`] defines the item argument and the common flags, [`output`] writes data and status,
//! [`Error`] carries a failure to its exit code, and [`runtime`] runs work that a signal can cancel.
#![forbid(unsafe_code)]

mod cli;
mod error;
pub mod flags;
mod old_wordings;
pub mod output;
pub mod runtime;
pub mod terminal;
mod usage;

use std::ffi::OsString;
use std::process::ExitCode;

use clap::{ArgMatches, Command};

pub use cli::{Globals, command, is_available};
pub use error::{Error, Signal};

/// Runs `scm` with the program's arguments, the program name first, and returns its exit code.
///
/// The root is always `scm`. The AIRS shortcut (ADR 0001) will choose it here from the name in
/// `args[0]`; [`run_with`] takes any root.
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    run_with(command(), args, cli::dispatch)
}

/// Parses `args` against `root`, hands the matches to `dispatch` and reports any error.
pub fn run_with(
    root: Command,
    args: impl IntoIterator<Item = OsString>,
    dispatch: impl FnOnce(&ArgMatches) -> Result<(), Error>,
) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    match execute(root, &args, dispatch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            error.report();
            ExitCode::from(error.exit_code())
        }
    }
}

fn execute(
    root: Command,
    args: &[OsString],
    dispatch: impl FnOnce(&ArgMatches) -> Result<(), Error>,
) -> Result<(), Error> {
    if let [_, flag] = args
        && (flag == "--version" || flag == "-V")
    {
        return output::write_data(&format!("{}\n", env!("CARGO_PKG_VERSION")));
    }
    if let Some(error) = old_wordings::find(&root, args.get(1..).unwrap_or_default()) {
        return Err(error);
    }
    match root.try_get_matches_from(args) {
        Ok(matches) if matches.get_flag(cli::VERSION) => Err(Error::Usage(
            "`--version` cannot be combined with other arguments".into(),
        )),
        Ok(matches) => dispatch(&matches),
        Err(error) if error.kind() == clap::error::ErrorKind::DisplayHelp => {
            output::write_data(&error.to_string())
        }
        Err(error) => Err(usage::describe(&error)),
    }
}
