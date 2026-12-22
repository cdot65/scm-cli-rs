//! Runs the built `scm` binary and checks standard output, standard error and the exit code.

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

fn scm(args: &[&str]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, SCM).args(args).run()
}

#[test]
fn version_flags_print_only_the_bare_version() {
    let expected = format!("{}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let output = scm(&[flag]).unwrap();

        assert_eq!(output.code(), Some(0), "{flag}");
        assert_eq!(output.stdout(), expected.as_bytes(), "{flag}");
        assert_eq!(output.stderr(), b"", "{flag}");
    }
}

#[test]
fn usage_errors_exit_2_and_leave_standard_output_empty() {
    let cases: [&[&str]; 4] = [
        &[],
        &["--no-such-flag"],
        &["no-such-domain"],
        &["--version", "extra"],
    ];
    for args in cases {
        let output = scm(args).unwrap();

        assert_eq!(output.code(), Some(2), "{args:?}");
        assert_eq!(output.stdout(), b"", "{args:?}");
        assert!(!output.stderr().is_empty(), "{args:?}");
    }
}

#[test]
fn usage_errors_do_not_repeat_the_arguments() {
    let output = scm(&["--token=example-secret"]).unwrap();

    assert_eq!(output.code(), Some(2));
    assert!(!output.stderr_text().contains("example-secret"));
}

/// A full disk must not look like success, and must not panic.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_to_standard_output_exits_1() {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let sandbox = Sandbox::new().unwrap();
    let output = Runner::new(&sandbox, SCM)
        .args(["--version"])
        .stdout_to(full)
        .run()
        .unwrap();

    assert_eq!(output.code(), Some(1));
    assert!(!output.stderr().is_empty());
}

/// `airs` is a link to `scm`. It has no commands of its own yet.
#[test]
fn the_airs_link_prints_the_version_too() {
    let sandbox = Sandbox::new().unwrap();
    let output = Runner::new(&sandbox, SCM)
        .through_airs_link()
        .args(["--version"])
        .run()
        .unwrap();

    assert_eq!(output.code(), Some(0));
    assert_eq!(output.stdout(), scm(&["--version"]).unwrap().stdout());
}
