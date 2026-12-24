//! No secret reaches the user or a debug trace, whatever a command does with it. The probe program
//! writes what the API answers as status, data and error, and the fixture repeats the secrets in it.

use std::error::Error;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::{Value, json};

type Outcome<T> = Result<T, Box<dyn Error>>;

const PROBE: &str = env!("CARGO_BIN_EXE_scm-cli-probe");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

/// Looks different in JSON, in a URL and in a form. The SDK accepts no backslash or control character
/// in a path; the tests in `redact.rs` cover those.
const CLIENT_SECRET: &str = "s3\"cr/et+val%ue é🔥";
const IN_FORM: &str = "s3%22cr%2Fet%2Bval%25ue+%C3%A9%F0%9F%94%A5";
const IN_PATH: &str = "s3%22cr%2Fet%2Bval%25ue%20%C3%A9%F0%9F%94%A5";

struct Api {
    fixture: Fixture,
    tenant: TestTenant,
}

/// An API that signs the probe in and then refuses its request, repeating every secret it was sent.
fn api() -> Result<Api, HarnessError> {
    let fixture = Fixture::start()?;
    let mut tenant = fixture.tenant();
    tenant.client_secret = CLIENT_SECRET.into();
    fixture.secret(CLIENT_SECRET);
    fixture.expect_token(&tenant);
    fixture.expect(
        Expect::get(format!("/things/{IN_PATH}"))
            .query("key", CLIENT_SECRET)
            .bearer(&tenant.access_token),
        Reply::json(
            400,
            json!({
                "message": format!("body-marker: {CLIENT_SECRET} is wrong"),
                "nested": json!({"secret": CLIENT_SECRET}).to_string(),
                "url": format!("/things/{IN_PATH}?key={IN_FORM}&other=1"),
                "headers": [
                    format!("Bearer {}", tenant.access_token),
                    format!("Basic {}", basic(&tenant)),
                ],
                CLIENT_SECRET: true,
            }),
        ),
    );
    Ok(Api { fixture, tenant })
}

fn basic(tenant: &TestTenant) -> String {
    STANDARD.encode(format!("{}:{IN_FORM}", tenant.client_id))
}

impl Api {
    fn echo<'a>(&self, sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
        Runner::new(sandbox, PROBE)
            .args(["probe", "echo", "--secret-stdin"])
            .args(["--api", &self.fixture.url()])
            .args(["--token-url", &self.fixture.token_url()])
            .args(["--client-id", &self.tenant.client_id])
            .args(["--tsg-id", &self.tenant.tsg_id])
            .args(args)
            .stdin(format!("{CLIENT_SECRET}\n"))
    }

    /// Every way in which a secret was sent or repeated.
    fn secrets(&self) -> [String; 6] {
        let in_json = Value::from(CLIENT_SECRET).to_string();
        [
            CLIENT_SECRET.into(),
            in_json.trim_matches('"').into(),
            IN_FORM.into(),
            IN_PATH.into(),
            self.tenant.access_token.clone(),
            basic(&self.tenant),
        ]
    }

    #[track_caller]
    fn assert_hidden(&self, what: &str, text: &str) {
        for (index, secret) in self.secrets().iter().enumerate() {
            assert!(!text.contains(secret), "secret {index} is in {what}");
        }
    }
}

fn traces(sandbox: &Sandbox) -> PathBuf {
    sandbox.home().join(".local/state/scm-cli/traces")
}

/// The path, the events and the text of the only trace.
fn trace(sandbox: &Sandbox) -> Outcome<(PathBuf, Vec<Value>, String)> {
    let files = fs::read_dir(traces(sandbox))?.collect::<Result<Vec<_>, _>>()?;
    let [file] = files.as_slice() else {
        return Err(format!("{} traces", files.len()).into());
    };
    let text = fs::read_to_string(file.path())?;
    let events = text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    Ok((file.path(), events, text))
}

fn mode(path: &Path) -> Outcome<u32> {
    Ok(fs::symlink_metadata(path)?.mode() & 0o7777)
}

fn stderr(run: &Run) -> String {
    run.stderr_text().into_owned()
}

#[test]
fn a_secret_that_the_api_repeats_reaches_no_output_and_no_trace() {
    for format in ["pretty", "table", "json"] {
        let (sandbox, api) = (Sandbox::new().unwrap(), api().unwrap());

        let run = api
            .echo(&sandbox, &["--debug", "--output", format])
            .run()
            .unwrap();
        let (stdout, stderr) = (run.stdout_text(), stderr(&run));
        let (file, _, trace) = trace(&sandbox).unwrap();

        assert_eq!(run.code(), Some(1), "{format}");
        api.assert_hidden("standard output", &stdout);
        api.assert_hidden("standard error", &stderr);
        api.assert_hidden("the trace", &trace);
        // The probe did write all of it: this is not a test of an empty output.
        assert!(stdout.matches("[redacted]").count() >= 6, "{stdout}");
        assert!(stdout.contains("body-marker: [redacted] is wrong"));
        for line in ["the API said ", "error: "] {
            let line = stderr.lines().find(|text| text.starts_with(line)).unwrap();
            assert!(line.contains("body-marker: [redacted] is wrong"), "{line}");
        }
        assert!(stderr.contains(&format!("debug trace: {}\n", file.display())));
        if format == "json" {
            let data: Value = serde_json::from_str(&stdout).unwrap();
            assert_eq!(data["json"]["[redacted]"], true);
            assert_eq!(data["json"]["headers"][1], "Basic [redacted]");
        }
        api.fixture.verify().unwrap();
    }
}

#[test]
fn a_trace_is_private_and_names_each_request_but_not_its_query_or_the_answer() {
    let (sandbox, api) = (Sandbox::new().unwrap(), api().unwrap());

    api.echo(&sandbox, &["--debug"]).run().unwrap();
    let (file, events, text) = trace(&sandbox).unwrap();

    assert_eq!(mode(&file).unwrap(), 0o600);
    assert_eq!(mode(&traces(&sandbox)).unwrap(), 0o700);
    let names: Vec<_> = events.iter().map(|event| &event["event"]).collect();
    assert_eq!(
        names,
        ["start", "request", "response", "request", "response", "end"]
    );
    assert!(events.iter().all(|event| event["time"].is_string()));
    assert_eq!(events[0]["command"], "scm probe echo");
    assert_eq!(events[1]["method"], "POST");
    assert_eq!(events[3]["path"], "/things/[redacted]");
    assert_eq!(events[4]["status"], 400);
    assert_eq!(events[4]["request"], events[3]["request"]);
    assert_eq!(events[5]["exit_code"], 1);
    // `key=` and `other=` are in the URLs, `body-marker` and `expires_in` in the answers.
    for left_out in ["?", "key", "other", "body-marker", "expires_in", "Bearer"] {
        assert!(!text.contains(left_out), "{left_out}: {text}");
    }
    api.fixture.verify().unwrap();
}

#[test]
fn no_trace_is_written_unless_asked_for() {
    let (sandbox, api) = (Sandbox::new().unwrap(), api().unwrap());
    let run = api.echo(&sandbox, &[]).run().unwrap();
    assert_eq!(run.code(), Some(1));
    assert!(!stderr(&run).contains("debug trace"));
    assert!(!sandbox.home().join(".local").exists());
}

#[test]
fn quiet_hides_the_path_of_the_trace_but_still_writes_it() {
    let (sandbox, api) = (Sandbox::new().unwrap(), api().unwrap());
    let run = api.echo(&sandbox, &["--debug", "--quiet"]).run().unwrap();
    assert_eq!(stderr(&run).lines().count(), 1, "{}", stderr(&run));
    assert!(stderr(&run).starts_with("error: "));
    assert_eq!(trace(&sandbox).unwrap().1.len(), 6);
}

#[test]
fn a_command_does_not_run_without_the_trace_it_was_asked_for() {
    let sandbox = Sandbox::new().unwrap();
    let elsewhere = sandbox.root().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::create_dir_all(sandbox.home().join(".local/state")).unwrap();
    symlink(&elsewhere, sandbox.home().join(".local/state/scm-cli")).unwrap();
    let fixture = Fixture::start().unwrap();
    let api = Api {
        tenant: fixture.tenant(),
        fixture,
    };

    let run = api.echo(&sandbox, &["--debug"]).run().unwrap();

    assert_eq!(run.code(), Some(1));
    assert_eq!(run.stdout(), b"");
    let link = sandbox.home().join(".local/state/scm-cli");
    assert_eq!(
        stderr(&run),
        format!(
            "error: cannot write a debug trace: {}: must be a folder, not a file or a symbolic link\n",
            link.display()
        )
    );
    assert_eq!(stderr(&run).lines().count(), 1, "{}", stderr(&run));
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    // Nothing was sent.
    api.fixture.verify().unwrap();
}

/// The names of the events in a trace, and the exit code in the last one.
fn outline(events: &[Value]) -> (Vec<&str>, Option<u64>) {
    let names = events.iter().filter_map(|event| event["event"].as_str());
    let code = events.last().and_then(|event| event["exit_code"].as_u64());
    (names.collect(), code)
}

#[test]
fn the_state_folder_can_be_moved_to_an_absolute_path() {
    let sandbox = Sandbox::new().unwrap();
    let moved = sandbox.root().join("state");
    for (variable, state) in [
        (moved.as_path(), moved.clone()),
        // A relative path is ignored.
        (Path::new("state"), sandbox.home().join(".local/state")),
    ] {
        let run = Runner::new(&sandbox, PROBE)
            .args(["probe", "data", "--debug"])
            .env("XDG_STATE_HOME", variable)
            .run()
            .unwrap();
        assert_eq!(run.code(), Some(0));
        let folder = state.join("scm-cli/traces");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let line = format!("debug trace: {}/", folder.display());
        assert!(stderr(&run).starts_with(&line), "{}", stderr(&run));
    }
    assert!(!sandbox.home().join("state").exists());
}

#[test]
fn a_request_that_fails_is_in_the_trace() {
    // Nothing listens on this port any more, but the open connection keeps it, so no listener of another
    // test gets it. The port of `client` would not do: Linux may give that one to the program as its own.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed = listener.local_addr().unwrap();
    let client = TcpStream::connect(closed).unwrap();
    let (held, _) = listener.accept().unwrap();
    drop(listener);
    let sandbox = Sandbox::new().unwrap();
    let url = format!("http://{closed}");

    let run = Runner::new(&sandbox, PROBE)
        .args(["probe", "echo", "--secret-stdin", "--debug"])
        .args(["--api", &url, "--token-url", &url])
        .args(["--client-id", "client", "--tsg-id", "1"])
        .stdin(CLIENT_SECRET)
        .run()
        .unwrap();
    drop((client, held));
    let (_, events, text) = trace(&sandbox).unwrap();

    assert_eq!(run.code(), Some(1));
    let failure = events.iter().find(|event| event["event"] == "failure");
    let failure = failure.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(failure["request"], events[1]["request"]);
    assert!(failure["milliseconds"].is_u64(), "{text}");
    assert!(
        failure["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty()),
        "{text}"
    );
    assert_eq!(outline(&events).1, Some(1));
}

#[test]
fn a_program_that_a_signal_ends_at_once_completes_its_trace() {
    // At a prompt.
    let sandbox = Sandbox::new().unwrap();
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([PROBE, "probe", "ask", "--debug"])
        .stdin("\u{3}")
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(130));
    let (_, events, _) = trace(&sandbox).unwrap();
    assert_eq!(outline(&events), (vec!["start", "end"], Some(130)));

    // In a command that does not stop by itself, by a second signal.
    let sandbox = Sandbox::new().unwrap();
    let mut running = Runner::new(&sandbox, PROBE)
        .args(["probe", "blocked", "--debug"])
        .start()
        .unwrap();
    running.wait_for_stderr("busy\n").unwrap();
    running.signal(Signal::Interrupt).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    running.signal(Signal::Terminate).unwrap();
    assert_eq!(running.finish().unwrap().code(), Some(130));
    let (_, events, _) = trace(&sandbox).unwrap();
    assert_eq!(outline(&events), (vec!["start", "end"], Some(130)));
}

#[test]
fn a_trace_that_stops_halfway_is_reported_and_changes_no_exit_code() {
    let sandbox = Sandbox::new().unwrap();
    // A file may have one block, of 512 or 1024 bytes. The trace of many requests needs more.
    let run = Runner::new(&sandbox, "/bin/sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 1; exec \"$@\"", "sh"])
        .args([PROBE, "probe", "many", "--debug", "--quiet"])
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(0), "{}", stderr(&run));
    assert!(
        stderr(&run).starts_with("error: the debug trace is incomplete: "),
        "{}",
        stderr(&run)
    );
    assert_eq!(stderr(&run).lines().count(), 1);
}

#[test]
fn an_interrupted_command_hides_secrets_and_completes_its_trace() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let (sandbox, api) = (Sandbox::new().unwrap(), api().unwrap());
        api.fixture.expect(
            Expect::get("/wait").bearer(&api.tenant.access_token),
            Reply::stall(),
        );

        let running = api.echo(&sandbox, &["--debug", "--wait"]).start().unwrap();
        api.fixture
            .wait_for_requests(3, Duration::from_secs(20))
            .unwrap();
        running.signal(signal).unwrap();
        let run = running.finish().unwrap();
        let (_, events, text) = trace(&sandbox).unwrap();

        assert_eq!(run.code(), Some(code));
        assert!(stderr(&run).contains("error: interrupted: "));
        assert!(stderr(&run).contains("body-marker: [redacted] is wrong"));
        api.assert_hidden("standard error", &stderr(&run));
        api.assert_hidden("the trace", &text);
        let [.., cancelled, end] = events.as_slice() else {
            panic!("{text}");
        };
        assert_eq!(cancelled["event"], "cancelled");
        assert_eq!(end["exit_code"], code);
        api.fixture.verify().unwrap();
    }
}

#[test]
fn a_panic_does_not_show_its_message() {
    let sandbox = Sandbox::new().unwrap();
    let run = Runner::new(&sandbox, PROBE)
        .args(["probe", "panic", "--secret-stdin", "--debug"])
        .env("RUST_BACKTRACE", "1")
        .stdin("s3cret-value")
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(1));
    // With the file and the line, also in a release without symbols (`cargo test --release`).
    let message = stderr(&run);
    let place = "scm has a bug at crates/scm-cli-probe/src/secrets.rs:";
    let Some((_, line)) = message.split_once(place) else {
        panic!("{message}");
    };
    assert!(
        line.starts_with(|first: char| first.is_ascii_digit()),
        "{message}"
    );
    assert!(!message.contains("cannot use"), "{message}");
    assert_eq!(trace(&sandbox).unwrap().1[1]["exit_code"], 1);
}

#[test]
fn a_secret_file_that_cannot_be_used_is_not_named() {
    let sandbox = Sandbox::new().unwrap();
    // A secret given to the wrong flag.
    for path in ["s3cret-value", "/"] {
        let run = Runner::new(&sandbox, PROBE)
            .args(["probe", "panic", "--secret-file", path])
            .run()
            .unwrap();
        assert_eq!(run.code(), Some(1));
        let stderr = stderr(&run);
        assert!(stderr.starts_with("error: cannot read the secret: "));
        assert!(!stderr.contains("s3cret-value"), "{stderr}");
    }
}

/// What `in-terminal` reports when the shell gets its terminal back as it was.
const GIVEN_BACK: &str = "typing is shown, 0 bytes are left\n";

/// Runs the probe on a terminal where the user types `typed` at the question. An option of
/// `in-terminal` may come before the name of the probe's command.
fn on_a_terminal(args: &[&str], typed: impl Into<Vec<u8>>) -> Result<Run, HarnessError> {
    let command = args.iter().position(|arg| *arg == "probe").unwrap_or(0);
    let (options, args) = args.split_at(command);
    Runner::new(&Sandbox::new()?, IN_TERMINAL)
        .args(options)
        .args([PROBE])
        .args(args)
        .stdin(typed)
        .run()
}

#[test]
fn a_secret_typed_at_the_prompt_is_not_shown() {
    let run = on_a_terminal(&["probe", "ask", "--quiet"], "typed-value\n").unwrap();
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert_eq!(
        shown.replace("\r\n", "\n"),
        "Client secret: \nSecret: [redacted]\nBytes:  11\n"
    );
    assert_eq!(stderr(&run), GIVEN_BACK);
}

#[test]
fn a_key_that_ends_the_prompt_gives_the_terminal_back() {
    // Ctrl-C and Ctrl-\.
    for (typed, code) in [("typed\u{3}", 130), ("typed\u{1c}", 131)] {
        let run = on_a_terminal(&["probe", "ask"], typed).unwrap();
        assert_eq!(run.code(), Some(code), "{}", run.stdout_text());
        assert!(!run.stdout_text().contains("typed"));
        assert_eq!(stderr(&run), GIVEN_BACK);
    }
}

#[test]
fn a_prompt_that_is_ended_leaves_nothing_typed_for_the_shell() {
    for (option, code) in [("--terminate", 143), ("--hang-up", 129)] {
        let run = on_a_terminal(&[option, "probe", "ask"], "typed").unwrap();
        assert_eq!(run.code(), Some(code), "{}", run.stdout_text());
        assert_eq!(run.stdout_text(), "Client secret: ");
        assert_eq!(stderr(&run), GIVEN_BACK);
    }
}

#[test]
fn a_paste_that_is_not_text_leaves_nothing_for_the_shell() {
    let mut typed = b"typed-caf\xe9\n".to_vec();
    typed.extend_from_slice(&b"typed-line\n".repeat(8));
    for (typed, why) in [
        (typed, "has more than one line"),
        (b"typed-caf\xe9\n".to_vec(), "is not valid UTF-8"),
    ] {
        let run = on_a_terminal(&["--slowly", "probe", "ask"], typed).unwrap();
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        assert!(shown.contains(why), "{shown}");
        assert!(!shown.contains("typed"), "{shown}");
        assert_eq!(stderr(&run), GIVEN_BACK);
    }
}

#[test]
fn a_secret_of_several_lines_is_refused_at_the_prompt_and_leaves_none_for_the_shell() {
    for typed in [
        "-----BEGIN PRIVATE KEY-----\ntyped-line-1\ntyped-line-2\n",
        // The last line has no line ending.
        "-----BEGIN PRIVATE KEY-----\ntyped-line-1",
    ] {
        let run = on_a_terminal(&["probe", "ask"], typed).unwrap();
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        assert!(shown.contains("has more than one line"), "{shown}");
        assert!(!shown.contains("typed-line"), "{shown}");
        assert!(!shown.contains("BEGIN"), "{shown}");
        assert_eq!(stderr(&run), GIVEN_BACK);
    }
}

#[test]
fn a_prompt_that_goes_on_after_a_stop_asks_again_and_shows_no_typing() {
    let args = ["--resume", "probe", "ask", "--quiet"];
    let run = on_a_terminal(&args, "typed-value\n").unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
    assert_eq!(
        run.stdout_text().replace("\r\n", "\n"),
        "Client secret: Client secret: \nSecret: [redacted]\nBytes:  11\n"
    );
    assert_eq!(stderr(&run), GIVEN_BACK);
}

#[test]
fn what_cannot_be_typed_as_a_secret_is_refused() {
    let long = "x".repeat(5000) + "\n";
    for (typed, why) in [
        (long.as_str(), "is too long to type"),
        // Ctrl-Z does not stop the program.
        ("typed\u{1a}\n", "has the suspend key in it"),
        // Nor does Ctrl-Y, which only macOS has for this.
        #[cfg(target_os = "macos")]
        ("typed\u{19}\n", "has the suspend key in it"),
    ] {
        let run = on_a_terminal(&["probe", "ask"], typed).unwrap();
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        assert!(shown.contains(why), "{shown}");
        assert!(!shown.contains("typed"), "{shown}");
        assert_eq!(stderr(&run), GIVEN_BACK);
    }
}

#[test]
fn the_question_does_not_show_a_secret() {
    let sandbox = Sandbox::new().unwrap();
    fs::write(sandbox.home().join("old"), "s3cret-value\n").unwrap();
    let run = Runner::new(&sandbox, IN_TERMINAL)
        .args([PROBE, "probe", "ask", "--secret-file", "old"])
        .stdin("typed-value\n")
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(0));
    assert!(run.stdout_text().starts_with("Not [redacted]: "));
}

#[test]
fn a_secret_is_only_asked_for_on_a_terminal_and_only_piped_from_elsewhere() {
    let sandbox = Sandbox::new().unwrap();
    let run = Runner::new(&sandbox, PROBE)
        .args(["probe", "ask"])
        .stdin("s3cret-value\n")
        .run()
        .unwrap();
    assert_eq!(run.code(), Some(1));
    assert!(stderr(&run).contains("no terminal to ask on"));

    let run = on_a_terminal(&["probe", "panic", "--secret-stdin"], "").unwrap();
    assert_eq!(run.code(), Some(1));
    assert!(run.stdout_text().contains("standard input is a terminal"));
}
