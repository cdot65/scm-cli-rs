//! The `scm` command line.
#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::process::ExitCode;

const OPERATIONAL_ERROR: u8 = 1;
const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [flag] = args.as_slice()
        && (flag == "--version" || flag == "-V")
    {
        return match write_data(&format!("{}\n", env!("CARGO_PKG_VERSION"))) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report(
                &format!("error: cannot write to standard output: {error}"),
                OPERATIONAL_ERROR,
            ),
        };
    }

    // The arguments are not repeated, because one of them may be a secret typed by mistake.
    report("usage: scm --version", USAGE_ERROR)
}

/// Writes `text` to standard output. The flush makes a failed write show up here, not get lost at exit.
fn write_data(text: &str) -> io::Result<()> {
    let mut out = io::stdout();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Writes `message` to standard error and returns `code`. A failed write is ignored, because there
/// is nowhere left to report it; the exit code still tells the caller.
fn report(message: &str, code: u8) -> ExitCode {
    let _ = writeln!(io::stderr(), "{message}");
    ExitCode::from(code)
}
