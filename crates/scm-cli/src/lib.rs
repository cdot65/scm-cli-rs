//! The `scm` command line as a library (docs/DESIGN.md).
//!
//! [`command`] is the whole command tree and [`run`] runs it. The rest is what commands are built
//! from: [`flags`] defines the item argument and the common flags, [`output`] writes data and status,
//! [`Error`] carries a failure to its exit code, and [`runtime`] runs work that a signal can cancel.
//! [`resource`] makes the everyday commands of a resource from its description.
//! [`tenant`] gives a command the registered tenant to act on, [`connection`] builds the SDK clients for
//! it, [`secret`] takes in secrets, [`confirm`] asks before something is destroyed, and [`transport`]
//! is what every SDK client sends its requests through.
#![forbid(unsafe_code)]
// Commands write through `output`, which hides secrets.
#![deny(clippy::print_stdout, clippy::print_stderr)]

mod airs;
mod browser;
mod child;
mod cli;
pub mod connection;
mod dlp;
mod doctor;
mod error;
mod firewalls;
pub mod flags;
mod iam;
mod incidents;
mod old_wordings;
pub mod output;
mod private;
mod prompt;
mod redact;
pub mod resource;
pub mod runtime;
mod sase;
pub mod secret;
mod shared;
mod shell;
mod shortcut;
mod subscription;
pub mod tenant;
pub mod terminal;
mod trace;
pub mod transport;
mod upload;
mod usage;
mod wait;
mod workflows;

use std::borrow::Cow;
use std::ffi::OsString;
use std::io::{self, Write};
use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;

use clap::{ArgMatches, Command};

pub use cli::{Globals, command, is_available};
pub use error::{Error, Signal};
pub use prompt::confirm;
pub use shared::name_both_spellings;
pub use shortcut::Program;

/// Runs `scm` with the program's arguments, the program name first, and returns its exit code.
///
/// If that name is `airs`, the arguments are read inside the airs domain (ADR 0001).
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    let program = Program::started_as(args.first());
    run_with(command(), args, |matches| cli::dispatch(program, matches))
}

/// Parses `args` against `root`, hands the matches to `dispatch` and reports any error.
///
/// `root` is the `scm` tree, and `dispatch` always gets matches of that tree: `airs runtime` gives it
/// the same ones as `scm airs runtime`.
pub fn run_with(
    root: Command,
    args: impl IntoIterator<Item = OsString>,
    dispatch: impl FnOnce(&ArgMatches) -> Result<(), Error>,
) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    panic::set_hook(Box::new(report_panic));
    let exit_code = match panic::catch_unwind(AssertUnwindSafe(|| execute(root, &args, dispatch))) {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            error.report();
            error.exit_code()
        }
        // Already reported.
        Err(_) => 1,
    };
    if let Err(error) = trace::finish(exit_code) {
        error.report();
    }
    ExitCode::from(exit_code)
}

/// Says where a panic happened, but not its message: that may quote any value the program holds.
fn report_panic(panic: &panic::PanicHookInfo<'_>) {
    let place = panic.location().map_or_else(String::new, |place| {
        format!(" at {}:{}", place.file(), place.line())
    });
    let _ = writeln!(
        io::stderr(),
        "error: scm has a bug{place}; please report it"
    );
}

fn execute(
    mut root: Command,
    args: &[OsString],
    dispatch: impl FnOnce(&ArgMatches) -> Result<(), Error>,
) -> Result<(), Error> {
    if let [_, flag] = args
        && (flag == "--version" || flag == "-V")
    {
        return output::write_data(&format!("{}\n", env!("CARGO_PKG_VERSION")));
    }
    let program = Program::started_as(args.first());
    let typed = args.get(1..).unwrap_or_default();
    if program == Program::Airs
        && let Some(error) = shortcut::find_other_domain(&root, typed)
    {
        return Err(error);
    }
    if let Some(error) = old_wordings::find(program, &root, typed) {
        return Err(error);
    }
    let mut args = Cow::Borrowed(args);
    if program == Program::Airs {
        // Help and errors come from this root, so they say `airs`.
        let Some(matches) = parse(program, &mut shortcut::root(&root), &args)? else {
            return Ok(());
        };
        args = Cow::Owned(shortcut::scm_args(&args, &matches));
    }
    match parse(program, &mut root, &args)? {
        Some(matches) => {
            // Only here, so one run writes one trace, though `airs` parses twice.
            start_trace(&root, &matches)?;
            dispatch(&matches)
        }
        None => Ok(()),
    }
}

/// Returns nothing if `args` asked for help, which this prints.
fn parse(
    program: Program,
    root: &mut Command,
    args: &[OsString],
) -> Result<Option<ArgMatches>, Error> {
    match root.try_get_matches_from_mut(args) {
        Ok(matches) if matches.get_flag(cli::VERSION) => Err(Error::Usage(
            "`--version` cannot be combined with other arguments".into(),
        )),
        Ok(matches) => Ok(Some(matches)),
        Err(error) if error.kind() == clap::error::ErrorKind::DisplayHelp => {
            output::write_data(&error.to_string()).map(|()| None)
        }
        Err(error) => {
            let is_unknown = error.kind() == clap::error::ErrorKind::InvalidSubcommand;
            let typed = args.get(1..).unwrap_or_default();
            let elsewhere = is_unknown.then(|| shared::only_in_other_domain(root, typed));
            Err(elsewhere
                .flatten()
                .unwrap_or_else(|| usage::describe(program, &error)))
        }
    }
}

/// Starts the debug trace if `--debug` was given and the command does something. Without the trace
/// the command does not run, because the user asked for one.
fn start_trace(root: &Command, matches: &ArgMatches) -> Result<(), Error> {
    let (mut command, mut matches) = (root, matches);
    let mut name = root.get_name().to_owned();
    while let Some((word, inner)) = matches.subcommand()
        && let Some(found) = command.find_subcommand(word)
    {
        (command, matches) = (found, inner);
        name = format!("{name} {}", found.get_name());
    }
    let globals = Globals::from_matches(matches);
    if globals.debug && is_available(command) {
        let path = trace::start(&name)?;
        output::Output::new(&globals).status(&format!("debug trace: {}", path.display()));
    }
    Ok(())
}
