//! `--workspace` of the commands of AI model security. The service takes the name of the scope in a header, acts in
//! the default workspace without the header, and answers a wrong name with nothing. So only a name that the Workspace
//! Service gave is sent, and only to the service that takes it.

use scm_cli_test_harness::Reply;

use super::super::{World, done};
use super::groups::{GROUP, convoy, file, in_list, member, one};
use super::rule_instances::instance;
use super::{Expect, Value, data, failure, help, json, listed, page, path, print, run, uuid};

const SERVICE: &str = "/airs/workspace/v1/workspaces";
const GATEWAY: &str = "/ai_gw/v2/workspaces";
pub(crate) const HEADER: &str = "x-workspace-id";

const SCANS: &str = "/aims/data/v1/artifact-scans";
const GROUPS: &str = "/aims/mgmt/v1/supply-chain-security-groups";
const OVERRIDES: &str = "/aims/mgmt/v1/artifact-overrides";

const DOCK: &str = "7c0d0000-0000-4000-8000-00000000d0c0";
pub(crate) const IN_DOCK: &str = "in the workspace dock (ID 7c0d0000-0000-4000-8000-00000000d0c0)";

/// The workspace `dock` as the Workspace Service has it. Its scope has a name of its own.
pub(crate) fn dock() -> Value {
    json!({
        "id": DOCK, "name": "dock", "description": null, "scope_name": "dock_scope_7", "is_default": false,
        "status": "active", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z", "updated_at": null,
        "created_by": "harbour@example.test",
    })
}

/// Has the endpoint of the Workspace Service too.
pub(crate) fn world(sign_ins: usize) -> World {
    done(World::new(&["apps", "sase"], sign_ins))
}

fn with(field: &str, value: impl Into<Value>) -> Value {
    let mut workspace = dock();
    workspace[field] = value.into();
    workspace
}

/// Expects both requests for a word that is no UUID. The Workspace Service has `items` of that name.
pub(crate) fn looks_up(world: &World, typed: &str, items: &[Value]) {
    let named = Expect::get(SERVICE)
        .query("limit", "100")
        .query("offset", "0")
        .query("exact_name", typed);
    let services =
        json!({"workspaces": items, "total_count": items.len(), "limit": 100, "offset": 0});
    world.expect(named, 200, services);
    let listed = json!([{
        "id": DOCK, "slug": "ws-dock-1", "name": "dock", "icon": null, "description": null,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "is_default": 0, "status": "active", "scope_name": "dock_scope_7", "object": "workspace",
    }]);
    let gateway = json!({"object": "list", "total": 1, "has_more": false, "data": listed});
    world.expect(Expect::get(GATEWAY), 200, gateway);
}

/// Which of the requests had the header, by their paths.
fn told(world: &World) -> (Vec<String>, Vec<String>) {
    let requests = world.fixture.requests();
    let (told, not): (Vec<_>, Vec<_>) = requests
        .iter()
        .partition(|request| request.header_names().iter().any(|name| name == HEADER));
    let paths = |requests: Vec<&scm_cli_test_harness::Recorded>| {
        requests.iter().map(|one| one.path().to_owned()).collect()
    };
    (paths(told), paths(not))
}

fn scan() -> Value {
    json!({
        "uuid": uuid(1), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "name": "knots", "source_type": "LOCAL", "channel": "API",
        "status": "COMPLETED", "fingerprint": print(7), "scsg_uuid": uuid(3),
    })
}

fn group() -> Value {
    json!({
        "uuid": uuid(3), "tsg_id": "1", "name": "convoy", "description": "", "state": "ACTIVE", "version": 6,
        "is_tombstone": false, "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-02T08:00:00Z",
        "model_security_groups": [], "skill_security_groups": [],
    })
}

/// A command of each resource and each that is written by hand, with its requests to the service. `Null` stands
/// for an empty answer.
fn cases(world: &World) -> Vec<(String, Vec<(Expect, Value)>)> {
    let (scan_id, group_id) = (uuid(1), uuid(3));
    let of_scan = |part: &str| format!("{SCANS}/{scan_id}/{part}");
    let of_group = format!("{GROUPS}/{group_id}");
    let secret = path(world, "upload.json");
    let upload = json!({
        "scan_uuid": uuid(1), "upload_url": "https://locker.example/knots.zip?Seal=pitch-88",
        "upload_expires_at": "2026-04-02T05:21:07Z", "upload_headers": {"x-berth-pass": "rope-ladder-9"},
    });
    let get = |path: String| Expect::get(path);
    // An ID could be the name of a group.
    let by_id = |more: Vec<(Expect, Value)>| {
        let nothing = listed("supply_chain_security_groups", &[], 0);
        let found = vec![(page(GROUPS, 0), nothing), (get(of_group.clone()), group())];
        found.into_iter().chain(more).collect::<Vec<_>>()
    };
    let mut cases = vec![
        (
            "skills list".into(),
            vec![(
                page("/aims/data/v1/artifacts", 0).query("artifact_type", "SKILL"),
                listed("artifacts", &[], 0),
            )],
        ),
        (
            format!("skill-scans get {scan_id}"),
            vec![(get(format!("{SCANS}/{scan_id}")), scan())],
        ),
        (
            format!(
                "skill-scans lookup --fingerprint {} --group-id {group_id}",
                print(7)
            ),
            vec![(
                Expect::post(format!("{SCANS}/lookup"))
                    .json(json!({"fingerprint": print(7), "scsg_uuid": group_id})),
                scan(),
            )],
        ),
        (
            format!("skill-scans upload-url --secret-output {secret}"),
            vec![(
                Expect::post(format!("{SCANS}/upload-url")).any_body(),
                upload,
            )],
        ),
        (
            format!("skill-scan-evaluations list --skill-scan-id {scan_id}"),
            vec![
                (get(format!("{SCANS}/{scan_id}")), scan()),
                (
                    page(&of_scan("evaluations"), 0),
                    listed("evaluations", &[], 0),
                ),
            ],
        ),
        (
            format!("skill-scan-violations list --skill-scan-id {scan_id}"),
            vec![
                (get(format!("{SCANS}/{scan_id}")), scan()),
                (
                    page(&of_scan("rule-violations"), 0),
                    listed("violations", &[], 0),
                ),
            ],
        ),
        (format!("groups get {group_id}"), by_id(vec![])),
        (
            format!("group-members list --group {group_id}"),
            by_id(vec![(get(of_group.clone()), group())]),
        ),
        (
            format!("rule-instances list --group {group_id}"),
            by_id(vec![(
                page(&format!("{of_group}/rule-instances"), 0),
                listed("rule_instances", &[], 0),
            )]),
        ),
        (
            "overrides list".into(),
            vec![(page(OVERRIDES, 0), listed("artifact_overrides", &[], 0))],
        ),
    ];
    cases.extend(changes(world));
    cases
}

/// The same for the changes. In the wrong workspace, one would hit something else.
fn changes(world: &World) -> Vec<(String, Vec<(Expect, Value)>)> {
    let trust = json!({
        "uuid": uuid(5), "tsg_id": "1", "artifact_type": "SKILL", "artifact_name": "knots",
        "fingerprint": print(7), "decision": "ALLOW", "trusted_by": "pilot", "reason": null,
        "original_scan_uuid": null, "created_by": uuid(901), "version": 0,
        "created_at": "2026-12-01T08:00:00Z", "updated_at": "2026-12-01T08:00:00Z",
    });
    let of_override = format!("{OVERRIDES}/{}", uuid(5));
    let definition = file(
        world,
        &json!({
            "name": "convoy", "description": "Bound for the north",
            "model_security_groups": [{"source_type": "S3"}], "skill_security_groups": [{}],
        }),
    );
    let in_list = || {
        let all = [in_list(&convoy())];
        (
            page(GROUPS, 0),
            listed("supply_chain_security_groups", &all, 1),
        )
    };
    let get = || (Expect::get(one(GROUP)), convoy());
    let patch = |answer: Value| (Expect::patch(one(GROUP)).any_body(), answer);
    let with = |field: &str, value: Value| {
        let mut group = convoy();
        group[field] = value;
        group
    };
    let more = json!([member(11, "MODEL", "S3"), member(13, "MODEL", "GCS")]);
    let rule = |state: &str| {
        let mut rule = instance(5, "SKILL");
        rule["state"] = state.into();
        rule
    };
    let rules = format!("{}/rule-instances", one(GROUP));
    vec![
        (
            format!(
                "overrides create --artifact-name knots --fingerprint {} --trusted-by pilot",
                print(7)
            ),
            vec![(Expect::post(OVERRIDES).any_body(), trust.clone())],
        ),
        (
            format!("overrides delete {} --force", uuid(5)),
            vec![
                (Expect::get(of_override.clone()), trust),
                (Expect::delete(of_override), Value::Null),
                (
                    page(OVERRIDES, 0).query("fingerprint", print(7)),
                    listed("artifact_overrides", &[], 0),
                ),
            ],
        ),
        (
            format!("groups create --file {definition}"),
            vec![(Expect::post(GROUPS).any_body(), convoy())],
        ),
        (
            "groups update convoy --name fleet".into(),
            vec![in_list(), get(), patch(with("name", "fleet".into()))],
        ),
        (
            "groups delete convoy --force".into(),
            vec![in_list(), (Expect::delete(one(GROUP)), Value::Null)],
        ),
        (
            "group-members create --group convoy --artifact-type MODEL --source-type GCS".into(),
            vec![in_list(), get(), patch(with("model_security_groups", more))],
        ),
        (
            format!("group-members delete {} --group convoy --force", uuid(12)),
            vec![
                in_list(),
                get(),
                get(),
                patch(with("skill_security_groups", json!([]))),
            ],
        ),
        (
            format!(
                "rule-instances update {} --group convoy --state DISABLED",
                uuid(5)
            ),
            vec![
                in_list(),
                (
                    Expect::get(format!("{rules}/{}", uuid(5))),
                    rule("BLOCKING"),
                ),
                (
                    Expect::patch(rules).any_body(),
                    json!({"rule_instances": [rule("DISABLED")]}),
                ),
            ],
        ),
        (
            format!(
                "skill-scans create --scan-name knots --group-id {} --upload-id {} --checksum 7Kq0Zg==",
                uuid(3),
                uuid(1)
            ),
            vec![(Expect::post(SCANS).any_body(), scan())],
        ),
    ]
}

/// Runs each command, and returns what it says.
#[track_caller]
fn run_each(more: &str, header: Option<&str>) {
    let count = cases(&world(0)).len();
    for number in 0..count {
        // After the question, a deletion signs in again.
        let is_deletion = cases(&world(0))[number].0.contains(" delete ");
        let world = world(if is_deletion { 2 } else { 1 });
        if more.contains("dock") {
            looks_up(&world, "dock", &[dock()]);
        }
        let (words, requests) = cases(&world).swap_remove(number);
        for (request, answer) in requests {
            let request = match header {
                Some(scope) => request.header(HEADER, scope),
                None => request,
            };
            let reply = match answer {
                Value::Null => Reply::empty(204),
                answer => Reply::json(200, answer),
            };
            let request = request.bearer(&world.tenant.access_token);
            world.fixture.expect(request, reply);
        }
        let run = run(&world, &format!("{words}{more}"));
        assert_eq!(run.code(), Some(0), "{words}: {}", run.stderr_text());
        let (told, not) = told(&world);
        assert!(
            told.iter().all(|path| path.starts_with("/aims/")),
            "{words}: {told:?}"
        );
        let is_silent = not.iter().any(|path| path.starts_with("/aims/"));
        assert_eq!(is_silent, header.is_none(), "{words}: {not:?}");
        world.done();
    }
}

#[test]
fn only_the_service_is_told_the_scope_of_the_workspace() {
    run_each(" --workspace dock", Some("dock_scope_7"));
}

#[test]
fn without_the_flag_no_workspace_is_sent() {
    run_each("", None);
}

#[test]
fn a_workspace_is_found_by_its_name_its_id_or_its_slug() {
    let list = || page(GROUPS, 0).header(HEADER, "dock_scope_7");
    let nothing = || listed("supply_chain_security_groups", &[], 0);
    let read = || Expect::get(format!("{SERVICE}/{DOCK}"));

    let by_id = world(1);
    by_id.expect(read(), 200, dock());
    by_id.expect(list(), 200, nothing());
    data(&run(
        &by_id,
        &format!("groups list --output json --workspace {DOCK}"),
    ));
    by_id.done();

    let by_slug = world(1);
    looks_up(&by_slug, "ws-dock-1", &[]);
    by_slug.expect(read(), 200, dock());
    by_slug.expect(list(), 200, nothing());
    data(&run(
        &by_slug,
        "groups list --output json --workspace ws-dock-1",
    ));
    by_slug.done();
}

/// The default one has a scope like any other, and its status does not matter.
#[test]
fn the_default_workspace_can_be_named() {
    let world = world(1);
    let mut main = with("scope_name", "workspace_default");
    main["is_default"] = true.into();
    looks_up(&world, "dock", &[main]);
    let list = page(GROUPS, 0).header(HEADER, "workspace_default");
    world.expect(list, 200, listed("supply_chain_security_groups", &[], 0));
    data(&run(&world, "groups list --output json --workspace dock"));
    world.done();
}

#[test]
fn a_workspace_that_the_service_could_not_know_ends_the_command() {
    for (items, typed, says) in [
        (
            vec![],
            "jetty",
            "there is no workspace with that name, ID or slug",
        ),
        (
            vec![with("scope_name", "")],
            "dock",
            "no usable `scope_name`",
        ),
        (
            vec![with("scope_name", "dock\r\nx-pass: 1")],
            "dock",
            "no usable `scope_name`",
        ),
        (
            vec![with("scope_name", "k\u{e4}hn")],
            "dock",
            "no usable `scope_name`",
        ),
        (
            vec![with("scope_name", "s".repeat(257))],
            "dock",
            "no usable `scope_name`",
        ),
    ] {
        let world = world(1);
        looks_up(&world, typed, &items);
        let words = format!(
            "skill-scans lookup --fingerprint {} --group-id {}",
            print(7),
            uuid(3)
        );
        let error = failure(&run(&world, &format!("{words} --workspace {typed}")), 1);
        assert!(error.contains(says), "{error}");
        world.done();
    }
}

#[test]
fn a_change_says_in_which_workspace_it_is() {
    for (more, place) in [
        (" --workspace dock", IN_DOCK),
        ("", "in the default workspace"),
    ] {
        let world = world(1);
        if !more.is_empty() {
            looks_up(&world, "dock", &[dock()]);
        }
        let nothing = listed("supply_chain_security_groups", &[], 0);
        world.expect(page(GROUPS, 0), 200, nothing);
        world.expect(Expect::get(format!("{GROUPS}/{}", uuid(3))), 200, group());
        let dry = run(
            &world,
            &format!("groups update {} --name fleet --dry-run{more}", uuid(3)),
        );
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        assert!(dry.stderr_text().contains(place), "{}", dry.stderr_text());
        world.done();
    }
}

#[test]
fn a_lookup_says_in_which_workspace_it_is() {
    let world = world(1);
    let lookup = format!(
        "skill-scans lookup --fingerprint {} --group-id {}",
        print(7),
        uuid(3)
    );
    looks_up(&world, "dock", &[dock()]);
    let dry = run(&world, &format!("{lookup} --workspace dock --dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert!(dry.stderr_text().contains(IN_DOCK), "{}", dry.stderr_text());
    world.done();

    let lost = self::world(1);
    looks_up(&lost, "dock", &[dock()]);
    let request = Expect::post(format!("{SCANS}/lookup")).any_body();
    lost.expect(request.header(HEADER, "dock_scope_7"), 502, json!({}));
    let error = failure(&run(&lost, &format!("{lookup} --workspace dock")), 1);
    let expected = format!("may already have acted on it {IN_DOCK}");
    assert!(error.contains(&expected), "{error}");
    lost.done();
}

#[test]
fn the_commands_of_agentguard_know_no_workspace() {
    let world = world(0);
    for words in [
        "agentguard-scans list".to_owned(),
        "agentguard-rules list".into(),
        "agentguard-stats get".into(),
        format!("agentguard-vulnerabilities list --scan-id {}", uuid(1)),
    ] {
        let error = failure(&run(&world, &format!("{words} --workspace dock")), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    let help = help(&world, "skill-scans lookup");
    assert!(
        help.contains("Without `--workspace`, this acts in the default workspace"),
        "{help}"
    );
    world.done();
}
