//! The AIRS shortcut (ADR 0001, DESIGN section 4): `scm` started through a link named `airs`.
//! `crates/scm-cli-probe/tests/shortcut.rs` tests it on commands that do something.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

const FORWARDED: [&str; 5] = ["dlp", "iam", "tenant", "doctor", "workflows"];

fn scm(args: &[&str]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, SCM).args(args).run()
}

fn airs(args: &[impl AsRef<OsStr>]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, SCM)
        .through_airs_link()
        .args(args)
        .run()
}

/// Runs `airs`, checks that it failed as a usage error with nothing on standard output, and returns
/// standard error.
#[track_caller]
fn usage_error(args: &[&str]) -> String {
    let output = airs(args).unwrap_or_else(|error| panic!("{args:?}: {error}"));
    let stderr = output.stderr_text().into_owned();
    assert_eq!(output.code(), Some(2), "{args:?}: {stderr}");
    assert_eq!(output.stdout(), b"", "{args:?}");
    assert!(stderr.starts_with("error: "), "{args:?}: {stderr}");
    stderr
}

/// Checks that `airs <typed>` and `scm <full>` end the same way and print the same, once `scm_name`
/// in the text of `scm` is read as `airs_name`.
#[track_caller]
fn assert_same(
    typed: &[&str],
    full: &[&str],
    scm_name: &str,
    airs_name: &str,
) -> Result<(), HarnessError> {
    let (airs, scm) = (airs(typed)?, scm(full)?);
    let renamed = |text: &str| text.replace(scm_name, airs_name);

    assert_eq!(airs.code(), scm.code(), "{typed:?}");
    assert_eq!(airs.stdout_text(), renamed(&scm.stdout_text()), "{typed:?}");
    assert_eq!(airs.stderr_text(), renamed(&scm.stderr_text()), "{typed:?}");
    Ok(())
}

#[test]
fn a_forwarded_command_is_the_scm_command() {
    for name in FORWARDED {
        let (scm_name, airs_name) = (format!("scm {name}"), format!("airs {name}"));
        // What `doctor` prints depends on the sandbox; `tests/doctor.rs` compares it.
        if name != "doctor" {
            assert_same(&[name], &[name], &scm_name, &airs_name).unwrap();
        }
        for args in [
            vec![name, "list"],
            vec![name, "area", "list", "--limit", "5"],
            vec!["--output", "json", "--tenant", "lab", name, "list"],
            vec![name, "--quiet", "--debug", "list"],
            vec![name, "--help"],
            vec![name, "--no-such-flag"],
            vec![name, "--output", "yaml"],
            vec![name, "--version"],
            vec!["--version", name],
        ] {
            assert_same(&args, &args, &scm_name, &airs_name).unwrap();
        }
    }
}

/// Both names use the same registered tenants.
#[test]
fn airs_tenant_list_is_scm_tenant_list() {
    let sandbox = Sandbox::new().unwrap();
    let run = |airs: bool, args: &[&str]| {
        let runner = Runner::new(&sandbox, SCM).args(args);
        let runner = if airs {
            runner.through_airs_link()
        } else {
            runner
        };
        runner.stdin("invented-secret").run().unwrap()
    };
    for (airs, name) in [(true, "one"), (false, "two")] {
        let add = [
            "tenant",
            "add",
            name,
            "--tsg-id=1",
            "--client-id=svc",
            "--client-secret-stdin",
        ];
        assert_eq!(run(airs, &add).code(), Some(0));
    }
    for args in [
        &["tenant", "list"][..],
        &["tenant", "list", "--output", "json"],
        &["--output", "table", "tenant", "ls"],
        &["tenant", "get", "two"],
        &["--tenant", "two", "tenant", "path"],
    ] {
        let (airs, scm) = (run(true, args), run(false, args));
        assert_eq!(airs.code(), Some(0), "{args:?}: {}", airs.stderr_text());
        assert!(airs.stdout_text().contains("two"), "{args:?}");
        assert_eq!(airs.stdout_text(), scm.stdout_text(), "{args:?}");
        assert_eq!(airs.stderr_text(), scm.stderr_text(), "{args:?}");
    }
}

#[test]
fn an_airs_command_is_the_scm_airs_command() {
    for args in [
        vec!["runtime"],
        vec!["runtime", "profiles", "create"],
        vec!["runtime", "deployment-profiles", "create"],
        vec!["redteam", "--quiet", "instances", "list", "--limit", "5"],
        vec!["--output", "json", "supplychain", "agentguard-scans"],
        vec!["workspaces", "archive", "s3cret"],
        vec!["--tenant=lab", "supplychain"],
        vec!["redteam", "network-broker", "stats"],
        vec!["redteam", "languages"],
        vec!["gateway", "workspaces", "create"],
        vec!["no-such-area"],
        vec!["show", "object"],
    ] {
        let full: Vec<&str> = ["airs"].iter().chain(&args).copied().collect();
        assert_same(&args, &full, "scm airs", "airs").unwrap();
    }
}

#[test]
fn what_has_not_landed_is_spelled_as_airs_reaches_it() {
    assert_eq!(
        usage_error(&["dlp"]),
        "error: `airs dlp` is not available yet\n"
    );
}

/// Clap reads no command after `--`, not even a forwarded one.
#[test]
fn a_word_after_two_dashes_is_no_command() {
    for args in [["--", "tenant", "list"], ["--", "runtime", "list"]] {
        let stderr = usage_error(&args);
        assert!(
            stderr.starts_with("error: unexpected argument\n"),
            "{stderr}"
        );
    }
}

#[test]
fn a_command_that_does_nothing_writes_no_debug_trace() {
    for args in [["--debug", "workflows"], ["tenant", "--debug"]] {
        let sandbox = Sandbox::new().unwrap();
        let output = Runner::new(&sandbox, SCM)
            .through_airs_link()
            .args(args)
            .run()
            .unwrap();
        assert_eq!(output.code(), Some(2));
        assert!(!output.stderr_text().contains("debug trace"));
        assert!(!sandbox.home().join(".local").exists());
    }
}

#[test]
fn help_lists_the_forwarded_commands_under_from_scm() {
    for flag in ["--help", "-h"] {
        let output = airs(&[flag]).unwrap();
        let stdout = output.stdout_text();

        assert_eq!(output.code(), Some(0), "{flag}");
        assert_eq!(output.stderr(), b"", "{flag}");
        assert!(stdout.contains("Usage: airs "), "{stdout}");
        let (own, forwarded) = stdout.split_once("\nFrom scm:\n").unwrap();
        for name in FORWARDED {
            assert!(forwarded.contains(&format!("  {name} ")), "{stdout}");
            assert!(!own.contains(&format!("\n  {name} ")), "{stdout}");
        }
        assert_eq!(forwarded.trim_end().lines().count(), 5, "{stdout}");
        for flag in ["--output", "--quiet", "--debug", "--tenant", "--version"] {
            assert!(own.contains(flag), "{stdout}");
        }
        assert!(!stdout.contains("sase"), "{stdout}");
    }
    assert!(!scm(&["--help"]).unwrap().stdout_text().contains("From scm"));
}

#[test]
fn any_other_domain_names_the_scm_command() {
    for (typed, domain) in [
        ("sase", "sase"),
        ("firewalls", "firewalls"),
        ("ngfw", "firewalls"),
        ("browser", "browser"),
        ("seb", "browser"),
        ("subscription", "subscription"),
        ("incidents", "incidents"),
    ] {
        for args in [
            vec![typed],
            vec![typed, "--help"],
            vec![typed, "s3cret", "--s3cret=s3cret"],
            vec!["--output", "json", typed, "list"],
            vec!["--version", typed],
            vec!["-V", typed],
        ] {
            assert_eq!(
                usage_error(&args),
                format!("error: `{domain}` is not part of `airs`; use `scm {domain}`\n"),
                "{args:?}"
            );
        }
    }
}

#[test]
fn a_second_airs_is_not_accepted() {
    for args in [vec!["airs"], vec!["--quiet", "airs", "s3cret", "--help"]] {
        assert_eq!(
            usage_error(&args),
            "error: `airs` is already inside the airs domain; leave out the second `airs`\n"
        );
    }
}

#[test]
fn an_old_wording_names_a_form_that_works_from_airs() {
    let cases: &[(&[&str], &[&str])] = &[
        (
            &["runtime", "dlp", "incidents"],
            &["`airs dlp`, which is not available yet"],
        ),
        (&["scopes", "list"], &["`airs iam scopes`"]),
        (&["gateway", "scopes", "list"], &["`airs iam scopes`"]),
        (&["tenant", "create", "s3cret"], &["`airs tenant add`"]),
        (&["tenant", "delete", "s3cret"], &["`airs tenant remove`"]),
        (&["tenant", "read", "s3cret"], &["`airs tenant get`"]),
        (&["tenant", "set", "s3cret"], &["`airs tenant update`"]),
        (&["tenant", "switch", "s3cret"], &["`airs tenant use`"]),
        (
            &["workflows", "strata-deploy"],
            &[
                "`airs workflows deploy`; it does not take a folder of prisma-airs-cli, so export again with scm, \
                 into files such as `objects/addresses.yaml`",
            ],
        ),
        (
            &["strata", "s3cret"],
            &["`scm firewalls` or `scm sase`, which does not have every command yet"],
        ),
        (
            &["--quiet", "strata", "objects", "s3cret"],
            &[
                "`scm firewalls objects` or `scm sase objects`, which does not have every command yet",
            ],
        ),
        (
            &["strata", "network", "nat-rule", "backup", "--file=s3cret"],
            &[
                "`scm firewalls network nat-rules export`; `--position` is now `--rulebase`, which is always \
                 required; it was `pre` if left out; `--file` is now `--to-file`",
            ],
        ),
        (
            &["strata", "incidents"],
            &["`scm incidents`, which is not available yet"],
        ),
    ];
    for (args, new) in cases {
        let stderr = usage_error(args);
        assert!(stderr.contains("prisma-airs-cli"), "{args:?}: {stderr}");
        assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        for name in *new {
            assert!(
                stderr.contains(&format!("is now {name}\n")),
                "{args:?}: {stderr}"
            );
        }
    }
}

#[test]
fn a_dropped_command_names_what_airs_reaches() {
    for old in ["tenancy", "tsg", "tsgs"] {
        for args in [
            &[old][..],
            &[old, "--help"],
            &["--quiet", old, "delete", "s3cret", "--s3cret"],
        ] {
            let stderr = usage_error(args);
            let expected =
                format!("error: `{old}` was dropped, because scm does not manage tenants");
            assert!(stderr.starts_with(&expected), "{args:?}: {stderr}");
            assert!(stderr.contains("; see `airs tenant`\n"), "{stderr}");
            assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        }
    }
}

#[test]
fn a_command_of_the_mcp_service_names_its_client() {
    for args in [
        &["mcp", "login", "s3cret"][..],
        &["runtime", "history", "query"],
        &["--quiet", "runtime", "sync", "--mcp", "s3cret"],
    ] {
        let stderr = usage_error(args);
        assert!(
            stderr.contains("` was dropped, because scm does"),
            "{stderr}"
        );
        assert!(
            stderr.contains("prisma-airs-cli remains its client\n"),
            "{stderr}"
        );
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
}

#[test]
fn usage_errors_never_repeat_what_was_typed() {
    let cases: &[&[&str]] = &[
        &["s3cret"],
        &["--s3cret"],
        &["--token=s3cret"],
        &["--token", "s3cret", "sase"],
        &["--", "s3cret"],
        &["--output=s3cret", "tenant"],
        &["--version", "s3cret"],
        &["tenant", "--s3cret"],
        &["runtime", "--key", "s3cret"],
        &["sases3cret"],
    ];
    for args in cases {
        let stderr = usage_error(args);
        assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
    }
}

#[test]
fn an_argument_that_is_not_utf_8_is_a_usage_error() {
    let output = airs(&[OsStr::from_bytes(b"\xff")]).unwrap();
    assert_eq!(output.code(), Some(2));
    assert_eq!(output.stdout(), b"");
}

/// The answer of `scm` to `incidents`, which the shortcut does not forward, tells the two apart.
#[test]
fn only_the_exact_base_name_airs_is_the_shortcut() {
    let is_shortcut = |name: &OsStr| {
        let sandbox = Sandbox::new().unwrap();
        let link = sandbox.home().join(name);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(SCM, &link).unwrap();
        let output = Runner::new(&sandbox, link)
            .args(["incidents"])
            .run()
            .unwrap();
        assert_eq!(output.code(), Some(2));
        match &*output.stderr_text() {
            "error: `scm incidents` is not available yet\n" => false,
            "error: `incidents` is not part of `airs`; use `scm incidents`\n" => true,
            other => panic!("{other}"),
        }
    };

    assert!(is_shortcut("airs".as_ref()));
    assert!(is_shortcut("scm/airs".as_ref()));
    for name in [
        "scm", "airs.exe", "AIRS", "airs-cli", "airs2", "my-airs", "airs ", "airs/scm",
    ] {
        assert!(!is_shortcut(name.as_ref()), "{name}");
    }
    // The file system of macOS refuses such a name, so no program can have it there.
    #[cfg(not(target_os = "macos"))]
    {
        let mut not_utf_8 = std::ffi::OsString::from("airs");
        not_utf_8.push(OsStr::from_bytes(b"\xff"));
        assert!(!is_shortcut(&not_utf_8));
    }
}
