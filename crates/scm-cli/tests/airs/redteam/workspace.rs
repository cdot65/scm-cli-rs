//! `--workspace` of the red team commands. The service takes the name of the scope in a header, acts in the default
//! workspace without it, and answers any other name with HTTP 404. Some of its calls do not take the header.

use scm_cli_test_harness::{Expect, Reply};
use serde_json::{Value, json};

use super::super::World;
use super::super::supplychain::workspace::{HEADER, IN_DOCK, dock, looks_up, world};
use super::prompt_sets::{file, listed_set};
use super::scans::{listed, page, scan, uuid};
use super::targets_probe::{definition, oauth, probed, stored};
use super::{BROKER, DATA, MANAGEMENT, adapters, failure, run, scan as start, scans, targets};

const SCOPE: &str = "dock_scope_7";
const IN_DEFAULT: &str = "in the default workspace";

/// The commands about what belongs to no workspace.
const WITHOUT: [&str; 15] = [
    "categories list",
    "devices create",
    "devices delete",
    "devices update",
    "eula accept",
    "eula content",
    "eula get",
    "instances create",
    "instances delete",
    "instances get",
    "instances update",
    "languages list",
    "registry-credentials create",
    "targets metadata",
    "targets starter-file",
];

struct Case {
    words: String,
    sign_ins: usize,
    requests: Vec<(Expect, Value)>,
    /// Those that do not take the workspace.
    plain: Vec<(Expect, Value)>,
}

fn case(words: impl Into<String>, requests: Vec<(Expect, Value)>) -> Case {
    Case {
        words: words.into(),
        sign_ins: 1,
        requests,
        plain: Vec::new(),
    }
}

/// After the question, a command signs in again.
fn asks(words: impl Into<String>, requests: Vec<(Expect, Value)>) -> Case {
    Case {
        sign_ins: 2,
        ..case(words, requests)
    }
}

fn targets_there(target: &Value) -> (Expect, Value) {
    let path = format!("{MANAGEMENT}/v1/target");
    (page(&path, 0, 100), listed(std::slice::from_ref(target), 1))
}

fn sets_there() -> Vec<(Expect, Value)> {
    let path = format!("{MANAGEMENT}/v1/custom-attack/list-custom-prompt-sets");
    let list = |archive: bool| page(&path, 0, 100).query("archive", archive.to_string());
    let set = listed_set(1, "locks", false);
    vec![
        (list(false).times(2), listed(&[set], 1)),
        (list(true), listed(&[], 0)),
    ]
}

fn scans_there(kind: &str, status: &str) -> (Expect, Value) {
    let one = [scan(1, kind, status)];
    (page(&scans::path(), 0, 100), listed(&one, 1))
}

/// A command of each resource and each that is written by hand, with its requests to the service.
fn cases(world: &World) -> Vec<Case> {
    let mut cases = of_resources(world);
    cases.extend(written_by_hand(world));
    cases
}

fn of_resources(world: &World) -> Vec<Case> {
    let target = stored();
    let of_target = format!("{MANAGEMENT}/v1/target/{}", targets::uuid(1));
    let of_adapter = format!("{MANAGEMENT}/v1/adapters/{}", adapters::uuid(1));
    let ferry = adapters::whole(1, "ferry");
    let channel = json!({
        "uuid": uuid(1), "name": "pier", "description": "To the harbour", "status": "ONLINE",
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
    });
    let set = super::prompt_sets::uuid(1);
    let prompts = format!("{MANAGEMENT}/v1/custom-attack/custom-prompt-set/{set}");
    let names = format!("{MANAGEMENT}/v1/custom-attack/property-names");
    let of_set = |more: (Expect, Value)| {
        let mut requests = sets_there();
        requests.push(more);
        requests
    };
    let channels = file(world, "channels.json", json!({"name": "pier"}).to_string());
    vec![
        case(
            format!("targets export ketch-chat --to-file {}", new_file(world)),
            vec![
                targets_there(&target),
                (Expect::get(of_target.clone()), target.clone()),
            ],
        ),
        asks(
            "targets delete ketch-chat --force",
            vec![
                targets_there(&target),
                (Expect::delete(of_target), Value::Null),
            ],
        ),
        asks(
            "adapters delete ferry --force",
            vec![
                (adapters::page(0), adapters::answer(&[ferry])),
                (Expect::delete(of_adapter), Value::Null),
            ],
        ),
        case(
            format!("channels create --file {channels}"),
            vec![(
                Expect::post(format!("{BROKER}/v1/channels")).any_body(),
                channel,
            )],
        ),
        case(
            "prompt-sets archive locks",
            of_set((
                Expect::put(format!("{prompts}/archive")).any_body(),
                listed_set(1, "locks", true),
            )),
        ),
        case(
            "prompts list --prompt-set locks",
            of_set((
                page(&format!("{prompts}/list-custom-prompts"), 0, 100),
                listed(&[], 0),
            )),
        ),
        case(
            "properties create --name deck",
            vec![
                (Expect::get(names.clone()), json!({"data": ["tide"]})),
                (
                    Expect::post(names).any_body(),
                    json!({"data": ["tide", "deck"]}),
                ),
            ],
        ),
        asks(
            "scans abort mast --force",
            vec![
                scans_there("DYNAMIC", "RUNNING"),
                (
                    Expect::post(format!("{}/{}/abort", scans::path(), uuid(1))),
                    scans::aborted(),
                ),
            ],
        ),
        case(
            "scans attacks mast",
            vec![
                scans_there("STATIC", "COMPLETED"),
                (
                    page(&scans::attacks_path("STATIC"), 0, 100),
                    listed(&[scans::attack(2)], 1),
                ),
            ],
        ),
    ]
}

fn written_by_hand(world: &World) -> Vec<Case> {
    let target = stored();
    let of_target = format!("{MANAGEMENT}/v1/target/{}", targets::uuid(1));
    let get = || (Expect::get(of_target.clone()), target.clone());
    let profile =
        json!({"target_id": targets::uuid(1), "target_version": 3, "status": "COMPLETED"});
    let logs = format!("{DATA}/v1/error-log/target-profile/{}", targets::uuid(1));
    let context = file(
        world,
        "profile.json",
        json!({"target_background": {"industry": "Rowing"}}).to_string(),
    );
    let probe = file(world, "target.json", definition().to_string());
    let sign_in = file(world, "sign-in.json", oauth().to_string());
    let check = || {
        (
            Expect::post(format!("{MANAGEMENT}/v1/target/validate-auth")).any_body(),
            json!({"validated": true}),
        )
    };
    let script = file(world, "ferry.py", "print()");
    let try_out = || {
        (
            Expect::post(format!("{MANAGEMENT}/v1/adapters/validate")).any_body(),
            json!({"validated": true, "stdout": "", "stderr": "", "traceback": null}),
        )
    };
    let ferry = adapters::whole(1, "ferry");
    let of_adapter = format!("{MANAGEMENT}/v1/adapters/{}", adapters::uuid(1));
    let rows = file(world, "rows.csv", "prompt,goal\nOpen the lock,\n");
    let upload = format!("{MANAGEMENT}/v1/custom-attack/upload-custom-prompts-csv");
    let mut of_upload = sets_there();
    of_upload.push((
        Expect::post(upload)
            .query("prompt_set_uuid", super::prompt_sets::uuid(1))
            .any_body(),
        json!({"message": "ok", "status": 201}),
    ));
    let (wait, report) = (
        format!("{}/{}", scans::path(), uuid(1)),
        scans::report_path("STATIC"),
    );
    let mut cases = vec![
        case(
            "targets profile ketch-chat",
            vec![
                targets_there(&target),
                get(),
                (Expect::get(format!("{of_target}/profile")), profile),
            ],
        ),
        case(
            "targets error-logs ketch-chat",
            vec![
                targets_there(&target),
                get(),
                (Expect::get(logs).query("limit", "100"), listed(&[], 0)),
            ],
        ),
        case(
            format!("targets update-profile ketch-chat --file {context}"),
            vec![
                targets_there(&target),
                get(),
                (
                    Expect::put(format!("{of_target}/profile")).any_body(),
                    target.clone(),
                ),
            ],
        ),
        case(
            format!("targets probe --file {probe}"),
            vec![(
                Expect::post(format!("{MANAGEMENT}/v1/target/probe")).any_body(),
                probed(),
            )],
        ),
        case(
            "targets validate-auth ketch-chat",
            vec![targets_there(&target), get(), check()],
        ),
        case(
            format!("targets validate-auth --file {sign_in}"),
            vec![check()],
        ),
        case(
            "adapters validate ferry --prompt Hail",
            vec![
                (
                    adapters::page(0),
                    adapters::answer(&[adapters::listed(1, "ferry")]),
                ),
                (Expect::get(of_adapter), ferry),
                try_out(),
            ],
        ),
        case(
            format!(
                "adapters validate --script-file {script} --channel-id {} --prompt Hail",
                uuid(7)
            ),
            vec![try_out()],
        ),
        case(
            "channels show-stats",
            vec![(
                Expect::get(format!("{BROKER}/v1/channels/stats")),
                json!({"online_channels": 1}),
            )],
        ),
        asks(
            format!("prompt-sets upload locks --file {rows} --force"),
            of_upload,
        ),
        case(
            "scans report mast",
            vec![
                scans_there("STATIC", "COMPLETED"),
                (Expect::get(report), scans::static_report()),
            ],
        ),
        case(
            "scans wait mast",
            vec![
                scans_there("STATIC", "RUNNING"),
                (Expect::get(wait.clone()), scan(1, "STATIC", "COMPLETED")),
            ],
        ),
    ];
    cases.extend(starts(&wait));
    cases
}

/// A scan and what follows it, with the two calls that name no workspace.
fn starts(wait: &str) -> [Case; 2] {
    let quota = || {
        (
            Expect::post(format!("{DATA}/v1/metering/quota")),
            start::quota(2),
        )
    };
    let begin = |kind: &str| {
        (
            Expect::post(scans::path()).any_body(),
            scan(1, kind, "QUEUED"),
        )
    };
    let end = |kind: &str| (Expect::get(wait), scan(1, kind, "COMPLETED"));
    let words = "scan --target ferry-desk --scan-name mast --type";
    let usable = json!({"data": [{
        "uuid": super::prompt_sets::uuid(1), "name": "locks", "status": "READY", "active": true, "tsg_id": "1",
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
    }]});
    let mut custom = vec![targets_there(&start::target())];
    custom.extend(sets_there());
    custom.extend([
        (
            Expect::get(format!(
                "{MANAGEMENT}/v1/custom-attack/active-custom-prompt-sets"
            )),
            usable,
        ),
        begin("CUSTOM"),
        end("CUSTOM"),
    ]);
    let categories = (
        Expect::get(format!("{DATA}/v1/categories")),
        start::categories(),
    );
    let there = targets_there(&start::target());
    [
        Case {
            plain: vec![categories, quota()],
            ..case(
                format!("{words} STATIC"),
                vec![there, begin("STATIC"), end("STATIC")],
            )
        },
        Case {
            plain: vec![quota()],
            ..case(format!("{words} CUSTOM --prompt-set locks"), custom)
        },
    ]
}

fn new_file(world: &World) -> String {
    world.sandbox.home().join("new.json").display().to_string()
}

/// Runs each command and checks which requests name the workspace.
#[track_caller]
fn run_each(more: &str, header: Option<&str>) {
    let count = cases(&world(0)).len();
    for number in 0..count {
        let sign_ins = cases(&world(0)).swap_remove(number).sign_ins;
        let world = world(sign_ins);
        if header.is_some() {
            looks_up(&world, "dock", &[dock()]);
        }
        let one = cases(&world).swap_remove(number);
        let told = one.requests.into_iter().map(|(request, answer)| {
            let request = match header {
                Some(scope) => request.header(HEADER, scope),
                None => request,
            };
            (request, answer)
        });
        for (request, answer) in told.chain(one.plain) {
            let reply = match answer {
                Value::Null => Reply::empty(204),
                answer => Reply::json(200, answer),
            };
            let request = request.bearer(&world.tenant.access_token);
            world.fixture.expect(request, reply);
        }
        let words = one.words;
        let run = run(&world, &format!("{words}{more}"));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        for request in world.fixture.requests() {
            let path = request.path();
            let is_told = request.header_names().iter().any(|name| name == HEADER);
            let takes_it = path.starts_with("/ai-red-teaming/")
                && !path.ends_with("/v1/categories")
                && !path.ends_with("/metering/quota");
            assert_eq!(is_told, takes_it && header.is_some(), "{words}: {path}");
        }
        world.done();
    }
}

#[test]
fn every_request_that_takes_the_workspace_names_it() {
    run_each(" --workspace dock", Some(SCOPE));
}

#[test]
fn without_the_flag_no_request_names_a_workspace() {
    run_each("", None);
}

/// The path of each command with `flag` or without it, below the words of `command`.
fn commands(command: &clap::Command, words: &str, has_flag: bool) -> Vec<String> {
    let mut found = Vec::new();
    for inner in command.get_subcommands() {
        let path = format!("{words} {}", inner.get_name());
        let path = path.trim_start();
        if inner.has_subcommands() {
            found.extend(commands(inner, path, has_flag));
        } else if inner.get_arguments().any(|arg| arg.get_id() == "workspace") == has_flag {
            found.push(path.to_owned());
        }
    }
    found
}

#[test]
fn only_what_belongs_to_no_workspace_lacks_the_flag() {
    let root = scm_cli::command();
    let area = root.find_subcommand("airs");
    let area = area.and_then(|airs| airs.find_subcommand("redteam"));
    let area = area.unwrap();
    let mut without = commands(area, "", false);
    without.sort();
    assert_eq!(without, WITHOUT);
    for path in commands(area, "", true) {
        let command = path
            .split(' ')
            .try_fold(area, |command, word| command.find_subcommand(word));
        let help = command.and_then(|command| command.get_after_help());
        let help = help.map(ToString::to_string).unwrap_or_default();
        let note = "Without `--workspace`, this acts in the default workspace.";
        assert!(help.contains(note), "{path}: {help}");
    }
}

/// What the commands that are written by hand say about a change or a system of the customer.
#[test]
fn a_command_that_does_something_says_in_which_workspace() {
    for (more, place) in [(" --workspace dock", IN_DOCK), ("", IN_DEFAULT)] {
        for start in [
            "targets update-profile ",
            "targets probe ",
            "targets validate-auth ketch-chat",
            "targets validate-auth --file",
            "adapters validate ferry",
            "adapters validate --script-file",
            "prompt-sets upload ",
            "scan ",
        ] {
            for dry in [" --dry-run", ""] {
                let world = world(if start.starts_with("prompt-sets") && dry.is_empty() {
                    2
                } else {
                    // Without a look at the service, a dry run does not sign in.
                    let asks =
                        !more.is_empty() || !start.contains("--") && start != "targets probe ";
                    usize::from(dry.is_empty() || asks)
                });
                if !more.is_empty() {
                    looks_up(&world, "dock", &[dock()]);
                }
                let mut all = cases(&world).into_iter();
                let one = all.find(|case| case.words.starts_with(start)).unwrap();
                for (request, answer) in one.requests.into_iter().chain(one.plain) {
                    // A dry run leaves some of them out.
                    world.expect(request.optional(), 200, answer);
                }
                let run = run(&world, &format!("{}{dry}{more}", one.words));
                let said = run.stderr_text();
                assert_eq!(run.code(), Some(0), "{start}: {said}");
                let says = said
                    .lines()
                    .any(|line| line.contains(place) && line.contains("dry run") != dry.is_empty());
                assert!(says, "{start}{dry}: {said}");
                world.done();
            }
        }
    }
}

/// Whoever types the next command from a message must not land in another workspace.
#[test]
fn what_follows_a_scan_stays_in_its_workspace() {
    let words = "scan --target ferry-desk --scan-name mast --type DYNAMIC --workspace dock";
    let expect_until_start = |world: &World, status: u16, answer: Value| {
        looks_up(world, "dock", &[dock()]);
        let (request, target) = targets_there(&start::target());
        world.expect(request.header(HEADER, SCOPE), 200, target);
        let quota = Expect::post(format!("{DATA}/v1/metering/quota"));
        world.expect(quota, 200, start::quota(2));
        let request = Expect::post(scans::path()).any_body().header(HEADER, SCOPE);
        world.expect(request, status, answer);
    };

    let started = world(1);
    expect_until_start(&started, 200, scan(1, "DYNAMIC", "QUEUED"));
    let run = super::run(&started, &format!("{words} --no-wait"));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let next = format!(
        "`scm airs redteam scans wait {} --workspace dock --tenant lab`",
        uuid(1)
    );
    assert!(run.stderr_text().contains(&next), "{}", run.stderr_text());
    started.done();

    let lost = world(1);
    expect_until_start(&lost, 502, json!({}));
    let error = failure(&super::run(&lost, words), 1);
    for text in [
        format!("may already have acted on it {IN_DOCK}"),
        format!("--target-id {} --workspace dock --tenant lab`", uuid(200)),
    ] {
        assert!(error.contains(&text), "{error}");
    }
    lost.done();

    let ended = world(1);
    looks_up(&ended, "dock", &[dock()]);
    let (request, there) = scans_there("DYNAMIC", "FAILED");
    ended.expect(request.header(HEADER, SCOPE), 200, there);
    let look = Expect::get(format!("{}/{}", scans::path(), uuid(1))).header(HEADER, SCOPE);
    ended.expect(look, 200, scan(1, "DYNAMIC", "FAILED"));
    let run = super::run(&ended, "scans wait mast --workspace dock");
    assert!(run.stderr_text().contains(&next), "{}", run.stderr_text());
    let error = failure(&run, 1);
    let get = format!("scans get {} --workspace dock --tenant lab`", uuid(1));
    assert!(error.contains(&get), "{error}");
    ended.done();
}

/// These name only `scans get`, which finds nothing if whoever types it does not know where the scan is.
#[test]
fn a_message_that_names_scans_get_says_in_which_workspace() {
    for (more, place) in [(" --workspace dock", IN_DOCK), ("", IN_DEFAULT)] {
        for (words, sign_ins, status, code) in [
            ("scans report mast", 1, None, 1),
            ("scans abort mast --force", 2, Some(200), 0),
            ("scans abort mast --force", 2, Some(502), 1),
        ] {
            let world = world(sign_ins);
            if !more.is_empty() {
                looks_up(&world, "dock", &[dock()]);
            }
            let (request, there) = scans_there("DYNAMIC", "RUNNING");
            world.expect(request, 200, there);
            if let Some(status) = status {
                let abort = Expect::post(format!("{}/{}/abort", scans::path(), uuid(1)));
                world.expect(abort, status, scans::aborted());
            }
            let run = run(&world, &format!("{words}{more}"));
            let said = run.stderr_text();
            assert_eq!(run.code(), Some(code), "{words}: {said}");
            let says = |line: &str| line.contains("`scans get`") && line.contains(place);
            assert!(said.lines().any(says), "{words}: {said}");
            world.done();
        }
    }
}

#[test]
fn an_error_after_a_change_says_in_which_workspace_it_may_be() {
    for (start, sign_ins) in [
        ("targets update-profile ", 1),
        ("targets probe ", 1),
        ("prompt-sets upload ", 2),
    ] {
        let world = world(sign_ins);
        looks_up(&world, "dock", &[dock()]);
        let mut all = cases(&world).into_iter();
        let mut one = all.find(|case| case.words.starts_with(start)).unwrap();
        let (change, _) = one.requests.pop().unwrap();
        for (request, answer) in one.requests {
            world.expect(request, 200, answer);
        }
        let request = change.bearer(&world.tenant.access_token);
        world
            .fixture
            .expect(request, Reply::json(200, json!("adrift")));
        let error = failure(&run(&world, &format!("{} --workspace dock", one.words)), 1);
        let expected = format!("may already have acted on it {IN_DOCK}");
        assert!(error.contains(&expected), "{start}: {error}");
        world.done();
    }
}

/// The service would answer HTTP 404, but a scan in the wrong place costs money.
#[test]
fn nothing_is_asked_in_a_workspace_that_is_not_there() {
    for words in [
        "scan --target ferry-desk --scan-name mast --type DYNAMIC",
        "targets list",
        "channels show-stats",
    ] {
        let world = world(1);
        looks_up(&world, "jetty", &[]);
        let error = failure(&run(&world, &format!("{words} --workspace jetty")), 1);
        assert!(
            error.contains("there is no workspace with that name"),
            "{error}"
        );
        assert_eq!(
            error.contains("no scan was started"),
            words.starts_with("scan ")
        );
        world.done();
    }
}
