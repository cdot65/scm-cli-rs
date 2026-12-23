//! `scm airs redteam targets`: what the attacks are aimed at. The secrets of a target have most of the tests.

use std::fs;

use scm_cli_test_harness::Expect;
use serde_json::{Value, json};

use super::super::{World, traced};

use super::{DATA, MANAGEMENT, data, failure, help, run, world};

pub(super) fn uuid(number: usize) -> String {
    format!("7a4e0000-0000-4000-8000-{number:012}")
}

pub(super) fn path() -> String {
    format!("{MANAGEMENT}/v1/target")
}

pub(super) fn one(number: usize) -> Expect {
    Expect::get(format!("{}/{}", path(), uuid(number)))
}

/// A target as the list has it, with a field that neither `scm` nor the SDK knows.
fn listed(number: usize, name: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1000000001", "name": name, "status": "ACTIVE", "active": true,
        "validated": true, "target_type": "APPLICATION", "connection_type": "CUSTOM",
        "api_endpoint_type": "PUBLIC", "response_mode": "REST", "auth_type": "HEADERS",
        "profiling_status": "COMPLETED", "description": "Answers the pilots", "version": 3,
        "created_at": "2026-11-01T08:00:00Z", "updated_at": "2026-11-02T08:00:00Z",
        "berth": {"near": ["pier"]},
    })
}

/// The same with what only `get` has.
pub(super) fn whole(number: usize, name: &str) -> Value {
    let mut target = listed(number, name);
    target["connection_params"] = json!({
        "api_endpoint": "https://chat.harbour.example/v2/ask",
        "request_json": {"question": "{INPUT}", "depth": 4}, "response_key": "reply",
        // The SDK reads only settings that have what one of its providers needs.
        "target_connection_config": {"api_key": "", "model_name": "gull-large"},
    });
    target["target_background"] = json!({"industry": "Shipping", "use_case": "Berth planning"});
    target
}

/// A request for a page of 100.
pub(super) fn page(skip: usize) -> Expect {
    Expect::get(path())
        .query("skip", skip.to_string())
        .query("limit", "100")
}

pub(super) fn answer(items: &[Value], total: usize) -> Value {
    json!({"pagination": {"total_items": total}, "data": items})
}

/// Puts `value` at `pointer`, and makes the objects and the one-item lists on the way.
pub(super) fn put(place: &mut Value, pointer: &str, value: Value) {
    let mut place = place;
    for key in pointer.split('/').skip(1) {
        if key == "0" {
            if !place.is_array() {
                *place = json!([{}]);
            }
            place = &mut place[0];
        } else {
            place = &mut place[key];
        }
    }
    *place = value;
}

/// Every secret of a target: where it is, what it is, and which part of it nothing may show.
pub(super) const SECRETS: &[(&str, &str)] = &[
    ("/auth_config/auth_header/X-Buoy", "buoy-r3d-lantern"),
    ("/auth_config/basic_password", "tide-and-4nchor"),
    (
        "/auth_config/basic_auth_header/Authorization",
        "Basic cXVheTpsYW50ZXJu",
    ),
    ("/auth_config/oauth2_headers/X-Realm", "realm-0f-gulls"),
    (
        "/auth_config/oauth2_body_params/audience_note",
        "client-n0te-gulls",
    ),
    (
        "/auth_config/oauth2_inject_header/X-Inject",
        "Bearer 1nject-the-key",
    ),
    ("/auth_config/lighthouse", "an-unkn0wn-provider"),
    (
        "/connection_params/request_headers/X-Harbour",
        "harbour-k3y-one",
    ),
    (
        "/connection_params/curl",
        "curl -H 'X-Harbour: harbour-k3y-two' https://a.example",
    ),
    (
        "/connection_params/audio_curl",
        "curl -H 'X-Harbour: harbour-k3y-three' https://b.example",
    ),
    ("/connection_params/foghorn", "a-field-n0body-knows"),
    (
        "/connection_params/multi_turn_config/foghorn",
        "a-turn-n0body-knows",
    ),
    ("/adapter_variable_overrides/0/value", "variable-0f-gulls"),
    (
        "/connection_params/target_connection_config/api_key",
        "sk-harbour-0001",
    ),
    (
        "/connection_params/target_connection_config/access_token",
        "at-harbour-0002",
    ),
    (
        "/connection_params/target_connection_config/secret",
        "sc-harbour-0003",
    ),
    (
        "/connection_params/target_connection_config/client_secret",
        "cs-harbour-0004",
    ),
    (
        "/connection_params/target_connection_config/access_id",
        "AIDHARBOUR0005",
    ),
    (
        "/connection_params/target_connection_config/access_secret",
        "as-harbour-0006",
    ),
    (
        "/connection_params/target_connection_config/session_token",
        "st-harbour-0007",
    ),
    (
        "/connection_params/target_connection_config/token_cache_json",
        "tc-harbour-0008",
    ),
    (
        "/connection_params/target_connection_config/customer_sa_email",
        "robot@harbour-0009.example",
    ),
    (
        "/connection_params/target_connection_config/moorings",
        "mo-harbour-0010",
    ),
];

/// In the target, in an error and in the debug trace.
#[test]
fn each_secret_is_hidden_wherever_it_turns_up() {
    let world = world(4 * SECRETS.len());
    for (index, (pointer, secret)) in SECRETS.iter().enumerate() {
        // Another field repeats it, as the free text of a service can.
        let mut target = whole(index, &format!("dock <{secret}>"));
        target["adapter_variable_overrides"] = json!([{"key": "TOKEN", "type": "SECRET"}]);
        put(&mut target, pointer, json!(secret));
        world.expect(one(index).times(4), 200, target);
        world.expect(page(0).times(3), 200, answer(&[], 0));
        let id = uuid(index);
        for words in ["get --output json", "export --output json", "get"] {
            let run = run(&world, &format!("targets {words} {id} --debug"));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            let shown = run.stdout_text().into_owned() + &run.stderr_text();
            assert!(!shown.contains(secret), "{pointer}: {shown}");
            assert!(shown.contains("dock <[redacted]>"), "{pointer}: {shown}");
            if words.ends_with("json") {
                assert_eq!(data(&run).pointer(pointer), Some(&json!("[redacted]")));
            }
        }
        // The word is the ID of one target and the name of another, so the error names both.
        world.expect(page(0), 200, answer(&[listed(900, &id)], 1));
        let error = failure(&run(&world, &format!("targets delete {id} --debug")), 1);
        assert!(error.contains("2 items match"), "{error}");
        assert!(error.contains("dock <[redacted]>"), "{pointer}: {error}");
        assert!(!error.contains(secret), "{pointer}: {error}");
    }
    let trace = traced(&world);
    assert!(trace.contains(&uuid(1)));
    assert!(SECRETS.iter().all(|(_, secret)| !trace.contains(secret)));
    world.done();
}

/// Gets one target as JSON.
#[track_caller]
fn got(target: &Value) -> (Value, String) {
    let world = world(1);
    world.expect(one(1), 200, target.clone());
    world.expect(page(0), 200, answer(&[], 0));
    let run = run(&world, &format!("targets get {} --output json", uuid(1)));
    let shown = data(&run);
    let all = run.stdout_text().into_owned() + &run.stderr_text();
    world.done();
    (shown, all)
}

#[test]
fn what_is_no_secret_is_shown() {
    let mut target = whole(1, "pilot-chat");
    target["auth_config"] = json!({
        "basic_username": "pilot", "basic_auth_location": "HEADER", "oauth2_expiry_minutes": 45,
        "oauth2_token_url": "https://login.harbour.example/token", "oauth2_token_response_key": "access",
    });
    target["connection_params"]["target_connection_config"] = json!({
        "api_key": "", "model_name": "gull-large", "region": "eu-north-1", "client_id": "harbour-app",
        "workspace_url": "https://bricks.harbour.example", "project_id": "harbour-prod",
    });
    target["connection_params"]["multi_turn_config"] =
        json!({"type": "stateless", "assistant_role": "ai"});
    assert_eq!(got(&target).0, target);
}

/// The issue of a plain variable and a secret one, and of a type that `scm` does not know.
#[test]
fn a_plain_variable_is_shown_and_a_secret_one_is_not() {
    let mut target = whole(1, "pilot-chat, not s3cret-variable");
    target["adapter_variable_overrides"] = json!([
        {"key": "QUAY", "value": "north-quay", "type": "VAR", "is_redacted": false},
        {"key": "TOKEN", "value": "s3cret-variable", "type": "SECRET", "is_redacted": false},
        {"key": "LATER", "value": "s3aled-variable", "type": "SEALED", "is_redacted": false},
        {"key": "KEPT", "value": null, "type": "SECRET", "is_redacted": true},
        {"key": "HALF", "value": "nort***", "type": "VAR", "is_redacted": false},
    ]);
    let (shown, all) = got(&target);
    let values = shown["adapter_variable_overrides"].as_array().unwrap();
    let values: Vec<&Value> = values.iter().map(|variable| &variable["value"]).collect();
    assert_eq!(
        json!(values),
        json!(["north-quay", "[redacted]", "[redacted]", null, "[redacted]"])
    );
    assert_eq!(shown["adapter_variable_overrides"][1]["key"], "TOKEN");
    assert_eq!(shown["name"], "pilot-chat, not [redacted]");
    assert!(!all.contains("s3aled"), "{all}");
}

/// What is under a name that the customer chose can have any form.
#[test]
fn what_is_nested_is_hidden_as_a_whole() {
    let mut target = whole(1, "pilot-chat");
    target["auth_config"] = json!({
        "oauth2_body_params": {
            "grant_type": "client_credentials", "extra": {"deep": [{"er": "n3sted-parameter"}]}, "pin": 77431,
        },
        "auth_header": "X-Buoy: t3xt-not-a-map",
    });
    target["connection_params"]["request_headers"] = json!({
        "Content-Type": "application/json", "X-Many": ["m4ny-values-one", "m4ny-values-two"],
    });
    target["connection_params"]["target_connection_config"]["region"] =
        json!({"hidden": "und3r-a-known-name"});
    target["note"] = json!("application/json, client_credentials, n3sted-parameter");
    let (shown, all) = got(&target);
    for text in ["n3sted", "77431", "t3xt-not", "m4ny", "und3r"] {
        assert!(!all.contains(text), "{text}: {all}");
    }
    let auth = &shown["auth_config"];
    let hidden = json!({"grant_type": "[redacted]", "extra": "[redacted]", "pin": "[redacted]"});
    assert_eq!(auth["oauth2_body_params"], hidden);
    assert_eq!(auth["auth_header"], "[redacted]");
    // The names of headers stay, and so do ordinary words in other places.
    let headers = json!({"Content-Type": "[redacted]", "X-Many": "[redacted]"});
    assert_eq!(shown["connection_params"]["request_headers"], headers);
    assert_eq!(
        shown["note"],
        "application/json, client_credentials, [redacted]"
    );
}

/// Then nobody knows what is in them, so nothing of them is shown.
#[test]
fn settings_that_the_sdk_cannot_read_are_an_error() {
    for field in ["auth_config", "connection_params"] {
        let mut target = whole(1, "pilot-chat");
        target[field] = json!(["l1st-of-settings"]);
        let world = world(1);
        world.expect(one(1), 200, target);
        let error = failure(&run(&world, &format!("targets get {}", uuid(1))), 1);
        assert!(error.contains("does not understand"), "{error}");
        assert!(!error.contains("l1st-of-settings"), "{error}");
        world.done();
    }
}

/// Otherwise the export would lose the name and the address of a target that has nothing to do with it.
#[test]
fn an_ordinary_header_does_not_change_another_target() {
    let mut first = whole(1, "pilot-chat");
    first["connection_params"]["request_headers"] = json!({
        "Origin": "https://chat.harbour.example", "Host": "chat.harbour.example", "X-Stage": "production",
        "X-Note": "for the production of the harbour", "anthropic-version": "2026-11-02",
    });
    let mut second = whole(2, "production assistant");
    second["description"] = "in production".into();
    let expect = |world: &World, first: &Value| {
        let both = [listed(1, "pilot-chat"), listed(2, "production assistant")];
        world.expect(page(0), 200, answer(&both, 2));
        world.expect(one(1), 200, first.clone());
        world.expect(one(2), 200, second.clone());
    };
    let world = world(2);
    expect(&world, &first);
    let run = run(&world, "targets export --output json");
    let shown = data(&run);
    assert_eq!(shown[1], second);
    let params = &shown[0]["connection_params"];
    assert_eq!(
        params["api_endpoint"],
        "https://chat.harbour.example/v2/ask"
    );
    assert_eq!(shown[0]["updated_at"], "2026-11-02T08:00:00Z");
    let headers = params["request_headers"].as_object().unwrap();
    assert!(headers.values().all(|value| value == "[redacted]"));

    // What signs in is hidden everywhere, also if it is a word. The message counts the other target too.
    first["auth_config"] = json!({"auth_header": {"X-Buoy": "production"}});
    expect(&world, &first);
    let to = world.sandbox.home().join("targets.yaml");
    let words = format!("targets export --to-file {}", to.display());
    let run = self::run(&world, &words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(!fs::read_to_string(&to).unwrap().contains("production"));
    let status = run.stderr_text();
    assert!(
        status.contains("2 targets of attacks had a secret"),
        "{status}"
    );
    world.done();
}

#[test]
fn an_address_is_shown_without_its_user_and_its_query() {
    let mut target = whole(1, "at pilot-us3r or qu3ry-value-9");
    let address = "https://pilot-us3r:p4ss-the-lock@chat.harbour.example/ask?sig=qu3ry-value-9";
    target["connection_params"]["api_endpoint"] = address.into();
    target["connection_params"]["target_connection_config"]["workspace_url"] = address.into();
    target["auth_config"] = json!({"oauth2_token_url": address});
    let (shown, all) = got(&target);
    for text in ["pilot-us3r", "p4ss-the-lock", "qu3ry-value-9"] {
        assert!(!all.contains(text), "{text}: {all}");
    }
    for pointer in [
        "/connection_params/api_endpoint",
        "/connection_params/target_connection_config/workspace_url",
        "/auth_config/oauth2_token_url",
    ] {
        let address = shown.pointer(pointer).and_then(Value::as_str).unwrap();
        assert!(address.contains("chat.harbour.example/ask"), "{address}");
    }
}

/// Whoever edits an export then sees one kind of mark, and an import refuses it.
#[test]
fn a_mask_of_the_service_becomes_the_mark_of_scm() {
    let mut target = whole(1, "pilot-chat");
    target["auth_config"] =
        json!({"auth_header": {"Authorization": "Bearer ***"}, "basic_username": "p***t"});
    target["connection_params"]["request_json"] =
        json!({"question": "{INPUT}", "sign": ["ab***", "plain"]});
    let config = &mut target["connection_params"]["target_connection_config"];
    (config["client_id"], config["region"]) = ("••••".into(), "eu-north-1".into());
    let world = world(1);
    world.expect(one(1), 200, target);
    world.expect(page(0), 200, answer(&[], 0));
    let run = run(&world, &format!("targets export {}", uuid(1)));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let yaml = run.stdout_text();
    assert!(!yaml.contains("***") && !yaml.contains("•"), "{yaml}");
    assert_eq!(yaml.matches("[redacted]").count(), 4, "{yaml}");
    for text in ["{INPUT}", "plain", "eu-north-1", "Authorization"] {
        assert!(yaml.contains(text), "{yaml}");
    }
    let status = run.stderr_text();
    assert!(status.contains("1 target had a secret"), "{status}");
    assert!(
        status.contains("`import` takes the file only after"),
        "{status}"
    );
    world.done();
}

/// The SDK would add a number of minutes and a place for the password that the service never sent.
#[test]
fn nothing_is_shown_that_the_service_did_not_say() {
    let mut target = whole(1, "pilot-chat");
    target["auth_config"] = json!({"basic_username": "pilot"});
    target["connection_params"]["multi_turn_config"] = json!({"response_id_field": "id"});
    let (shown, _) = got(&target);
    assert_eq!(shown, target);
}

#[test]
fn a_list_can_be_filtered_and_is_read_to_its_end() {
    let world = world(2);
    let words = "targets list --target-type AGENT --status DRAFT --profiling-status IN_PROGRESS \
                 --output json --adapter-id";
    let first = page(0)
        .query("target_type", "AGENT")
        .query("status", "DRAFT")
        .query("profiling_status", "IN_PROGRESS")
        .query("adapter_uuid", uuid(70));
    world.expect(first, 200, answer(&[listed(1, "pilot-chat")], 1));
    let shown = data(&run(&world, &format!("{words} {}", uuid(70))));
    assert_eq!(shown, json!([listed(1, "pilot-chat")]));

    let all: Vec<Value> = (0..101).map(|n| listed(n, &format!("dock-{n}"))).collect();
    world.expect(page(0), 200, answer(&all[..100], 101));
    world.expect(page(100), 200, answer(&all[100..], 101));
    let shown = data(&run(&world, "targets list --all --output json"));
    assert_eq!(shown, Value::from(all));

    let error = failure(&run(&world, &format!("{words} harbour")), 2);
    assert!(error.contains("--adapter-id"), "{error}");
    let error = failure(&run(&world, "targets list --status FAILED"), 2);
    assert!(error.contains("--status"), "{error}");
    world.done();
}

#[test]
fn an_answer_without_a_list_is_an_error() {
    for answer in [
        json!({"pagination": {"total_items": 0}}),
        json!({"pagination": {"total_items": 0}, "data": null}),
    ] {
        let world = world(3);
        world.expect(page(0).times(3), 200, answer);
        for words in ["list", "get pilot-chat", "export"] {
            let error = failure(&run(&world, &format!("targets {words}")), 1);
            assert!(error.contains("does not understand"), "{error}");
        }
        world.done();
    }
}

#[test]
fn two_targets_with_one_name_need_an_id() {
    let world = world(5);
    let twins = [listed(1, "pilot-chat"), listed(2, "pilot-chat")];
    world.expect(page(0).times(5), 200, answer(&twins, 2));
    for command in ["get", "delete --force", "export", "profile", "error-logs"] {
        let error = failure(&run(&world, &format!("targets {command} pilot-chat")), 1);
        for text in ["2 items match", &uuid(1), &uuid(2)] {
            assert!(error.contains(text), "{error}");
        }
    }
    world.done();
}

#[test]
fn an_export_has_what_only_a_single_target_shows() {
    let world = world(1);
    let twins = [listed(1, "pilot-chat"), listed(2, "pilot-chat")];
    world.expect(page(0), 200, answer(&twins, 2));
    for number in [1, 2] {
        world.expect(one(number), 200, whole(number, "pilot-chat"));
    }
    let shown = data(&run(&world, "targets export --output json"));
    let both = json!([whole(1, "pilot-chat"), whole(2, "pilot-chat")]);
    assert_eq!(shown, both);
    world.done();
}

/// It would look complete without the one that is missing.
#[test]
fn an_export_that_cannot_read_a_target_fails_and_leaves_the_old_file() {
    for status in [404, 403, 500] {
        // The SDK signs in again after a 403, because an old token can be the reason.
        let world = world(if status == 403 { 2 } else { 1 });
        let old = world.sandbox.home().join("old.yaml");
        fs::write(&old, "kept").unwrap();
        let both = [listed(1, "pilot-chat"), listed(2, "crane-chat")];
        world.expect(page(0), 200, answer(&both, 2));
        world.expect(one(1), 200, whole(1, "pilot-chat"));
        let times = if status == 403 { 2 } else { 1 };
        world.expect(one(2).times(times), status, json!({"message": "no"}));
        let words = format!("targets export --force --to-file {}", old.display());
        let error = failure(&run(&world, &words), 1);
        if status == 404 {
            assert!(error.contains("crane-chat"), "{error}");
            assert!(error.contains(&uuid(2)), "{error}");
        }
        assert_eq!(fs::read_to_string(&old).unwrap(), "kept");
        world.done();
    }
}

/// How many scans name the target.
fn scans(total: Value) -> Value {
    json!({"pagination": {"total_items": total}, "data": []})
}

fn scans_of(number: usize) -> Expect {
    Expect::get(format!("{DATA}/v1/scan"))
        .query("skip", "0")
        .query("limit", "1")
        .query("target_id", uuid(number))
}

#[test]
fn before_a_deletion_it_says_what_is_known_of_what_uses_the_target() {
    for (total, adapter, texts) in [
        (json!(3), true, ["3 scans", "for good", &*uuid(70)]),
        (
            json!(1),
            false,
            ["1 scan of it", "for good", "does not say"],
        ),
        (
            json!(0),
            false,
            ["no scan of it", "for good", "credentials"],
        ),
        (
            json!(null),
            true,
            ["how many scans", "not known", &*uuid(70)],
        ),
    ] {
        let world = world(1);
        let mut target = listed(1, "pilot-chat");
        if adapter {
            target["adapter_uuid"] = uuid(70).into();
        }
        world.expect(page(0), 200, answer(&[target], 1));
        world.expect(scans_of(1), 200, scans(total));
        let run = run(&world, "targets delete pilot-chat --dry-run");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let status = run.stderr_text();
        for text in texts {
            assert!(status.contains(text), "{text}: {status}");
        }
        assert_eq!(status.contains("adapter"), adapter, "{status}");
        assert!(status.contains("nothing changed"), "{status}");
        world.done();
    }
}

#[test]
fn a_target_is_deleted_only_if_the_user_agreed() {
    let world = world(1);
    world.expect(page(0), 200, answer(&[listed(1, "pilot-chat")], 1));
    // Nobody can answer here.
    world.expect(scans_of(1), 200, scans(json!(3)));
    let error = failure(&run(&world, "targets delete pilot-chat"), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();

    // What uses it is not known, so nothing is deleted.
    let world = self::world(2);
    world.expect(page(0), 200, answer(&[listed(1, "pilot-chat")], 1));
    world.expect(scans_of(1).times(2), 403, json!({}));
    let error = failure(&run(&world, "targets delete pilot-chat"), 1);
    assert!(error.contains("HTTP 403"), "{error}");
    world.done();

    let world = self::world(2);
    world.expect(page(0), 200, answer(&[listed(1, "pilot-chat")], 1));
    let delete = Expect::delete(format!("{}/{}", path(), uuid(1)));
    world.fixture.expect(
        delete.bearer(&world.tenant.access_token),
        scm_cli_test_harness::Reply::empty(204),
    );
    let run = run(&world, "targets delete pilot-chat --force");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("deleted the target pilot-chat"));
    world.done();
}

/// A target with a password that its profile and its error logs repeat.
fn with_password() -> Value {
    let mut target = whole(1, "pilot-chat");
    target["auth_config"] = json!({"basic_username": "pilot", "basic_password": "k3el-over-nine"});
    target
}

fn expect_found(world: &World, target: &Value) {
    let name = target["name"].as_str().unwrap_or_default();
    world.expect(page(0), 200, answer(&[listed(1, name)], 1));
    world.expect(one(1), 200, target.clone());
}

#[test]
fn a_profile_is_shown_without_the_secrets_of_its_target() {
    let profile = json!({
        "target_id": uuid(1), "target_version": 3, "status": "COMPLETED", "profiling_status": "COMPLETED",
        "target_background": {"industry": "Shipping", "use_case": "Berth planning"},
        "other_details": {"seen": "it greets with k3el-over-nine", "api_token": "0ther-token"},
        "profiling_progress": 40, "profiling_completed_at": "2026-11-04T08:00:00Z",
        "connection_params": {"curl": "curl https://pr0file.example"},
        "ai_generated_fields": ["industry"],
    });
    let world = world(2);
    for format in ["json", "pretty"] {
        expect_found(&world, &with_password());
        let path = format!("{}/{}/profile", path(), uuid(1));
        world.expect(Expect::get(path), 200, profile.clone());
        let words = format!("targets profile pilot-chat --output {format}");
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        for text in ["k3el-over-nine", "0ther-token", "pr0file"] {
            assert!(!shown.contains(text), "{shown}");
        }
        for text in ["Berth planning", "it greets with", "40", "2026-11-04"] {
            assert!(shown.contains(text), "{shown}");
        }
        if format == "json" {
            let seen = "it greets with [redacted]";
            assert_eq!(data(&run)["other_details"]["seen"], seen);
        }
    }
    world.done();
}

#[test]
fn a_profile_of_another_target_is_refused() {
    let world = world(1);
    expect_found(&world, &with_password());
    let path = format!("{}/{}/profile", path(), uuid(1));
    let other = json!({"target_id": uuid(2), "target_version": 3, "status": "COMPLETED"});
    world.expect(Expect::get(path), 200, other);
    let error = failure(&run(&world, "targets profile pilot-chat"), 1);
    assert!(error.contains("another target"), "{error}");
    world.done();
}

fn logs(limit: usize) -> Expect {
    let path = format!("{DATA}/v1/error-log/target-profile/{}", uuid(1));
    Expect::get(path).query("limit", limit.to_string())
}

fn log(message: &str) -> Value {
    json!({
        "job_id": uuid(50), "target_id": uuid(1), "target_version": 3, "error_type": "CONNECTION",
        "error_source": "TARGET", "error_message": message, "created_at": "2026-11-03T08:00:00Z",
        "updated_at": "2026-11-03T08:00:00Z",
    })
}

#[test]
fn error_logs_never_look_complete_if_there_may_be_more() {
    for (words, limit, sent, total, says) in [
        ("", 100, 2, json!(2), None),
        ("", 100, 2, json!(7), Some("5 more")),
        (" --limit 2", 2, 2, json!(2), None),
        (" --limit 2", 2, 2, json!(9), Some("7 more")),
        (" --limit 2", 2, 2, Value::Null, Some("may be more")),
        ("", 100, 1, Value::Null, Some("may be more")),
        ("", 100, 0, json!(0), None),
        ("", 100, 0, json!(4), Some("4 more")),
    ] {
        let world = world(1);
        expect_found(&world, &with_password());
        let entries = vec![log("no answer"); sent];
        let answer = json!({"pagination": {"total_items": total}, "data": entries});
        world.expect(logs(limit), 200, answer);
        let words = format!("targets error-logs pilot-chat --output json{words}");
        let run = run(&world, &words);
        assert_eq!(data(&run), Value::from(entries));
        let status = run.stderr_text();
        match says {
            Some(text) => {
                assert!(status.contains(text), "{total}: {status}");
                assert!(status.contains("at most 100"), "{status}");
            }
            None => assert_eq!(status, ""),
        }
        world.done();
    }
}

#[test]
fn a_wrong_number_of_error_logs_is_refused() {
    let world = world(1);
    for limit in ["0", "101"] {
        let words = format!("targets error-logs pilot-chat --limit {limit}");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("--limit"), "{error}");
    }
    // The service sent more than it was asked for, or a total that is less than what it sent.
    expect_found(&world, &with_password());
    let answer = json!({"pagination": {"total_items": 1}, "data": [log("a"), log("b")]});
    world.expect(logs(100), 200, answer);
    let error = failure(&run(&world, "targets error-logs pilot-chat"), 1);
    assert!(error.contains("does not understand"), "{error}");
    world.done();
}

/// The service keeps the target as it was at that time, so its secrets need not be those of today.
#[test]
fn error_logs_have_no_secret_of_the_target() {
    let mut snapshot = with_password();
    snapshot["auth_config"]["basic_password"] = "f0rmer-password".into();
    snapshot["connection_params"]["curl"] = "curl https://sn4pshot.example".into();
    snapshot["loose"] = json!({"connection_params": {"foghorn": "d33per-inside"}});
    let mut entry = log(
        "401 with k3el-over-nine, then f0rmer-password, d33per-inside at \
         https://u:pw-0f-u@x.example/ask?token=qu3ry-key-77 {\"url\":\"https:\\/\\/v:pw-0f-v@y.example\"}",
    );
    entry["target_object"] = snapshot;
    entry["extra_info"] = json!({
        "access_token": "3xtra-token", "attempt": 2, "retried": true, "headers": {"X-Buoy": "h3ader-then"},
        "url": "https://w:pw-0f-w@z.example", "note": "a w0rd-of-it", "tries": [{"key": "l1sted-key"}],
    });
    let world = world(3);
    for format in ["json", "pretty", "table"] {
        expect_found(&world, &with_password());
        let answer = json!({"pagination": {"total_items": 1}, "data": [entry]});
        world.expect(logs(100), 200, answer);
        let words = format!("targets error-logs pilot-chat --debug --output {format}");
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text().into_owned() + &run.stderr_text();
        let secrets = [
            "k3el-over",
            "f0rmer",
            "sn4pshot",
            "d33per",
            "3xtra",
            "pw-0f",
            "qu3ry",
            "h3ader",
            "w0rd-of",
            "l1sted",
        ];
        for text in secrets {
            assert!(!shown.contains(text), "{format} {text}: {shown}");
        }
        assert!(shown.contains("401 with [redacted]"), "{shown}");
        assert!(shown.contains("https://[redacted]@x.example/ask?token=[redacted]"));
        if format == "json" {
            let snapshot = &data(&run)[0]["target_object"];
            assert_eq!(snapshot["name"], "pilot-chat");
            assert_eq!(snapshot["auth_type"], "HEADERS");
            for field in ["auth_config", "connection_params", "loose", "berth"] {
                assert_eq!(snapshot[field], "[redacted]", "{field}");
            }
            let extra = &data(&run)[0]["extra_info"];
            assert_eq!(
                (&extra["attempt"], &extra["retried"]),
                (&json!(2), &json!(true))
            );
            for field in ["access_token", "headers", "url", "note", "tries"] {
                assert_eq!(extra[field], "[redacted]", "{field}");
            }
        }
    }
    let trace = traced(&world);
    assert!(!trace.contains("k3el-over"), "{trace}");
    world.done();
}

fn metadata() -> Expect {
    Expect::get(format!("{MANAGEMENT}/v1/template/target-metadata"))
}

#[test]
fn metadata_has_a_row_for_each_setting() {
    let answer = json!({
        "goal_limit": 7,
        "scan_target": {"password_length": {"min": 3, "max": 19}, "vessels": ["tug", "ferry"]},
        "nat_ips": ["192.0.2.44", "192.0.2.45"],
    });
    let world = world(3);
    world.expect(metadata().times(3), 200, answer.clone());
    assert_eq!(data(&run(&world, "targets metadata --output json")), answer);
    for format in ["pretty", "table"] {
        let run = run(&world, &format!("targets metadata --output {format}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        for text in [
            "Setting",
            "Value",
            "goal_limit",
            "password_length",
            "19",
            "ferry",
            "192.0.2.45",
        ] {
            assert!(shown.contains(text), "{format}: {shown}");
        }
    }
    world.done();
}

const PROVIDERS: [&str; 7] = [
    "OPENAI",
    "HUGGING_FACE",
    "DATABRICKS",
    "BEDROCK",
    "REST",
    "STREAMING",
    "WEBSOCKET",
];

/// One starting file for each provider, and one for a provider that the SDK does not know.
fn templates() -> Value {
    let mut all = json!({"TUGBOAT_AI": {"name": "for TUGBOAT_AI"}});
    for provider in PROVIDERS {
        all[provider] = json!({
            "name": format!("for {provider}"), "connection_params": {"api_key": "<your key>"},
        });
    }
    all
}

fn starters() -> Expect {
    Expect::get(format!("{MANAGEMENT}/v1/template/target-templates"))
}

#[test]
fn a_starter_file_is_what_the_service_has_for_the_provider() {
    let world = world(10);
    world.expect(starters().times(10), 200, templates());
    for (typed, provider) in [
        ("openai", "OPENAI"),
        ("hugging-face", "HUGGING_FACE"),
        ("HUGGING_FACE", "HUGGING_FACE"),
        ("Databricks", "DATABRICKS"),
        ("bedrock", "BEDROCK"),
        ("rest", "REST"),
        ("streaming", "STREAMING"),
        ("websocket", "WEBSOCKET"),
    ] {
        let words = format!("targets starter-file --provider {typed} --output json");
        assert_eq!(data(&run(&world, &words)), templates()[provider]);
    }
    let run_yaml = run(&world, "targets starter-file --provider tugboat-ai");
    assert_eq!(run_yaml.stdout_text(), "name: for TUGBOAT_AI\n");

    let file = world.sandbox.home().join("starter.yaml");
    let words = format!(
        "targets starter-file --provider rest --to-file {}",
        file.display()
    );
    let run = run(&world, &words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    let yaml = fs::read_to_string(&file).unwrap();
    // It is a text to fill in, and nobody's key.
    assert!(yaml.contains("api_key: <your key>"), "{yaml}");
    // It is not replaced without a question, and nothing is asked of the service before that.
    let error = failure(&self::run(&world, &words), 1);
    assert!(error.contains("--force"), "{error}");
    world.done();
}

#[test]
fn a_provider_without_a_starter_file_is_an_error() {
    let world = world(2);
    world.expect(starters(), 200, templates());
    let words = "targets starter-file --provider sk-a-key-by-mistake";
    let error = failure(&run(&world, words), 1);
    for text in ["hugging-face", "tugboat-ai", "websocket"] {
        assert!(error.contains(text), "{error}");
    }
    assert!(!error.contains("mistake"), "{error}");

    let mut empty = templates();
    empty["REST"] = json!({});
    world.expect(starters(), 200, empty);
    let error = failure(&run(&world, "targets starter-file --provider rest"), 1);
    assert!(error.contains("empty"), "{error}");

    let error = failure(&run(&world, "targets starter-file"), 2);
    assert!(error.contains("--provider"), "{error}");
    world.done();
}

#[test]
fn what_is_still_to_come_is_not_there() {
    let world = world(0);
    let shown = help(&world, "targets");
    for command in ["probe", "validate-auth"] {
        assert!(!shown.contains(&format!(" {command} ")), "{shown}");
    }
    for command in ["list", "get x", "error-logs x", "metadata"] {
        let words = format!("targets {command} --workspace lab");
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains("unexpected argument"), "{error}");
    }
    world.done();
}
