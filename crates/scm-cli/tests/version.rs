//! Runs the built `scm` binary and checks standard output, standard error and the exit code.

use std::process::{Command, Output};

fn scm(args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_scm")).args(args).output()
}

#[test]
fn version_flags_print_only_the_bare_version() {
    let expected = format!("{}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let output = scm(&[flag]).unwrap();

        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert_eq!(output.stdout, expected.as_bytes(), "{flag}");
        assert_eq!(output.stderr, b"", "{flag}");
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

        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(output.stdout, b"", "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn usage_errors_do_not_repeat_the_arguments() {
    let output = scm(&["--token=example-secret"]).unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("example-secret"));
}

/// A full disk must not look like success, and must not panic.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_to_standard_output_exits_1() {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_scm"))
        .arg("--version")
        .stdout(full)
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}
