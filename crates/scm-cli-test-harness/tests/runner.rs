//! The sandbox and the runner, exercised with the probe binary.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{HarnessError, Runner, Sandbox, Signal};

const PROBE: &str = env!("CARGO_BIN_EXE_harness-probe");

fn probe<'a>(sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
    Runner::new(sandbox, PROBE).args(args)
}

#[test]
fn the_sandbox_is_private_and_removed_afterwards() {
    let sandbox = Sandbox::new().unwrap();
    let root = sandbox.root().to_owned();

    for directory in [sandbox.root(), sandbox.home(), sandbox.config_home()] {
        let mode = directory.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", directory.display());
        assert!(directory.starts_with(&root));
    }

    let file = sandbox
        .write_config("tenants/example.toml", "x = 1\n")
        .unwrap();
    assert_eq!(
        file,
        sandbox.config_home().join("scm-cli/tenants/example.toml")
    );
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let parent = file.parent().unwrap().metadata().unwrap();
    assert_eq!(parent.permissions().mode() & 0o777, 0o700);

    drop(sandbox);
    assert!(!root.exists());
}

#[test]
fn config_files_cannot_be_written_outside_the_sandbox() {
    let sandbox = Sandbox::new().unwrap();
    for path in ["../escape", "/tmp/escape", "a/../../escape", ""] {
        assert!(sandbox.write_config(path, "").is_err(), "{path}");
    }
}

/// The list is exact, so a variable that leaks in from the developer's shell fails the test.
#[test]
fn the_child_sees_only_the_sandbox_environment() {
    let sandbox = Sandbox::new().unwrap();
    let run = probe(&sandbox, &["environment"])
        .env("EXAMPLE", "a b=c")
        .run()
        .unwrap();

    let mut names = Vec::new();
    for line in run.stdout_text().lines() {
        let (name, value) = line.split_once('=').unwrap();
        names.push(name.to_owned());
        match name {
            "HOME" => assert_eq!(value, sandbox.home().to_str().unwrap()),
            "XDG_CONFIG_HOME" => assert_eq!(value, sandbox.config_home().to_str().unwrap()),
            "TMPDIR" => assert!(value.starts_with(sandbox.root().to_str().unwrap())),
            "EXAMPLE" => assert_eq!(value, "a b=c"),
            _ => {}
        }
    }
    names.sort();
    let expected = [
        "ALL_PROXY",
        "EXAMPLE",
        "HOME",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "TMPDIR",
        "XDG_CONFIG_HOME",
        "all_proxy",
        "http_proxy",
        "https_proxy",
        "no_proxy",
    ];
    assert_eq!(names, expected);
}

#[test]
fn the_folder_variables_can_be_broken_but_never_leave_the_sandbox() {
    let sandbox = Sandbox::new().unwrap();
    let environment = |runner: Runner<'_>| runner.run().unwrap().stdout_text().into_owned();
    let probe = || probe(&sandbox, &["environment"]);

    let bare = environment(probe().without_home().config_home(None::<&str>));
    assert!(!bare.contains("HOME="), "{bare}");
    let inside = sandbox.root().join("other");
    for value in ["", "relative", inside.to_str().unwrap()] {
        let shown = environment(probe().config_home(Some(value)));
        let line = format!("XDG_CONFIG_HOME={value}");
        assert!(shown.lines().any(|shown| shown == line), "{shown}");
    }
    let sideways = sandbox.root().join("../other");
    for value in ["/etc", "../..", sideways.to_str().unwrap()] {
        assert!(probe().config_home(Some(value)).run().is_err(), "{value}");
    }
}

#[test]
fn the_child_starts_inside_the_sandbox() {
    let sandbox = Sandbox::new().unwrap();
    let home = probe(&sandbox, &["home"]).run().unwrap();
    assert_eq!(
        home.stdout_text().trim_end(),
        sandbox.home().to_str().unwrap()
    );

    let directory = probe(&sandbox, &["directory"]).run().unwrap();
    let expected = sandbox.home().canonicalize().unwrap();
    assert_eq!(
        directory.stdout_text().trim_end(),
        expected.to_str().unwrap()
    );
}

#[test]
fn variables_that_hold_the_sandbox_together_cannot_be_replaced() {
    let sandbox = Sandbox::new().unwrap();
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "https_proxy",
        "NO_PROXY",
        "",
        "A=B",
    ] {
        let error = probe(&sandbox, &["home"])
            .env(name, "value")
            .run()
            .unwrap_err();
        assert!(matches!(error, HarnessError::Usage(_)), "{name}: {error}");
    }
}

/// More input and output than a pipe holds, so a runner that does not read and write at the same
/// time would hang.
#[test]
fn standard_input_reaches_the_child_and_output_is_captured() {
    let sandbox = Sandbox::new().unwrap();
    let input = vec![b'x'; 1 << 20];
    let run = probe(&sandbox, &["echo"])
        .stdin(input.clone())
        .run()
        .unwrap();

    assert_eq!(run.code(), Some(0));
    assert!(run.stdout() == input);
    assert_eq!(run.stderr(), b"done");
}

#[test]
fn standard_input_is_empty_unless_given() {
    let sandbox = Sandbox::new().unwrap();
    let run = probe(&sandbox, &["echo"]).run().unwrap();
    assert_eq!((run.code(), run.stdout()), (Some(0), &b""[..]));
}

/// The child may exit without reading its input. That is not a harness failure.
#[test]
fn unread_standard_input_is_not_an_error() {
    let sandbox = Sandbox::new().unwrap();
    let run = probe(&sandbox, &["exit", "7"])
        .stdin(vec![0; 1 << 20])
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(7));
    assert_eq!(run.signal(), None);
}

#[test]
fn the_airs_link_starts_the_same_binary_under_that_name() {
    let sandbox = Sandbox::new().unwrap();
    for _ in 0..2 {
        let run = probe(&sandbox, &["name"])
            .through_airs_link()
            .run()
            .unwrap();
        assert!(run.stdout_text().trim_end().ends_with("/airs"));
    }
    let run = probe(&sandbox, &["name"]).run().unwrap();
    assert_eq!(run.stdout_text().trim_end(), PROBE);
}

#[test]
fn the_airs_link_is_not_reused_for_another_binary() {
    let sandbox = Sandbox::new().unwrap();
    probe(&sandbox, &["name"])
        .through_airs_link()
        .run()
        .unwrap();
    let error = Runner::new(&sandbox, "/bin/sh")
        .through_airs_link()
        .run()
        .unwrap_err();
    assert!(matches!(error, HarnessError::Usage(_)), "{error}");
}

#[test]
fn a_child_that_runs_too_long_is_stopped() {
    let sandbox = Sandbox::new().unwrap();
    let started = Instant::now();
    let error = probe(&sandbox, &["sleep"])
        .timeout(Duration::from_millis(300))
        .run()
        .unwrap_err();
    assert!(matches!(error, HarnessError::Timeout(_)), "{error}");
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn signals_reach_the_child() {
    let sandbox = Sandbox::new().unwrap();
    let running = probe(&sandbox, &["sleep"]).start().unwrap();
    running.signal(Signal::Terminate).unwrap();
    let run = running.finish().unwrap();
    assert_eq!((run.code(), run.signal()), (None, Some(15)));
}

/// A shell without job control ignores `SIGINT` in what it starts behind a `&`, such as these tests.
#[test]
fn signals_reach_the_child_where_the_tests_ignore_them() {
    let these_tests = std::env::current_exe().unwrap();
    for test in [
        "signals_reach_the_child",
        "a_test_can_wait_for_a_line_on_standard_error",
    ] {
        let run = Command::new("/bin/sh")
            .args(["-c", r#"trap '' INT TERM; exec "$@""#, "sh"])
            .arg(&these_tests)
            .args(["--exact", test])
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&run.stdout);
        assert!(output.contains("1 passed"), "{output}");
    }
}

#[test]
fn a_test_can_wait_for_a_line_on_standard_error() {
    let sandbox = Sandbox::new().unwrap();
    let mut running = Runner::new(&sandbox, "/bin/sh")
        .args(["-c", "echo first >&2; echo ready >&2; exec sleep 600"])
        .start()
        .unwrap();
    running.wait_for_stderr("ready\n").unwrap();
    running.signal(Signal::Interrupt).unwrap();
    let run = running.finish().unwrap();
    assert_eq!(run.signal(), Some(2));
    assert_eq!(run.stderr(), b"first\nready\n");
}

/// The first part is there before the child writes the second, for which it waits.
#[test]
fn a_test_can_wait_for_a_part_of_standard_output() {
    let sandbox = Sandbox::new().unwrap();
    let mut running = Runner::new(&sandbox, "/bin/sh")
        .args([
            "-c",
            "printf one; while [ ! -e go ]; do sleep 0.05; done; printf two",
        ])
        .start()
        .unwrap();
    running.wait_for_stdout("one").unwrap();
    std::fs::write(sandbox.home().join("go"), "").unwrap();
    running.wait_for_stdout("two").unwrap();
    assert_eq!(running.finish().unwrap().stdout(), b"onetwo");
}

#[test]
fn waiting_for_a_line_that_never_comes_fails() {
    let sandbox = Sandbox::new().unwrap();
    let mut ended = probe(&sandbox, &["exit", "0"]).start().unwrap();
    let error = ended.wait_for_stderr("ready").unwrap_err();
    assert!(matches!(error, HarnessError::Usage(_)), "{error}");

    let mut silent = probe(&sandbox, &["sleep"])
        .timeout(Duration::from_millis(300))
        .start()
        .unwrap();
    let error = silent.wait_for_stderr("ready").unwrap_err();
    assert!(matches!(error, HarnessError::Timeout(_)), "{error}");
}

/// Copies that every child inherits, as a copy without close-on-exec does. There are enough for numbers with
/// two digits, which not every shell can close.
fn inheritable(descriptor: impl AsFd) -> nix::Result<Vec<OwnedFd>> {
    (0..12).map(|_| nix::unistd::dup(&descriptor)).collect()
}

#[test]
fn the_child_gets_no_descriptor_but_its_three_streams() {
    let sandbox = Sandbox::new().unwrap();
    let (_reader, writer) = std::io::pipe().unwrap();
    let _copies = inheritable(&writer).unwrap();
    let run = probe(&sandbox, &["descriptors"]).run().unwrap();
    assert_eq!(run.stdout_text(), "/dev/fd/0\n/dev/fd/1\n/dev/fd/2\n");
}

/// Or a test that waits for the end of its pipe would wait for the child of another test.
#[test]
fn a_running_child_does_not_hold_a_pipe_of_a_test_open() {
    let sandbox = Sandbox::new().unwrap();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let copies = inheritable(&writer).unwrap();
    let mut running = Runner::new(&sandbox, "/bin/sh")
        .args(["-c", "echo ready; exec sleep 600"])
        .start()
        .unwrap();
    running.wait_for_stdout("ready\n").unwrap();
    drop((writer, copies));

    let (ended, end) = mpsc::channel();
    thread::spawn(move || ended.send(reader.read(&mut [0]).unwrap()));
    assert_eq!(end.recv_timeout(Duration::from_secs(20)), Ok(0));
}

/// The child starts through other programs, none of which may change what it gets.
#[test]
fn arguments_and_variables_reach_the_child_unchanged() {
    let sandbox = Sandbox::new().unwrap();
    let texts = [
        &b"a  b"[..],
        b"",
        b"'\"\\$HOME`*",
        b"\nline\n\n",
        b"-i",
        b"--",
        b"A=B",
        b"\xff\xfe\x01\x7f",
    ];
    for text in texts {
        let run = Runner::new(&sandbox, "/bin/sh")
            .args(["-c", r#"printf '%s|' "$EXAMPLE" "$@""#, "sh"])
            .args(texts.map(OsStr::from_bytes))
            .env("EXAMPLE", OsStr::from_bytes(text))
            .run()
            .unwrap();
        let expected = [&[text], &texts[..], &[b""]].concat().join(&b'|');
        assert_eq!(run.stdout(), expected);
    }
}

/// The child holds the only other end of the pipe, so the pipe closes when the child has ended.
#[test]
fn dropping_a_running_child_ends_it() {
    let sandbox = Sandbox::new().unwrap();
    let (mut output, child_output) = std::io::pipe().unwrap();
    let running = probe(&sandbox, &["sleep"])
        .stdout_to(File::from(OwnedFd::from(child_output)))
        .start()
        .unwrap();

    let started = Instant::now();
    drop(running);
    assert_eq!(output.read(&mut [0]).unwrap(), 0);
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// It may be killed at the moment in which the guard has seen that a thread stopped, but has not looked at it yet.
#[test]
fn a_busy_child_with_another_thread_can_be_dropped() {
    let (done, waiting) = mpsc::channel();
    // A thread of its own, so that a drop that hangs fails the test and does not keep it.
    let children = thread::spawn(move || {
        let sandbox = Sandbox::new().unwrap();
        for _ in 0..150 {
            let mut running = probe(&sandbox, &["stay-busy"]).start().unwrap();
            running.wait_for_stdout("busy").unwrap();
            drop(running);
            done.send(()).unwrap();
        }
    });
    for number in 0..150 {
        let dropped = waiting.recv_timeout(Duration::from_secs(20));
        assert!(dropped.is_ok(), "child {number}: {dropped:?}");
    }
    // It still has to remove its folder.
    children.join().unwrap();
}

/// The end of a child kills its other threads, also one that the guard is looking at.
#[test]
fn a_child_may_end_while_its_threads_are_busy() {
    let sandbox = Sandbox::new().unwrap();
    for _ in 0..200 {
        let run = probe(&sandbox, &["exit-with-busy-threads"]).run().unwrap();
        assert_eq!(run.code(), Some(0));
    }
}

/// The guard cannot pass on a real-time signal, so the run fails, and says why.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn a_real_time_signal_is_named_as_the_cause() {
    let sandbox = Sandbox::new().unwrap();
    let error = Runner::new(&sandbox, "/bin/sh")
        .args(["-c", "kill -40 $$"])
        .run()
        .unwrap_err();
    assert!(matches!(error, HarnessError::Guard(_)), "{error}");
    assert!(error.to_string().contains("real-time signal"), "{error}");
}

/// A process the child leaves behind keeps its output pipes open. It is ended with the child.
#[cfg(target_os = "linux")]
#[test]
fn processes_left_behind_are_stopped() {
    let sandbox = Sandbox::new().unwrap();
    let started = Instant::now();
    let run = probe(&sandbox, &["spawn-and-leave", "sleep"])
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(0));
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_missing_binary_is_reported() {
    let sandbox = Sandbox::new().unwrap();
    let missing = sandbox.root().join("missing");
    assert!(matches!(
        Runner::new(&sandbox, missing).run().unwrap_err(),
        HarnessError::Io(..)
    ));
}

#[test]
fn failure_messages_leave_out_arguments_input_and_output() {
    let sandbox = Sandbox::new().unwrap();
    let error = probe(&sandbox, &["sleep", "example-secret"])
        .env("HOME", "example-secret")
        .stdin("example-secret")
        .run()
        .unwrap_err();
    assert!(!format!("{error} {error:?}").contains("example-secret"));

    let run = probe(&sandbox, &["echo"])
        .stdin("example-secret")
        .run()
        .unwrap();
    assert!(!format!("{run:?}").contains("example-secret"));
}
