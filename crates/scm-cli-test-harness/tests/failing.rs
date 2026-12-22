//! What a developer sees when a test fails on an assertion of its own, before it gets to `verify` or
//! `finish`. Each test here runs itself again in a process where it is to fail, and reads the output.

use std::io;
use std::process::Command;

use scm_cli_test_harness::{Expect, Fixture, Reply};

const FAIL: &str = "SCM_CLI_TEST_HARNESS_FAIL";

fn is_to_fail() -> bool {
    std::env::var_os(FAIL).is_some()
}

/// Runs one test of this file so that it fails, and returns what it wrote to standard error.
fn failure_of(test: &str) -> io::Result<String> {
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", test, "--nocapture"])
        .env(FAIL, "1")
        .output()?;
    if output.status.success() {
        return Err(io::Error::other("the test did not fail"));
    }
    Ok(String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn the_fixture_reports_what_went_wrong() {
    if is_to_fail() {
        let fixture = Fixture::start().unwrap();
        fixture.secret("example-secret");
        fixture.expect(Expect::get("/never/example-secret"), Reply::empty(200));
        panic!("the test's own assertion");
    }
    let shown = failure_of("the_fixture_reports_what_went_wrong").unwrap();
    assert!(shown.contains("the test's own assertion"), "{shown}");
    assert!(shown.contains("GET /never/[redacted]"), "{shown}");
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn the_runner_reports_attempts_to_leave_the_machine() {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::OwnedFd;

    use scm_cli_test_harness::{Runner, Sandbox};

    if is_to_fail() {
        let sandbox = Sandbox::new().unwrap();
        let (mut output, child_output) = io::pipe().unwrap();
        let _running = Runner::new(&sandbox, env!("CARGO_BIN_EXE_harness-probe"))
            .args(["tcp", "255.255.255.255:443"])
            .stdout_to(File::from(OwnedFd::from(child_output)))
            .start()
            .unwrap();
        // The pipe closes when the guard has ended the child.
        assert_eq!(output.read(&mut [0]).unwrap(), 0);
        panic!("the test's own assertion");
    }
    let shown = failure_of("the_runner_reports_attempts_to_leave_the_machine").unwrap();
    assert!(shown.contains("the test's own assertion"), "{shown}");
    assert!(shown.contains("255.255.255.255:443"), "{shown}");
}
