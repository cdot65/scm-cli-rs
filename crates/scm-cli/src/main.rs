//! The `scm` command line. Everything is in the library, so other programs and tests can use it.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    scm_cli::run(std::env::args_os())
}
