//! What a user sees for help, unknown commands, placeholders and old wordings.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use scm_cli_test_harness::{HarnessError, Run, Runner, Sandbox, close_reader};

const SCM: &str = env!("CARGO_BIN_EXE_scm");

const DOMAINS: [&str; 11] = [
    "airs",
    "sase",
    "firewalls",
    "browser",
    "dlp",
    "iam",
    "subscription",
    "incidents",
    "tenant",
    "doctor",
    "workflows",
];

fn scm(args: &[impl AsRef<OsStr>]) -> Result<Run, HarnessError> {
    Runner::new(&Sandbox::new()?, SCM).args(args).run()
}

/// The domains that do something.
const AVAILABLE: [&str; 7] = [
    "airs",
    "sase",
    "firewalls",
    "iam",
    "tenant",
    "doctor",
    "workflows",
];

/// Runs `scm`, checks that it failed as a usage error with nothing on standard output, and returns
/// standard error.
fn usage_error(args: &[&str]) -> String {
    let output = scm(args).unwrap_or_else(|error| panic!("{args:?}: {error}"));
    let stderr = output.stderr_text().into_owned();
    assert_eq!(output.code(), Some(2), "{args:?}: {stderr}");
    assert_eq!(output.stdout(), b"", "{args:?}");
    assert!(stderr.starts_with("error: "), "{args:?}: {stderr}");
    stderr
}

#[test]
fn help_goes_to_standard_output_and_lists_every_domain() {
    for flag in ["--help", "-h"] {
        let output = scm(&[flag]).unwrap();
        let stdout = output.stdout_text();

        assert_eq!(output.code(), Some(0), "{flag}");
        assert_eq!(output.stderr(), b"", "{flag}");
        for domain in DOMAINS {
            assert!(stdout.contains(&format!("\n  {domain} ")), "{domain}");
        }
        for global in ["--output", "--quiet", "--debug", "--tenant", "--version"] {
            assert!(stdout.contains(global), "{global}");
        }
    }
}

#[test]
fn a_domain_has_its_own_help() {
    // One that works, and one that is still to come.
    for domain in ["sase", "dlp"] {
        let output = scm(&[domain, "--help"]).unwrap();

        assert_eq!(output.code(), Some(0));
        assert_eq!(output.stderr(), b"");
        let usage = format!("Usage: scm {domain}");
        assert!(output.stdout_text().contains(&usage), "{domain}");
    }
}

#[test]
fn a_domain_that_has_not_landed_says_so() {
    for domain in DOMAINS {
        if AVAILABLE.contains(&domain) {
            continue;
        }
        for args in [
            vec![domain],
            vec!["--output", "json", domain],
            vec![domain, "--quiet", "--output", "json"],
            vec![domain, "area", "resource", "list", "--limit", "5"],
        ] {
            let stderr = usage_error(&args);
            assert_eq!(
                stderr,
                format!("error: `scm {domain}` is not available yet\n"),
                "{args:?}"
            );
        }
    }
}

#[test]
fn help_marks_no_area_of_airs_as_not_available() {
    let output = scm(&["airs", "--help"]).unwrap();
    let stdout = output.stdout_text();
    assert_eq!(output.code(), Some(0));
    assert!(!stdout.contains("not available yet"), "{stdout}");
    for line in [
        "  runtime         Runtime security\n",
        "  gateway         AI Gateway\n",
        "  redteam         AI Red Teaming\n",
        "  model-security  AI model security for models; for skills it is in `supplychain`\n",
        "  supplychain     Security of AI skills: their scans, the groups with the rules, and what may pass\n",
        "  workspaces      Workspaces\n",
    ] {
        assert!(stdout.contains(line), "{stdout}");
    }
    let output = scm(&["--help"]).unwrap();
    let stdout = output.stdout_text();
    assert!(stdout.contains("Prisma AIRS\n"));
}

#[test]
fn a_workflow_that_has_not_landed_says_so() {
    let workflow = "deploy";
    for more in [
        &[][..],
        &["s3cret", "--dry-run"],
        &["--dir", "s3cret"],
        &["--name=s3cret", "--dry-run", "--output", "json"],
        &["--quiet", "-x", "s3cret"],
    ] {
        let args = [&["workflows", workflow], more].concat();
        assert_eq!(
            usage_error(&args),
            format!("error: `scm workflows {workflow}` is not available yet\n")
        );
    }
    assert!(usage_error(&["workflows"]).contains("migrate-to-scm-cli"));
    assert!(usage_error(&["workflows", "deploy", "--output", "yaml"]).contains("accepted values"));
    let help = scm(&["workflows", "deploy", "--help"]).unwrap();
    assert_eq!(help.code(), Some(0));
    assert!(help.stdout_text().contains("not available yet"));
}

#[test]
fn a_command_that_does_nothing_writes_no_debug_trace() {
    let sandbox = Sandbox::new().unwrap();
    for args in [
        &["--debug", "dlp"][..],
        &["browser", "--debug"],
        &["workflows", "deploy", "--debug"],
    ] {
        let output = Runner::new(&sandbox, SCM).args(args).run().unwrap();
        assert_eq!(output.code(), Some(2));
        assert!(!output.stderr_text().contains("debug trace"));
        assert!(!sandbox.home().join(".local").exists());
    }
}

#[test]
fn short_names_reach_their_domain() {
    assert!(usage_error(&["ngfw"]).contains("Usage: scm firewalls"));
    assert!(usage_error(&["seb"]).contains("`scm browser` is not available yet"));
}

#[test]
fn no_command_lists_the_commands() {
    let stderr = usage_error(&[]);
    for domain in DOMAINS {
        assert!(stderr.contains(domain), "{domain}: {stderr}");
    }
}

#[test]
fn a_mistyped_command_flag_or_value_gets_help_from_known_names() {
    assert!(usage_error(&["firewals"]).contains("`firewalls`"));
    assert!(usage_error(&["--outptu", "json"]).contains("`--output`"));

    let stderr = usage_error(&["sase", "--output", "yaml"]);
    assert!(stderr.contains("--output <FORMAT>"), "{stderr}");
    assert!(stderr.contains("pretty, table, json"), "{stderr}");

    assert!(usage_error(&["sase", "--tenant"]).contains("--tenant <NAME>"));
}

#[test]
fn the_word_help_points_to_the_help_flag() {
    for args in [vec!["help"], vec!["--quiet", "help", "sase"]] {
        let stderr = usage_error(&args);
        assert!(stderr.contains("`scm --help`"), "{stderr}");
        assert!(!stderr.contains("did you mean"), "{stderr}");
    }
}

#[test]
fn the_version_flag_cannot_be_combined_with_a_command() {
    assert!(usage_error(&["--version", "dlp"]).contains("--version"));
    usage_error(&["dlp", "--version"]);
    usage_error(&["--quiet", "--version"]);
}

/// Any argument may be a secret typed in the wrong place.
#[test]
fn usage_errors_never_repeat_what_was_typed() {
    let cases: &[&[&str]] = &[
        &["s3cret"],
        &["--s3cret"],
        &["--token=s3cret"],
        &["--token", "s3cret"],
        &["-xs3cret"],
        &["-Vs3cret"],
        &["--", "s3cret"],
        &["--", "--s3cret"],
        &["--output", "s3cret"],
        &["--output=s3cret", "sase"],
        &["--quiet=s3cret", "sase"],
        &["--tenant", "s3cret"],
        &["--tenant=a", "--tenant=s3cret", "sase"],
        &["--version", "s3cret"],
        &["--version=s3cret"],
        &["sase", "s3cret"],
        &["dlp", "s3cret"],
        &["dlp", "--key=s3cret"],
        &[
            "sase", "objects", "tags", "list", "--folder", "s3cret", "--s3cret",
        ],
        &["sase", "--s3cret"],
        &["sase", "--key=s3cret"],
        &["airs", "s3cret"],
        &["airs", "--s3cret"],
        &["airs", "runtime", "--key", "s3cret"],
        &["sases3cret"],
        &["strata", "s3cret"],
        &["strata", "objects", "s3cret", "--key=s3cret"],
        &["scopes", "s3cret"],
        &["show", "s3cret"],
        &["tenant", "create", "s3cret"],
        &["tenant", "s3cret"],
        &["tenant", "get", "lab", "s3cret"],
        &["tenant", "add", "lab", "--client-secret", "s3cret"],
        &["tenant", "add", "lab", "--client-secret-stdin=s3cret"],
        &["tenant", "update", "lab", "--reset", "s3cret"],
    ];
    for args in cases {
        let stderr = usage_error(args);
        assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
    }
}

#[test]
fn an_argument_that_is_not_utf_8_is_a_usage_error() {
    use std::os::unix::ffi::OsStrExt;
    let bad = OsStr::from_bytes(b"\xff");
    for args in [vec![bad], vec!["--tenant".as_ref(), bad, "sase".as_ref()]] {
        let output = scm(&args).unwrap();
        assert_eq!(output.code(), Some(2));
        assert_eq!(output.stdout(), b"");
        assert!(!output.stderr().is_empty());
    }
}

/// `src/old_wordings/strata.rs` types every old command of `strata` inside one process. These run as a user runs them,
/// under both names. `airs` reaches neither domain, so the error is the same.
#[test]
fn an_old_strata_wording_names_the_whole_command_in_each_domain_that_has_it() {
    let cases = [
        (
            "strata objects tags list --folder s3cret",
            "strata objects tags list` from prisma-airs-cli is now `scm firewalls objects tags list` or `scm sase \
             objects tags list`",
        ),
        (
            "strata obj address backup --file s3cret --format json",
            "strata objects addresses backup` from prisma-airs-cli is now `scm firewalls objects addresses export` or \
             `scm sase objects addresses export`; `--file` is now `--to-file`; `--format` is \
             now `--output json`, or nothing for YAML",
        ),
        (
            "strata net ike-crypto-profile update s3cret --add-hash s3cret --clear-lifetime",
            "strata network ike-crypto-profiles update` from prisma-airs-cli is now `scm firewalls network \
             ike-crypto-profiles update` or `scm sase network ike-crypto-profiles update`; `--clear-…` is gone; leave \
             the field out of the file of `replace`, where the resource has it; `--add-…` is gone; the flag of the \
             field, or a file, has the whole list",
        ),
        (
            "strata net bgp-filtering-profile update s3cret --clear-description",
            "strata network bgp-filtering-profiles update` from prisma-airs-cli is now `scm firewalls network \
             bgp-filtering-profiles update`; `--clear-…` is gone; leave the field out of the file of `replace`, where \
             the resource has it",
        ),
        (
            "strata net logical-router get s3cret",
            "strata network logical-routers get` from prisma-airs-cli is now `scm firewalls network logical-routers \
             get`",
        ),
        (
            "strata network bgp-route-maps create --name s3cret",
            "strata network bgp-route-maps create` from prisma-airs-cli is now `scm firewalls network bgp-route-maps \
             create`, which is still to come or may be left out, because the vendor's documents and the SDK disagree \
             about it",
        ),
        (
            "strata net ethernet-interface update s3cret --clear-pppoe",
            "strata network ethernet-interfaces update` from prisma-airs-cli is now `scm firewalls network \
             ethernet-interfaces update`; `--clear-…` is gone; leave the field out of the file of `replace`, where the \
             resource has it",
        ),
        (
            "strata net dns-proxy get s3cret",
            "strata network dns-proxies get` from prisma-airs-cli is now `scm firewalls network dns-proxies get`",
        ),
        (
            "strata network interface-management-profiles create --name s3cret",
            "strata network interface-management-profiles create` from prisma-airs-cli is now `scm firewalls network \
             interface-management-profiles create`, which is still to come or may be left out, because the vendor's \
             documents and the SDK disagree about it",
        ),
        (
            "strata obj hip-object update s3cret",
            "strata objects hip-objects update` from prisma-airs-cli is now `scm firewalls objects hip-objects update` \
             or `scm sase objects hip-objects update`, which is still to come or may be left out, because the vendor's \
             documents and the SDK disagree about it",
        ),
        (
            "strata network security-zone ls",
            "strata network zones list` from prisma-airs-cli is now `scm firewalls network zones list` or `scm sase \
             network zones list`",
        ),
        (
            "strata net nat-rules update s3cret --position pre --add-source=s3cret",
            "strata network nat-rules update` from prisma-airs-cli is now `scm firewalls network nat-rules update`; \
             `--position` is now `--rulebase`, which is always required; it was `pre` if left out; `--add-…` is gone; the flag of the field, or a file, has the whole list",
        ),
        (
            "strata dep remote-network get s3cret",
            "strata deployment remote-networks get` from prisma-airs-cli is now `scm sase deployment remote-networks \
             get`",
        ),
        (
            "strata commit --folder s3cret --wait --timeout 60 --poll-interval 5",
            "strata commit` from prisma-airs-cli is now `scm firewalls commit` or `scm sase commit`; `--timeout` is \
             now `--wait-timeout`; `--poll-interval` is gone, because the pauses grow from 1 to 30 seconds; `--wait` is \
             gone, because it now waits unless `--no-wait` is given",
        ),
        (
            "strata operations jobs wait s3cret",
            "strata operations jobs wait` from prisma-airs-cli is now `scm firewalls jobs wait` or `scm sase jobs \
             wait`",
        ),
        (
            "strata setup devices backup --file s3cret",
            "strata setup devices backup` was dropped, because an import could not create a device; see `scm firewalls \
             setup devices list`",
        ),
        (
            "strata objects quarantined-device backup --file s3cret",
            "strata objects quarantined-devices backup` was dropped, because they are a state and not a definition; see \
             `scm firewalls objects quarantined-devices list --all --output json` or `scm sase objects \
             quarantined-devices list --all --output json`",
        ),
        (
            "strata objects quarantined-devices create --host-id s3cret --serial-number s3cret",
            "strata objects quarantined-devices create` from prisma-airs-cli is now `scm firewalls objects \
             quarantined-devices create` or `scm sase objects quarantined-devices create`; `--host-id` is now `--name`",
        ),
        (
            "strata setup device ls --exact-match",
            "strata setup devices list` from prisma-airs-cli is now `scm firewalls setup devices list`; `--exact-match` \
             is gone, because it had no effect",
        ),
        (
            "strata setup devices update s3cret --folder s3cret",
            "strata setup devices update` from prisma-airs-cli is now `scm firewalls setup devices update`, which is \
             still to come",
        ),
    ];
    for (typed, says) in cases {
        let args = typed.split(' ');
        let as_airs = Runner::new(&Sandbox::new().unwrap(), SCM)
            .through_airs_link()
            .args(args.clone())
            .run()
            .unwrap();
        for run in [scm(&args.collect::<Vec<_>>()).unwrap(), as_airs] {
            let stderr = run.stderr_text();
            let expected = format!("error: `{says}\nMigration guide: https://");
            assert!(stderr.starts_with(&expected), "{typed}: {stderr}");
            assert!(!stderr.contains("s3cret"), "{typed}: {stderr}");
            assert_eq!(run.code(), Some(2), "{typed}");
            assert_eq!(run.stdout(), b"", "{typed}");
        }
    }
}

#[test]
fn an_old_wording_names_its_new_form() {
    let cases: &[(&[&str], &[&str])] = &[
        (&["runtime", "dlp", "incidents"], &["`scm dlp`"]),
        (
            &["runtime", "dashboard", "applications", "--interval", "7"],
            &["`scm airs runtime applications list`"],
        ),
        (
            &["runtime", "dashboard", "apps-list"],
            &["`scm airs runtime applications list`"],
        ),
        (
            &["airs", "runtime", "dashboard", "application", "--app-id"],
            &["`scm airs runtime applications get`"],
        ),
        (
            &["runtime", "dashboard", "application-violations"],
            &["`scm airs runtime applications violations`"],
        ),
        (
            &["runtime", "dashboard", "top-applications"],
            &["`scm airs runtime applications ranking`"],
        ),
        (
            &["runtime", "dashboard", "violations-trend"],
            &["`scm airs runtime applications trend`"],
        ),
        (
            &["runtime", "dashboard", "--help"],
            &["`scm airs runtime applications`"],
        ),
        (
            &["runtime", "sessions", "scan-content", "--scan-id"],
            &["`scm airs runtime sessions content`"],
        ),
        (
            &["runtime", "bulk-scan", "--profile", "x", "--file", "y"],
            &["`scm airs runtime scan-batches start`"],
        ),
        (
            &["airs", "runtime", "resume-poll", "x"],
            &["`scm airs runtime scan-batches resume`"],
        ),
        (
            &["runtime", "scan-logs", "results", "--scan-id", "x"],
            &["`scm airs runtime scan-results lookup`"],
        ),
        (
            &["runtime", "scan-logs", "query", "--interval", "9"],
            &["`scm airs runtime scan-results search`"],
        ),
        (
            &["airs", "runtime", "scan-logs", "reports", "--help"],
            &["`scm airs runtime scan-reports lookup`"],
        ),
        (
            &["runtime", "scan", "--profile", "x", "--response=y", "z"],
            &["`scm airs runtime scan --response-file`"],
        ),
        (
            &[
                "runtime",
                "topics",
                "eval",
                "--profile",
                "x",
                "--prompts",
                "y",
            ],
            &["`scm airs runtime topics eval --file`"],
        ),
        (
            &[
                "runtime",
                "topics",
                "apply",
                "--profile",
                "x",
                "--name",
                "y",
            ],
            &["`scm airs runtime topics apply`"],
        ),
        (
            &["runtime", "topics", "revert", "--name=y", "--force"],
            &["`scm airs runtime topics revert`"],
        ),
        (
            &["runtime", "topics", "eval", "--topic=x"],
            &["`scm airs runtime topics eval`"],
        ),
        (
            &[
                "redteam",
                "network-broker",
                "channels",
                "list",
                "--max",
                "3",
            ],
            &["`scm airs redteam channels`"],
        ),
        (
            &["airs", "redteam", "network-broker", "stats"],
            &["`scm airs redteam channels show-stats`"],
        ),
        (
            &["redteam", "network-broker", "--help"],
            &["`scm airs redteam channels`"],
        ),
        (
            &["redteam", "categories"],
            &["`scm airs redteam categories list`"],
        ),
        (
            &["redteam", "prompt-sets", "download", "locks"],
            &["`scm airs redteam prompt-sets template`"],
        ),
        (
            &[
                "airs",
                "redteam",
                "prompt-sets",
                "archive",
                "locks",
                "--unarchive",
            ],
            &["`scm airs redteam prompt-sets unarchive`"],
        ),
        (
            &["redteam", "eula", "status"],
            &["`scm airs redteam eula get`"],
        ),
        (
            &["airs", "redteam", "registry-credentials"],
            &["`scm airs redteam registry-credentials create --secret-output`"],
        ),
        (
            &[
                "redteam",
                "instances",
                "create",
                "--tsg-id",
                "1",
                "--region",
                "x",
            ],
            &["`scm airs redteam instances create --file`"],
        ),
        (
            &[
                "airs",
                "redteam",
                "instances",
                "update",
                "x",
                "--app-id",
                "y",
            ],
            &["`scm airs redteam instances update --file`"],
        ),
        (
            &["redteam", "devices", "create", "x", "--config", "x.json"],
            &["`scm airs redteam devices create --file`"],
        ),
        (
            &[
                "airs", "redteam", "devices", "update", "x", "--config", "x.json",
            ],
            &["`scm airs redteam devices update --file`"],
        ),
        (
            &["redteam", "devices", "delete", "x", "--serial-numbers", "y"],
            &["`scm airs redteam devices delete`"],
        ),
        (
            &["airs", "redteam", "eula", "accept", "--confirm"],
            &["`scm airs redteam eula accept --force`"],
        ),
        (
            &["redteam", "targets", "templates"],
            &["`scm airs redteam targets starter-file --provider`"],
        ),
        (
            &["airs", "redteam", "targets", "init", "OPENAI"],
            &["`scm airs redteam targets starter-file --provider`"],
        ),
        (
            &["redteam", "targets", "probe", "--config", "x.json"],
            &["`scm airs redteam targets probe --file`"],
        ),
        (
            &[
                "airs",
                "redteam",
                "targets",
                "validate-auth",
                "--config",
                "x.json",
            ],
            &["`scm airs redteam targets validate-auth --file`"],
        ),
        (
            &[
                "redteam",
                "targets",
                "validate-auth",
                "--auth-type",
                "OAUTH2",
            ],
            &["`scm airs redteam targets validate-auth --file`"],
        ),
        (
            &["redteam", "targets", "validate-auth", "--target-id", "x"],
            &["`scm airs redteam targets validate-auth`"],
        ),
        (
            &["redteam", "targets", "backup", "x.json"],
            &["`scm airs redteam targets export`"],
        ),
        (
            &["redteam", "targets", "restore", "x.json"],
            &["`scm airs redteam targets import`"],
        ),
        (
            &["redteam", "adapter", "create", "--name", "x"],
            &["`scm airs redteam adapters`"],
        ),
        (
            &["airs", "redteam", "adapter", "validate", "--adapter", "x"],
            &["`scm airs redteam adapters`"],
        ),
        (
            &["redteam", "prompts", "add", "x", "--prompt", "y"],
            &["`scm airs redteam prompts create --prompt-set`"],
        ),
        (
            &["airs", "redteam", "properties", "add-value", "--name", "x"],
            &["`scm airs redteam properties create-value`"],
        ),
        (
            &["airs", "redteam", "languages", "--output", "json"],
            &["`scm airs redteam languages list`"],
        ),
        (
            &["airs", "redteam", "languages", "--management"],
            &["`scm airs redteam languages list --plane management`"],
        ),
        (
            &["redteam", "scan", "--target", "x", "--name", "y"],
            &["`scm airs redteam scan --scan-name`"],
        ),
        (
            &["airs", "redteam", "scan", "--categories", "{}"],
            &["`scm airs redteam scan --category`"],
        ),
        (
            &["airs", "redteam", "scan", "--prompt-sets=x,y"],
            &["`scm airs redteam scan --prompt-set`"],
        ),
        (
            &["redteam", "scan", "--goals", "goals.json"],
            &["`scm airs redteam scan --goal`"],
        ),
        (
            &["redteam", "list", "--status", "x"],
            &["`scm airs redteam scans list`"],
        ),
        (
            &["airs", "redteam", "ls"],
            &["`scm airs redteam scans list`"],
        ),
        (
            &["redteam", "status", "x"],
            &["`scm airs redteam scans get`"],
        ),
        (
            &["airs", "redteam", "abort", "x", "--force"],
            &["`scm airs redteam scans abort`"],
        ),
        (
            &["redteam", "report", "x", "--attacks"],
            &[
                "`scm airs redteam scans report`",
                "`scm airs redteam scans attacks`",
            ],
        ),
        (
            &["airs", "redteam", "report"],
            &[
                "`scm airs redteam scans report`",
                "the HTML report of the whole environment, which it made without a job, was dropped",
            ],
        ),
        (
            &["model-security", "scans", "evaluations", "x"],
            &["`scm airs model-security scan-evaluations list --scan-id`"],
        ),
        (
            &["model-security", "scans", "evaluation", "x"],
            &["`scm airs model-security scan-evaluations get`"],
        ),
        (
            &["model-security", "scans", "violations", "x"],
            &["`scm airs model-security scan-violations list --scan-id`"],
        ),
        (
            &["model-security", "scans", "violation", "x"],
            &["`scm airs model-security scan-violations get`"],
        ),
        (
            &["model-security", "scans", "files", "x"],
            &["`scm airs model-security scan-files list --scan-id`"],
        ),
        (
            &["model-security", "labels", "add", "x"],
            &["`scm airs model-security scans label`"],
        ),
        (
            &["model-security", "labels", "set", "x"],
            &["`scm airs model-security scans replace-labels`"],
        ),
        (
            &["model-security", "labels", "delete", "x"],
            &["`scm airs model-security scans unlabel`"],
        ),
        (
            &["model-security", "labels", "rm", "x"],
            &["`scm airs model-security scans unlabel`"],
        ),
        (
            &["model-security", "labels", "keys", "x"],
            &["`scm airs model-security scan-label-keys list`"],
        ),
        (
            &["model-security", "labels", "values", "x"],
            &["`scm airs model-security scan-label-values list --label-key`"],
        ),
        (
            &["model-security", "artifact-scans", "evaluations", "x"],
            &["`scm airs supplychain skill-scan-evaluations list --skill-scan-id`"],
        ),
        (
            &["model-security", "artifact-scans", "violations", "x"],
            &["`scm airs supplychain skill-scan-violations list --skill-scan-id`"],
        ),
        (
            &["model-security", "models", "versions", "x"],
            &["`scm airs model-security model-versions list --model`"],
        ),
        (
            &["model-security", "models", "version", "x"],
            &["`scm airs model-security model-versions get`"],
        ),
        (
            &["model-security", "models", "files", "x"],
            &["`scm airs model-security model-version-files list --model-version-id`"],
        ),
        (&["scopes", "list"], &["`scm iam scopes`"]),
        (&["airs", "scopes", "list"], &["`scm iam scopes`"]),
        (
            &["scopes", "access-policies", "list"],
            &["`scm iam access-policies list`"],
        ),
        (&["gateway", "scopes", "list"], &["`scm iam scopes`"]),
        (
            &["gateway", "egress-allowlist", "create", "--domain", "x"],
            &["`scm airs gateway egress-allowlist create --name`"],
        ),
        (
            &[
                "airs",
                "gateway",
                "egress-allowlist",
                "update",
                "x",
                "--domain=y",
            ],
            &["`scm airs gateway egress-allowlist update --name`"],
        ),
        (
            &[
                "gateway",
                "egress-allowlist",
                "update",
                "x",
                "--clear-description",
            ],
            &["`scm airs gateway egress-allowlist update --description \"\"`"],
        ),
        (
            &["supplychain", "scans", "vulnerabilities", "x"],
            &["`scm airs supplychain agentguard-vulnerabilities list --scan-id`"],
        ),
        (
            &["airs", "supplychain", "stats", "--output", "json"],
            &["`scm airs supplychain agentguard-stats get`"],
        ),
        (
            &["gateway", "telemetry", "cost", "--days", "3"],
            &["`scm airs gateway telemetry cost get`"],
        ),
        (
            &["gateway", "audit-logs", "list", "--days", "3"],
            &["`scm airs gateway audit-logs list --start`"],
        ),
        (
            &["airs", "gateway", "telemetry", "filter-boundaries"],
            &["`scm airs gateway telemetry filter-boundaries get`"],
        ),
        (
            &["gateway", "telemetry", "cache", "summary"],
            &["`scm airs gateway telemetry cache-summary get`"],
        ),
        (
            &["airs", "gateway", "telemetry", "cache", "trend"],
            &["`scm airs gateway telemetry cache-hit-trend get`"],
        ),
        (
            &["gateway", "telemetry", "feedback", "distribution"],
            &["`scm airs gateway telemetry feedback-score-distribution get`"],
        ),
        (
            &["gateway", "telemetry", "feedback", "models"],
            &["`scm airs gateway telemetry feedback-models get`"],
        ),
        (
            &["gateway", "telemetry", "feedback", "trend"],
            &["`scm airs gateway telemetry feedback-trend get`"],
        ),
        (
            &["gateway", "telemetry", "feedback", "weighted"],
            &["`scm airs gateway telemetry feedback-weighted get`"],
        ),
        (
            &["gateway", "telemetry", "group-by", "model"],
            &["`scm airs gateway telemetry groups list --by`"],
        ),
        (
            &["gateway", "integrations", "providers"],
            &["`scm airs gateway ai-providers list`"],
        ),
        (
            &["gateway", "integrations", "list", "--workspace", "x"],
            &["`scm airs gateway integrations list --in-workspace`"],
        ),
        (
            &["gateway", "integrations", "create", "--ai-provider-id", "x"],
            &["`scm airs gateway integrations create --ai-provider`"],
        ),
        (
            &["airs", "gateway", "integrations", "create", "--key", "x"],
            &["`scm airs gateway integrations create --key-file`"],
        ),
        (
            &["gateway", "integrations", "create", "--base-url=x"],
            &["`scm airs gateway integrations create --file`"],
        ),
        (
            &["gateway", "integrations", "update", "x", "--key=y"],
            &["`scm airs gateway integrations update --key-file`"],
        ),
        (
            &["gateway", "integrations", "update", "x", "--clear-tags"],
            &["`scm airs gateway integrations update --file`"],
        ),
        (
            &["gateway", "configs", "versions", "x"],
            &["`scm airs gateway configs list-versions`"],
        ),
        (
            &["gateway", "configs", "create", "--set", "a=1"],
            &["`scm airs gateway configs create --file`"],
        ),
        (
            &["gateway", "configs", "update", "x", "--file", "y"],
            &["`scm airs gateway configs import --file`"],
        ),
        (
            &["gateway", "configs", "update", "x", "--status=y"],
            &["`scm airs gateway configs import --file`"],
        ),
        (
            &["gateway", "providers", "create", "--integration-id", "x"],
            &["`scm airs gateway providers create --integration`"],
        ),
        (
            &["gateway", "providers", "create", "--rate-limit", "x"],
            &["`scm airs gateway providers create --file`"],
        ),
        (
            &[
                "gateway",
                "providers",
                "update",
                "x",
                "--set-string",
                "note=y",
            ],
            &["`scm airs gateway providers update --file`"],
        ),
        (
            &["gateway", "providers", "update", "x", "--usage-limit=y"],
            &["`scm airs gateway providers update --file`"],
        ),
        (
            &["gateway", "guardrails", "catalog"],
            &["`scm airs gateway guardrail-checks list`"],
        ),
        (
            &["gateway", "guardrails", "create", "--checks", "[]"],
            &["`scm airs gateway guardrails create --file`"],
        ),
        (
            &["gateway", "guardrails", "update", "x", "--actions={}"],
            &["`scm airs gateway guardrails import --file`"],
        ),
        (
            &["gateway", "guardrails", "update", "x", "--file", "y"],
            &["`scm airs gateway guardrails import --file`"],
        ),
        (
            &["gateway", "api-keys"],
            &[
                "`scm airs gateway service-api-keys`",
                "`scm airs gateway user-api-keys`",
            ],
        ),
        (
            &[
                "airs",
                "gateway",
                "api-keys",
                "service",
                "list",
                "--workspace",
                "x",
            ],
            &["`scm airs gateway service-api-keys`"],
        ),
        (
            &[
                "gateway",
                "api-keys",
                "user",
                "create",
                "--scopes",
                "a,b",
                "--alert-emails=x",
                "--type",
                "y",
            ],
            &[
                "`scm airs gateway user-api-keys`",
                "`--scope`",
                "`--alert-email`",
                "`--type` is gone",
            ],
        ),
        (
            &[
                "gateway",
                "api-keys",
                "service",
                "rotate",
                "x",
                "--transition-ms",
                "1800000",
            ],
            &[
                "`scm airs gateway service-api-keys`",
                "`--transition`",
                "`30m`",
            ],
        ),
        (
            &[
                "gateway",
                "api-keys",
                "user",
                "update",
                "x",
                "--file",
                "y",
                "--reset-usage",
                "true",
            ],
            &[
                "`scm airs gateway user-api-keys update`",
                "`import --file`",
                "`reset-usage`",
            ],
        ),
        (
            &[
                "gateway",
                "api-keys",
                "service",
                "update",
                "x",
                "--set",
                "a=1",
                "--scopes=y",
            ],
            &[
                "`scm airs gateway service-api-keys update`",
                "`import --file`",
                "`--scope`",
            ],
        ),
        (
            &["gateway", "admin-guardrails", "mcp-servers", "list", "x"],
            &["`scm airs gateway admin-guardrails list-mcp-servers`"],
        ),
        (
            &[
                "gateway",
                "admin-guardrails",
                "mcp-servers",
                "sync",
                "x",
                "--set=a",
            ],
            &[
                "`scm airs gateway admin-guardrails sync-mcp-servers`",
                "`--set` is now `--file`",
            ],
        ),
        (
            &[
                "gateway",
                "admin-guardrails",
                "mcp-servers",
                "upsert",
                "x",
                "y",
            ],
            &["`scm airs gateway admin-guardrails set-mcp-server`"],
        ),
        (
            &["gateway", "admin-guardrails", "list", "--workspace", "x"],
            &["`scm airs gateway admin-guardrails list --in-workspace`"],
        ),
        (
            &["gateway", "admin-guardrails", "ls", "--page-size", "5"],
            &["`scm airs gateway admin-guardrails list --limit`"],
        ),
        (
            &["gateway", "admin-guardrails", "create", "--workspace", "x"],
            &["`scm airs gateway admin-guardrails create --file`"],
        ),
        (
            &["gateway", "admin-guardrails", "create", "--checks", "[]"],
            &["`scm airs gateway admin-guardrails create --file`"],
        ),
        (
            &["gateway", "admin-guardrails", "update", "x", "--actions={}"],
            &["`scm airs gateway admin-guardrails import --file`"],
        ),
        (
            &["airs", "gateway", "telemetry", "group-by", "ai_service"],
            &["`scm airs gateway telemetry groups list --by ai-service`"],
        ),
        (
            &["gateway", "telemetry", "group-by", "api_key"],
            &["`scm airs gateway telemetry groups list --by api-key`"],
        ),
        (
            &["gateway", "telemetry", "group-by", "status_code"],
            &["`scm airs gateway telemetry groups list --by status-code`"],
        ),
        (
            &["gateway", "telemetry", "group-by", "users"],
            &["`scm airs gateway telemetry groups list --by user`"],
        ),
        (
            &["gateway", "telemetry", "logs", "list", "--page-size", "20"],
            &["`scm airs gateway telemetry logs list --limit`"],
        ),
        (
            &[
                "airs",
                "gateway",
                "telemetry",
                "logs",
                "ls",
                "--current-page=2",
            ],
            &["`scm airs gateway telemetry logs list --all`"],
        ),
        (
            &["gateway", "integrations", "models", "list", "x"],
            &["`scm airs gateway integrations list-models`"],
        ),
        (
            &["gateway", "integrations", "models", "ls", "x"],
            &["`scm airs gateway integrations list-models`"],
        ),
        (
            &[
                "airs",
                "gateway",
                "integrations",
                "models",
                "set",
                "x",
                "--model=y",
            ],
            &[
                "`scm airs gateway integrations set-models`",
                "`--model` is now `--file`",
            ],
        ),
        (
            &["gateway", "integrations", "workspaces", "list", "x"],
            &["`scm airs gateway integrations list-workspaces`"],
        ),
        (
            &[
                "gateway",
                "integrations",
                "workspaces",
                "set",
                "x",
                "--workspace-binding",
                "y",
                "--preserve-existing",
            ],
            &[
                "`scm airs gateway integrations set-workspaces`",
                "`--workspace-binding` is now `--enable` or `--disable`",
                "`--preserve-existing` is gone",
                "`--remove-others`",
            ],
        ),
        (
            &["gateway", "mcp", "ls"],
            &[
                "`scm airs gateway mcp-integrations`",
                "`scm airs gateway mcp-servers`",
            ],
        ),
        (
            &["gateway", "mcp", "integrations", "ls"],
            &["`scm airs gateway mcp-integrations list`"],
        ),
        (
            &["gateway", "mcp", "integrations", "list", "--workspace", "x"],
            &[
                "`scm airs gateway mcp-integrations list`",
                "`--workspace` is now `--in-workspace`",
            ],
        ),
        (
            &[
                "airs",
                "gateway",
                "mcp",
                "integrations",
                "list",
                "--page-size=9",
            ],
            &["`--page-size` is now `--limit`"],
        ),
        (
            &[
                "gateway",
                "mcp",
                "integrations",
                "create",
                "--organisation-id",
                "x",
                "--tag",
                "y",
            ],
            &[
                "`scm airs gateway mcp-integrations create`",
                "`--organisation-id` is gone",
                "`--tag` is now `--file`",
            ],
        ),
        (
            &[
                "gateway",
                "mcp",
                "integrations",
                "update",
                "x",
                "--clear-tags",
            ],
            &[
                "`scm airs gateway mcp-integrations update`",
                "`--clear-tags` is now `tags: null` in `--file`",
            ],
        ),
        (
            &["gateway", "mcp", "integrations", "metadata", "x"],
            &["`scm airs gateway mcp-integrations show-metadata`"],
        ),
        (
            &[
                "gateway",
                "mcp",
                "integrations",
                "capabilities",
                "list",
                "x",
            ],
            &["`scm airs gateway mcp-integrations list-capabilities`"],
        ),
        (
            &[
                "gateway",
                "mcp",
                "integrations",
                "capabilities",
                "set",
                "x",
                "--capability",
                "y",
                "--set",
                "a=b",
                "--set-string",
                "a=b",
            ],
            &[
                "`scm airs gateway mcp-integrations set-capabilities`",
                "`--capability` is now `--file`",
                "`--set` is now `--file`",
                "`--set-string` is now `--file`",
            ],
        ),
        (
            &["gateway", "mcp", "integrations", "workspaces", "list", "x"],
            &["`scm airs gateway mcp-integrations list-workspaces`"],
        ),
        (
            &[
                "gateway",
                "mcp",
                "integrations",
                "workspaces",
                "set",
                "x",
                "--workspace-binding",
                "y",
                "--preserve-existing",
                "--set",
                "a=b",
                "--set-string",
                "a=b",
            ],
            &[
                "`scm airs gateway mcp-integrations set-workspaces`",
                "`--workspace-binding` is now `--enable` or `--disable`",
                "`--preserve-existing` is gone",
                "`--set` is now `--file`",
                "`--set-string` is now `--file`",
            ],
        ),
        (
            &[
                "gateway",
                "deployments",
                "archive",
                "x",
                "--organisation-id=y",
            ],
            &[
                "`scm airs gateway deployments delete`",
                "`--organisation-id` is gone",
            ],
        ),
        (
            &["airs", "gateway", "deployments", "archive", "x"],
            &["`scm airs gateway deployments delete`"],
        ),
        (
            &["gateway", "deployments", "create", "--auth-settings", "{}"],
            &["`scm airs gateway deployments create --file`"],
        ),
        (
            &["gateway", "deployments", "update", "x", "--set-string=a=b"],
            &["`scm airs gateway deployments update --file`"],
        ),
        (
            &["gateway", "deployments", "update", "x", "--rotate-auth"],
            &["`scm airs gateway deployments rotate-credentials --secret-output`"],
        ),
        (
            &["gateway", "organisations", "self", "get"],
            &["`scm airs gateway organisation get`"],
        ),
        (
            &["airs", "gateway", "organisations", "self", "update"],
            &["`scm airs gateway organisation update`"],
        ),
        (
            &["gateway", "organisations", "self", "update", "--set=a=b"],
            &[
                "`scm airs gateway organisation update`",
                "`--set` is now `--file`",
            ],
        ),
        (
            &[
                "gateway",
                "organisations",
                "auth-settings",
                "get",
                "--tsg-id=7",
            ],
            &["`scm airs gateway auth-settings get`", "`--tsg-id` is gone"],
        ),
        (
            &[
                "gateway",
                "organisations",
                "auth-settings",
                "update",
                "--domains",
                "a.example",
            ],
            &[
                "`scm airs gateway auth-settings update`",
                "`--domains` is now `--domain`",
            ],
        ),
        (
            &[
                "airs",
                "gateway",
                "organisations",
                "auth-settings",
                "update",
                "--scim-token",
                "s3cret",
            ],
            &[
                "`scm airs gateway auth-settings update`",
                "now `--scim-token-file`",
            ],
        ),
        (
            &["gateway", "plugins", "create", "--credential", "a=s3cret"],
            &["`scm airs gateway plugins create --file`"],
        ),
        (
            &["gateway", "plugins", "create", "--integration-id", "x"],
            &["`scm airs gateway plugins create --file`"],
        ),
        (&["airs", "gateway", "scopes"], &["`scm iam scopes`"]),
        (&["airs", "iam", "roles", "list"], &["now `scm iam`"]),
        (&["airs", "runtime", "dlp"], &["`scm dlp`"]),
        (
            &["runtime", "profiles", "backup"],
            &["`scm airs runtime profiles export`"],
        ),
        (
            &["airs", "runtime", "profiles", "restore", "x"],
            &["`scm airs runtime profiles import --file`"],
        ),
        (
            &["runtime", "profiles", "cleanup", "--updated-by", "x"],
            &["`scm airs runtime profiles prune`"],
        ),
        (
            &["airs", "runtime", "profiles", "list", "--all-versions"],
            &["`scm airs runtime profiles revisions`"],
        ),
        (
            &["runtime", "profiles", "get", "x", "--revision=3"],
            &["`scm airs runtime profiles revisions`"],
        ),
        (
            &["runtime", "profiles", "get", "x", "--all-versions"],
            &["`scm airs runtime profiles revisions`"],
        ),
        (&["airs", "browser", "users"], &["`scm browser`"]),
        (&["airs", "subscription"], &["`scm subscription`"]),
        (&["tenant", "create", "x"], &["`scm tenant add`"]),
        (&["tenant", "delete", "x"], &["`scm tenant remove`"]),
        (&["tenant", "read"], &["`scm tenant get`"]),
        (&["tenant", "set", "x"], &["`scm tenant update`"]),
        (&["tenant", "unset", "x"], &["`scm tenant update`"]),
        (&["tenant", "switch", "x"], &["`scm tenant use`"]),
        (&["workflows", "strata-deploy"], &["`scm workflows deploy`"]),
        (
            &["workflows", "workspace-bootstrap", "--name", "x"],
            &["`scm workflows workspace-bootstrap --workspace-name`"],
        ),
        (
            &["workflows", "workspace-bootstrap", "--self-role=x"],
            &["`scm workflows workspace-bootstrap --assign-self`"],
        ),
        (
            &["workflows", "gateway-provider-onboard", "--name", "x"],
            &["`scm workflows gateway-provider-onboard --integration-name`"],
        ),
        (
            &["workflows", "gateway-provider-onboard", "--workspace=x"],
            &["`scm workflows gateway-provider-onboard --bind-workspace`"],
        ),
        (
            &[
                "workflows",
                "gateway-provider-onboard",
                "--ai-provider-id=x",
            ],
            &["`scm workflows gateway-provider-onboard --ai-provider`"],
        ),
        (
            &["workflows", "gateway-model-onboard"],
            &["`scm workflows gateway-provider-onboard`"],
        ),
        (
            &[
                "workflows",
                "gateway-model-onboard",
                "--name=x",
                "--workspace",
                "x",
                "--ai-provider-id=x",
            ],
            &[
                "`scm workflows gateway-provider-onboard`",
                "`--name` is now `--integration-name`",
                "`--workspace` is now `--bind-workspace`",
                "`--ai-provider-id` is now `--ai-provider`",
            ],
        ),
        // Flags around the words do not hide them.
        (
            &[
                "--output",
                "json",
                "tenant",
                "--quiet",
                "--tenant=x",
                "create",
            ],
            &["`scm tenant add`"],
        ),
        (&["--version", "scopes"], &["`scm iam scopes`"]),
        (&["-V", "scopes"], &["`scm iam scopes`"]),
    ];
    for (args, new) in cases {
        let stderr = usage_error(args);
        assert!(stderr.contains("prisma-airs-cli"), "{args:?}: {stderr}");
        for name in *new {
            assert!(stderr.contains(name), "{args:?}: {stderr}");
        }
    }
}

#[test]
fn what_was_in_airs_and_is_not_now_names_its_domain() {
    let name = "--workspace-name=x";
    for (args, new) in [
        (
            ["airs", "workflows", "workspace-bootstrap", name],
            "workflows",
        ),
        (["airs", "tenant", "list", "--quiet"], "tenant"),
    ] {
        let stderr = usage_error(&args);
        let is_now = format!("`airs {new}` from prisma-airs-cli is now `scm {new}`");
        assert!(stderr.contains(&is_now), "{args:?}: {stderr}");
    }
}

#[test]
fn a_dropped_flag_of_a_gateway_provider_says_why() {
    for (command, flag, why) in [
        ("create", "--ai-provider-id", "`--integration` names"),
        ("update", "--reset-usage", "no command for it"),
    ] {
        let stderr = usage_error(&["gateway", "providers", command, "x", flag, "y"]);
        assert!(stderr.contains("was dropped"), "{flag}: {stderr}");
        assert!(stderr.contains(flag), "{flag}: {stderr}");
        assert!(stderr.contains(why), "{flag}: {stderr}");
    }
}

#[test]
fn a_dropped_flag_of_the_workspace_workflow_says_why() {
    for (flag, parts) in [
        (
            "--workspace=x",
            &["`scm iam scopes bind`", "`scm iam scopes assign`"][..],
        ),
        ("--skip-bind", &["`scm iam scopes assign`"]),
        (
            "--no-assign-self",
            &["`scm workflows workspace-bootstrap --assign-self`"],
        ),
    ] {
        let stderr = usage_error(&["workflows", "workspace-bootstrap", flag]);
        for part in [&["was dropped"], parts].concat() {
            assert!(stderr.contains(part), "{flag}: {stderr}");
        }
    }
}

#[test]
fn a_dropped_flag_of_an_admin_guardrail_says_why() {
    for (command, flag, why) in [
        ("create", "--organisation", "the tenant of the login"),
        ("update", "--workspace", "`scm airs gateway guardrails`"),
        ("get", "--workspace", "the whole tenant"),
        ("set-mcp-server", "--workspace", "the whole tenant"),
    ] {
        let stderr = usage_error(&["gateway", "admin-guardrails", command, "x", flag, "y"]);
        for part in ["was dropped", flag, why] {
            assert!(stderr.contains(part), "{command} {flag}: {stderr}");
        }
    }
}

#[test]
fn a_dropped_flag_of_a_deployment_says_why() {
    for (command, flag, why) in [
        ("create", "--organisation-id", "the tenant of the login"),
        (
            "update",
            "--status",
            "`scm airs gateway deployments delete`",
        ),
        ("update", "--status", "`status: active`"),
        ("update", "--override-existing", "nobody says what it does"),
    ] {
        let stderr = usage_error(&["gateway", "deployments", command, "x", flag, "y"]);
        for part in ["was dropped", flag, why] {
            assert!(stderr.contains(part), "{command} {flag}: {stderr}");
        }
    }
}

#[test]
fn the_other_look_at_the_organisation_was_dropped() {
    for domain in [&["gateway"][..], &["airs", "gateway"]] {
        let stderr = usage_error(&[domain, &["organisations", "info", "--tsg-id", "7"]].concat());
        for part in ["was dropped", "`scm airs gateway organisation get`"] {
            assert!(stderr.contains(part), "{stderr}");
        }
    }
    let stderr = usage_error(&["gateway", "plugins", "create", "--organisation-id", "7"]);
    for part in ["was dropped", "the tenant of the login"] {
        assert!(stderr.contains(part), "{stderr}");
    }
}

#[test]
fn a_dropped_flag_of_inference_says_where_its_value_is_now() {
    for (command, flag, why) in [
        ("chat", "--endpoint", "`scm tenant update`"),
        ("count-tokens", "--endpoint", "`scm tenant update`"),
        ("decisions", "--endpoint", "`scm tenant update`"),
        ("decisions", "--state", "`--file` has the whole request"),
        ("decisions", "--questions", "`--file` has the whole request"),
        ("decisions", "--model", "`--file` has the whole request"),
    ] {
        for domain in [&["gateway"][..], &["airs", "gateway"]] {
            let words = [domain, &["inference", command, flag, "s3cret"]].concat();
            let stderr = usage_error(&words);
            assert!(
                stderr.contains(why) && !stderr.contains("s3cret"),
                "{stderr}"
            );
        }
    }
}

#[test]
fn a_dropped_flag_says_why_and_what_is_left() {
    for (flag, why) in [
        (
            "--scanner",
            "a registered tenant has one scanner; see `scm tenant update`\n",
        ),
        (
            "--record-history",
            "does not include the commands of the MCP service",
        ),
    ] {
        for typed in [&[flag, "s3cret"][..], &[&format!("{flag}=s3cret")]] {
            for start in [&["runtime", "scan"][..], &["airs", "runtime", "scan"]] {
                let args = [start, &["--profile", "s3cret"], typed, &["s3cret"]].concat();
                let stderr = usage_error(&args);
                let expected = format!("error: `runtime scan {flag}` was dropped, because ");
                assert!(stderr.starts_with(&expected), "{stderr}");
                assert!(stderr.contains(why), "{stderr}");
                assert!(!stderr.contains("s3cret"), "{stderr}");
            }
        }
    }
}

#[test]
fn the_sample_of_a_prompt_file_is_in_the_help_now() {
    for args in [
        &["runtime", "topics", "sample"][..],
        &["airs", "runtime", "topics", "sample", "--output", "s3cret"],
    ] {
        let stderr = usage_error(args);
        let start = "error: `runtime topics sample` was dropped, because the help of `eval` ";
        assert!(stderr.starts_with(start), "{stderr}");
        assert!(
            stderr.contains("see `scm airs runtime topics eval`\n"),
            "{stderr}"
        );
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
}

#[test]
fn the_report_of_the_supply_chain_names_the_commands_with_its_data() {
    for args in [
        &["supplychain", "report", "--output-file", "s3cret"][..],
        &["airs", "supplychain", "report"],
    ] {
        let stderr = usage_error(args);
        let expected = "error: `supplychain report` was dropped, because scm makes no HTML report of the whole \
                        environment; see `scm airs supplychain agentguard-stats get` or \
                        `scm airs supplychain agentguard-scans list`\n";
        assert!(stderr.starts_with(expected), "{stderr}");
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
}

#[test]
fn the_page_about_the_whole_red_team_environment_is_gone() {
    // It took the ID of a job too, and showed its report.
    let stderr = usage_error(&["airs", "redteam", "dashboard", "s3cret"]);
    assert!(
        stderr.contains("`scm airs redteam scans report`"),
        "{stderr}"
    );
    assert!(!stderr.contains("s3cret"), "{stderr}");
    let stderr = usage_error(&["redteam", "dashboard", "--output-file", "s3cret"]);
    let start = "error: `redteam dashboard` was dropped, because scm makes no HTML report";
    assert!(stderr.starts_with(start), "{stderr}");
    assert!(
        stderr.contains("`scm airs redteam scans report`"),
        "{stderr}"
    );
    assert!(!stderr.contains("s3cret"), "{stderr}");
}

#[test]
fn a_dropped_flag_of_a_topic_in_a_profile_says_why() {
    for (verb, flag, reason) in [
        (
            "apply",
            "--ai-profile-index",
            "a policy with more than one entry",
        ),
        ("revert", "--ai-profile-index", "every part of the policy"),
        ("revert", "--direction", "every part of the policy"),
    ] {
        let stderr = usage_error(&["runtime", "topics", verb, "--name", "s3cret", flag, "1"]);
        let start = format!("error: `runtime topics {verb} {flag}` was dropped, because ");
        assert!(stderr.starts_with(&start), "{stderr}");
        assert!(stderr.contains(reason), "{stderr}");
        assert!(!stderr.contains("s3cret"), "{stderr}");
    }
}

#[test]
fn nothing_shows_the_bodies_in_the_audit_logs() {
    for verb in ["list", "ls"] {
        let stderr = usage_error(&["gateway", "audit-logs", verb, "--reveal-sensitive"]);
        let start =
            "error: `gateway audit-logs --reveal-sensitive` was dropped, because the bodies, ";
        assert!(stderr.starts_with(start), "{stderr}");
        assert!(
            stderr.contains("`scm airs gateway audit-logs list`"),
            "{stderr}"
        );
    }
}

/// prisma-airs-cli had these, and so did earlier builds of `scm`.
#[test]
fn a_dropped_command_says_why_and_what_is_left() {
    for old in ["tenancy", "tsg", "tsgs"] {
        for args in [
            &[old][..],
            &[old, "--help"],
            &[old, "delete", "s3cret", "--force"],
            &[old, "list", "--s3cret=s3cret"],
            &["airs", old, "list"],
            &["--output", "json", "--tenant=s3cret", old, "s3cret"],
            &["--version", old],
        ] {
            let expected = format!(
                "error: `{old}` was dropped, because scm does not manage tenants in the cloud, \
                 only registered tenants on this machine; see `scm tenant`\nMigration guide: https://"
            );
            let stderr = usage_error(args);
            assert!(stderr.starts_with(&expected), "{args:?}: {stderr}");
            assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        }
    }
    let help = scm(&["--help"]).unwrap();
    assert!(!help.stdout_text().contains("tenancy"));
    let help = scm(&["tenant", "--help"]).unwrap();
    let text = help.stdout_text();
    assert!(
        text.contains("does not manage tenants in the cloud"),
        "{text}"
    );
}

#[test]
fn a_workspace_cannot_be_deleted() {
    for old in ["workspaces archive", "workspaces delete"] {
        let words: Vec<&str> = old.split(' ').collect();
        for args in [
            [&["airs"], &words[..], &["s3cret", "--force"]].concat(),
            [&["--quiet"], &words[..]].concat(),
        ] {
            let expected = format!(
                "error: `{old}` was dropped, because the service cannot delete a workspace\n\
                 Migration guide: https://"
            );
            let stderr = usage_error(&args);
            assert!(stderr.starts_with(&expected), "{args:?}: {stderr}");
            assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        }
    }
}

/// The commands of the MCP service, which stays with prisma-airs-cli.
#[test]
fn a_command_of_the_mcp_service_names_its_client() {
    for old in [
        "mcp",
        "runtime history",
        "runtime jobs",
        "runtime schedules",
        "runtime receipts",
        "runtime sync",
    ] {
        let words: Vec<&str> = old.split(' ').collect();
        for args in [
            words.clone(),
            [&words[..], &["list", "--mcp", "s3cret"]].concat(),
            [&["airs", "--quiet"], &words[..], &["--help"]].concat(),
        ] {
            let expected = format!(
                "error: `{old}` was dropped, because scm does not include the commands of the MCP \
                 service, and prisma-airs-cli remains its client\nMigration guide: https://"
            );
            let stderr = usage_error(&args);
            assert!(stderr.starts_with(&expected), "{args:?}: {stderr}");
            assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        }
    }
    // The gateway has MCP servers of its own.
    let stderr = usage_error(&["airs", "gateway", "mcp", "integrations", "list"]);
    assert!(!stderr.contains("dropped"), "{stderr}");
}

/// Strata Cloud Manager manages the workspaces, so the gateway only shows them.
#[test]
fn a_change_to_a_workspace_of_the_gateway_names_the_commands_that_work() {
    for (verb, reason, instead) in [
        ("create", MANAGED, "`scm airs workspaces create`"),
        ("update", MANAGED, "`scm airs workspaces update`"),
        ("archive", NO_ARCHIVE, "`scm airs workspaces`"),
        ("delete", NO_ARCHIVE, "`scm airs workspaces`"),
    ] {
        for args in [
            vec!["airs", "gateway", "workspaces", verb, "s3cret"],
            vec!["--quiet", "gateway", "workspaces", verb, "--help"],
        ] {
            let expected = format!(
                "error: `gateway workspaces {verb}` was dropped, because {reason}; see {instead}\n\
                 Migration guide: https://"
            );
            let stderr = usage_error(&args);
            assert!(stderr.starts_with(&expected), "{args:?}: {stderr}");
            assert!(!stderr.contains("s3cret"), "{args:?}: {stderr}");
        }
    }
}

const MANAGED: &str =
    "Strata Cloud Manager manages the workspaces, and the gateway refuses to change them";
const NO_ARCHIVE: &str = "Strata Cloud Manager manages the workspaces, and nothing can delete one";

#[test]
fn a_flag_value_is_not_mistaken_for_an_old_wording() {
    let stderr = usage_error(&["--tenant", "strata", "dlp"]);
    assert!(
        stderr.contains("`scm dlp` is not available yet"),
        "{stderr}"
    );
    let listed = scm(&["--tenant", "strata", "tenant", "list"]).unwrap();
    assert_eq!(listed.code(), Some(0), "{}", listed.stderr_text());
}

#[test]
fn verb_first_wording_points_to_the_migration_guide() {
    let first = usage_error(&["show", "object", "address"]);
    assert!(first.contains("https://"), "{first}");
    for verb in ["set", "delete", "load", "backup"] {
        assert_eq!(usage_error(&[verb, "object", "address"]), first, "{verb}");
    }
}

/// `scm --help | head -1` must not panic or print an error.
#[test]
fn a_closed_pipe_ends_quietly() {
    for flag in ["--help", "--version"] {
        let (reader, writer) = std::io::pipe().unwrap();
        // Closed before scm starts, so its first write fails.
        close_reader(reader, &writer).unwrap();
        let output = Runner::new(&Sandbox::new().unwrap(), SCM)
            .args([flag])
            .stdout_to(OwnedFd::from(writer).into())
            .run()
            .unwrap();

        assert_eq!(output.stderr(), b"", "{flag}");
        assert_eq!(output.code(), Some(0), "{flag}");
    }
}
