//! The questions of `scm tenant`, answered on a terminal. Everything else is tested in
//! `crates/scm-cli/tests/tenant.rs`.

use scm_cli_test_harness::{Run, Runner, Sandbox};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");

const LAB: &str = "name = \"lab\"\ntsg_id = \"1\"\nclient_id = \"svc\"\n\
                   client_secret = \"invented-s3cret\"\n";

fn sandbox() -> Sandbox {
    let sandbox = Sandbox::new().unwrap_or_else(|error| panic!("{error}"));
    for (path, text) in [("tenants/lab.toml", LAB), ("selected-tenant", "lab\n")] {
        let written = sandbox.write_config(path, text);
        assert!(written.is_ok());
    }
    sandbox
}

/// Runs `scm tenant` on a terminal and types `typed` at its first question.
fn answer(sandbox: &Sandbox, options: &[&str], args: &[&str], typed: &str) -> Run {
    Runner::new(sandbox, IN_TERMINAL)
        .args(options)
        .args([SCM, "tenant"])
        .args(args)
        .stdin(typed)
        .run()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn is_registered(sandbox: &Sandbox, name: &str) -> bool {
    let path = format!("scm-cli/tenants/{name}.toml");
    sandbox.config_home().join(path).exists()
}

#[test]
fn remove_asks_first_and_names_the_tenant() {
    for yes in ["y\n", "Y\n", "yes\n", " YES \n"] {
        let sandbox = sandbox();
        let run = answer(&sandbox, &[], &["remove", "lab"], yes);
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(0), "{shown}");
        assert!(
            shown.contains("Remove the registered tenant lab"),
            "{shown}"
        );
        assert!(!is_registered(&sandbox, "lab"), "{yes}");
        assert!(
            !sandbox
                .config_home()
                .join("scm-cli/selected-tenant")
                .exists()
        );
    }
}

/// The short name has the same question.
#[test]
fn rm_asks_first_as_remove_does() {
    for (typed, code) in [("n\n", 1), ("y\n", 0)] {
        let sandbox = sandbox();
        let run = answer(&sandbox, &[], &["rm", "lab"], typed);
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(code), "{shown}");
        assert!(
            shown.contains("Remove the registered tenant lab"),
            "{shown}"
        );
        assert_eq!(is_registered(&sandbox, "lab"), code == 1, "{shown}");
    }
}

#[test]
fn anything_but_yes_changes_nothing() {
    // The last one is Ctrl-D, the end of the input.
    for no in ["\n", "n\n", "no\n", "yep\n", "lab\n", "\u{4}"] {
        let sandbox = sandbox();
        let run = answer(&sandbox, &[], &["remove", "lab"], no);
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{no}: {shown}");
        assert!(shown.contains("nothing changed"), "{shown}");
        assert!(is_registered(&sandbox, "lab"), "{no}");
        assert!(
            sandbox
                .config_home()
                .join("scm-cli/selected-tenant")
                .exists()
        );
    }
}

#[test]
fn a_signal_at_the_question_changes_nothing() {
    for (options, typed, code) in [
        (&[][..], "\u{3}", 130),
        (&["--terminate"], "y", 143),
        (&["--hang-up"], "", 129),
    ] {
        let sandbox = sandbox();
        let run = answer(&sandbox, options, &["remove", "lab"], typed);
        assert_eq!(run.code(), Some(code), "{}", run.stdout_text());
        assert!(is_registered(&sandbox, "lab"));
    }
}

#[test]
fn force_asks_nothing_and_a_missing_tenant_neither() {
    let sandbox = sandbox();
    let run = answer(&sandbox, &[], &["remove", "other"], "y\n");
    assert_eq!(run.code(), Some(1));
    assert!(!run.stdout_text().contains("[y/N]"));
    let run = answer(&sandbox, &[], &["remove", "lab", "--force"], "");
    assert_eq!(run.code(), Some(0));
    assert!(!run.stdout_text().contains("[y/N]"));
    assert!(!is_registered(&sandbox, "lab"));
}

#[test]
fn add_asks_for_the_secret_without_showing_it() {
    let sandbox = sandbox();
    let args = ["add", "two", "--tsg-id", "2", "--client-id", "svc"];
    let run = answer(&sandbox, &[], &args, "typed-s3cret\n");
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(shown.contains("Client secret: "), "{shown}");
    assert!(!shown.contains("typed-s3cret"), "{shown}");
    let path = sandbox.config_home().join("scm-cli/tenants/two.toml");
    let saved = std::fs::read_to_string(path).unwrap();
    assert!(
        saved.contains("client_secret = \"typed-s3cret\"\n"),
        "{saved}"
    );
}

#[test]
fn nobody_is_asked_for_a_secret_that_cannot_be_saved() {
    let sandbox = sandbox();
    for (args, code) in [
        (["add", "lab", "--tsg-id=2", "--client-id=svc"], 1),
        (["add", "two", "--tsg-id=x", "--client-id=svc"], 2),
        (["update", "two", "--tsg-id=2", "--client-secret-prompt"], 1),
    ] {
        let run = answer(&sandbox, &[], &args, "typed-s3cret\n");
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(code), "{shown}");
        assert!(!shown.contains("secret: "), "{shown}");
    }
}

#[test]
fn nothing_is_asked_while_a_file_is_broken() {
    let add = &["add", "two", "--tsg-id=2", "--client-id=svc"][..];
    let update = &["update", "lab", "--client-secret-prompt"][..];
    let remove = &["remove", "lab"][..];
    for (broken, commands) in [
        ("tenants/lab.toml", &[update][..]),
        ("selected-tenant", &[add, update, remove]),
    ] {
        let sandbox = sandbox();
        assert!(sandbox.write_config(broken, "not valid").is_ok());
        for args in commands {
            let run = answer(&sandbox, &[], args, "typed-s3cret\n");
            let shown = run.stdout_text();
            assert_eq!(run.code(), Some(1), "{shown}");
            assert!(shown.contains(broken), "{shown}");
            for question in ["secret: ", "[y/N]"] {
                assert!(!shown.contains(question), "{shown}");
            }
        }
    }
}

#[test]
fn update_asks_for_a_new_secret_only_when_told_to() {
    let sandbox = sandbox();
    let args = ["update", "lab", "--client-secret-prompt"];
    let run = answer(&sandbox, &[], &args, "typed-s3cret\n");
    let shown = run.stdout_text();
    assert_eq!(run.code(), Some(0), "{shown}");
    assert!(!shown.contains("typed-s3cret"), "{shown}");
    let path = sandbox.config_home().join("scm-cli/tenants/lab.toml");
    let saved = std::fs::read_to_string(path).unwrap();
    assert!(
        saved.contains("client_secret = \"typed-s3cret\"\n"),
        "{saved}"
    );
}

/// The other secrets are asked for only when told to, after everything else has been checked.
#[test]
fn the_other_secrets_are_asked_for_only_when_told_to() {
    for (flag, label, setting) in [
        (
            "--scanner-api-key-prompt",
            "Scanner API key: ",
            "scanner.api_key",
        ),
        (
            "--scanner-api-token-prompt",
            "Scanner API token: ",
            "scanner.api_token",
        ),
        (
            "--inference-api-key-prompt",
            "Inference API key: ",
            "inference.api_key",
        ),
    ] {
        let sandbox = sandbox();
        let secret = sandbox.home().join("secret");
        std::fs::write(&secret, "invented-oauth").unwrap();
        let from_file = format!("--client-secret-file={}", secret.display());
        let add = ["add", "two", "--tsg-id=2", "--client-id=svc", &from_file];
        for (name, args) in [("two", &add[..]), ("lab", &["update", "lab"])] {
            // Other formats show the settings under the same words.
            let args = [args, &[flag, "--output=json"]].concat();
            let run = answer(&sandbox, &[], &args, "typed-s3cret\n");
            let shown = run.stdout_text();
            assert_eq!(run.code(), Some(0), "{shown}");
            assert!(shown.contains(label), "{shown}");
            assert!(!shown.contains("typed-s3cret"), "{shown}");
            let path = format!("scm-cli/tenants/{name}.toml");
            let saved = std::fs::read_to_string(sandbox.config_home().join(path)).unwrap();
            let line = format!("\n{setting} = \"typed-s3cret\"\n");
            assert!(saved.contains(&line), "{saved}");
        }

        // Without the flag, or for nothing, nobody is asked.
        let update = ["update", "lab", "--tsg-id=3", "--output=json"];
        let run = answer(&sandbox, &[], &update, "");
        assert_eq!(run.code(), Some(0), "{}", run.stdout_text());
        assert!(!run.stdout_text().contains(label));
        for name in ["lab", "x y"] {
            let add = ["add", name, "--tsg-id=2", "--client-id=svc", &from_file];
            let run = answer(&sandbox, &[], &[&add[..], &[flag]].concat(), "typed\n");
            assert_ne!(run.code(), Some(0));
            assert!(!run.stdout_text().contains(label));
        }
    }
}

/// Several may be asked for in one run.
#[test]
fn a_typed_secret_that_is_refused_is_named() {
    let add = ["add", "two", "--tsg-id=2", "--client-id=svc"];
    let update = |flag| ["update", "lab", flag, "--output=json"];
    for (args, what) in [
        (add, "the client secret: "),
        (update("--scanner-api-key-prompt"), "the scanner API key: "),
        (
            update("--inference-api-key-prompt"),
            "the inference API key: ",
        ),
    ] {
        let sandbox = sandbox();
        let run = answer(&sandbox, &[], &args, "ab\n");
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(1), "{shown}");
        let error = format!("{what}the secret has fewer than 4 characters");
        assert!(shown.contains(&error), "{shown}");
    }
}
