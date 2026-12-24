//! Exit codes, signals and output of commands that do real work. No shipped command does any yet, so
//! these run the probe program, which adds a `probe` command to the library's own entry point.

use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox, Signal};

const PROBE: &str = env!("CARGO_BIN_EXE_scm-cli-probe");

fn run(args: &[&str]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, PROBE).args(args).run()
}

struct Stopped {
    code: Option<i32>,
    stderr: String,
    waited: Duration,
}

/// Starts `probe <mode>`, waits until it says it is busy, sends each signal and waits for the end.
/// Nobody reads its standard output.
fn signal(mode: &str, signals: &[Signal]) -> Result<Stopped, HarnessError> {
    let sandbox = Sandbox::new()?;
    let (_unread, stdout) =
        std::io::pipe().map_err(|error| HarnessError::Io("create a pipe", error))?;
    let mut running = Runner::new(&sandbox, PROBE)
        .args(["probe", mode])
        .stdout_to(OwnedFd::from(stdout).into())
        .start()?;
    running.wait_for_stderr("busy\n")?;

    let start = Instant::now();
    for (index, signal) in signals.iter().enumerate() {
        if index > 0 {
            // Two pending signals of one kind would merge into one.
            std::thread::sleep(Duration::from_millis(200));
        }
        running.signal(*signal)?;
    }
    let run = running.finish()?;
    Ok(Stopped {
        code: run.code(),
        stderr: run.stderr_text().into_owned(),
        waited: start.elapsed(),
    })
}

#[test]
fn a_signal_cancels_the_request_in_flight() {
    for (sent, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let stopped = signal("request", &[sent]).unwrap();

        assert_eq!(stopped.code, Some(code), "{sent:?}: {}", stopped.stderr);
        // The SDK dropped the request because the session was cancelled, not because the process died.
        assert!(
            stopped.stderr.contains("request dropped\n"),
            "{}",
            stopped.stderr
        );
        assert!(
            stopped.stderr.contains("error: interrupted"),
            "{}",
            stopped.stderr
        );
        // It only read, so nothing can have changed.
        assert!(
            !stopped.stderr.contains("may already have acted"),
            "{}",
            stopped.stderr
        );
        assert!(
            stopped.waited < Duration::from_secs(2),
            "{:?}",
            stopped.waited
        );
    }
}

#[test]
fn a_command_that_ignores_cancellation_is_stopped_anyway() {
    for (sent, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let stopped = signal("blocked", &[sent]).unwrap();
        assert_eq!(stopped.code, Some(code), "{sent:?}");
        assert!(
            stopped.waited < Duration::from_secs(10),
            "{:?}",
            stopped.waited
        );
    }
}

#[test]
fn a_second_signal_stops_at_once_with_the_code_of_the_first() {
    for (sent, code) in [
        ([Signal::Interrupt, Signal::Interrupt], 130),
        ([Signal::Interrupt, Signal::Terminate], 130),
        ([Signal::Terminate, Signal::Interrupt], 143),
    ] {
        let stopped = signal("blocked", &sent).unwrap();
        assert_eq!(stopped.code, Some(code), "{sent:?}");
        assert!(
            stopped.waited < Duration::from_millis(1500),
            "{sent:?}: {:?}",
            stopped.waited
        );
    }
}

#[test]
fn a_signal_after_the_asynchronous_work_stops_at_once() {
    for (sent, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let stopped = signal("unread", &[sent]).unwrap();
        assert_eq!(stopped.code, Some(code), "{sent:?}: {}", stopped.stderr);
        assert!(
            stopped.waited < Duration::from_millis(1500),
            "{sent:?}: {:?}",
            stopped.waited
        );
    }
}

#[test]
fn no_new_work_starts_after_a_signal() {
    let stopped = signal("again", &[Signal::Interrupt]).unwrap();
    assert_eq!(stopped.code, Some(130));
    // A second request would say it is busy again.
    assert_eq!(
        stopped.stderr,
        "busy\nrequest dropped\nerror: interrupted\n"
    );
}

#[test]
fn a_blocking_call_left_running_does_not_delay_the_exit() {
    let start = Instant::now();
    let output = run(&["probe", "leftover"]).unwrap();
    assert_eq!(output.code(), Some(0));
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn an_operational_error_exits_1_with_nothing_on_standard_output() {
    for format in ["pretty", "table", "json"] {
        let output = run(&["probe", "fail", "--output", format]).unwrap();

        assert_eq!(output.code(), Some(1), "{format}");
        assert_eq!(output.stdout(), b"", "{format}");
        assert_eq!(
            output.stderr(),
            b"error: the probe failed\\n\\u{1b}[31m\n",
            "{format}"
        );
    }
}

#[test]
fn json_output_is_only_json_wherever_the_flag_is_written() {
    let cases: [&[&str]; 3] = [
        &["--output", "json", "probe", "data"],
        &["probe", "--output=json", "data"],
        &["probe", "data", "--output", "json"],
    ];
    for args in cases {
        let output = run(args).unwrap();
        let stdout = output.stdout_text();
        let items: serde_json::Value = serde_json::from_str(&stdout).unwrap();

        assert_eq!(output.code(), Some(0), "{args:?}");
        assert_eq!(items[0]["name"], "evil\u{1b}]0;title\u{7}", "{args:?}");
        assert_eq!(output.stderr(), b"reading \\u{1b}[2J\n", "{args:?}");
    }
}

#[test]
fn quiet_hides_status_but_not_data_or_errors() {
    let output = run(&["--quiet", "probe", "data"]).unwrap();
    assert!(!output.stdout().is_empty());
    assert_eq!(output.stderr(), b"");

    let output = run(&["probe", "fail", "--quiet"]).unwrap();
    assert!(output.stderr().starts_with(b"error: "));
}

#[test]
fn control_characters_never_reach_the_terminal() {
    for format in ["pretty", "table"] {
        let output = run(&["probe", "data", "--output", format]).unwrap();
        let stdout = output.stdout_text();

        assert_eq!(output.code(), Some(0), "{format}");
        assert!(
            stdout.contains(r"evil\u{1b}]0;title\u{7}"),
            "{format}: {stdout}"
        );
        assert!(
            stdout.chars().all(|c| c == '\n' || !c.is_control()),
            "{format}"
        );
    }
}
