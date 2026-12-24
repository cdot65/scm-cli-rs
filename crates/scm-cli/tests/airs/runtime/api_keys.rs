//! `scm airs runtime api-keys`. No call changes one, so there is no `update`, and no `export` or `import`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use scm_cli_test_harness::{Expect, Run, Runner};
use serde_json::{Value, json};

use super::super::{SCM, World, data, done, failure};

const KEY: &str = "/aisec/v1/mgmt/apikey";
const PROFILES: &str = "/aisec/v1/mgmt/deploymentprofiles";
/// Nothing in their names or forms says that they are secrets.
const CODE: &str = "Q5530871";
const OTHER_CODE: &str = "Q9914026";
const MADE: &str = "zebra-lantern-0042-quill";

/// A key as the service lists it, with a field that neither `scm` nor the SDK knows.
fn key(id: &str, name: &str) -> Value {
    json!({
        "api_key_id": id, "api_key_name": name, "api_key_last8": "ab12cd34", "auth_code": CODE,
        "cust_app": "kiosk", "cust_env": "pilot", "dp_name": "gold", "expiration": "2027-03-01T00:00:00Z",
        "revoked": false, "status": "active", "rotation_time_interval": 6, "rotation_time_unit": "weeks",
        "created_by": "ravi@example.com", "region_hint": {"near": ["sea"]},
    })
}

/// The answer to `create` and `regenerate`, which has the value of the key.
fn made(id: &str, name: &str) -> Value {
    let mut key = key(id, name);
    key["api_key"] = MADE.into();
    // Only knowing the secrets can hide them here.
    key["region_hint"] = json!({"near": [format!("{MADE} {CODE}")]});
    key
}

fn hidden(mut key: Value) -> Value {
    for field in ["auth_code", "api_key"] {
        if key.get(field).is_some() {
            key[field] = "[redacted]".into();
        }
    }
    key
}

/// What `create` sends for [`CREATE`].
fn body(who: &str) -> Value {
    json!({
        "api_key_name": "front", "cust_app": "kiosk", "rotation_time_interval": 6,
        "rotation_time_unit": "weeks", "revoked": false, "created_by": who, "auth_code": CODE,
    })
}

const CREATE: &str = "create --name front --customer-app kiosk --rotation-interval 6 --rotation-unit weeks \
                      --output json";

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

fn page(world: &World, offset: &str) -> Expect {
    Expect::get(format!("{KEY}s/tsg/{}", world.tenant.tsg_id))
        .query("offset", offset)
        .query("limit", "100")
        .header("x-workspace-id", "workspace_default")
}

/// The service lists these on one page, as often as it is asked.
fn listed(world: &World, times: usize, keys: &[Value]) {
    let answer = json!({"api_keys": keys, "next_offset": 0});
    world.expect(page(world, "0").times(times), 200, answer);
}

/// The service has these deployment profiles.
fn profiles(world: &World, times: usize, profiles: &[(&str, &str)]) {
    let profiles = profiles
        .iter()
        .map(|(name, code)| json!({"dp_name": name, "auth_code": code}));
    let answer = json!({"deployment_profiles": profiles.collect::<Vec<_>>(), "status": "success"});
    world.expect(Expect::get(PROFILES).times(times), 200, answer);
}

fn post(body: Value) -> Expect {
    let request = Expect::post(KEY).header("x-workspace-id", "workspace_default");
    request.json(body)
}

fn regenerate(id: &str, interval: u64, unit: &str, who: &str) -> Expect {
    Expect::post(format!("{KEY}/regenerate/{id}"))
        .header("x-workspace-id", "workspace_default")
        .json(json!({
            "rotation_time_interval": interval, "rotation_time_unit": unit, "updated_by": who,
        }))
}

fn delete(name: &str, who: &str) -> Expect {
    Expect::delete(format!("{KEY}/delete/{name}"))
        .query("updated_by", who)
        .header("x-workspace-id", "workspace_default")
}

fn words(words: &str) -> Vec<String> {
    let words = format!("airs runtime api-keys {words}");
    words.split_whitespace().map(str::to_owned).collect()
}

/// Runs `scm airs runtime api-keys <words>`.
#[track_caller]
fn run(world: &World, typed: &str) -> Run {
    run_with(world, typed, "")
}

#[track_caller]
fn run_with(world: &World, typed: &str, stdin: &str) -> Run {
    let runner = Runner::new(&world.sandbox, SCM).args(words(typed));
    done(runner.stdin(stdin).run())
}

/// The same where a file can be made, but nothing can be written to it.
#[track_caller]
fn run_with_a_full_disk(world: &World, typed: &str) -> Run {
    let script = "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"";
    let runner = Runner::new(&world.sandbox, "/bin/sh").args(["-c", script, SCM]);
    done(runner.args(words(typed)).run())
}

fn path(world: &World, name: &str) -> PathBuf {
    world.sandbox.home().join(name)
}

fn file(world: &World, name: &str, text: &str) -> String {
    let path = path(world, name);
    fs::write(&path, text).unwrap_or_else(|error| panic!("{error}"));
    path.to_string_lossy().into_owned()
}

/// `--secret-output` with a file that is not there yet.
fn output(world: &World, name: &str) -> String {
    format!(" --secret-output {}", path(world, name).display())
}

/// The flags for who makes the change, and what the service then gets.
fn both(world: &World) -> [(&'static str, String); 2] {
    [
        ("", world.tenant.client_id.clone()),
        (" --updated-by mara@example.com", "mara@example.com".into()),
    ]
}

/// The file has nothing but the new key, and only the user can read it.
#[track_caller]
fn assert_saved(world: &World, name: &str) {
    let path = path(world, name);
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(MADE));
    let mode = fs::metadata(path).map(|file| file.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
}

#[test]
fn they_are_listed_page_by_page_and_found_by_name_and_id() {
    let world = world(4);
    // The service may show the value here too.
    let (front, back) = (made("k-1", "front"), key("k-2", "back"));
    let first = json!({"api_keys": [front], "next_offset": 100});
    world.expect(page(&world, "0").times(4), 200, first);
    world.expect(
        page(&world, "100").times(4),
        200,
        json!({"api_keys": [back]}),
    );
    let mut shown = hidden(front);
    shown["region_hint"] = json!({"near": ["[redacted] [redacted]"]});
    let all = data(&run(&world, "list --all --output json"));
    assert_eq!(all, json!([shown, hidden(back.clone())]));
    for word in ["back", "k-2"] {
        let one = data(&run(&world, &format!("get {word} --output json")));
        assert_eq!(one, hidden(back.clone()));
    }
    let table = run(&world, "list --all --output table");
    let table = table.stdout_text();
    for text in ["front", "k-1", "ab12cd34", "kiosk", "gold", "active"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn an_answer_without_a_list_or_with_a_strange_offset_is_an_error() {
    let row = key("k-1", "front");
    for answer in [
        json!({"next_offset": 0}),
        json!({"api_keys": null}),
        json!({"api_keys": [row], "next_offset": 1.5}),
    ] {
        let world = world(1);
        world.expect(page(&world, "0"), 200, answer);
        let error = failure(&run(&world, "list --all"), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

#[test]
fn a_new_key_goes_to_its_file_and_its_auth_code_comes_from_one_or_from_standard_input() {
    let world = world(3);
    let code = file(&world, "code", &format!("{CODE}\n"));
    let typed = format!(" --auth-code-file {code}");
    for (index, (more, who)) in both(&world).into_iter().enumerate() {
        let (flag, stdin) = match index {
            0 => (&*typed, ""),
            _ => (" --auth-code-stdin", CODE),
        };
        let name = format!("key-{index}");
        let dry = format!("{CREATE}{flag}{more} --dry-run");
        assert_eq!(data(&run_with(&world, &dry, stdin)), hidden(body(&who)));
        world.expect(post(body(&who)), 200, made("k-1", "front"));
        let words = format!("{CREATE}{flag}{more}{}", output(&world, &name));
        let created = run_with(&world, &words, stdin);
        let shown = data(&created);
        assert_eq!(shown["api_key_id"], "k-1");
        assert_eq!(shown["api_key"], "[redacted]");
        assert_eq!(shown["auth_code"], "[redacted]");
        assert!(!created.stdout_text().contains(MADE));
        assert_saved(&world, &name);
    }
    // A file says the same, and more. What the service sets is not sent.
    let mut definition = body("somebody@example.com");
    definition["cust_env"] = "pilot".into();
    let mut sent = definition.clone();
    sent["created_by"] = world.tenant.client_id.as_str().into();
    for (field, value) in [("revoked", json!(true)), ("api_key", MADE.into())] {
        definition[field] = value;
    }
    world.expect(post(sent), 200, made("k-1", "front"));
    let definition = file(&world, "key.json", &definition.to_string());
    let words = format!("create --file {definition}{}", output(&world, "third"));
    let created = run(&world, &words);
    assert_eq!(created.code(), Some(0), "{}", created.stderr_text());
    assert_saved(&world, "third");
    world.done();
}

#[test]
fn each_optional_flag_fills_its_own_field() {
    let world = world(0);
    let words = format!(
        "{CREATE} --auth-code-stdin --environment pilot --cloud-provider nimbus \
         --ai-agent-framework loom --dry-run"
    );
    let mut expected = hidden(body(&world.tenant.client_id));
    expected["cust_env"] = "pilot".into();
    expected["cust_cloud_provider"] = "nimbus".into();
    expected["cust_ai_agent_framework"] = "loom".into();
    assert_eq!(data(&run_with(&world, &words, CODE)), expected);
    world.done();
}

/// Such as one that `get` showed. It must not give the new key what belongs to the old one.
#[test]
fn a_definition_copied_from_another_key_takes_nothing_that_the_service_set() {
    let world = world(1);
    let mut definition = body("somebody@example.com");
    definition["cust_app"] = "other-app".into();
    let mut sent = definition.clone();
    sent["created_by"] = world.tenant.client_id.as_str().into();
    for (field, value) in [
        ("api_key_id", json!("k-1")),
        ("customer_appId", json!("app-old")),
        ("csp_id", json!("csp-9")),
        ("tsg_id", json!("111")),
        ("lic_expiration", json!("2027-03-01")),
        ("avg_text_records", json!(5)),
    ] {
        definition[field] = value;
    }
    let definition = file(&world, "key.json", &definition.to_string());
    let words = format!("create --file {definition}");
    let dry = run(&world, &format!("{words} --output json --dry-run"));
    assert_eq!(data(&dry), hidden(sent.clone()));
    world.expect(post(sent), 200, made("k-2", "front"));
    let created = run(&world, &format!("{words}{}", output(&world, "key")));
    assert_eq!(created.code(), Some(0), "{}", created.stderr_text());
    // The ID of the old key would lead to the wrong one.
    for (run, status) in [
        (
            dry,
            "would create the API key front in the default workspace;",
        ),
        (created, "created the API key front"),
    ] {
        let text = run.stderr_text();
        assert!(text.contains(status) && !text.contains("k-1"), "{text}");
    }
    world.done();
}

#[test]
fn the_auth_code_can_come_from_a_deployment_profile_so_that_nobody_sees_it() {
    // Each looks the profile up with a sign-in of its own, and a request to create needs another.
    let world = world(5);
    profiles(&world, 3, &[("silver", OTHER_CODE), ("gold", CODE)]);
    let mut sent = body(&world.tenant.client_id);
    sent["dp_name"] = "gold".into();
    let words = format!("{CREATE} --deployment-profile gold");
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(data(&dry), hidden(sent.clone()));
    world.expect(post(sent.clone()).times(2), 200, made("k-1", "front"));
    let created = run(&world, &format!("{words}{}", output(&world, "first")));
    assert_eq!(data(&created)["auth_code"], "[redacted]");
    // A file can do without the code in the same way.
    let mut definition = sent;
    definition
        .as_object_mut()
        .map(|key| key.remove("auth_code"));
    let definition = file(&world, "key.json", &definition.to_string());
    let words = format!("create --file {definition}{}", output(&world, "second"));
    let from_file = run(&world, &words);
    assert_eq!(from_file.code(), Some(0), "{}", from_file.stderr_text());
    for (run, name) in [(created, "first"), (from_file, "second")] {
        assert_saved(&world, name);
        assert!(!run.stderr_text().contains(CODE));
    }
    world.done();
}

#[test]
fn a_deployment_profile_that_is_not_the_only_one_creates_nothing() {
    let world = world(8);
    let there = [
        ("gold", CODE),
        ("gold", OTHER_CODE),
        ("tin", ""),
        ("lead", "****"),
    ];
    profiles(&world, 8, &there);
    for (name, why) in [
        ("gold", "2 deployment profiles have that name"),
        (
            "copper",
            "there is no deployment profile with that name; a name finds only those that \
             `deployment-profiles list` shows without `--unactivated`",
        ),
        ("tin", "did not send its `auth_code`"),
        ("lead", "did not send its `auth_code`"),
    ] {
        for more in [" --dry-run", &output(&world, "key")] {
            let words = format!("{CREATE} --deployment-profile {name}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(why), "{error}");
            assert!(error.contains("`--deployment-profile`"), "{error}");
            assert!(
                !error.contains(CODE) && !error.contains(OTHER_CODE),
                "{error}"
            );
        }
        assert!(!path(&world, "key").exists());
    }
    world.done();
}

#[test]
fn what_cannot_be_a_new_key_is_refused_before_anything_is_sent() {
    let world = world(0);
    let code = file(&world, "code", CODE);
    let base = "create --name front --customer-app kiosk --rotation-unit weeks --dry-run";
    let long = format!("--rotation-interval 2147483648 --auth-code-file {code}");
    for (more, code, why) in [
        ("--rotation-interval 6", 2, "--deployment-profile"),
        (
            "--rotation-interval 0 --deployment-profile gold",
            1,
            "`rotation_time_interval`",
        ),
        (&*long, 1, "`rotation_time_interval`"),
        (
            "--rotation-interval 6 --deployment-profile gold --auth-code-stdin",
            2,
            "--auth-code-stdin",
        ),
    ] {
        let error = failure(&run_with(&world, &format!("{base} {more}"), CODE), code);
        assert!(error.contains(why), "{error}");
        assert!(!error.contains(CODE), "{error}");
    }
    let mut definition = body("");
    definition["dp_name"] = "gold".into();
    let definition = file(&world, "key.json", &definition.to_string());
    let words = format!("create --dry-run --file {definition}");
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("exactly one of"), "{error}");
    world.done();
}

#[test]
fn a_regenerated_key_goes_to_its_file_and_keeps_its_rotation_unless_told() {
    let world = world(6);
    listed(&world, 4, &[key("k-1", "front"), key("k-2", "back")]);
    let rotations = [
        ("", 6, "weeks"),
        (" --rotation-interval 45 --rotation-unit days", 45, "days"),
    ];
    for ((rotation, interval, unit), (more, who)) in rotations.into_iter().zip(both(&world)) {
        let words = format!("regenerate back --output json{rotation}{more}");
        let dry = run(&world, &format!("{words} --dry-run"));
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        let text = dry.stderr_text();
        let would = format!(
            "would regenerate the API key back (ID k-2), whose value stops working at once, with a rotation \
             of {interval} {unit}, in the default workspace, in the name of {who};"
        );
        assert!(text.contains(&would), "{text}");
        world.expect(
            regenerate("k-2", interval, unit, &who),
            200,
            made("k-2", "back"),
        );
        let words = format!("{words} --force{}", output(&world, unit));
        let new = run(&world, &words);
        assert_eq!(data(&new)["api_key"], "[redacted]");
        assert_saved(&world, unit);
        // The auth code is the one that the key had.
        let status = new.stderr_text();
        assert!(!status.contains("made `auth_code`"), "{status}");
        assert!(!status.contains(MADE), "{status}");
    }
    world.done();
}

#[test]
fn a_key_is_not_regenerated_without_a_yes_or_a_rotation() {
    let world = world(4);
    let mut bare = key("k-2", "bare");
    bare["rotation_time_unit"] = "".into();
    let mut odd = key("k-3", "odd");
    odd["rotation_time_interval"] = 1.5.into();
    listed(&world, 4, &[key("k-1", "front"), bare, odd]);
    let secret = output(&world, "key");
    let error = failure(&run(&world, &format!("regenerate front{secret}")), 1);
    assert!(error.contains("--force"), "{error}");
    for more in [
        "bare --dry-run",
        &format!("bare --force{secret}"),
        "odd --dry-run",
    ] {
        let error = failure(&run(&world, &format!("regenerate {more}")), 1);
        assert!(
            error.contains("no rotation that can be sent back"),
            "{error}"
        );
        assert!(error.contains("`--rotation-interval`"), "{error}");
    }
    assert!(!path(&world, "key").exists());
    // One without the other would mean something else, such as 45 weeks.
    for flags in [
        "--rotation-interval 45",
        "--rotation-unit days",
        "--rotation-interval 0 --rotation-unit days",
        "--rotation-interval 2147483648 --rotation-unit days",
    ] {
        failure(
            &run(&world, &format!("regenerate front {flags} --dry-run")),
            2,
        );
    }
    let error = failure(&run(&world, "regenerate front --force"), 2);
    assert!(error.contains("--secret-output"), "{error}");
    world.done();
}

#[test]
fn a_deletion_takes_the_name_of_the_key_and_says_what_goes_with_it() {
    let world = world(6);
    listed(&world, 8, &[key("k-1", "front"), key("k-2", "back")]);
    for (more, who) in both(&world) {
        let dry = run(&world, &format!("delete k-1 --dry-run{more}"));
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        let text = dry.stderr_text();
        let would = format!(
            "would delete the API key front (ID k-1), and with it its customer app kiosk, \
             in the default workspace, in the name of {who};"
        );
        assert!(text.contains(&would), "{text}");
        world.expect(delete("front", &who), 200, json!({"message": "gone"}));
        let gone = run(&world, &format!("delete k-1 --force{more}"));
        assert_eq!(gone.code(), Some(0), "{}", gone.stderr_text());
    }
    world.done();
}

#[test]
fn a_key_that_shares_its_name_is_not_deleted() {
    let world = world(3);
    listed(&world, 4, &[key("k-1", "front"), key("k-2", "front")]);
    let error = failure(&run(&world, "delete k-1 --force"), 1);
    assert!(error.contains("2 API keys have that name"), "{error}");
    for words in ["delete front --force", "regenerate front --dry-run"] {
        let error = failure(&run(&world, words), 1);
        assert!(error.contains("2 items match"), "{error}");
        assert!(error.contains("k-1") && error.contains("k-2"), "{error}");
    }
    world.done();
}

/// Neither the old key nor the new one can then be used.
#[test]
fn a_lost_key_is_reported_with_the_state_that_it_leaves() {
    let world = world(9);
    let code = file(&world, "code", CODE);
    let create = format!("{CREATE} --auth-code-file {code}{}", output(&world, "key"));
    let again = format!("regenerate front --force{}", output(&world, "key"));
    let who = world.tenant.client_id.clone();
    listed(&world, 3, &[key("k-1", "front")]);
    let new = "the API key is there without it; in the same workspace, `regenerate` gives it another value, and \
               `delete` removes it";
    let old = "the old value of the key has stopped working; run `regenerate` again in the same workspace";
    // Without the value of the key.
    let short = key("k-1", "front");
    for (words, request, state) in [
        (&create, post(body(&who)), new),
        (&again, regenerate("k-1", 6, "weeks", &who), old),
    ] {
        for (status, answer, is_full, why) in [
            (
                500,
                json!({}),
                false,
                "may already have acted on it in the default workspace, and then the secret that it made is lost and",
            ),
            (200, short.clone(), false, "did not send `api_key`;"),
            (
                200,
                made("k-1", "front"),
                true,
                "cannot write the file that `--secret-output` names",
            ),
        ] {
            world.expect(request.clone(), status, answer);
            let run = match is_full {
                true => run_with_a_full_disk(&world, words),
                false => run(&world, words),
            };
            let error = failure(&run, 1);
            for text in [why, "lost", state] {
                assert!(error.contains(text), "{text}: {error}");
            }
            assert!(!error.contains(MADE) && !error.contains(CODE), "{error}");
            assert!(!path(&world, "key").exists());
        }
    }
    world.done();
}

/// The old key goes on working if there is no place for the new one.
#[test]
fn a_file_that_cannot_be_made_costs_no_key() {
    let world = world(1);
    listed(&world, 1, &[key("k-1", "front")]);
    let code = file(&world, "code", CODE);
    for words in [
        format!("{CREATE} --auth-code-file {code}"),
        "regenerate front --force".into(),
    ] {
        let error = failure(&run(&world, &format!("{words} --secret-output {code}")), 1);
        assert!(error.contains("exists already"), "{error}");
        assert!(!error.contains("lost"), "{error}");
    }
    assert_eq!(fs::read_to_string(code).ok().as_deref(), Some(CODE));
    world.done();
}

#[test]
fn neither_secret_is_ever_shown() {
    let world = world(11);
    let who = world.tenant.client_id.clone();
    let code = file(&world, "code", CODE);
    listed(&world, 6, &[made("k-1", "front")]);
    profiles(&world, 1, &[("gold", CODE)]);
    let refused = || json!({"error": {"message": format!("{CODE} and {MADE} are not valid")}});
    let create = format!("{CREATE} --auth-code-file {code} --debug");
    let again = "regenerate front --force --debug";
    let mut runs = vec![
        run(&world, "list --output json --debug"),
        run(&world, "list --output table --debug"),
        run(&world, "get front --output pretty --debug"),
        // Whether it finds something would tell whether the guess was right.
        run(&world, &format!("list --search {CODE} --debug")),
        run(
            &world,
            &format!("{CREATE} --deployment-profile gold --dry-run --debug"),
        ),
    ];
    assert_eq!(runs[3].stdout_text(), "");
    world.expect(post(body(&who)), 200, made("k-1", "front"));
    runs.push(run(&world, &format!("{create}{}", output(&world, "a"))));
    world.expect(
        regenerate("k-1", 6, "weeks", &who),
        200,
        made("k-1", "front"),
    );
    runs.push(run(&world, &format!("{again}{}", output(&world, "b"))));
    world.expect(post(body(&who)), 400, refused());
    runs.push(run(&world, &format!("{create}{}", output(&world, "c"))));
    world.expect(regenerate("k-1", 6, "weeks", &who), 400, refused());
    runs.push(run(&world, &format!("{again}{}", output(&world, "d"))));
    let codes: Vec<_> = runs.iter().map(Run::code).collect();
    assert_eq!(codes, [0, 0, 0, 0, 0, 0, 0, 1, 1].map(Some));
    let traced = runs.len();
    // There is no flag that takes one, and the error does not repeat it.
    for words in [
        format!("{CREATE} --auth-code {CODE}"),
        format!("{CREATE} --api-key {MADE}"),
        format!("create {MADE}"),
        format!("regenerate front {CODE}"),
    ] {
        runs.push(run(&world, &words));
        assert_eq!(runs.last().and_then(Run::code), Some(2));
    }
    let is_clean = |text: &str| !text.contains(CODE) && !text.contains(MADE);
    for run in &runs {
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(is_clean(&text), "{text}");
        }
    }
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    let traces: Vec<_> = fs::read_dir(traces).unwrap().collect();
    assert_eq!(traces.len(), traced);
    for trace in traces {
        let trace = fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(trace.contains("/aisec/") && is_clean(&trace), "{trace}");
    }
    world.done();
}

#[test]
fn what_no_call_can_do_is_no_command() {
    let world = world(0);
    let help = run(&world, "--help");
    assert!(help.stdout_text().contains("regenerate"));
    for verb in ["update", "replace", "export", "import"] {
        let error = failure(&run(&world, verb), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}

/// A real service refused such a key without a reason.
#[test]
fn help_says_what_the_service_may_refuse() {
    let world = world(0);
    let help = run(&world, "create --help").stdout_text().into_owned();
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in ["without `--cloud-provider`", "has a key already"] {
        assert!(help.contains(part), "{part}: {help}");
    }
    world.done();
}
