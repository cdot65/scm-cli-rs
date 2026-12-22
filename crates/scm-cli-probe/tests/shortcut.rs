//! The AIRS shortcut (DESIGN section 4) on domains that have commands. `shortcut-probe` has a
//! `tenant` and an `airs` domain in the place of the placeholders of `scm`.

use std::error::Error;
use std::fs;

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox};
use serde_json::Value;

const PROBE: &str = env!("CARGO_BIN_EXE_shortcut-probe");

fn scm(args: &[&str]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, PROBE).args(args).run()
}

fn airs(args: &[&str]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, PROBE)
        .through_airs_link()
        .args(args)
        .run()
}

/// Checks that `airs <typed>` and `scm <full>` end with `code` and print the same, once `scm_name`
/// in the text of `scm` is read as `airs_name`.
#[track_caller]
fn assert_same(
    typed: &[&str],
    full: &[&str],
    code: i32,
    (scm_name, airs_name): (&str, &str),
) -> Result<(), HarnessError> {
    let (airs, scm) = (airs(typed)?, scm(full)?);
    let renamed = |text: &str| text.replace(scm_name, airs_name);

    assert_eq!(scm.code(), Some(code), "{full:?}: {}", scm.stderr_text());
    assert_eq!(airs.code(), Some(code), "{typed:?}: {}", airs.stderr_text());
    assert_eq!(airs.stdout_text(), renamed(&scm.stdout_text()), "{typed:?}");
    assert_eq!(airs.stderr_text(), renamed(&scm.stderr_text()), "{typed:?}");
    Ok(())
}

#[test]
fn airs_tenant_list_matches_scm_tenant_list() {
    for args in [
        "tenant list",
        "--output json --tenant lab tenant list --limit 5",
        "tenant --output table list --quiet --tenant=lab",
        "--tenant one tenant list --tenant two",
    ] {
        let args: Vec<&str> = args.split(' ').collect();
        assert_same(&args, &args, 0, ("", "")).unwrap();
    }
    let output = airs(&["tenant", "list", "--output", "json", "--tenant", "lab"]).unwrap();
    let data: Value = serde_json::from_slice(output.stdout()).unwrap();
    let expected = serde_json::json!([{"command": "tenant list", "limit": 100, "tenant": "lab"}]);
    assert_eq!(data, expected);
}

#[test]
fn a_forwarded_command_fails_as_it_does_in_scm() {
    for (args, code) in [
        ("tenant get x", 1),
        ("tenant", 2),
        ("tenant get", 2),
        ("tenant lst", 2),
        ("tenant help", 2),
        ("tenant list --limit x", 2),
        ("tenant list --version", 2),
        ("tenant list --help", 0),
    ] {
        let args: Vec<&str> = args.split(' ').collect();
        // The hint after `help` names the program alone.
        let names = match args[..] {
            [_, "help"] => ("`scm --help`", "`airs --help`"),
            _ => ("scm tenant", "airs tenant"),
        };
        assert_same(&args, &args, code, names).unwrap();
    }
}

#[test]
fn an_airs_command_matches_scm_airs() {
    for (typed, code) in [
        ("runtime profiles list", 0),
        ("--output json runtime --tenant lab profiles list", 0),
        ("--tenant one workspaces list --tenant two", 0),
        ("workspaces list --help", 0),
        ("workspaces get x", 1),
        ("workspaces get", 2),
        ("runtime", 2),
        ("runtime dlp", 2),
    ] {
        let typed: Vec<&str> = typed.split(' ').collect();
        let full: Vec<&str> = ["airs"].iter().chain(&typed).copied().collect();
        let names = match typed[..] {
            [_, "dlp"] => ("`scm dlp`", "`airs dlp`"),
            _ => ("scm airs", "airs"),
        };
        assert_same(&typed, &full, code, names).unwrap();
    }
}

#[test]
fn help_shows_the_areas_apart_from_the_forwarded_commands() {
    let output = airs(&["--help"]).unwrap();
    let stdout = output.stdout_text();

    assert_eq!(output.code(), Some(0));
    assert!(stdout.starts_with("Prisma AIRS\n\nUsage: airs [OPTIONS] <COMMAND>\n"));
    let (own, forwarded) = stdout.split_once("\nFrom scm:\n").unwrap();
    for area in ["runtime", "workspaces"] {
        assert!(own.contains(&format!("\n  {area} ")), "{stdout}");
        assert!(!forwarded.contains(area), "{stdout}");
    }
    assert!(forwarded.contains("  tenant "), "{stdout}");
    assert!(!own.contains("\n  tenant "), "{stdout}");
}

#[test]
fn an_unknown_name_is_an_ordinary_usage_error() {
    for args in [["s3cret", "list"], ["show", "s3cret"], ["scm", "s3cret"]] {
        let output = airs(&args).unwrap();
        let stderr = output.stderr_text();

        assert_eq!(output.code(), Some(2), "{args:?}");
        assert_eq!(output.stdout(), b"", "{args:?}");
        assert!(stderr.starts_with("error: unknown command\n"), "{stderr}");
        assert!(stderr.contains("Usage: airs "), "{stderr}");
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
}

#[test]
fn a_mistyped_or_missing_command_gets_help_from_airs() {
    let stderr = |args: &[&str]| airs(args).unwrap().stderr_text().into_owned();

    assert!(stderr(&["runtme"]).contains("did you mean `runtime`?"));
    assert!(stderr(&["tenatn"]).contains("did you mean `tenant`?"));
    assert!(stderr(&["help"]).contains("use `airs --help`"));
    let missing = stderr(&[]);
    assert!(missing.contains("a command is required"), "{missing}");
    for name in ["runtime", "workspaces", "tenant", "workflows"] {
        assert!(missing.contains(name), "{name}: {missing}");
    }
    assert!(!missing.contains("sase"), "{missing}");
}

/// The path and the events of a debug trace.
type Trace = (String, Vec<Value>);

/// Every debug trace that the program wrote.
fn traces(sandbox: &Sandbox) -> Result<Vec<Trace>, Box<dyn Error>> {
    let folder = sandbox.home().join(".local/state/scm-cli/traces");
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut traces = Vec::new();
    for file in fs::read_dir(folder)? {
        let path = file?.path();
        let text = fs::read_to_string(&path)?;
        let events = text.lines().map(serde_json::from_str);
        traces.push((
            path.display().to_string(),
            events.collect::<Result<_, _>>()?,
        ));
    }
    Ok(traces)
}

/// The program reads its arguments twice when it is started as `airs`.
#[test]
fn a_debug_trace_from_airs_is_one_file_that_names_the_scm_command() {
    for (args, command, code) in [
        (
            "--debug runtime profiles list",
            "scm airs runtime profiles list",
            0,
        ),
        ("workspaces list --debug", "scm airs workspaces list", 0),
        (
            "workspaces --debug get s3cret-item",
            "scm airs workspaces get",
            1,
        ),
        ("--debug tenant list", "scm tenant list", 0),
        ("tenant get s3cret-item --debug", "scm tenant get", 1),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let run = Runner::new(&sandbox, PROBE)
            .through_airs_link()
            .args(args.split(' '))
            .run()
            .unwrap();
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{args}: {stderr}");

        let traces = traces(&sandbox).unwrap();
        let [(path, events)] = traces.as_slice() else {
            panic!("{args}: {} traces", traces.len());
        };
        assert_eq!(stderr.matches("debug trace: ").count(), 1, "{stderr}");
        assert!(stderr.contains(&format!("debug trace: {path}\n")));
        let [start, end] = events.as_slice() else {
            panic!("{args}: {} events", events.len());
        };
        assert_eq!(start["event"], "start", "{args}");
        assert_eq!(start["command"], command, "{args}");
        assert_eq!(end["event"], "end", "{args}");
        assert_eq!(end["exit_code"], code, "{args}");
    }
}

#[test]
fn airs_writes_no_debug_trace_when_no_command_runs() {
    for (args, code) in [
        ("--debug workspaces get", 2),
        ("--debug no-such-area", 2),
        ("--debug sase", 2),
        ("--debug airs workspaces list", 2),
        ("--debug tenant create", 2),
        ("workspaces list --debug --version", 2),
        ("workspaces list --debug --help", 0),
    ] {
        let sandbox = Sandbox::new().unwrap();
        let run = Runner::new(&sandbox, PROBE)
            .through_airs_link()
            .args(args.split(' '))
            .run()
            .unwrap();
        assert_eq!(run.code(), Some(code), "{args}: {}", run.stderr_text());
        assert!(!sandbox.home().join(".local").exists(), "{args}");
    }
}

#[test]
fn a_command_of_airs_shows_no_secret() {
    for args in [
        "workspaces get x --secret-stdin --debug",
        "tenant get x --secret-stdin --debug",
    ] {
        let sandbox = Sandbox::new().unwrap();
        let run = Runner::new(&sandbox, PROBE)
            .through_airs_link()
            .args(args.split(' '))
            .stdin("s3cret-value\n")
            .run()
            .unwrap();
        let stderr = run.stderr_text();

        assert_eq!(run.code(), Some(1), "{args}: {stderr}");
        assert_eq!(run.stdout(), b"", "{args}");
        assert!(stderr.contains("looking with [redacted]\n"), "{stderr}");
        assert!(
            stderr.contains("error: no item for [redacted]\n"),
            "{stderr}"
        );
        assert!(!stderr.contains("s3cret-value"), "{stderr}");
        let traces = traces(&sandbox).unwrap();
        assert_eq!(traces.len(), 1, "{args}");
        for event in &traces[0].1 {
            assert!(!event.to_string().contains("s3cret-value"), "{event}");
        }
    }
}
