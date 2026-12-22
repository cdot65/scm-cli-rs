//! Test-only program, never shipped: `scm` as it is. `tests/tenant.rs` needs it next to
//! `in-terminal`, because Cargo tells the tests of a package only where its own programs are.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    scm_cli::run(std::env::args_os())
}
