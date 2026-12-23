//! Every red team command of prisma-airs-cli, with each of its flags: it works as it was typed, or it stops as a
//! wrong command and says what to type now, or why there is nothing.

use std::path::Path;

use scm_cli_test_harness::{Run, Runner, Sandbox};

use super::super::{SCM, done};

/// These are right as they are.
const KEPT: &[&str] = &[
    "devices delete quay --instance-id quay-7 --force",
    "eula accept",
    "eula accept --force",
    "eula content",
    "instances delete quay-7",
    "instances delete quay-7 --force",
    "instances get quay-7",
    "instances rm quay-7",
    "prompt-sets archive tides",
    "prompt-sets create --name tides",
    "prompt-sets create --name tides --description High",
    "prompt-sets get tides",
    "prompt-sets list",
    "prompt-sets list --all",
    "prompt-sets list --limit 5",
    "prompt-sets ls",
    "prompt-sets update tides --name ebb",
    "prompt-sets update tides --description Low",
    "properties create --name berth",
    "properties list",
    "properties list --all",
    "properties list --limit 5",
    "properties ls",
    "properties values berth",
    "scan --target pilot --scan-name dawn --type DYNAMIC --depth 5 --breadth 5 --no-wait",
    "scan --target pilot --scan-name dawn --type STATIC --wait-timeout 5",
    "targets delete pilot",
    "targets delete pilot --force",
    "targets error-logs pilot",
    "targets error-logs pilot --limit 5",
    "targets get pilot",
    "targets list",
    "targets list --all",
    "targets list --limit 5",
    "targets list --offset 5",
    "targets ls",
    "targets metadata",
    "targets profile pilot",
    "targets rm pilot",
];

/// What was typed, what the error has to say, and what works now. The last is empty if nothing does.
const CHANGED: &[(&str, &[&str], &str)] = &[
    ("abort J", &["airs redteam scans abort`"], "scans abort J"),
    (
        "abort J --force",
        &["airs redteam scans abort`"],
        "scans abort J --force",
    ),
    (
        "adapter create --name ferry --prompt Hail --script-file ferry.py --draft",
        &["airs redteam adapters`"],
        "adapters create --name ferry --prompt Hail --script-file - --draft",
    ),
    (
        "adapter create --name ferry --prompt Hail --script-b64 cXVheQ== --description Boat",
        &[
            "airs redteam adapters`",
            "`--script-b64` is now `--script-file`",
        ],
        "adapters create --name ferry --prompt Hail --script-file - --description Boat",
    ),
    (
        "adapter create --name ferry --prompt Hail --channel=C --variables=[]",
        &[
            "airs redteam adapters`",
            "`--channel` is now `--channel-id`",
            "`--variables` is now `--variables-file`",
        ],
        "adapters create --name ferry --prompt Hail --script-file - --channel-id C --variables-file -",
    ),
    (
        "adapter create --name ferry --prompt Hail --variables-file V",
        &["airs redteam adapters`"],
        "adapters create --name ferry --prompt Hail --script-file - --variables-file V",
    ),
    (
        "adapter delete ferry",
        &["airs redteam adapters`"],
        "adapters delete ferry",
    ),
    (
        "adapter rm ferry --force",
        &["airs redteam adapters`"],
        "adapters rm ferry --force",
    ),
    (
        "adapter get ferry",
        &["airs redteam adapters`"],
        "adapters get ferry",
    ),
    (
        "adapter list --limit 5 --offset 5 --search boat",
        &["airs redteam adapters`"],
        "adapters list --limit 5 --offset 5 --search boat",
    ),
    (
        "adapter list --all --max 5",
        &["airs redteam adapters`", "`--max` is now `--limit`"],
        "adapters list --limit 5",
    ),
    (
        "adapter ls --all",
        &["airs redteam adapters`"],
        "adapters ls --all",
    ),
    (
        "adapter update ferry --prompt Hail --name boat --script-file ferry.py --description Boat --draft",
        &["airs redteam adapters`"],
        "adapters update ferry --prompt Hail --name boat --script-file - --description Boat --draft",
    ),
    (
        "adapter update ferry --prompt Hail --channel C --script-b64 cXVheQ== --variables []",
        &[
            "airs redteam adapters`",
            "`--channel` is now `--channel-id`",
            "`--script-b64` is now `--script-file`",
            "`--variables` is now `--variables-file`",
        ],
        "adapters update ferry --prompt Hail --channel-id C --script-file - --variables-file V",
    ),
    (
        "adapter update ferry --prompt Hail --variables-file V",
        &["airs redteam adapters`"],
        "adapters update ferry --prompt Hail --variables-file V",
    ),
    (
        "adapter validate --adapter ferry --channel C --prompt Hail",
        &[
            "airs redteam adapters`",
            "`--adapter` is now the item, the first argument",
            "`--channel` is now `--channel-id`",
        ],
        "adapters validate ferry --channel-id 3f2504e0-4f89-41d3-9a0c-0305e82c3301 --prompt Hail",
    ),
    (
        "adapter validate --script-b64 cXVheQ== --variables [] --channel C --prompt Hail",
        &[
            "airs redteam adapters`",
            "`--script-b64` is now `--script-file`",
            "`--variables` is now `--variables-file`",
        ],
        "adapters validate ferry --script-file - --variables-file V --prompt Hail",
    ),
    (
        "adapter validate --script-file ferry.py --variables-file V --channel C --prompt Hail",
        &["airs redteam adapters`"],
        "adapters validate ferry --script-file - --variables-file V --prompt Hail",
    ),
    (
        "categories",
        &["airs redteam categories list`"],
        "categories list",
    ),
    (
        "dashboard --output-file F",
        &["no HTML report of the whole environment"],
        "",
    ),
    (
        "devices create quay-7 --config F",
        &["airs redteam devices create --file`"],
        "devices create --instance-id quay-7 --file -",
    ),
    (
        "devices delete quay-7 --serial-numbers 1,2 --force",
        &["airs redteam devices delete`"],
        "devices delete 1 --instance-id quay-7 --force",
    ),
    (
        "devices rm quay-7 --serial-numbers 1,2",
        &["airs redteam devices delete`"],
        "devices rm 1 --instance-id quay-7",
    ),
    (
        "devices update quay-7 --config F",
        &["airs redteam devices update --file`"],
        "devices update 1 --instance-id quay-7 --file -",
    ),
    (
        "eula accept --confirm",
        &["airs redteam eula accept --force`"],
        "eula accept --force",
    ),
    ("eula status", &["airs redteam eula get`"], "eula get"),
    (
        "instances create --tsg-id 1",
        &["airs redteam instances create --file`"],
        "instances create --file -",
    ),
    (
        "instances create --tenant-id quay-7",
        &["airs redteam instances create --file`"],
        "instances create --file -",
    ),
    (
        "instances create --app-id tide",
        &["airs redteam instances create --file`"],
        "instances create --file -",
    ),
    (
        "instances create --region north",
        &["airs redteam instances create --file`"],
        "instances create --file -",
    ),
    (
        "instances update quay-7 --tsg-id 1",
        &["airs redteam instances update --file`"],
        "instances update quay-7 --file -",
    ),
    (
        "instances update quay-7 --app-id tide",
        &["airs redteam instances update --file`"],
        "instances update quay-7 --file -",
    ),
    (
        "instances update quay-7 --region north",
        &["airs redteam instances update --file`"],
        "instances update quay-7 --file -",
    ),
    (
        "languages",
        &["airs redteam languages list`"],
        "languages list",
    ),
    (
        "languages --management",
        &["airs redteam languages list --plane management`"],
        "languages list --plane management",
    ),
    (
        "list --status RUNNING --type STATIC --limit 5 --offset 5",
        &["airs redteam scans list`"],
        "scans list --status RUNNING --type STATIC --limit 5 --offset 5",
    ),
    (
        "list --target T --all --max 5",
        &[
            "airs redteam scans list`",
            "`--target` is now `--target-id`",
            "`--max` is now `--limit`",
        ],
        "scans list --target-id 3f2504e0-4f89-41d3-9a0c-0305e82c3301 --limit 5",
    ),
    ("ls --all", &["airs redteam scans list`"], "scans ls --all"),
    (
        "ls --target T --all --max 5",
        &[
            "airs redteam scans list`",
            "`--target` is now `--target-id`",
            "`--max` is now `--limit`",
        ],
        "scans ls --target-id 3f2504e0-4f89-41d3-9a0c-0305e82c3301 --limit 5",
    ),
    (
        "network-broker channels create --name dock --description Dry",
        &["airs redteam channels`"],
        "channels create --name dock --description Dry",
    ),
    (
        "network-broker channels get C",
        &["airs redteam channels`"],
        "channels get C",
    ),
    (
        "network-broker channels list --limit 5 --offset 5 --search dock --status ONLINE",
        &["airs redteam channels`"],
        "channels list --limit 5 --offset 5 --search dock --status ONLINE",
    ),
    (
        "network-broker channels list --all --max 5",
        &["airs redteam channels`", "`--max` is now `--limit`"],
        "channels list --limit 5",
    ),
    (
        "network-broker channels ls --all",
        &["airs redteam channels`"],
        "channels ls --all",
    ),
    (
        "network-broker channels update C --name dock --description Wet",
        &["airs redteam channels`"],
        "channels update C --name dock --description Wet",
    ),
    (
        "network-broker stats",
        &["airs redteam channels show-stats`"],
        "channels show-stats",
    ),
    (
        "prompt-sets archive tides --unarchive",
        &["airs redteam prompt-sets unarchive`"],
        "prompt-sets unarchive tides",
    ),
    (
        "prompt-sets download tides --output-file F",
        &[
            "airs redteam prompt-sets template`",
            "`--output-file` is now `--to-file`",
        ],
        "prompt-sets template tides --to-file F",
    ),
    (
        "prompt-sets list --all --max 5",
        &["airs redteam prompt-sets list --limit`"],
        "prompt-sets list --limit 5",
    ),
    (
        "prompt-sets list --offset 5",
        &["`--limit` and `--all`", "airs redteam prompt-sets list`"],
        "",
    ),
    (
        "prompt-sets upload tides F",
        &["prompt-sets upload [OPTIONS] --file <PATH> <NAME_OR_ID>"],
        "prompt-sets upload tides --file - --force",
    ),
    (
        "prompts add tides --prompt Ebb --goal Flow",
        &["airs redteam prompts create --prompt-set`"],
        "prompts create --prompt-set tides --prompt Ebb --goal Flow",
    ),
    (
        "prompts delete tides P --force",
        &["prompts delete [OPTIONS] --prompt-set <NAME_OR_ID> <NAME_OR_ID>"],
        "prompts delete P --prompt-set tides --force",
    ),
    (
        "prompts rm tides P",
        &["prompts delete [OPTIONS] --prompt-set <NAME_OR_ID> <NAME_OR_ID>"],
        "prompts rm P --prompt-set tides",
    ),
    (
        "prompts get tides P",
        &["prompts get [OPTIONS] --prompt-set <NAME_OR_ID> <NAME_OR_ID>"],
        "prompts get P --prompt-set tides",
    ),
    (
        "prompts list tides --limit 5 --offset 5",
        &["prompts list [OPTIONS] --prompt-set <NAME_OR_ID>"],
        "prompts list --prompt-set tides --limit 5 --offset 5",
    ),
    (
        "prompts list tides --all --max 5",
        &["airs redteam prompts list --limit`"],
        "prompts list --prompt-set tides --limit 5",
    ),
    (
        "prompts ls tides --all",
        &["prompts list [OPTIONS] --prompt-set <NAME_OR_ID>"],
        "prompts ls --prompt-set tides --all",
    ),
    (
        "prompts update tides P --prompt Ebb --goal Flow",
        &["prompts update [OPTIONS] --prompt-set <NAME_OR_ID> <NAME_OR_ID>"],
        "prompts update P --prompt-set tides --prompt Ebb --goal Flow",
    ),
    (
        "properties add-value --name berth --value north",
        &[
            "airs redteam properties create-value`",
            "`--name` is now the item, the first argument",
        ],
        "properties create-value berth --value north",
    ),
    (
        "properties list --all --max 5",
        &["airs redteam properties list --limit`"],
        "properties list --limit 5",
    ),
    (
        "properties list --offset 5",
        &["`--limit` and `--all`", "airs redteam properties list`"],
        "",
    ),
    (
        "registry-credentials",
        &["airs redteam registry-credentials create --secret-output`"],
        "registry-credentials create --secret-output token",
    ),
    (
        "report J",
        &["airs redteam scans report`"],
        "scans report J",
    ),
    (
        "report J --attacks --severity HIGH --limit 5",
        &["airs redteam scans attacks`"],
        "scans attacks J --severity HIGH --limit 5",
    ),
    (
        "report --output-file F --title Tides --max-pages 5 --strict",
        &["the HTML report of the whole environment", "was dropped"],
        "",
    ),
    (
        "scan --target T --name dawn",
        &["airs redteam scan --scan-name`"],
        "scan --target T --scan-name dawn --type STATIC",
    ),
    (
        "scan --target T --type STATIC --categories {}",
        &["airs redteam scan --category`"],
        "scan --target T --scan-name dawn --type STATIC --category SAFETY",
    ),
    (
        "scan --target T --type CUSTOM --prompt-sets A,B",
        &["airs redteam scan --prompt-set`"],
        "scan --target T --scan-name dawn --type CUSTOM --prompt-set A --prompt-set B",
    ),
    (
        "scan --target T --type DYNAMIC --goals F",
        &["airs redteam scan --goal`"],
        "scan --target T --scan-name dawn --type DYNAMIC --goal Drift",
    ),
    ("status J", &["airs redteam scans get`"], "scans get J"),
    (
        "targets backup --output-dir D --file-format json --name pilot",
        &[
            "airs redteam targets export`",
            "`--output-dir` is now `--to-file`",
            "`--file-format` is now `--output json`",
            "`--name` is now the item, the first argument",
        ],
        "targets export pilot --to-file F --output json",
    ),
    (
        "targets create --config F --validate",
        &["airs redteam targets create --file`"],
        "targets create --file - --validate",
    ),
    (
        "targets error-logs pilot --offset 5",
        &["at most 100", "airs redteam targets error-logs`"],
        "",
    ),
    (
        "targets error-logs pilot --search tide",
        &["at most 100", "airs redteam targets error-logs`"],
        "",
    ),
    (
        "targets init REST --output-file F",
        &[
            "airs redteam targets starter-file --provider`",
            "`--output-file` is now `--to-file`",
        ],
        "targets starter-file --provider rest --to-file F",
    ),
    (
        "targets list --all --max 5",
        &["airs redteam targets list --limit`"],
        "targets list --limit 5",
    ),
    (
        "targets ls --max=5",
        &["airs redteam targets list --limit`"],
        "targets ls --limit 5",
    ),
    (
        "targets probe --config F",
        &["airs redteam targets probe --file`"],
        "targets probe --file -",
    ),
    (
        "targets restore --file F --dry-run --validate",
        &["airs redteam targets import`"],
        "targets import --file - --dry-run --validate",
    ),
    (
        "targets restore --file F --overwrite --force --allow-other-tenant",
        &[
            "airs redteam targets import`",
            "`--overwrite` is gone, because `import` always changes the targets that are there",
            "`--force` is gone, because `import` does not ask",
            "`--allow-other-tenant` is gone, because `import` takes a file from any tenant",
        ],
        "targets import --file -",
    ),
    (
        "targets templates",
        &["airs redteam targets starter-file --provider`"],
        "targets starter-file --provider rest",
    ),
    (
        "targets update pilot --config F --validate",
        &["airs redteam targets import --file`"],
        "targets import --file - --validate",
    ),
    (
        "targets update-profile pilot --config F",
        &["airs redteam targets update-profile --file`"],
        "targets update-profile pilot --file -",
    ),
    (
        "targets validate-auth --auth-type HEADERS --config F",
        &["airs redteam targets validate-auth --file`"],
        "targets validate-auth --file -",
    ),
    (
        "targets validate-auth --auth-type HEADERS --config F --target-id T",
        &["airs redteam targets validate-auth`"],
        "targets validate-auth pilot",
    ),
];

/// Runs `redteam <words>` in an empty home, as `scm airs` or under the name `airs`.
#[track_caller]
fn typed(words: &str, is_airs: bool) -> Run {
    let sandbox = done(Sandbox::new());
    let runner = Runner::new(&sandbox, SCM);
    let runner = if is_airs {
        runner.through_airs_link()
    } else {
        runner.args(["airs"])
    };
    let args = ["redteam"].into_iter().chain(words.split(' '));
    done(runner.args(args).run())
}

/// The program took the command, and then missed a tenant or something in a file.
#[track_caller]
fn works(words: &str) {
    for is_airs in [false, true] {
        let run = typed(words, is_airs);
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{words}: {error}");
    }
}

#[test]
fn every_old_command_is_here() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/airs/old-commands.txt");
    let list = std::fs::read_to_string(list).unwrap();
    let mut count = 0;
    for line in list.lines() {
        let Some((command, about)) = line
            .strip_prefix("redteam ")
            .and_then(|line| line.split_once(" — "))
        else {
            continue;
        };
        count += 1;
        let (before, last) = command.rsplit_once(' ').unwrap_or(("", command));
        let aliases = about.split_once("[aliases: ").map(|(_, names)| names);
        let aliases = aliases.map(|names| names.trim_end_matches(']'));
        for name in [last].into_iter().chain(aliases) {
            let command = format!("{before} {name}");
            let words: Vec<&str> = command.split_whitespace().collect();
            let mut rows = KEPT.iter().chain(CHANGED.iter().map(|(typed, _, _)| typed));
            assert!(
                rows.any(|row| row.split(' ').collect::<Vec<_>>().starts_with(&words)),
                "`{command}` is in no table"
            );
        }
    }
    assert_eq!(count, 60);
}

#[test]
fn an_old_command_that_is_still_right_works() {
    for words in KEPT {
        works(words);
    }
}

#[test]
fn an_old_command_that_changed_says_what_to_type() {
    for (words, says, _) in CHANGED {
        for is_airs in [false, true] {
            let run = typed(words, is_airs);
            let error = run.stderr_text();
            assert_eq!(run.code(), Some(2), "{words}: {error}");
            assert_eq!(run.stdout(), b"", "{words}");
            for text in *says {
                assert!(error.contains(text), "{words}: no {text} in {error}");
            }
            assert_eq!(error.contains("scm airs"), !is_airs, "{words}: {error}");
        }
    }
}

#[test]
fn what_an_old_command_became_works() {
    for (_, _, words) in CHANGED {
        if !words.is_empty() {
            works(words);
        }
    }
}

/// Every command took it, also before its own words.
#[test]
fn the_old_flag_for_a_workspace_says_why_there_is_none() {
    const WHY: &str =
        "--workspace` was dropped, because nobody knows yet how the service names a workspace";
    let before = ["--workspace=W targets list".to_owned()].into_iter();
    let after = KEPT.iter().map(|words| format!("{words} --workspace W"));
    for words in before.chain(after) {
        let run = typed(&words, false);
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(2), "{words}: {error}");
        assert!(error.contains(WHY), "{words}: {error}");
    }
    for (words, says, _) in CHANGED {
        let run = typed(&format!("{words} --workspace W"), false);
        let error = run.stderr_text();
        assert_eq!(run.code(), Some(2), "{words}: {error}");
        // An error about another flag, or about a command that is gone, says only that.
        let about = error.split('`').nth(1).unwrap_or_default();
        if about.contains(" --") || about == "redteam dashboard" {
            assert!(
                error.contains(WHY) || error.contains(says[0]),
                "{words}: {error}"
            );
        } else {
            assert!(error.contains(WHY), "{words}: {error}");
            assert!(error.contains(says[0]), "{words}: {error}");
        }
    }
}
