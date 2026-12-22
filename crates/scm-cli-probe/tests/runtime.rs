//! Exit codes, signals and output of commands that do real work. No shipped command does any yet, so
//! these run the probe program, which adds a `probe` command to the library's own entry point.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn probe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_scm-cli-probe"))
}

fn run(args: &[&str]) -> std::io::Result<Output> {
    probe().args(args).output()
}

struct Stopped {
    code: Option<i32>,
    stderr: String,
    waited: Duration,
}

/// Starts `probe <mode>`, waits until it says it is busy, sends each signal and waits for the end.
/// Nobody reads its standard output.
#[cfg(unix)]
fn signal(mode: &str, signals: &[&str]) -> std::io::Result<Stopped> {
    let mut child = probe()
        .args(["probe", mode])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pipe = child.stderr.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let mut reader = BufReader::new(pipe);
    let mut stderr = String::new();
    reader.read_line(&mut stderr)?;
    assert_eq!(stderr, "busy\n");

    let start = Instant::now();
    for (index, signal) in signals.iter().enumerate() {
        if index > 0 {
            // Two pending signals of one kind would merge into one.
            std::thread::sleep(Duration::from_millis(200));
        }
        // The shell's own `kill`, so no extra package is needed.
        let kill = format!("kill -{signal} {}", child.id());
        assert!(Command::new("sh").args(["-c", &kill]).status()?.success());
    }
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(15) {
            // Fails the test, because a killed program has no exit code.
            child.kill()?;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    reader.read_to_string(&mut stderr)?;
    let code = child.wait()?.code();
    Ok(Stopped {
        code,
        stderr,
        waited: start.elapsed(),
    })
}

#[cfg(unix)]
#[test]
fn a_signal_cancels_the_request_in_flight() {
    for (name, code) in [("INT", 130), ("TERM", 143)] {
        let stopped = signal("request", &[name]).unwrap();

        assert_eq!(stopped.code, Some(code), "{name}: {}", stopped.stderr);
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
        assert!(
            stopped.stderr.contains("may already have acted"),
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

#[cfg(unix)]
#[test]
fn a_command_that_ignores_cancellation_is_stopped_anyway() {
    for (name, code) in [("INT", 130), ("TERM", 143)] {
        let stopped = signal("blocked", &[name]).unwrap();
        assert_eq!(stopped.code, Some(code), "{name}");
        assert!(
            stopped.waited < Duration::from_secs(10),
            "{:?}",
            stopped.waited
        );
    }
}

#[cfg(unix)]
#[test]
fn a_second_signal_stops_at_once_with_the_code_of_the_first() {
    for (names, code) in [
        (["INT", "INT"], 130),
        (["INT", "TERM"], 130),
        (["TERM", "INT"], 143),
    ] {
        let stopped = signal("blocked", &names).unwrap();
        assert_eq!(stopped.code, Some(code), "{names:?}");
        assert!(
            stopped.waited < Duration::from_millis(1500),
            "{names:?}: {:?}",
            stopped.waited
        );
    }
}

#[cfg(unix)]
#[test]
fn a_signal_after_the_asynchronous_work_stops_at_once() {
    for (name, code) in [("INT", 130), ("TERM", 143)] {
        let stopped = signal("unread", &[name]).unwrap();
        assert_eq!(stopped.code, Some(code), "{name}: {}", stopped.stderr);
        assert!(
            stopped.waited < Duration::from_millis(1500),
            "{name}: {:?}",
            stopped.waited
        );
    }
}

#[cfg(unix)]
#[test]
fn no_new_work_starts_after_a_signal() {
    let stopped = signal("again", &["INT"]).unwrap();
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
    assert_eq!(output.status.code(), Some(0));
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

        assert_eq!(output.status.code(), Some(1), "{format}");
        assert_eq!(output.stdout, b"", "{format}");
        assert_eq!(
            output.stderr, b"error: the probe failed\\n\\u{1b}[31m\n",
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
        let stdout = String::from_utf8(output.stdout).unwrap();
        let items: serde_json::Value = serde_json::from_str(&stdout).unwrap();

        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert_eq!(items[0]["name"], "evil\u{1b}]0;title\u{7}", "{args:?}");
        assert_eq!(output.stderr, b"reading \\u{1b}[2J\n", "{args:?}");
    }
}

#[test]
fn quiet_hides_status_but_not_data_or_errors() {
    let output = run(&["--quiet", "probe", "data"]).unwrap();
    assert!(!output.stdout.is_empty());
    assert_eq!(output.stderr, b"");

    let output = run(&["probe", "fail", "--quiet"]).unwrap();
    assert!(output.stderr.starts_with(b"error: "));
}

#[test]
fn control_characters_never_reach_the_terminal() {
    for format in ["pretty", "table"] {
        let output = run(&["probe", "data", "--output", format]).unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();

        assert_eq!(output.status.code(), Some(0), "{format}");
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
