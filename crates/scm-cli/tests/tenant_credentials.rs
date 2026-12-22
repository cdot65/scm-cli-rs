//! The credentials that a registered tenant can have beside its OAuth client: those of the runtime
//! scanner and the key for AI Gateway inference (ADR 0007). Prompts are tested in
//! `crates/scm-cli-probe`.

use std::fs;
use std::path::PathBuf;

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox};
use serde_json::{Value, json};
use toml::Table;

const SCM: &str = env!("CARGO_BIN_EXE_scm");

/// A file as `scm` wrote it before it knew these settings.
const OLD: &str = "# A registered tenant of scm. Keep this file private: it holds a secret.\n\
                   name = \"lab\"\ntsg_id = \"1\"\nclient_id = \"svc\"\n\
                   client_secret = \"made-up-oauth\"\n\n\
                   [endpoints]\nsase = \"https://sase.example\"\n";

const SECRETS: [(&str, &str, &str); 3] = [
    ("scanner-api-key", "/scanner/api_key", "made-up-scan-key"),
    (
        "scanner-api-token",
        "/scanner/api_token",
        "made-up-scan-token",
    ),
    (
        "inference-api-key",
        "/inference/api_key",
        "made-up-infer-key",
    ),
];

const ENDPOINTS: [(&str, &str, &str); 2] = [
    (
        "scanner-endpoint",
        "/endpoints/scanner",
        "https://scan.example",
    ),
    (
        "inference-endpoint",
        "/endpoints/inference",
        "https://infer.example/v1",
    ),
];

const DEFAULT_SCANNER: &str = "https://service.api.aisecurity.paloaltonetworks.com";

/// `scm`, with a debug trace.
fn scm<'a>(sandbox: &'a Sandbox, args: &[&str]) -> Runner<'a> {
    Runner::new(sandbox, SCM).args(args).args(["--debug"])
}

/// Runs a command that must work, and returns its JSON.
#[track_caller]
fn json(runner: Runner<'_>) -> Value {
    let run = runner.args(["--output", "json"]).run();
    let run = run.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"))
}

/// Runs a command that must fail with `code`, and returns standard error.
#[track_caller]
fn failing(runner: Runner<'_>, code: i32) -> String {
    let run = runner.run().unwrap_or_else(|error| panic!("{error}"));
    let stderr = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(code), "{stderr}");
    assert_eq!(run.stdout(), b"", "{stderr}");
    stderr
}

fn path(sandbox: &Sandbox) -> PathBuf {
    sandbox.config_home().join("scm-cli/tenants/lab.toml")
}

#[track_caller]
fn text(sandbox: &Sandbox) -> String {
    fs::read_to_string(path(sandbox)).unwrap_or_else(|error| panic!("{error}"))
}

/// What the file sets, without its comments.
#[track_caller]
fn saved(sandbox: &Sandbox) -> Table {
    text(sandbox)
        .parse()
        .unwrap_or_else(|error| panic!("{error}"))
}

/// A sandbox with one registered tenant, whose file is `text`.
fn with_file(text: &str) -> Result<Sandbox, HarnessError> {
    let sandbox = Sandbox::new()?;
    sandbox.write_config("selected-tenant", "lab\n")?;
    sandbox.write_config("tenants/lab.toml", text)?;
    Ok(sandbox)
}

/// Writes `value` to a file outside the folder of `scm`, and returns its path.
#[track_caller]
fn secret_file(sandbox: &Sandbox, name: &str, value: &str) -> String {
    let path = sandbox.home().join(name);
    let written = fs::write(&path, value);
    written.unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

/// The flags that give every new setting, with the secrets in files.
#[track_caller]
fn every_flag(sandbox: &Sandbox) -> Vec<String> {
    let mut flags = Vec::new();
    for (flag, _, secret) in SECRETS {
        let path = secret_file(sandbox, flag, &format!("{secret}\n"));
        flags.extend([format!("--{flag}-file"), path]);
    }
    for (flag, _, url) in ENDPOINTS {
        flags.extend([format!("--{flag}"), url.to_owned()]);
    }
    flags
}

/// Fails if `text` is in the output of `run` or in any debug trace.
#[track_caller]
fn is_nowhere(sandbox: &Sandbox, run: &Run, text: &str) {
    for shown in [run.stdout_text(), run.stderr_text()] {
        assert!(!shown.contains(text), "{shown}");
    }
    let traces = fs::read_dir(sandbox.home().join(".local/state/scm-cli/traces"));
    let traces = traces.unwrap_or_else(|error| panic!("{error}"));
    for trace in traces.flatten() {
        let trace = fs::read_to_string(trace.path()).unwrap_or_else(|error| panic!("{error}"));
        assert!(!trace.contains(text), "{trace}");
    }
}

/// The lines that set something once their `#` is gone.
fn commented(text: &str) -> Vec<&str> {
    let is_setting = |line: &&str| line.starts_with("# ") && line.contains(" = ");
    text.lines().filter(is_setting).collect()
}

#[test]
fn add_saves_every_new_setting_and_shows_no_secret() {
    let sandbox = Sandbox::new().unwrap();
    let oauth = secret_file(&sandbox, "oauth", "made-up-oauth");
    let add = scm(&sandbox, &["tenant", "add", "lab"])
        .args(["--tsg-id", "1", "--client-id", "svc"])
        .args(["--client-secret-file", &oauth])
        .args(every_flag(&sandbox));

    let shown = json(add);

    let expected: Table = toml::toml! {
        name = "lab"
        tsg_id = "1"
        client_id = "svc"
        client_secret = "made-up-oauth"
        scanner.api_key = "made-up-scan-key"
        scanner.api_token = "made-up-scan-token"
        inference.api_key = "made-up-infer-key"
        [endpoints]
        scanner = "https://scan.example"
        inference = "https://infer.example/v1"
    };
    assert_eq!(saved(&sandbox), expected);
    assert!(commented(&text(&sandbox)).is_empty());
    for (_, pointer, _) in SECRETS {
        assert_eq!(shown.pointer(pointer), Some(&json!("[redacted]")));
    }
    for (_, pointer, url) in ENDPOINTS {
        assert_eq!(shown.pointer(pointer), Some(&json!(url)));
    }
    for format in ["pretty", "table", "json"] {
        for args in [
            &["tenant", "get"][..],
            &["tenant", "list"],
            &["tenant", "use", "lab"],
            &["tenant", "update", "lab", "--tsg-id", "5"],
        ] {
            let run = scm(&sandbox, args)
                .args(["--output", format])
                .run()
                .unwrap();
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            is_nowhere(&sandbox, &run, "made-up");
        }
    }
}

/// Neither asks for one of these by itself: there is no terminal here.
#[test]
fn what_is_not_set_is_shown_as_not_set() {
    let sandbox = Sandbox::new().unwrap();
    let add = scm(&sandbox, &["tenant", "add", "lab", "--client-secret-stdin"])
        .args(["--tsg-id", "1", "--client-id", "svc"])
        .stdin("made-up-oauth");
    json(add);

    let listed = json(scm(&sandbox, &["tenant", "list"]));
    for shown in [&json(scm(&sandbox, &["tenant", "get"])), &listed[0]] {
        for (_, pointer, _) in SECRETS {
            assert_eq!(shown.pointer(pointer), Some(&Value::Null), "{pointer}");
        }
        assert_eq!(shown["endpoints"]["scanner"], DEFAULT_SCANNER);
        assert_eq!(shown["endpoints"]["inference"], Value::Null);
    }
    let run = scm(&sandbox, &["tenant", "get"]).run().unwrap();
    let shown = run.stdout_text();
    let line = |heading: &str| shown.lines().find(|line| line.starts_with(heading));
    for heading in ["Scanner API key", "Scanner API token", "Inference API key"] {
        assert!(line(heading).is_some_and(|line| line.ends_with(" -")));
    }
}

/// Removing one `#` and filling in the value sets what the line names, and nothing else.
#[test]
fn each_commented_line_works_alone() {
    let all: Vec<_> = SECRETS.iter().chain(&ENDPOINTS).collect();
    for (set, count) in [
        (&["--tsg-id", "7"][..], 5),
        (&["--scanner-api-token-stdin"], 4),
        (&["--sase-endpoint", "https://other.example"], 5),
        (&["--reset", "sase-endpoint"], 5),
        (&["--scanner-endpoint", "https://scan.example"], 4),
        (&["--inference-endpoint", "https://infer.example"], 4),
    ] {
        let sandbox = with_file(OLD).unwrap();
        json(
            scm(&sandbox, &["tenant", "update", "lab"])
                .args(set)
                .stdin("made-up-scan-token"),
        );
        let (written, before) = (text(&sandbox), saved(&sandbox));
        let lines = commented(&written);
        assert_eq!(lines.len(), count, "{written}");
        for line in lines {
            let (setting, placeholder) = line[2..].split_once(" = ").unwrap();
            // `scanner.api_key` is a setting of its own, `scanner` one of the endpoints.
            let pointer = if setting.contains('.') {
                format!("/{}", setting.replace('.', "/"))
            } else {
                format!("/endpoints/{setting}")
            };
            let (_, _, value) = all.iter().find(|(_, known, _)| *known == pointer).unwrap();
            assert!(placeholder.starts_with("\"<") && placeholder.ends_with(">\""));

            for uncommented in [&line[1..], &line[2..]] {
                let filled = uncommented.replace(placeholder, &format!("\"{value}\""));
                let edited = written.replace(line, &filled);
                sandbox.write_config("tenants/lab.toml", &edited).unwrap();
                json(scm(&sandbox, &["tenant", "get"]));

                let mut expected = before.clone();
                let (table, key) = pointer[1..].split_once('/').unwrap();
                let table = expected.entry(table).or_insert(Table::new().into());
                let table = table.as_table_mut().unwrap();
                assert!(table.insert(key.into(), (*value).into()).is_none());
                assert_eq!(saved(&sandbox), expected, "{line}");

                // It is still there, as a setting and not as a comment, after the next change.
                json(scm(&sandbox, &["tenant", "update", "lab", "--tsg-id", "9"]));
                expected.insert("tsg_id".into(), "9".into());
                assert_eq!(saved(&sandbox), expected, "{line}");
                assert_eq!(commented(&text(&sandbox)).len(), count - 1);
            }
        }
    }
}

/// Not filled in at all, or filled in with the brackets left on.
#[test]
fn a_placeholder_is_refused_with_the_name_of_the_setting() {
    let sandbox = with_file(OLD).unwrap();
    json(scm(&sandbox, &["tenant", "update", "lab", "--tsg-id", "1"]));
    let written = text(&sandbox);
    assert_eq!(commented(&written).len(), 5, "{written}");
    for line in commented(&written) {
        let (setting, placeholder) = line[2..].split_once(" = ").unwrap();
        let name = if setting.contains('.') {
            format!("`{setting}`")
        } else {
            format!("`endpoints.{setting}`")
        };
        let mut values = vec![
            placeholder.to_owned(),
            "\"<made-up-value>\"".into(),
            "\"<made-up-value\"".into(),
            placeholder.replace('>', ">made-up-value"),
            placeholder.replace('<', "made-up-value<"),
        ];
        if setting.contains('.') {
            values.push("\"made-up-value>\"".into());
            values.push("[\"made-up-value\"]".into());
            // A placeholder that the user wrote, with words of the name that the error has to show.
            for inner in [
                "api_key",
                "api_token",
                "token",
                "scanner",
                "API key",
                setting,
            ] {
                values.push(format!("\"<{inner}>\""));
            }
        } else {
            values.push("\"https://<made-up-value>\"".into());
        }
        for value in values {
            let edited = written.replace(line, &format!("{setting} = {value}"));
            sandbox.write_config("tenants/lab.toml", &edited).unwrap();
            for args in [
                &["tenant", "get"][..],
                &["tenant", "list"],
                &["tenant", "use", "lab"],
                &["tenant", "update", "lab", "--client-id", "new"],
                &["iam", "scopes", "list"],
                &["doctor"],
            ] {
                let run = scm(&sandbox, args).run().unwrap();
                assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
                let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
                assert!(shown.contains(&name), "{setting} = {value}: {shown}");
                assert!(!shown.contains("[redacted]"), "{shown}");
                is_nowhere(&sandbox, &run, "made-up");
            }
            assert_eq!(text(&sandbox), edited);
        }
        let unfilled = written.replace(line, &line[2..]);
        sandbox.write_config("tenants/lab.toml", &unfilled).unwrap();
        let stderr = failing(scm(&sandbox, &["tenant", "get"]), 1);
        assert!(stderr.contains("placeholder"), "{stderr}");
    }
}

#[test]
fn a_broken_setting_is_refused_without_showing_it() {
    for (line, why) in [
        ("scanner = \"made-up\"", "`scanner`"),
        ("inference = \"made-up\"", "`inference`"),
        (
            "scanner.made-up = \"made-up\"",
            "`scanner.api_key`, `scanner.api_token`",
        ),
        ("inference.token = \"made-up\"", "`inference.api_key`"),
        ("scanner.api_key = 12345678", "`scanner.api_key`"),
        ("scanner.api_key = \"\"", "`scanner.api_key`"),
        ("scanner.api_key = \"q7z\"", "`scanner.api_key`"),
        ("scanner.api_token = \"made up\"", "`scanner.api_token`"),
        ("inference.api_key = \"made-üp\"", "`inference.api_key`"),
        ("inference.api_key = \"made-up", "line 8"),
        ("scanner.api_key = made-up", "line 8"),
        // Below `[endpoints]`, where it means something else.
        (
            "[endpoints]\nscanner.api_key = \"made-up\"",
            "`endpoints.scanner`",
        ),
        (
            "[endpoints]\nscanner = \"http://made-up.example\"",
            "`endpoints.scanner`",
        ),
        // Whatever else is wrong with the file.
        (
            "scanner.api_key = \"made-up-key\"\ntypo = 1",
            "does not know",
        ),
    ] {
        let (settings, _) = OLD.split_once("\n[endpoints]").unwrap();
        let sandbox = with_file(&format!("{settings}\n\n{line}\n")).unwrap();
        for args in [&["tenant", "get"][..], &["tenant", "list"], &["doctor"]] {
            let run = scm(&sandbox, args).run().unwrap();
            assert_eq!(run.code(), Some(1), "{line}: {}", run.stderr_text());
            let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
            assert!(shown.contains(why), "{line}: {shown}");
            for value in ["made", "12345678", "q7z"] {
                is_nowhere(&sandbox, &run, value);
            }
        }
    }
}

/// TOML has other ways to write the same.
#[test]
fn a_file_may_use_tables_too() {
    let text = OLD.to_owned()
        + "[inference]\napi_key = \"made-up-infer-key\"\n[scanner]\napi_key = \"made-up-scan-key\"\n";
    let sandbox = with_file(&text).unwrap();
    let before = saved(&sandbox);
    json(scm(
        &sandbox,
        &["tenant", "update", "lab", "--client-id", "svc"],
    ));
    assert_eq!(saved(&sandbox), before);
}

#[test]
fn a_file_from_before_is_read_and_keeps_what_it_has() {
    for old in [OLD, OLD.split_once("\n[endpoints]").unwrap().0] {
        let sandbox = with_file(old).unwrap();
        let before = saved(&sandbox);
        assert_eq!(json(scm(&sandbox, &["tenant", "get"]))["name"], "lab");
        assert_eq!(text(&sandbox), old, "reading changes nothing");

        json(scm(
            &sandbox,
            &["tenant", "update", "lab", "--client-id", "new"],
        ));

        let mut expected = before;
        expected.insert("client_id".into(), "new".into());
        let endpoints = expected.entry("endpoints");
        endpoints.or_insert(Table::new().into());
        assert_eq!(saved(&sandbox), expected);
    }
}

#[test]
fn update_changes_and_resets_one_setting_and_keeps_the_others() {
    let sandbox = with_file(OLD).unwrap();
    json(scm(&sandbox, &["tenant", "update", "lab"]).args(every_flag(&sandbox)));
    let full = saved(&sandbox);
    for (flag, pointer, old) in SECRETS.into_iter().chain(ENDPOINTS) {
        let (table, key) = pointer[1..].split_once('/').unwrap();
        let is_secret = !flag.ends_with("endpoint");

        let new = if is_secret {
            "made-up-anew"
        } else {
            "https://new.example"
        };
        let update = scm(&sandbox, &["tenant", "update", "lab"]);
        json(if is_secret {
            update.args([format!("--{flag}-stdin")]).stdin(new)
        } else {
            update.args([format!("--{flag}"), new.into()])
        });
        let mut expected = full.clone();
        expected[table][key] = new.into();
        assert_eq!(saved(&sandbox), expected, "{flag}");

        let shown = json(scm(&sandbox, &["tenant", "update", "lab", "--reset", flag]));
        let not_set = match flag {
            "scanner-endpoint" => json!(DEFAULT_SCANNER),
            _ => Value::Null,
        };
        assert_eq!(shown.pointer(pointer), Some(&not_set), "{flag}");
        let table = expected[table].as_table_mut().unwrap();
        table.remove(key);
        let mut left = saved(&sandbox);
        // The last one of a table takes the table with it.
        left.entry("inference").or_insert(Table::new().into());
        assert_eq!(left, expected, "{flag}");
        assert!(!text(&sandbox).contains(old), "{flag}");
        assert_eq!(commented(&text(&sandbox)).len(), 1, "{flag}");

        sandbox
            .write_config("tenants/lab.toml", full.to_string())
            .unwrap();
    }
    let all: Vec<_> = SECRETS.iter().chain(&ENDPOINTS).collect();
    let resets = all.iter().flat_map(|(flag, _, _)| ["--reset", *flag]);
    json(scm(&sandbox, &["tenant", "update", "lab"]).args(resets));
    assert_eq!(saved(&sandbox), OLD.parse::<Table>().unwrap());
}

#[test]
fn flags_that_do_not_go_together_are_a_usage_error() {
    let sandbox = with_file(OLD).unwrap();
    let mut typed = Vec::new();
    let mut wrong = vec![vec![
        "--scanner-endpoint=https://a.example".to_owned(),
        "--reset=scanner-endpoint".into(),
    ]];
    let secrets = ["client-secret"]
        .into_iter()
        .chain(SECRETS.map(|(flag, _, _)| flag));
    for flag in secrets.clone() {
        for other in secrets.clone().filter(|other| *other != flag) {
            // There is one standard input, and a prompt needs it to be a terminal.
            wrong.push(vec![format!("--{flag}-stdin"), format!("--{other}-stdin")]);
            wrong.push(vec![format!("--{flag}-stdin"), format!("--{other}-prompt")]);
        }
        let ways = [
            format!("--{flag}-stdin"),
            format!("--{flag}-file=/dev/null"),
            format!("--{flag}-prompt"),
        ];
        for (first, second) in [(0, 1), (0, 2), (1, 2)] {
            wrong.push(vec![ways[first].clone(), ways[second].clone()]);
        }
        if flag != "client-secret" {
            wrong.push(vec![format!("--{flag}-stdin"), format!("--reset={flag}")]);
            wrong.push(vec![format!("--{flag}-prompt"), format!("--reset={flag}")]);
        }
        // A secret as an argument, in every form that somebody may try.
        typed.push(vec![format!("--{flag}"), "made-up-typed".into()]);
        typed.push(vec![format!("--{flag}=made-up-typed")]);
        typed.push(vec![format!("--{flag}-stdin=made-up-typed")]);
        typed.push(vec![format!("--{flag}-prompt=made-up-typed")]);
        typed.push(vec!["--reset".into(), format!("{flag}=made-up-typed")]);
    }
    let wrong = wrong.into_iter().map(|args| (args, "cannot be used"));
    for (args, why) in wrong.chain(typed.into_iter().map(|args| (args, ""))) {
        let update = scm(&sandbox, &["tenant", "update", "lab"])
            .args(&args)
            .stdin("made-up-piped");
        let stderr = failing(update, 2);
        assert!(stderr.contains(why), "{args:?}: {stderr}");
        assert!(!stderr.contains("made-up"), "{args:?}: {stderr}");
    }
    let add = scm(&sandbox, &["tenant", "add", "two", "--tsg-id=2"])
        .args(["--client-id=svc", "--client-secret-stdin"])
        .args(["--inference-api-key-stdin"])
        .stdin("made-up-piped");
    assert!(failing(add, 2).contains("cannot be used"));
    assert_eq!(text(&sandbox), OLD);
}

/// `add` asks for the client secret unless a flag gives it, and that needs standard input too.
#[test]
fn add_reads_another_secret_from_standard_input_only_with_a_file_for_the_client_secret() {
    let sandbox = with_file(OLD).unwrap();
    let args = ["tenant", "add", "two", "--tsg-id=2", "--client-id=svc"];
    for (flag, pointer, _) in SECRETS {
        let flag = format!("--{flag}-stdin");
        // A secret that would be refused, had it been read.
        let stderr = failing(scm(&sandbox, &args).args([&flag]).stdin("q7z"), 2);
        assert!(stderr.contains(&format!("`{flag}`")), "{stderr}");
        assert!(stderr.contains("`--client-secret-file`"), "{stderr}");
        assert!(
            !sandbox
                .config_home()
                .join("scm-cli/tenants/two.toml")
                .exists()
        );

        let secret = sandbox.home().join("secret");
        fs::write(&secret, "made-up-client").unwrap();
        let file = format!("--client-secret-file={}", secret.display());
        let add = scm(&sandbox, &args).args([flag, file]);
        assert_eq!(
            json(add.stdin("made-up-piped")).pointer(pointer),
            Some(&json!("[redacted]"))
        );
        assert_eq!(
            scm(&sandbox, &["tenant", "remove", "two", "--force"])
                .run()
                .unwrap()
                .code(),
            Some(0)
        );
    }
}

/// Without a terminal to ask on, the error says which secret is missing.
#[test]
fn a_prompt_without_a_terminal_names_the_secret() {
    let sandbox = with_file(OLD).unwrap();
    let add = ["tenant", "add", "two", "--tsg-id=2", "--client-id=svc"];
    let update = |flag| ["tenant", "update", "lab", flag];
    for (args, what) in [
        (&add[..], "the client secret: "),
        (&update("--client-secret-prompt"), "the client secret: "),
        (&update("--scanner-api-key-prompt"), "the scanner API key: "),
        (
            &update("--scanner-api-token-prompt"),
            "the scanner API token: ",
        ),
        (
            &update("--inference-api-key-prompt"),
            "the inference API key: ",
        ),
    ] {
        let stderr = failing(scm(&sandbox, args), 1);
        assert!(stderr.contains(what), "{args:?}: {stderr}");
        assert!(stderr.contains("no terminal to ask on"), "{stderr}");
    }
}

/// The limits of the SDK, which would otherwise refuse the value only at the first request.
#[test]
fn a_value_that_the_sdk_refuses_is_refused_when_it_is_entered() {
    let sandbox = with_file(OLD).unwrap();
    for (flag, _, _) in SECRETS {
        let longest = if flag == "inference-api-key" {
            16 * 1024
        } else {
            2048
        };
        let long = "x".repeat(longest + 1);
        for (value, why) in [
            (
                long.as_str(),
                if longest == 2048 { "2048" } else { "16 KiB" },
            ),
            ("", "is empty"),
            ("q7z", "fewer than 4"),
            ("made up", "visible ASCII"),
            ("made-up\nmore", "visible ASCII"),
            ("made-up\u{1b}", "visible ASCII"),
            ("made-üp", "visible ASCII"),
            ("<made-up>", "`<`"),
        ] {
            let path = secret_file(&sandbox, "made-up-file", value);
            let file =
                scm(&sandbox, &["tenant", "update", "lab"]).args([format!("--{flag}-file"), path]);
            let stdin = scm(&sandbox, &["tenant", "update", "lab"])
                .args([format!("--{flag}-stdin")])
                .stdin(value);
            for (runner, way) in [(file, "file"), (stdin, "stdin")] {
                let stderr = failing(runner, 1);
                assert!(stderr.contains(why), "{flag} {value:?}: {stderr}");
                assert!(stderr.contains(&format!("`--{flag}-{way}`")), "{stderr}");
                for part in ["made", "q7z", "xxxx"] {
                    assert!(!stderr.contains(part), "{stderr}");
                }
            }
            assert_eq!(text(&sandbox), OLD);
        }
        // Characters that TOML escapes, which make the file as long as it can be.
        let longest = "\\\"".repeat(longest / 2);
        json(
            scm(&sandbox, &["tenant", "update", "lab"])
                .args([format!("--{flag}-stdin")])
                .stdin(format!("{longest}\n")),
        );
        assert!(text(&sandbox).len() > longest.len());
        json(scm(&sandbox, &["tenant", "get"]));
        sandbox.write_config("tenants/lab.toml", OLD).unwrap();
    }
    // The path may be the secret itself.
    let stderr = failing(
        scm(&sandbox, &["tenant", "update", "lab"]).args(["--scanner-api-key-file", "made-up-key"]),
        1,
    );
    assert!(!stderr.contains("made-up"), "{stderr}");
}

#[test]
fn an_endpoint_of_the_new_services_has_the_rules_of_the_others() {
    let sandbox = with_file(OLD).unwrap();
    for (flag, _, _) in ENDPOINTS {
        for url in [
            "made-up",
            "http://made-up.example",
            "https://made-up@a.example",
            "https://a.example?made-up",
            "<made-up>",
        ] {
            let update = scm(&sandbox, &["tenant", "update", "lab"]);
            let stderr = failing(update.args([format!("--{flag}={url}")]), 2);
            assert!(stderr.contains(&format!("`--{flag}`")), "{stderr}");
            assert!(!stderr.contains("made-up"), "{stderr}");
        }
    }
    assert_eq!(text(&sandbox), OLD);
}

/// A comment that somebody wrote is gone after `update` (DESIGN section 6), and help says so.
#[test]
fn update_drops_comments_and_says_so() {
    let sandbox = with_file(&format!("{OLD}# mine\n")).unwrap();
    json(scm(&sandbox, &["tenant", "update", "lab", "--tsg-id", "2"]));
    assert!(!text(&sandbox).contains("mine"));
    let help = scm(&sandbox, &["tenant", "update", "--help"])
        .run()
        .unwrap();
    assert!(help.stdout_text().contains("comments"));
}
