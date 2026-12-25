//! `scm tenant` and the files it keeps. Prompts are tested in `crates/scm-cli-probe`, which has a
//! terminal to offer.

use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_scm");
const SECRET: &str = "invented-s3cret/+\"value";

const DEFAULTS: [(&str, &str); 5] = [
    (
        "token",
        "https://auth.apps.paloaltonetworks.com/oauth2/access_token",
    ),
    ("apps", "https://api.apps.paloaltonetworks.com"),
    ("sase", "https://api.sase.paloaltonetworks.com"),
    ("strata", "https://api.strata.paloaltonetworks.com"),
    ("dlp", "https://api.dlp.paloaltonetworks.com"),
];

fn runner<'a>(sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
    Runner::new(sandbox, SCM).arg("tenant").args(args)
}

trait Arg {
    fn arg(self, arg: &str) -> Self;
}

impl Arg for Runner<'_> {
    fn arg(self, arg: &str) -> Self {
        self.args([arg])
    }
}

fn run(sandbox: &Sandbox, args: &[&str]) -> Result<Run, HarnessError> {
    runner(sandbox, args).run()
}

fn adding<'a>(sandbox: &'a Sandbox, name: &str, more: &[&str]) -> Runner<'a> {
    runner(sandbox, &["add", name])
        .args(["--tsg-id", "1234567890", "--client-id", "svc@example"])
        .arg("--client-secret-stdin")
        .args(more)
        .stdin(format!("{SECRET}\n"))
}

#[track_caller]
fn add(sandbox: &Sandbox, name: &str, more: &[&str]) {
    let run = adding(sandbox, name, more).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// What a command printed with `--output json`.
#[track_caller]
fn json(sandbox: &Sandbox, args: &[&str]) -> Value {
    let run = runner(sandbox, args).args(["--output", "json"]).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(run.code(), Some(0), "{args:?}: {}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{args:?}: {error}"))
}

/// Runs a command that must fail with `code`, and returns standard error.
#[track_caller]
fn failing(runner: Runner<'_>, code: i32) -> String {
    let run = runner.run().unwrap_or_else(|error| panic!("{error}"));
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    assert_eq!(run.stdout(), b"", "{stderr}");
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert!(!stderr.contains(SECRET), "{stderr}");
    stderr
}

#[track_caller]
fn fails(sandbox: &Sandbox, args: &[&str]) -> String {
    failing(runner(sandbox, args), 1)
}

fn folder(sandbox: &Sandbox) -> PathBuf {
    sandbox.config_home().join("scm-cli")
}

fn file(sandbox: &Sandbox, name: &str) -> PathBuf {
    folder(sandbox).join("tenants").join(format!("{name}.toml"))
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).map_or(0, |metadata| metadata.mode() & 0o7777)
}

fn chmod(path: &Path, mode: u32) -> std::io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(mode))
}

fn names(sandbox: &Sandbox) -> Vec<String> {
    let listed = json(sandbox, &["list"]);
    let items = listed.as_array().into_iter().flatten();
    items
        .filter_map(|item| Some(item["name"].as_str()?.to_owned()))
        .collect()
}

/// The names that `list` marks as selected.
fn selected(sandbox: &Sandbox) -> Vec<String> {
    let listed = json(sandbox, &["list"]);
    let items = listed.as_array().into_iter().flatten();
    items
        .filter(|item| item["selected"] == true)
        .filter_map(|item| Some(item["name"].as_str()?.to_owned()))
        .collect()
}

const VALID: &str = "name = \"lab\"\ntsg_id = \"1\"\nclient_id = \"svc\"\n\
                     client_secret = \"invented-s3cret\"\n";

#[test]
fn a_tenant_that_was_added_is_kept_in_private_files() {
    let sandbox = Sandbox::new().unwrap();
    add(
        &sandbox,
        "lab",
        &["--sase-endpoint", "http://127.0.0.1:9/base/"],
    );

    for path in [folder(&sandbox), folder(&sandbox).join("tenants")] {
        assert_eq!(mode(&path), 0o700, "{}", path.display());
    }
    for path in [
        file(&sandbox, "lab"),
        folder(&sandbox).join("selected-tenant"),
        folder(&sandbox).join("lock"),
    ] {
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
    let entries = fs::read_dir(folder(&sandbox).join("tenants")).unwrap();
    assert_eq!(entries.count(), 1, "a temporary file was left behind");

    let text = fs::read_to_string(file(&sandbox, "lab")).unwrap();
    let saved: toml::Table = text.parse().unwrap();
    let expected: toml::Table = toml::toml! {
        name = "lab"
        tsg_id = "1234567890"
        client_id = "svc@example"
        client_secret = "invented-s3cret/+\"value"
        [endpoints]
        sase = "http://127.0.0.1:9/base/"
    };
    assert_eq!(saved, expected);
}

#[test]
fn a_tenant_is_shown_with_its_endpoints_and_without_its_secret() {
    let sandbox = Sandbox::new().unwrap();
    let url = "https://api.example.com/base";
    add(&sandbox, "lab", &["--dlp-endpoint", url]);

    let mut endpoints: serde_json::Map<String, Value> = DEFAULTS
        .iter()
        .map(|(name, url)| ((*name).to_owned(), json!(url)))
        .collect();
    endpoints["dlp"] = json!(url);
    endpoints.insert(
        "scanner".into(),
        json!("https://service.api.aisecurity.paloaltonetworks.com"),
    );
    endpoints.insert("inference".into(), Value::Null);
    assert_eq!(
        json(&sandbox, &["get", "lab"]),
        json!({
            "name": "lab",
            "tsg_id": "1234567890",
            "client_id": "svc@example",
            "client_secret": "[redacted]",
            "scanner": {"api_key": null, "api_token": null},
            "inference": {"api_key": null},
            "region": null,
            "endpoints": endpoints,
            "selected": true,
        })
    );
}

#[test]
fn no_command_prints_the_secret() {
    for format in ["pretty", "table", "json"] {
        let sandbox = Sandbox::new().unwrap();
        let global = ["--output", format, "--debug"];
        let show = |runner: Runner<'_>| {
            let run = runner.args(global).run().unwrap();
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            for text in [run.stdout_text(), run.stderr_text()] {
                assert!(!text.contains("invented-s3cret"), "{text}");
            }
            run.stdout_text().into_owned()
        };
        assert!(show(adding(&sandbox, "lab", &[])).contains("[redacted]"));
        for args in [
            &["list"][..],
            &["get"],
            &["get", "lab"],
            &["path"],
            &["use", "lab"],
            &["update", "lab", "--tsg-id", "5"],
            &["remove", "lab", "--force"],
        ] {
            show(runner(&sandbox, args));
        }
        let traces = sandbox.home().join(".local/state/scm-cli/traces");
        for trace in fs::read_dir(traces).unwrap() {
            let text = fs::read_to_string(trace.unwrap().path()).unwrap();
            assert!(!text.contains("invented-s3cret"), "{text}");
        }
    }
}

#[test]
fn the_secret_can_come_from_a_file() {
    let sandbox = Sandbox::new().unwrap();
    let path = sandbox.home().join("secret.txt");
    fs::write(&path, format!("{SECRET}\n")).unwrap();
    let args = ["add", "lab", "--tsg-id", "1", "--client-id", "svc"];
    let from_file = ["--client-secret-file", path.to_str().unwrap()];

    let run = runner(&sandbox, &args).args(from_file).run().unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let text = fs::read_to_string(file(&sandbox, "lab")).unwrap();
    let saved: toml::Table = text.parse().unwrap();
    assert_eq!(saved["client_secret"].as_str(), Some(SECRET));

    let both = runner(&sandbox, &args)
        .args(from_file)
        .arg("--client-secret-stdin");
    failing(both, 2);
    // Without either, there is nobody to ask.
    let stderr = failing(
        runner(
            &sandbox,
            &["add", "b", "--tsg-id", "1", "--client-id", "svc"],
        ),
        1,
    );
    assert!(stderr.contains("no terminal"), "{stderr}");
    assert_eq!(names(&sandbox), ["lab"]);
}

#[test]
fn only_the_first_tenant_is_selected_by_adding_it() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "one", &[]);
    let added = adding(&sandbox, "two", &[]).run().unwrap();
    assert!(added.stderr_text().contains("`scm tenant use two`"));
    assert_eq!(names(&sandbox), ["one", "two"]);
    assert_eq!(selected(&sandbox), ["one"]);

    // After the selected one is gone, scm does not pick another one, not even a new one.
    let run = run(&sandbox, &["remove", "one", "--force"]).unwrap();
    assert_eq!(run.code(), Some(0));
    assert!(run.stderr_text().contains("`scm tenant use <name>`"));
    assert!(selected(&sandbox).is_empty());
    add(&sandbox, "three", &[]);
    assert!(selected(&sandbox).is_empty());
    let stderr = fails(&sandbox, &["get"]);
    assert!(stderr.contains("no tenant is selected"), "{stderr}");
    assert!(stderr.contains("`scm tenant use <name>`"), "{stderr}");
}

#[test]
fn use_changes_what_commands_use() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "one", &[]);
    add(&sandbox, "two", &[]);
    assert_eq!(json(&sandbox, &["get"])["name"], "one");
    assert_eq!(json(&sandbox, &["use", "two"])["selected"], true);
    assert_eq!(json(&sandbox, &["get"])["name"], "two");
    assert_eq!(json(&sandbox, &["path"])["name"], "two");

    // `--tenant` is for one command only.
    let once = json(&sandbox, &["get", "--tenant", "one"]);
    assert_eq!(
        (&once["name"], &once["selected"]),
        (&json!("one"), &json!(false))
    );
    assert_eq!(json(&sandbox, &["path", "--tenant", "one"])["name"], "one");
    assert_eq!(selected(&sandbox), ["two"]);

    // Updating or removing another one leaves the selection alone.
    json(&sandbox, &["update", "one", "--tsg-id", "5"]);
    run(&sandbox, &["remove", "one", "--force"]).unwrap();
    assert_eq!(selected(&sandbox), ["two"]);
}

/// prisma-airs-cli has `switch`, and so did earlier builds of `scm`.
#[test]
fn switch_names_use_and_selects_nothing() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "one", &[]);
    add(&sandbox, "lab", &[]);
    for args in [&["switch", "lab"][..], &["switch", "lab", "--help"]] {
        let stderr = failing(runner(&sandbox, args), 2);
        assert!(stderr.contains("`scm tenant use`"), "{stderr}");
        assert!(!stderr.contains("lab"), "{stderr}");
    }
    assert_eq!(selected(&sandbox), ["one"]);
}

#[test]
fn a_tenant_that_is_not_there_is_an_error_that_does_not_repeat_the_name() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    for args in [
        &["get", "typed"][..],
        &["get", "Typed/../x"],
        &["get", "99"],
        &["path", "typed"],
        &["use", "typed"],
        &["update", "typed", "--tsg-id", "5"],
        &["remove", "typed", "--force"],
        &["remove", "../selected-tenant", "--force"],
        &["get", "--tenant", "typed"],
        &["path", "--tenant", "typed"],
        // `--tenant` takes a name only.
        &["get", "--tenant", "1234567890"],
    ] {
        let stderr = fails(&sandbox, args);
        assert!(stderr.contains("no registered tenant"), "{stderr}");
        assert!(stderr.contains("lab"), "{stderr}");
        assert!(!stderr.to_lowercase().contains("typed"), "{stderr}");
    }
    assert_eq!(selected(&sandbox), ["lab"]);
}

#[test]
fn a_tenant_can_be_named_by_its_tsg_id_if_that_is_clear() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "one", &[]);
    assert_eq!(json(&sandbox, &["get", "1234567890"])["name"], "one");
    add(&sandbox, "two", &[]);
    let stderr = fails(&sandbox, &["remove", "1234567890", "--force"]);
    assert!(stderr.contains("one, two"), "{stderr}");
    assert_eq!(names(&sandbox), ["one", "two"]);
}

#[test]
fn help_says_which_id_names_a_tenant() {
    let sandbox = Sandbox::new().unwrap();
    for verb in ["get", "update", "remove", "use", "path"] {
        let run = run(&sandbox, &[verb, "--help"]).unwrap();
        let help = run.stdout_text();
        assert!(help.contains("is its TSG ID"), "{verb}: {help}");
    }
}

#[test]
fn a_name_and_the_tenant_flag_do_not_go_together() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    for args in [
        &["get", "lab"][..],
        &["path", "lab"],
        &["use", "lab"],
        &["update", "lab", "--tsg-id", "5"],
        &["remove", "lab", "--force"],
        &["add", "two", "--tsg-id", "5", "--client-id", "svc"],
    ] {
        let stderr = failing(runner(&sandbox, args).args(["--tenant", "lab"]), 2);
        assert!(stderr.contains("--tenant"), "{stderr}");
    }
    assert_eq!(names(&sandbox), ["lab"]);
}

#[test]
fn an_existing_tenant_is_not_replaced_by_adding_it_again() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let before = fs::read(file(&sandbox, "lab")).unwrap();
    let stderr = failing(
        adding(&sandbox, "lab", &["--sase-endpoint", "https://x.example"]),
        1,
    );
    assert!(stderr.contains("`scm tenant update`"), "{stderr}");
    assert_eq!(fs::read(file(&sandbox, "lab")).unwrap(), before);
}

#[test]
fn names_that_are_no_safe_file_name_are_refused() {
    let sandbox = Sandbox::new().unwrap();
    let long = "x".repeat(65);
    for name in [
        "", ".", "..", "../lab", "a/b", "/lab", ".lab", "-lab", "_lab", "Lab", "lab.toml", "l ab",
        "läb", "lab\n", "123", "con", "nul", "com1", "lpt9", &long,
    ] {
        let stderr = failing(
            runner(&sandbox, &["add"])
                .args([
                    "--tsg-id",
                    "1",
                    "--client-id",
                    "svc",
                    "--client-secret-stdin",
                ])
                .args(["--", name])
                .stdin(SECRET),
            2,
        );
        assert!(stderr.contains("name"), "{name}: {stderr}");
        assert!(!folder(&sandbox).exists(), "{name}");
    }
    let longest = "x".repeat(64);
    for name in ["a", "0", "9-lab_2", "console", &longest] {
        let run = adding(&sandbox, name, &[]).run().unwrap();
        let valid = name != "0";
        assert_eq!(run.code(), Some(if valid { 0 } else { 2 }), "{name}");
    }
}

#[test]
fn settings_that_are_not_valid_are_refused_without_repeating_them() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let before = fs::read(file(&sandbox, "lab")).unwrap();
    for (flag, value) in [
        ("--tsg-id", ""),
        ("--tsg-id", "typed"),
        ("--tsg-id", "123456789012345678901234567890123"),
        ("--client-id", ""),
        ("--client-id", " typed"),
        ("--client-id", "typed\u{1b}"),
        ("--sase-endpoint", ""),
        ("--sase-endpoint", "typed"),
        ("--sase-endpoint", "typed.example.com"),
        ("--sase-endpoint", "http://typed.example.com"),
        ("--sase-endpoint", "ftp://typed.example.com"),
        ("--sase-endpoint", "https://typed@example.com"),
        ("--sase-endpoint", "https://a:typed@example.com"),
        ("--sase-endpoint", "https://example.com?typed"),
        ("--sase-endpoint", "https://example.com?"),
        ("--sase-endpoint", "https://example.com/#typed"),
        ("--sase-endpoint", "https://exa\nmple.com/typed"),
        ("--sase-endpoint", "http://127.0.0.1.example.com/typed"),
    ] {
        let stderr = failing(
            runner(&sandbox, &["update", "lab", &format!("{flag}={value}")]),
            2,
        );
        assert!(stderr.contains(flag), "{flag} {value}: {stderr}");
        assert!(!stderr.contains("typed"), "{value}: {stderr}");
    }
    assert_eq!(fs::read(file(&sandbox, "lab")).unwrap(), before);

    for (secret, why) in [
        ("", "is empty"),
        ("abc", "fewer than 4"),
        ("two\nlines", "control"),
    ] {
        let runner = runner(&sandbox, &["update", "lab", "--client-secret-stdin"]).stdin(secret);
        let stderr = failing(runner, 1);
        assert!(stderr.contains(why), "{stderr}");
    }
    assert_eq!(fs::read(file(&sandbox, "lab")).unwrap(), before);
}

/// Saving writes each byte of `é` as three, and the file must still be accepted.
#[test]
fn an_endpoint_that_is_too_long_once_it_is_saved_is_refused() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let before = fs::read(file(&sandbox, "lab")).unwrap();
    let start = "https://a.example/";
    // `é` has 2 bytes in the argument and 6 in the file.
    let longest = format!("{start}{}{}", "é".repeat(338), "x".repeat(2));
    let longer = format!("{longest}x");
    let update = |url| runner(&sandbox, &["update", "lab", "--dlp-endpoint", url]);

    assert!(failing(update(&longer), 2).contains("2048 bytes"));
    let add_longer = adding(&sandbox, "two", &["--dlp-endpoint", &longer]);
    failing(add_longer, 2);
    assert_eq!(fs::read(file(&sandbox, "lab")).unwrap(), before);

    assert_eq!(update(&longest).run().unwrap().code(), Some(0));
    let saved = json(&sandbox, &["get", "lab"])["endpoints"]["dlp"].clone();
    assert_eq!(saved.as_str().map(str::len), Some(2048));
}

#[test]
fn an_endpoint_on_this_machine_may_use_http() {
    for url in [
        "http://127.0.0.1:8080",
        "http://localhost:1/x",
        "http://[::1]:2",
    ] {
        let sandbox = Sandbox::new().unwrap();
        add(&sandbox, "lab", &["--token-endpoint", url]);
        assert_eq!(json(&sandbox, &["get"])["endpoints"]["token"], url);
    }
}

#[test]
fn update_changes_only_what_is_given() {
    let sandbox = Sandbox::new().unwrap();
    let (one, two) = ("https://one.example.com", "https://two.example.com");
    add(
        &sandbox,
        "lab",
        &["--sase-endpoint", one, "--dlp-endpoint", one],
    );
    let before = json(&sandbox, &["get"]);

    let after = json(
        &sandbox,
        &[
            "update",
            "lab",
            "--client-id",
            "new",
            "--strata-endpoint",
            two,
            "--reset",
            "dlp-endpoint",
        ],
    );
    let mut expected = before;
    expected["client_id"] = json!("new");
    expected["endpoints"]["strata"] = json!(two);
    expected["endpoints"]["dlp"] = json!(DEFAULTS[4].1);
    assert_eq!(after, expected);
    assert_eq!(json(&sandbox, &["get"]), expected);
    let text = fs::read_to_string(file(&sandbox, "lab")).unwrap();
    assert!(!text.contains("dlp ="), "{text}");
    let saved: toml::Table = text.parse().unwrap();
    assert_eq!(saved["client_secret"].as_str(), Some(SECRET));

    let changed = runner(&sandbox, &["update", "lab", "--client-secret-stdin"])
        .stdin("another-invented\n")
        .run()
        .unwrap();
    assert_eq!(changed.code(), Some(0));
    let text = fs::read_to_string(file(&sandbox, "lab")).unwrap();
    assert!(text.contains("another-invented") && !text.contains("s3cret"));
    assert_eq!(mode(&file(&sandbox, "lab")), 0o600);
}

#[test]
fn an_update_that_makes_no_sense_is_a_usage_error() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let url = "https://one.example.com";
    for args in [
        &["update", "lab"][..],
        &["update", "lab", "--reset", "client-secret"],
        &["update", "lab", "--reset", "tsg-id"],
        &[
            "update",
            "lab",
            "--reset",
            "sase-endpoint",
            "--sase-endpoint",
            url,
        ],
        &["update", "lab", "--name", "new"],
        &["update", "lab", "--client-secret", "typed"],
    ] {
        let stderr = failing(runner(&sandbox, args), 2);
        assert!(!stderr.contains("typed"), "{stderr}");
    }
}

#[test]
fn remove_without_a_terminal_needs_force() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    for input in ["", "y\n"] {
        let stderr = failing(runner(&sandbox, &["remove", "lab"]).stdin(input), 1);
        assert!(stderr.contains("`--force`"), "{stderr}");
        assert_eq!(names(&sandbox), ["lab"]);
    }
    let run = run(&sandbox, &["remove", "lab", "--force"]).unwrap();
    assert_eq!((run.code(), run.stdout()), (Some(0), &b""[..]));
    assert!(!file(&sandbox, "lab").exists());
    assert!(!folder(&sandbox).join("selected-tenant").exists());
    assert!(names(&sandbox).is_empty());
}

#[test]
fn without_a_tenant_the_error_says_how_to_add_one() {
    for (airs, add, copy) in [
        (
            false,
            "`scm tenant add`",
            "`scm workflows migrate-to-scm-cli`",
        ),
        (
            true,
            "`airs tenant add`",
            "`airs workflows migrate-to-scm-cli`",
        ),
    ] {
        let sandbox = Sandbox::new().unwrap();
        for args in [
            &["get"][..],
            &["path"],
            &["get", "lab"],
            &["get", "--tenant", "lab"],
        ] {
            let mut runner = runner(&sandbox, args);
            if airs {
                runner = runner.through_airs_link();
            }
            let stderr = failing(runner, 1);
            assert!(stderr.contains("no tenant is registered"), "{stderr}");
            assert!(stderr.contains(add), "{stderr}");
            assert!(stderr.contains(copy), "{stderr}");
        }
        assert_eq!(json(&sandbox, &["list"]), json!([]));
        assert!(!folder(&sandbox).exists(), "reading created the folder");
    }
}

#[test]
fn path_names_the_file_even_if_it_is_broken() {
    let sandbox = Sandbox::new().unwrap();
    let path = sandbox.write_config("tenants/lab.toml", "broken").unwrap();
    assert_eq!(
        json(&sandbox, &["path", "lab"]),
        json!({"name": "lab", "path": path.to_str().unwrap()})
    );
}

#[test]
fn a_broken_file_is_refused_without_showing_what_is_in_it() {
    let with = |line: &str| format!("{VALID}{line}\n");
    let without = |key: &str| {
        let lines = VALID.lines().filter(|line| !line.starts_with(key));
        lines.map(|line| format!("{line}\n")).collect::<String>()
    };
    for (what, text, why) in [
        ("not TOML", format!("{VALID}typed = invented"), "line 5"),
        ("a repeated key", with("client_id = \"typed\""), "line 5"),
        ("an unknown key", with("typed = 1"), "does not know"),
        (
            "an unknown endpoint",
            with("[endpoints]\ntyped = \"https://a.example\""),
            "does not know",
        ),
        (
            "a plain endpoint",
            with("[endpoints]\nsase = \"http://typed.example\""),
            "`endpoints.sase`",
        ),
        (
            "endpoints of the wrong type",
            with("endpoints = \"typed\""),
            "`endpoints`",
        ),
        ("no secret", without("client_secret"), "`client_secret`"),
        (
            "a secret of the wrong type",
            without("client_secret") + "client_secret = 12345678\n",
            "`client_secret`",
        ),
        (
            "a short secret",
            without("client_secret") + "client_secret = \"abc\"\n",
            "fewer than 4",
        ),
        ("no TSG ID", without("tsg_id"), "`tsg_id`"),
        (
            "a TSG ID that is a number",
            without("tsg_id") + "tsg_id = 12345678\n",
            "`tsg_id`",
        ),
        (
            "a bad client ID",
            without("client_id") + "client_id = \"typed\\n\"\n",
            "`client_id`",
        ),
        (
            "another name",
            without("name") + "name = \"typed\"\n",
            "`name`",
        ),
        ("not text", String::from("\u{0}typed"), "line 1"),
        ("too much", with(&"# typed\n".repeat(40_000)), "too large"),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let path = sandbox.write_config("tenants/lab.toml", text).unwrap();
        for args in [
            &["get", "lab"][..],
            &["list"],
            &["use", "lab"],
            &["update", "lab", "--tsg-id", "5"],
        ] {
            let stderr = fails(&sandbox, args);
            assert!(stderr.contains(why), "{what}: {stderr}");
            assert!(stderr.contains(path.to_str().unwrap()), "{what}: {stderr}");
            for value in ["typed", "invented", "12345678", "abc"] {
                assert!(!stderr.contains(value), "{what}: {stderr}");
            }
        }
        // It can still be removed.
        let run = run(&sandbox, &["remove", "lab", "--force"]).unwrap();
        assert_eq!(run.code(), Some(0), "{what}: {}", run.stderr_text());
    }
}

#[test]
fn files_and_folders_that_others_could_change_are_refused() {
    let new = || {
        let sandbox = Sandbox::new().unwrap();
        add(&sandbox, "lab", &[]);
        sandbox
    };
    for (path, open, expected) in [
        ("", 0o750, "0700"),
        ("tenants", 0o701, "0700"),
        ("tenants/lab.toml", 0o640, "0600"),
        ("tenants/lab.toml", 0o604, "0600"),
        ("selected-tenant", 0o620, "0600"),
    ] {
        let sandbox = new();
        let path = folder(&sandbox).join(path);
        chmod(&path, open).unwrap();
        let stderr = fails(&sandbox, &["get"]);
        assert!(stderr.contains(expected), "{stderr}");
        assert!(
            stderr.contains(path.to_str().unwrap().trim_end_matches('/')),
            "{stderr}"
        );
        assert_eq!(mode(&path), open, "scm does not repair it silently");
    }
    for path in ["", "tenants", "tenants/lab.toml", "selected-tenant"] {
        let sandbox = new();
        let path = folder(&sandbox).join(path);
        let path = Path::new(path.to_str().unwrap().trim_end_matches('/')).to_owned();
        let elsewhere = sandbox.root().join("elsewhere");
        fs::rename(&path, &elsewhere).unwrap();
        symlink(&elsewhere, &path).unwrap();
        let stderr = fails(&sandbox, &["get"]);
        assert!(stderr.contains("symbolic link"), "{stderr}");
    }
}

#[test]
fn removing_a_link_leaves_what_it_points_to() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let elsewhere = sandbox.root().join("elsewhere");
    fs::rename(file(&sandbox, "lab"), &elsewhere).unwrap();
    symlink(&elsewhere, file(&sandbox, "lab")).unwrap();
    let run = run(&sandbox, &["remove", "lab", "--force"]).unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(elsewhere.exists());
    assert!(names(&sandbox).is_empty());
}

#[test]
fn a_selection_that_makes_no_sense_is_an_error_until_use() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    add(&sandbox, "two", &[]);
    for (text, why) in [
        ("gone\n", "no longer registered"),
        ("../typed\n", "selected-tenant"),
        ("", "selected-tenant"),
        ("lab\ntwo\n", "selected-tenant"),
    ] {
        sandbox.write_config("selected-tenant", text).unwrap();
        let stderr = fails(&sandbox, &["get"]);
        assert!(stderr.contains(why), "{stderr}");
        assert!(stderr.contains("`scm tenant use <name>`"), "{stderr}");
        assert!(!stderr.contains("typed"), "{stderr}");
        // `--tenant` does not need the selection.
        assert_eq!(
            runner(&sandbox, &["path", "--tenant", "two"])
                .run()
                .unwrap()
                .code(),
            Some(0)
        );
        json(&sandbox, &["use", "two"]);
        assert_eq!(json(&sandbox, &["get"])["name"], "two");
    }
}

#[test]
fn removing_a_tenant_also_removes_what_an_interrupted_write_left() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    sandbox
        .write_config("tenants/.unfinished", "client_secret = \"invented\"\n")
        .unwrap();
    let run = run(&sandbox, &["remove", "lab", "--force"]).unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let left = fs::read_dir(folder(&sandbox).join("tenants")).unwrap();
    assert_eq!(left.count(), 0);
}

/// A command that needs the selection fails before it changes anything, and names the way out.
#[test]
fn a_selection_that_cannot_be_read_changes_nothing_and_names_the_way_out() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    add(&sandbox, "two", &[]);
    let before = fs::read(file(&sandbox, "lab")).unwrap();
    let selection = folder(&sandbox).join("selected-tenant");
    for (text, open) in [("BAD x", 0o600), ("lab\n", 0o644)] {
        sandbox.write_config("selected-tenant", text).unwrap();
        chmod(&selection, open).unwrap();
        for runner in [
            runner(&sandbox, &["list"]),
            runner(&sandbox, &["get", "lab"]),
            runner(&sandbox, &["get"]),
            runner(&sandbox, &["update", "lab", "--tsg-id", "9"]),
            runner(&sandbox, &["remove", "two", "--force"]),
            adding(&sandbox, "three", &[]),
        ] {
            let stderr = failing(runner, 1);
            assert!(stderr.contains("selected-tenant"), "{stderr}");
            assert!(stderr.contains("`scm tenant use <name>`"), "{stderr}");
            assert_eq!(stderr.lines().count(), 1, "{stderr}");
        }
        assert_eq!(fs::read(file(&sandbox, "lab")).unwrap(), before);
        json(&sandbox, &["use", "lab"]);
        assert_eq!(names(&sandbox), ["lab", "two"]);
    }

    // Without a tenant there is nothing to select, and the first one replaces the selection.
    let sandbox = Sandbox::new().unwrap();
    sandbox.write_config("selected-tenant", "BAD x").unwrap();
    assert!(names(&sandbox).is_empty());
    add(&sandbox, "lab", &[]);
    assert_eq!(selected(&sandbox), ["lab"]);
}

/// The selection outlives a tenant file that the user deleted.
#[test]
fn a_new_tenant_does_not_take_over_an_old_selection() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    add(&sandbox, "two", &[]);
    fs::remove_file(file(&sandbox, "lab")).unwrap();
    let added = adding(&sandbox, "lab", &["--output", "json"])
        .run()
        .unwrap();
    assert_eq!(added.code(), Some(0), "{}", added.stderr_text());
    let shown: Value = serde_json::from_slice(added.stdout()).unwrap();
    assert_eq!(shown["selected"], false);
    assert!(selected(&sandbox).is_empty());
}

/// As a crash leaves it: between the tenant file and the selection, and in the middle of a write.
#[test]
fn a_crash_between_two_writes_leaves_a_state_that_can_go_on() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    fs::remove_file(folder(&sandbox).join("selected-tenant")).unwrap();
    let left = sandbox
        .write_config("tenants/.unfinished", "client_secret = \"half-wri")
        .unwrap();
    assert_eq!(names(&sandbox), ["lab"]);
    assert!(fails(&sandbox, &["get"]).contains("no tenant is selected"));

    json(&sandbox, &["update", "lab", "--tsg-id", "5"]);
    assert!(!left.exists());
    json(&sandbox, &["use", "lab"]);
    assert_eq!(json(&sandbox, &["get"])["tsg_id"], "5");
}

#[test]
fn writers_at_the_same_time_lose_nothing() {
    let sandbox = Sandbox::new().unwrap();
    let writers: Vec<_> = (0..8)
        .map(|number| {
            adding(&sandbox, &format!("t{number}"), &[])
                .start()
                .unwrap()
        })
        .collect();
    for writer in writers {
        let run = writer.finish().unwrap();
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    assert_eq!(names(&sandbox).len(), 8);
    assert_eq!(selected(&sandbox).len(), 1);

    // Each changes another setting of one tenant.
    let flags = [
        "--token-endpoint",
        "--apps-endpoint",
        "--sase-endpoint",
        "--dlp-endpoint",
    ];
    let writers: Vec<_> = flags
        .iter()
        .map(|flag| {
            let args = ["update", "t0", flag, "https://new.example.com"];
            runner(&sandbox, &args).start().unwrap()
        })
        .collect();
    for writer in writers {
        let run = writer.finish().unwrap();
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    let endpoints = &json(&sandbox, &["get", "t0"])["endpoints"];
    for name in ["token", "apps", "sase", "dlp"] {
        assert_eq!(endpoints[name], "https://new.example.com", "{name}");
    }
}

#[test]
fn of_two_programs_that_add_one_name_only_one_does() {
    let sandbox = Sandbox::new().unwrap();
    let writers: Vec<_> = (0..4)
        .map(|_| adding(&sandbox, "lab", &[]).start().unwrap())
        .collect();
    let mut added = 0;
    for writer in writers {
        let run = writer.finish().unwrap();
        if run.code() == Some(0) {
            added += 1;
        } else {
            assert_eq!(run.code(), Some(1));
            let stderr = run.stderr_text();
            assert!(stderr.contains("already registered"), "{stderr}");
        }
    }
    assert_eq!(added, 1);
}

/// How many running `scm` programs have this file open. Only Linux shows that in its file system.
#[cfg(target_os = "linux")]
fn programs_with(path: &Path) -> std::io::Result<usize> {
    let scm = fs::canonicalize(SCM)?;
    let has_open = |process: &Path| {
        let files = fs::read_dir(process.join("fd")).into_iter().flatten();
        fs::read_link(process.join("exe")).is_ok_and(|exe| exe == scm)
            && files
                .flatten()
                .any(|file| fs::read_link(file.path()).is_ok_and(|open| open == path))
    };
    let processes = fs::read_dir("/proc")?.flatten();
    Ok(processes.filter(|entry| has_open(&entry.path())).count())
}

/// The test is the other program: it makes its changes while both writers wait for the lock, so what
/// they looked up before is out of date.
#[cfg(target_os = "linux")]
#[test]
fn a_writer_that_waited_sees_what_changed_meanwhile() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let path = folder(&sandbox).join("lock");
    let lock = fs::File::open(&path).unwrap();
    lock.lock().unwrap();
    let update = runner(&sandbox, &["update", "lab", "--tsg-id", "5"]);
    let update = update.start().unwrap();
    let add = adding(&sandbox, "two", &[]).start().unwrap();
    let started = std::time::Instant::now();
    while programs_with(&path).unwrap() < 2 {
        assert!(started.elapsed() < Duration::from_secs(8), "nobody waits");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lab = VALID.replace("\"svc\"", "\"changed\"");
    let two = VALID.replace("\"lab\"", "\"two\"");
    sandbox.write_config("tenants/lab.toml", lab).unwrap();
    sandbox.write_config("tenants/two.toml", &two).unwrap();
    drop(lock);

    let run = update.finish().unwrap();
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let run = add.finish().unwrap();
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("already registered"));
    assert_eq!(fs::read_to_string(file(&sandbox, "two")).unwrap(), two);
    let lab = json(&sandbox, &["get", "lab"]);
    assert_eq!(
        (&lab["tsg_id"], &lab["client_id"]),
        (&json!("5"), &json!("changed"))
    );
}

/// The lock keeps others out, but not for ever, and readers do not need it.
#[test]
fn a_writer_gives_up_on_a_lock_that_stays() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let lock = fs::File::open(folder(&sandbox).join("lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(names(&sandbox), ["lab"]);
    let started = std::time::Instant::now();
    let stderr = fails(&sandbox, &["update", "lab", "--tsg-id", "5"]);
    assert!(stderr.contains("another scm"), "{stderr}");
    assert!(started.elapsed() < Duration::from_secs(25));
    assert_eq!(json(&sandbox, &["get"])["tsg_id"], "1234567890");
}

/// Stands in for a read-only disk.
#[test]
fn a_folder_that_cannot_be_written_can_still_be_read() {
    // Nothing is closed to the administrator, as which CI may run.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    add(&sandbox, "two", &[]);
    let folders = [folder(&sandbox), folder(&sandbox).join("tenants")];
    for folder in &folders {
        chmod(folder, 0o500).unwrap();
    }
    assert_eq!(names(&sandbox), ["lab", "two"]);
    assert_eq!(json(&sandbox, &["get"])["name"], "lab");
    failing(adding(&sandbox, "typed", &[]), 1);
    for args in [
        &["update", "lab", "--tsg-id", "5"][..],
        &["use", "two"],
        &["remove", "two", "--force"],
        &["remove", "lab", "--force"],
    ] {
        let stderr = fails(&sandbox, args);
        assert!(stderr.contains("scm-cli"), "{stderr}");
    }
    assert_eq!(selected(&sandbox), ["lab"]);
    for folder in &folders {
        chmod(folder, 0o700).unwrap();
    }
    assert_eq!(json(&sandbox, &["get"])["tsg_id"], "1234567890");
    assert_eq!(names(&sandbox), ["lab", "two"]);
}

/// The selection goes first, and the error says that it is gone.
#[test]
fn a_remove_that_stops_half_way_says_what_is_left() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let tenants = folder(&sandbox).join("tenants");
    chmod(&tenants, 0o500).unwrap();
    let stderr = fails(&sandbox, &["remove", "lab", "--force"]);
    assert!(
        stderr.contains("still registered, but no longer selected"),
        "{stderr}"
    );
    assert!(selected(&sandbox).is_empty());
    chmod(&tenants, 0o700).unwrap();
    let run = run(&sandbox, &["remove", "lab", "--force"]).unwrap();
    assert_eq!(run.code(), Some(0));
}

#[test]
fn the_folder_follows_xdg_config_home_only_if_it_is_absolute() {
    let sandbox = Sandbox::new().unwrap();
    let in_home = sandbox.home().join(".config/scm-cli/tenants/lab.toml");
    assert_eq!(
        adding(&sandbox, "lab", &[])
            .config_home(Some(""))
            .run()
            .unwrap()
            .code(),
        Some(0)
    );
    assert!(in_home.is_file());
    assert_eq!(mode(&sandbox.home().join(".config")), 0o700);
    for value in [None, Some(""), Some("relative"), Some(".")] {
        let run = runner(&sandbox, &["path", "--output", "json"])
            .config_home(value)
            .run()
            .unwrap();
        let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(shown["path"], in_home.to_str().unwrap(), "{value:?}");
    }
    assert!(
        names(&sandbox).is_empty(),
        "XDG_CONFIG_HOME is another folder"
    );
}

#[test]
fn without_a_home_folder_the_error_says_so() {
    let sandbox = Sandbox::new().unwrap();
    for args in [&["list"][..], &["get"]] {
        let runner = runner(&sandbox, args)
            .without_home()
            .config_home(None::<&str>);
        assert!(failing(runner, 1).contains("set HOME"));
    }
    // `XDG_CONFIG_HOME` is enough.
    assert_eq!(
        adding(&sandbox, "lab", &[])
            .without_home()
            .run()
            .unwrap()
            .code(),
        Some(0)
    );
}

/// Tenant files are the only source (DESIGN section 6).
#[test]
fn no_environment_variable_changes_a_tenant() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let plain = json(&sandbox, &["get"]);
    let mut runner = runner(&sandbox, &["get", "--output", "json"]);
    for prefix in ["SCM", "PANW", "PANW_MGMT", "AIRS"] {
        for name in [
            "CLIENT_ID",
            "CLIENT_SECRET",
            "TSG_ID",
            "TOKEN_ENDPOINT",
            "TENANT",
        ] {
            runner = runner.env(format!("{prefix}_{name}"), "7777");
        }
    }
    let run = runner.run().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(run.stdout()).unwrap(),
        plain
    );
}

#[test]
fn a_file_in_the_folder_that_is_no_tenant_is_named_or_ignored() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    for ignored in [".lab.toml.swp", "._lab.toml", "lab.toml~", "notes.txt"] {
        sandbox
            .write_config(format!("tenants/{ignored}"), "x")
            .unwrap();
    }
    assert_eq!(names(&sandbox), ["lab"]);
    sandbox.write_config("tenants/Prod.toml", "x").unwrap();
    let stderr = fails(&sandbox, &["list"]);
    assert!(stderr.contains("Prod.toml"), "{stderr}");
}

#[test]
fn a_named_pipe_does_not_make_scm_wait() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let path = file(&sandbox, "lab");
    fs::remove_file(&path).unwrap();
    let made = Command::new("mkfifo")
        .args(["-m", "600"])
        .arg(&path)
        .status();
    assert!(made.unwrap().success());
    assert!(fails(&sandbox, &["get"]).contains("ordinary file"));
}

/// Nobody guesses it: a tenant has one only if it was given, and a file without it stays valid.
#[test]
fn a_region_can_be_set_changed_and_removed() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let text = || fs::read_to_string(file(&sandbox, "lab")).unwrap();
    assert!(!text().contains("region"), "{}", text());
    assert_eq!(json(&sandbox, &["get"])["region"], Value::Null);

    let update = |args: &[&str]| json(&sandbox, &[&["update", "lab"], args].concat());
    assert_eq!(update(&["--region", "americas"])["region"], "americas");
    assert!(text().contains("\nregion = \"americas\"\n"), "{}", text());
    // Another change keeps it.
    assert_eq!(update(&["--tsg-id", "7"])["region"], "americas");
    assert_eq!(update(&["--region", "eu_1-a"])["region"], "eu_1-a");
    assert_eq!(json(&sandbox, &["list"])[0]["region"], "eu_1-a");
    let table = run(&sandbox, &["list", "--output", "table"]).unwrap();
    let table = table.stdout_text();
    assert!(
        table.contains("Region") && table.contains("eu_1-a"),
        "{table}"
    );
    assert_eq!(update(&["--reset", "region"])["region"], Value::Null);
    assert!(!text().contains("region"), "{}", text());

    add(&sandbox, "other", &["--region", "europe"]);
    assert_eq!(json(&sandbox, &["get", "other"])["region"], "europe");
}

#[test]
fn a_region_that_no_request_could_carry_is_refused_without_repeating_it() {
    let sandbox = Sandbox::new().unwrap();
    add(&sandbox, "lab", &[]);
    let long = "typed".repeat(13);
    for region in ["", "typed region", "<typed>", "typed/x", "typéd", &long] {
        for runner in [
            adding(&sandbox, "new", &["--region", region]),
            runner(&sandbox, &["update", "lab", "--region", region]),
        ] {
            let stderr = failing(runner, 2);
            assert!(stderr.contains("`--region` must be"), "{stderr}");
            assert!(!stderr.contains("typ"), "{stderr}");
        }
        sandbox
            .write_config(
                "tenants/lab.toml",
                format!("{VALID}region = \"{region}\"\n"),
            )
            .unwrap();
        let stderr = fails(&sandbox, &["get"]);
        assert!(stderr.contains("`region` must be"), "{stderr}");
        assert!(!stderr.contains("typ"), "{stderr}");
        sandbox.write_config("tenants/lab.toml", VALID).unwrap();
    }
    let both = ["update", "lab", "--region", "europe", "--reset", "region"];
    let stderr = failing(runner(&sandbox, &both), 2);
    assert!(stderr.contains("`--reset region`"), "{stderr}");
}
