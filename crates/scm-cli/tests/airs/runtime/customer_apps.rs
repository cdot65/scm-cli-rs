//! `scm airs runtime customer-apps`. Nothing creates one, so there is no `export` and no `import` either.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, data, done, failure};

const APP: &str = "/aisec/v1/mgmt/customerapp";
/// Nothing in their names or forms says that they are secrets.
const CODES: [&str; 2] = ["K4410927", "K8203316"];

/// An app that two API keys use, with a field that neither `scm` nor the SDK knows.
fn app(id: &str, name: &str) -> Value {
    let key = |name: &str, code: &str| json!({"api_key_name": name, "dp_name": "gold", "auth_code": code});
    json!({
        "customer_appId": id, "app_name": name, "tsg_id": "1234567890", "model_name": "heron-2",
        "cloud_provider": "harbour", "environment": "pilot", "ai_agent_framework": "loom",
        "created_by": "ravi@example.com", "updated_by": "ravi@example.com", "region_hint": {"near": ["sea"]},
        "api_keys_dp_info": [key("first", CODES[0]), key("second", CODES[1])],
    })
}

/// What a PUT of `app` has: all of it but the keys.
fn body(app: &Value, who: &str) -> Value {
    let mut body = app.clone();
    body.as_object_mut()
        .map(|app| app.remove("api_keys_dp_info"));
    body["updated_by"] = who.into();
    body
}

fn hidden(mut app: Value) -> Value {
    for key in app["api_keys_dp_info"].as_array_mut().into_iter().flatten() {
        key["auth_code"] = "[redacted]".into();
    }
    app
}

fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// A request for the page that starts at `offset`.
fn page(world: &World, offset: &str) -> Expect {
    Expect::get(format!("{APP}/tsg/{}", world.tenant.tsg_id))
        .query("offset", offset)
        .query("limit", "100")
        .header("x-workspace-id", "workspace_default")
}

/// The service lists these on one page, as often as it is asked.
fn listed(world: &World, times: usize, apps: &[Value]) {
    let answer = json!({"customer_apps": apps, "next_offset": 0});
    world.expect(page(world, "0").times(times), 200, answer);
}

fn put(id: &str, body: Value) -> Expect {
    Expect::put(APP)
        .query("customer_app_id", id)
        .header("x-workspace-id", "workspace_default")
        .json(body)
}

fn delete(name: &str, who: &str) -> Expect {
    Expect::delete(APP)
        .query("app_name", name)
        .query("updated_by", who)
        .header("x-workspace-id", "workspace_default")
}

/// Runs `scm airs runtime customer-apps <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let words = format!("airs runtime customer-apps {words}");
    let args: Vec<&str> = words.split(' ').collect();
    done(world.runner(&args).run())
}

/// The flags for who makes the change, and what the service then gets.
fn both(world: &World) -> [(&'static str, String); 2] {
    [
        ("", world.tenant.client_id.clone()),
        (" --updated-by mara@example.com", "mara@example.com".into()),
    ]
}

#[test]
fn they_are_listed_page_by_page_and_found_by_name_and_id() {
    let world = world(4);
    let (kiosk, till) = (app("a-1", "kiosk"), app("a-2", "till"));
    // The service says where the next page starts, which is not after the one item of this one.
    let first = json!({"customer_apps": [kiosk], "next_offset": 100});
    world.expect(page(&world, "0").times(4), 200, first);
    // Without an offset the list ends too.
    let last = json!({"customer_apps": [till]});
    world.expect(page(&world, "100").times(4), 200, last);
    let all = data(&run(&world, "list --all --output json"));
    assert_eq!(all, json!([hidden(kiosk.clone()), hidden(till.clone())]));
    for word in ["till", "a-2"] {
        let one = data(&run(&world, &format!("get {word} --output json")));
        assert_eq!(one, hidden(till.clone()));
    }
    let table = run(&world, "list --all --output table");
    let table = table.stdout_text();
    for text in ["kiosk", "a-1", "harbour", "pilot"] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn an_answer_without_a_list_or_with_a_strange_offset_is_an_error() {
    let row = app("a-1", "kiosk");
    for answer in [
        json!({}),
        json!({"next_offset": 0}),
        json!({"customer_apps": null}),
        json!({"customer_apps": [row], "next_offset": -1}),
        json!({"customer_apps": [row], "next_offset": 1.5}),
    ] {
        let world = world(1);
        world.expect(page(&world, "0"), 200, answer);
        let error = failure(&run(&world, "list --all"), 1);
        assert!(error.contains("does not understand"), "{error}");
        world.done();
    }
}

/// Nobody knows whether the PUT clears what is left out.
#[test]
fn an_update_sends_the_whole_app_by_its_id_and_says_who_makes_it() {
    let world = world(4);
    let kiosk = app("a-1", "kiosk");
    listed(&world, 4, &[kiosk.clone(), app("a-2", "till")]);
    for (flag, who) in both(&world) {
        let mut sent = body(&kiosk, &who);
        sent["environment"] = "live".into();
        let words = format!("update kiosk --environment live --output json{flag}");
        let dry = data(&run(&world, &format!("{words} --dry-run")));
        assert_eq!(body(&dry, &who), sent);
        assert_eq!(dry["updated_by"], *who);
        world.expect(put("a-1", sent.clone()), 200, sent.clone());
        assert_eq!(data(&run(&world, &words)), sent);
    }
    world.done();
}

/// The SDK's type for the PUT takes no null in these two, but its type for the list lets it through.
#[test]
fn an_app_with_a_null_that_the_put_does_not_take_can_be_updated() {
    let world = world(2);
    let mut kiosk = app("a-1", "kiosk");
    for field in ["created_by", "status", "note"] {
        kiosk[field] = Value::Null;
    }
    listed(&world, 2, &[kiosk.clone()]);
    let mut sent = body(&kiosk, &world.tenant.client_id);
    sent["environment"] = "live".into();
    // A null in a field that nobody knows is sent as it is.
    if let Some(sent) = sent.as_object_mut() {
        sent.remove("created_by");
        sent.remove("status");
    }
    let words = "update kiosk --environment live --output json";
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(data(&dry)["environment"], "live");
    world.expect(put("a-1", sent.clone()), 200, sent.clone());
    assert_eq!(data(&run(&world, words)), sent);
    world.done();
}

#[test]
fn an_app_gets_another_name_by_its_id() {
    let world = world(1);
    // The service has two of this name, but the PUT takes the ID.
    listed(&world, 1, &[app("a-1", "kiosk"), app("a-2", "kiosk")]);
    let mut sent = body(&app("a-2", "kiosk"), &world.tenant.client_id);
    sent["app_name"] = "till".into();
    world.expect(put("a-2", sent.clone()), 200, sent.clone());
    let words = "update a-2 --name till --output json";
    assert_eq!(data(&run(&world, words)), sent);
    world.done();
}

/// To name somebody is no change by itself.
#[test]
fn nothing_is_sent_if_nothing_changes() {
    let world = world(1);
    listed(&world, 1, &[app("a-1", "kiosk")]);
    let who = "--updated-by mara@example.com";
    let same = run(&world, &format!("update kiosk --environment pilot {who}"));
    assert_eq!(same.code(), Some(0), "{}", same.stderr_text());
    assert!(same.stderr_text().contains("nothing changed"));
    failure(&run(&world, &format!("update kiosk {who}")), 2);
    world.done();
}

/// The service may show a mask in place of a secret, which would then become the secret.
#[test]
fn a_mask_in_an_unknown_field_is_never_sent_back() {
    let world = world(2);
    let mut kiosk = app("a-1", "kiosk");
    kiosk["hook"] = json!({"signing_secret": "********"});
    listed(&world, 2, &[kiosk]);
    for more in ["", " --dry-run"] {
        let words = format!("update kiosk --environment live{more}");
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains("would lose `hook.signing_secret`"),
            "{error}"
        );
        assert!(!error.contains("`import`"), "{error}");
    }
    world.done();
}

#[test]
fn a_deletion_takes_the_name_of_the_app_and_says_who_makes_it() {
    let world = world(6);
    let apps = [app("a-1", "kiosk 7"), app("a-2", "till")];
    // It is found by its ID, and then nobody else may have its name.
    listed(&world, 8, &apps);
    for (flag, who) in both(&world) {
        let dry = run(&world, &format!("delete a-1 --dry-run{flag}"));
        assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
        let text = dry.stderr_text();
        let would = format!(
            "would delete the customer app kiosk 7 (ID a-1), which 2 API keys use, and nobody knows what \
             happens to those, in the default workspace, in the name of {who};"
        );
        assert!(text.contains(&would), "{text}");
        world.expect(delete("kiosk 7", &who), 200, json!({"message": "gone"}));
        let gone = run(&world, &format!("delete a-1 --force{flag}"));
        assert_eq!(gone.code(), Some(0), "{}", gone.stderr_text());
        assert_eq!(gone.stdout_text(), "");
        let text = gone.stderr_text();
        assert!(text.contains("deleted the customer app kiosk 7"), "{text}");
    }
    world.done();
}

#[test]
fn an_app_that_shares_its_name_is_not_deleted() {
    let world = world(2);
    let apps = [app("a-1", "kiosk"), app("a-2", "kiosk")];
    listed(&world, 3, &apps);
    let error = failure(&run(&world, "delete a-1 --force"), 1);
    assert!(error.contains("2 customer apps have that name"), "{error}");
    let error = failure(&run(&world, "delete kiosk --force"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

/// They also stand in other fields here, where only knowing them can hide them. That a PUT does not have
/// them is in the tests above, which name its whole body.
#[test]
fn an_auth_code_is_never_shown() {
    let world = world(10);
    let mut kiosk = app("a-1", "kiosk");
    kiosk["model_name"] = format!("heron-{}", CODES[0]).into();
    listed(&world, 9, &[kiosk.clone()]);
    let mut sent = body(&kiosk, &world.tenant.client_id);
    sent["model_name"] = "egret".into();
    let mut answer = sent.clone();
    answer["api_keys_dp_info"] = kiosk["api_keys_dp_info"].clone();
    world.expect(put("a-1", sent.clone()), 200, answer);
    let refused = json!({"error": {"message": format!("{} is not valid", CODES[1])}});
    let mut runs = vec![
        run(&world, "list --output json --debug"),
        run(&world, "list --output table --debug"),
        run(&world, "get kiosk --output pretty --debug"),
        // Whether it finds something would tell whether the guess was right.
        run(&world, &format!("list --search {} --debug", CODES[0])),
        run(&world, "update kiosk --model-name egret --dry-run --debug"),
        run(&world, "update kiosk --model-name egret --debug"),
        run(&world, "delete kiosk --dry-run --debug"),
    ];
    assert_eq!(runs[3].stdout_text(), "");
    assert!(runs[2].stdout_text().contains("first"));
    world.expect(put("a-1", sent), 400, refused.clone());
    runs.push(run(&world, "update kiosk --model-name egret --debug"));
    let who = world.tenant.client_id.clone();
    world.expect(delete("kiosk", &who), 400, refused);
    runs.push(run(&world, "delete kiosk --force --debug"));
    let codes: Vec<_> = runs.iter().map(Run::code).collect();
    assert_eq!(codes, [0, 0, 0, 0, 0, 0, 0, 1, 1].map(Some));
    let free_of_codes = |text: &str| !CODES.iter().any(|code| text.contains(code));
    for run in &runs {
        for text in [run.stdout_text(), run.stderr_text()] {
            assert!(free_of_codes(&text), "{text}");
        }
    }
    let traces = world.sandbox.home().join(".local/state/scm-cli/traces");
    let traces: Vec<_> = fs::read_dir(traces).unwrap().collect();
    assert_eq!(traces.len(), runs.len());
    for trace in traces {
        let trace = fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(trace.contains(APP) && free_of_codes(&trace), "{trace}");
    }
    world.done();
}

#[test]
fn what_no_call_can_do_is_no_command() {
    let world = world(0);
    for verb in ["create", "replace", "export", "import"] {
        let error = failure(&run(&world, verb), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
