//! `scm airs supplychain install`: starts `uv`, which gets the address of the vendor's package index in its
//! environment. A script stands in for `uv`, so nothing is ever installed.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use scm_cli_test_harness::{Reply, Running, Signal};

use super::super::traced;
use super::*;

const PATH: &str = "/aims/mgmt/v1/pypi/authenticate";
const URL: &str =
    "https://oauth2accesstoken:rudder%2B31%2Dgaff.Yk@cove.example/bins/lanterns/simple/";
const TOKEN: &str = "rudder+31-gaff.Yk";
/// What nothing but the environment of `uv` may have. The rest of the address is no secret.
const SECRETS: [&str; 4] = [TOKEN, "rudder%2B31%2Dgaff.Yk", "rudder", "gaff"];
const SYNC: &str = "sync --no-config --no-build";

fn answer(url: &str) -> Value {
    json!({"url": url, "expires_at": "2026-08-14T05:20:41"})
}

/// Writes a program. A shell does it, because a test that starts a process at the same moment would hand on a
/// file that is open here, and a program that is open for writing cannot be started.
#[track_caller]
fn program(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap_or(path)).unwrap_or_else(|error| panic!("{error}"));
    let script = "printf '%s' \"$1\" > \"$0\" && chmod 700 \"$0\"";
    let mut shell = Command::new("/bin/sh");
    let status = shell.args(["-c", script]).arg(path).arg(text).status();
    assert!(status.is_ok_and(|status| status.success()));
}

/// A tenant, and a stand-in for `uv` that notes how it was started and then runs `script`.
struct Dock {
    world: World,
    root: PathBuf,
}

impl Dock {
    #[track_caller]
    fn new(sign_ins: usize, script: &str) -> Self {
        let world = world(sign_ins);
        let root = world.sandbox.root().to_owned();
        let notes = root.join("notes");
        fs::create_dir(&notes).unwrap_or_else(|error| panic!("{error}"));
        let notes = notes.display();
        let text = format!(
            "#!/bin/sh\nnotes='{notes}'\nprintf '%s\\n' \"$@\" > \"$notes/arguments\"\n\
             env > \"$notes/environment\"\npwd -P > \"$notes/folder\"\n{script}\n"
        );
        program(&root.join("bin/uv"), &text);
        Self { world, root }
    }

    /// With an answer of the service.
    #[track_caller]
    fn answered(script: &str) -> Self {
        let dock = Self::new(1, script);
        dock.world.expect(Expect::get(PATH), 200, answer(URL));
        dock
    }

    fn search_path(&self) -> String {
        format!("{}:/usr/bin:/bin", self.root.join("bin").display())
    }

    fn runner<'a>(&'a self, words: &str) -> scm_cli_test_harness::Runner<'a> {
        let words = format!("airs supplychain install {words}");
        let words: Vec<&str> = words.split_whitespace().collect();
        self.world.runner(&words)
    }

    #[track_caller]
    fn run(&self, words: &str) -> Run {
        done(self.runner(words).env("PATH", self.search_path()).run())
    }

    #[track_caller]
    fn start(&self, words: &str) -> Running<'_> {
        done(self.runner(words).env("PATH", self.search_path()).start())
    }

    #[track_caller]
    fn note(&self, name: &str) -> String {
        let path = self.root.join("notes").join(name);
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn has_started(&self) -> bool {
        self.root.join("notes/arguments").exists()
    }

    fn home(&self, name: &str) -> PathBuf {
        self.world.sandbox.home().join(name)
    }

    #[track_caller]
    fn project(&self, name: &str) -> String {
        let path = self.home(name).join("pyproject.toml");
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"))
    }

    #[track_caller]
    fn done(self) {
        self.world.done();
    }
}

/// The text of every file under `folder`.
#[track_caller]
fn every_file(folder: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(folder).unwrap_or_else(|error| panic!("{error}")) {
        let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
        if path.is_dir() {
            text.push_str(&every_file(&path));
        } else {
            let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
            text.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    text
}

#[test]
fn uv_installs_into_a_new_project_and_only_its_environment_has_the_credential() {
    let dock = Dock::answered("echo 'to standard output'; echo 'to standard error' >&2");
    let run = dock.run("--dir berth --debug --output json");
    let error = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{error}");
    assert_eq!(run.stdout_text(), "");
    for text in ["to standard output", "to standard error", "berth/.venv"] {
        assert!(error.contains(text), "{error}");
    }
    // Which program it is, before what that says.
    let uv = dock.root.join("bin/uv").display().to_string();
    let (started, said) = (error.find(&uv), error.find("to standard output"));
    assert!(started.is_some() && started < said, "{error}");

    assert_eq!(dock.note("arguments").trim().replace('\n', " "), SYNC);
    let berth = dock.home("berth").canonicalize().unwrap();
    assert_eq!(dock.note("folder").trim(), berth.to_string_lossy());
    let index = format!("UV_INDEX=model-security={URL}");
    let environment = dock.note("environment");
    assert_eq!(environment.lines().filter(|line| *line == index).count(), 1);
    hides(&environment.replace(&index, ""), &SECRETS);

    let project = dock.project("berth");
    for text in [
        "requires-python = \">=3.11,<3.13\"",
        "dependencies = [\"model-security-client[all]\"]",
        // The vendor's package never comes from another index, and no project further up takes this one in.
        "model-security-client = { index = \"model-security\" }",
        "name = \"model-security\"\nurl = \"https://cove.example/bins/lanterns/simple/\"",
        "[tool.uv.workspace]",
    ] {
        assert!(project.contains(text), "{project}");
    }
    for text in [
        &*error,
        &every_file(dock.world.sandbox.home()),
        &traced(&dock.world),
    ] {
        hides(text, &SECRETS);
        hides(text, &["oauth2accesstoken"]);
    }
    dock.done();
}

#[test]
fn uv_gets_no_other_secret_and_no_setting_that_changes_the_index() {
    let dock = Dock::answered("");
    let mut runner = dock
        .runner("")
        .env("PATH", format!(":.:lib:{}", dock.search_path()));
    for name in [
        "UV_INDEX",
        "UV_INDEX_URL",
        "UV_EXTRA_INDEX_URL",
        "UV_DEFAULT_INDEX",
        "UV_INDEX_STRATEGY",
        "UV_INDEX_MODEL_SECURITY_PASSWORD",
        "UV_FIND_LINKS",
        "UV_CONFIG_FILE",
        "UV_INSECURE_HOST",
        "UV_KEYRING_PROVIDER",
        "UV_PROJECT",
        "UV_PROJECT_ENVIRONMENT",
        "UV_WORKING_DIR",
        "UV_NO_SOURCES",
        "PIP_INDEX_URL",
        "PIP_EXTRA_INDEX_URL",
        "MODEL_SECURITY_CLIENT_SECRET",
        "AWS_SECRET_ACCESS_KEY",
        "PYTHONPATH",
        "RUST_LOG",
        "VIRTUAL_ENV",
    ] {
        runner = runner.env(name, "flotsam-9");
    }
    // What uv needs to work on this machine.
    let kept = [
        "UV_HTTP_TIMEOUT",
        "UV_PYTHON_DOWNLOADS",
        "XDG_CACHE_HOME",
        "LANG",
    ];
    for name in kept {
        runner = runner.env(name, "ballast-4");
    }
    let run = done(runner.run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let environment = dock.note("environment");
    hides(&environment, &["flotsam"]);
    for name in kept {
        assert!(
            environment.contains(&format!("{name}=ballast-4\n")),
            "{environment}"
        );
    }
    hides(
        &environment,
        &[
            &dock.world.tenant.client_secret,
            &dock.world.tenant.access_token,
        ],
    );
    // In the folder that uv works in, a relative one would be another.
    assert!(
        environment.contains(&format!("\nPATH={}\n", dock.search_path())),
        "{environment}"
    );
    // The folder without `--dir`.
    assert!(dock.project("model-security").contains("[project]"));
    dock.done();
}

#[test]
fn extras_are_checked_and_each_is_named_once() {
    let dock = Dock::answered("");
    let run = dock.run("--extras gcp --extras aws --extras gcp");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let project = dock.project("model-security");
    assert!(
        project.contains("\"model-security-client[aws,gcp]\""),
        "{project}"
    );
    dock.done();

    let dock = Dock::new(0, "");
    for extra in ["jib", "aws,gcp", "aws]jib", "AWS", "aws\"jib"] {
        let error = failure(&dock.run(&format!("--extras {extra}")), 2);
        assert!(error.contains("artifactory"), "{error}");
        hides(&error, &["jib", "aws,gcp"]);
    }
    failure(&dock.run("--extras --index=jib"), 2);
    assert!(!dock.has_started());
    dock.done();
}

#[test]
fn uv_is_taken_only_from_a_folder_that_path_names_in_full() {
    let dock = Dock::new(0, "");
    program(&dock.home("uv"), "#!/bin/sh\ntouch taken\n");
    program(&dock.home("bin/uv"), "#!/bin/sh\ntouch taken\n");
    let empty = dock.root.join("empty");
    fs::create_dir_all(empty.join("folder/uv")).unwrap();
    fs::create_dir(empty.join("file")).unwrap();
    fs::write(empty.join("file/uv"), "#!/bin/sh\n").unwrap();
    let empty = empty.display();
    for path in [
        String::new(),
        ":".into(),
        ".:bin:./bin".into(),
        format!(":{empty}:"),
        // Neither a folder nor a file that cannot be executed is a program.
        format!("{empty}/folder:{empty}/file"),
    ] {
        for more in ["", "--dry-run"] {
            let error = failure(&done(dock.runner(more).env("PATH", &path).run()), 1);
            assert!(error.contains("`uv`") && error.contains("PATH"), "{error}");
        }
    }
    let error = failure(&done(dock.runner("").run()), 1);
    assert!(error.contains("PATH"), "{error}");
    assert!(!dock.home("taken").exists() && !dock.home("model-security").exists());
    dock.done();
}

#[test]
fn a_dry_run_starts_and_asks_for_nothing() {
    let dock = Dock::new(0, "");
    let run = dock.run("--dry-run --dir berth --extras azure");
    let error = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{error}");
    assert_eq!(run.stdout_text(), "");
    let uv = format!("`{} {SYNC}`", dock.root.join("bin/uv").display());
    for text in [
        "dry run",
        &uv,
        "model-security-client[azure]",
        "berth",
        "nothing was started",
    ] {
        assert!(error.contains(text), "{error}");
    }
    assert!(!dock.has_started() && !dock.home("berth").exists());
    dock.done();
}

#[test]
fn a_folder_that_is_there_is_left_alone() {
    let dock = Dock::new(0, "");
    fs::create_dir(dock.home("folder")).unwrap();
    fs::write(dock.home("file"), "mine").unwrap();
    std::os::unix::fs::symlink("nowhere", dock.home("link")).unwrap();
    for more in ["", " --dry-run"] {
        for name in ["folder", "file", "link", ".", ".."] {
            let error = failure(&dock.run(&format!("--dir {name}{more}")), 1);
            assert!(error.contains("exists already"), "{error}");
        }
        for name in ["missing/berth", "file/berth"] {
            let error = failure(&dock.run(&format!("--dir {name}{more}")), 1);
            assert!(error.contains("`--dir`"), "{error}");
        }
        let run = done(
            dock.world
                .runner(&["airs", "supplychain", "install", "--dir", ""])
                .run(),
        );
        assert!(failure(&run, 2).contains("--dir"));
    }
    assert!(!dock.has_started() && !dock.home("nowhere").exists());
    assert_eq!(fs::read_dir(dock.home("folder")).unwrap().count(), 0);
    dock.done();
}

#[test]
fn a_dry_run_finds_out_that_the_folder_cannot_be_made() {
    // Nothing is closed to the administrator, as which CI may run.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let dock = Dock::new(0, "");
    let closed = dock.home("closed");
    fs::create_dir(&closed).unwrap();
    for mode in [0o500, 0o600] {
        fs::set_permissions(&closed, fs::Permissions::from_mode(mode)).unwrap();
        let [real, dry] = ["", " --dry-run"]
            .map(|more| failure(&dock.run(&format!("--dir closed/berth{more}")), 1));
        assert!(real.contains("`--dir`"), "{real}");
        assert_eq!(real, dry);
    }
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!dock.has_started());
    dock.done();
}

/// `uv` works in the new project, where a relative path would be another one.
#[test]
fn a_relative_path_in_a_setting_stays_where_the_user_is() {
    let dock = Dock::answered("");
    let mut runner = dock.runner("").env("PATH", dock.search_path());
    for (name, value) in [
        ("UV_CACHE_DIR", "cache"),
        ("UV_PYTHON_INSTALL_DIR", "/pythons"),
        ("UV_PYTHON_DOWNLOADS", "never"),
        // By its specification, a relative one does not count.
        ("XDG_CACHE_HOME", "ignored"),
    ] {
        runner = runner.env(name, value);
    }
    let run = done(runner.run());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let home = dock.world.sandbox.home().canonicalize().unwrap();
    let home = home.display();
    let environment = dock.note("environment");
    for line in [
        format!("UV_CACHE_DIR={home}/cache"),
        "UV_PYTHON_INSTALL_DIR=/pythons".into(),
        "UV_PYTHON_DOWNLOADS=never".into(),
        "XDG_CACHE_HOME=ignored".into(),
    ] {
        assert!(
            environment.lines().any(|found| found == line),
            "{line}: {environment}"
        );
    }
    dock.done();
}

#[test]
fn without_an_address_uv_does_not_start_and_no_folder_is_left() {
    for (status, answer) in [
        (404, answer(URL)),
        (200, json!({"url": URL})),
        (200, answer(&URL.replace("https", "http"))),
        // The part that is no secret would show it.
        (
            200,
            answer(&URL.replace("lanterns", "rudder%2B31%2Dgaff.Yk")),
        ),
        (200, answer(&URL.replace("lanterns", "rudder+31-gaff.Yk"))),
    ] {
        let dock = Dock::new(1, "");
        dock.world.expect(Expect::get(PATH), status, answer);
        let error = failure(&dock.run("--dir berth"), 1);
        hides(&error, &SECRETS);
        assert!(!dock.has_started() && !dock.home("berth").exists());
        dock.done();
    }
    let world = world(1);
    program(&world.sandbox.root().join("bin/uv"), "#!/bin/sh\n");
    let path = world.sandbox.root().join("bin");
    let request = Expect::get(PATH).bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let runner = world.runner(&["airs", "supplychain", "install", "--dir", "berth"]);
    let running = done(runner.env("PATH", path).start());
    done(world.fixture.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    failure(&done(running.finish()), 130);
    assert!(!world.sandbox.home().join("berth").exists());
    world.done();
}

#[test]
fn a_strange_address_stays_one_text_in_the_project() {
    let dock = Dock::new(1, "");
    let url = URL.replace("lanterns", "lan\"te\\rns");
    dock.world.expect(Expect::get(PATH), 200, answer(&url));
    let run = dock.run("");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let project = dock.project("model-security");
    let line = r#"url = "https://cove.example/bins/lan\"te\\rns/simple/""#;
    assert!(project.contains(line), "{project}");
    dock.done();
}

#[test]
fn what_uv_says_is_shown_while_it_runs_and_without_the_credential() {
    let script = r#"
url=${UV_INDEX#*=}
echo "looking at $url"
printf 'token rudder+31'
sleep 1
printf -- '-gaff.Yk\n'
printf 'wrapped rudder+31-\ngaff.Yk\n'
printf 'short rud\n'
sleep 0.3
printf 'der+31-\n'
sleep 0.3
printf 'gaff.Yk after\n'
printf 'colour \033[31m\n' >&2
echo ready
while [ ! -e "$notes/go" ]; do sleep 0.1; done
printf 'without an end rudder%%2B31%%2Dgaff.Yk'
exit 4"#;
    let dock = Dock::answered(script);
    let mut running = dock.start("--dir berth");
    done(running.wait_for_stderr("ready"));
    fs::write(dock.root.join("notes/go"), "").unwrap();
    let error = failure(&done(running.finish()), 1);
    hides(&error, &SECRETS);
    hides(&error, &["der+31"]);
    for text in [
        "looking at [redacted]\n",
        "token [redacted]\n",
        "wrapped [redacted]\n",
        "short rud\n[redacted] after\n",
        "colour \\u{1b}[31m\n",
        "without an end [redacted]\n",
        "exit code 4",
        "berth",
    ] {
        assert!(error.contains(text), "{text}: {error}");
    }
    dock.done();
}

#[test]
fn quiet_is_passed_on_and_an_error_of_uv_is_still_shown() {
    let dock = Dock::answered("");
    let run = dock.run("--quiet");
    assert_eq!((run.code(), &*run.stderr_text()), (Some(0), ""));
    let arguments = dock.note("arguments").trim().replace('\n', " ");
    assert_eq!(arguments, format!("{SYNC} --quiet"));
    dock.done();

    let dock = Dock::answered("echo 'no such berth' >&2; exit 1");
    let error = failure(&dock.run("--quiet"), 1);
    assert!(error.contains("no such berth"), "{error}");
    dock.done();
}

#[test]
fn a_uv_that_is_killed_or_does_not_start_is_an_error() {
    let dock = Dock::answered("kill -KILL $$");
    let error = failure(&dock.run("--dir berth"), 1);
    assert!(
        error.contains("signal 9") && error.contains("berth"),
        "{error}"
    );
    dock.done();

    let dock = Dock::answered("");
    program(&dock.root.join("bin/uv"), "#!/nowhere/interpreter\n");
    let error = failure(&dock.run("--dir berth"), 1);
    assert!(
        error.contains("cannot start") && error.contains("bin/uv"),
        "{error}"
    );
    hides(&error, &SECRETS);
    dock.done();
}

/// `uv` and what it started get the signal, and `scm` waits for both. The stand-in sends it, because it knows when
/// it is ready.
#[test]
fn a_signal_ends_uv_and_what_it_started() {
    for (signal, passed_on, code) in [
        ("INT", "INT", 130),
        ("TERM", "TERM", 143),
        ("HUP", "HUP", 129),
        // It would leave the memory of `uv` in a file, with the credential.
        ("QUIT", "TERM", 131),
    ] {
        // A shell makes its background jobs ignore SIGINT and SIGQUIT, and cannot take that back. So the second
        // one is in the foreground, and this script gets the signal after it.
        let script = format!(
            "trap 'echo first >> \"$notes/ended\"; exit 7' {passed_on}\n\
             /bin/sh -c 'trap \"echo second >> \\\"$1/ended\\\"; exit\" {passed_on}; kill -{signal} \"$2\"; \
             while :; do sleep 0.1; done' sh \"$notes\" \"$PPID\""
        );
        let dock = Dock::answered(&script);
        let error = failure(&dock.run("--dir berth"), code);
        assert_eq!(dock.note("ended"), "second\nfirst\n", "{signal}");
        assert!(
            error.contains("interrupted") && error.contains("berth"),
            "{error}"
        );
        dock.done();
    }
}

#[test]
fn a_uv_that_ignores_the_signal_is_killed() {
    let dock = Dock::answered("trap '' TERM; kill -TERM $PPID; while :; do sleep 0.1; done");
    failure(&dock.run(""), 143);
    dock.done();
}

#[test]
fn help_says_what_uv_does() {
    let world = world(0);
    let help = help(&world, "install");
    for text in [
        "`uv`",
        "PyPI",
        "UV_DEFAULT_INDEX",
        "UV_PYTHON_DOWNLOADS=never",
        "[default: all]",
        "[default: model-security]",
    ] {
        assert!(help.contains(text), "{help}");
    }
    world.done();
}

#[test]
fn the_old_flag_says_why_it_is_gone() {
    let world = world(0);
    let old = ["airs", "model-security", "install", "--fetch-uv"];
    let error = failure(&done(world.runner(&old).run()), 2);
    assert!(error.contains("does not download"), "{error}");
    world.done();
}
