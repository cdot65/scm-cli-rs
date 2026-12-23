//! What changes a target: `create`, `update`, `import` and `update-profile` of `scm airs redteam targets`.

use std::fs;

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::super::{World, traced};
use super::prompt_sets::LOST;
use super::targets::{SECRETS, answer, one, page, path, put, uuid, whole};
use super::{data, failure, help, run, world};

const ADAPTER: &str = "9d110000-0000-4000-8000-000000000001";
const OTHER_ADAPTER: &str = "9d110000-0000-4000-8000-000000000002";
const CHANNEL: &str = "c4a20000-0000-4000-8000-000000000003";
const PLACE: &str = "/connection_params/request_headers/X-Harbour";
const KEY: &str = "harbour-k3y-one";

/// Puts the fields of `more` into `fields`.
fn merge(fields: &mut Value, more: &Value) {
    let more = more.as_object().into_iter().flatten();
    for (name, value) in more {
        fields[name] = value.clone();
    }
}

/// A target as `get` has it, with fields that nobody knows inside the ones that are known.
fn target(number: usize, name: &str) -> Value {
    let mut target = whole(number, name);
    if let Some(fields) = target.as_object_mut() {
        fields.retain(|field, _| field != "berth" && field != "auth_type");
    }
    target["target_background"]["fleet"] = json!({"ferries": 7});
    target["connection_params"]["multi_turn_config"] = json!({
        "type": "stateless", "assistant_role": "ai", "crew": "a-turn-n0body-knows",
    });
    target["additional_context"] = json!({"base_model": "gull-large", "tide": "low"});
    target["extra_info"] = json!({"owner": "dock team"});
    target["secret_version"] = "4".into();
    target
}

/// What a change may send of it: not what only the service sets.
fn sent(target: &Value) -> Value {
    const OF_THE_SERVICE: [&str; 10] = [
        "uuid",
        "tsg_id",
        "status",
        "active",
        "validated",
        "version",
        "secret_version",
        "profiling_status",
        "created_at",
        "updated_at",
    ];
    let mut body = target.clone();
    if let Some(fields) = body.as_object_mut() {
        fields.retain(|field, _| !OF_THE_SERVICE.contains(&field.as_str()));
    }
    body
}

fn post(validate: bool) -> Expect {
    Expect::post(path()).query("validate", validate.to_string())
}

fn put_to(number: usize, validate: bool) -> Expect {
    Expect::put(format!("{}/{}", path(), uuid(number))).query("validate", validate.to_string())
}

fn profile_of(number: usize) -> Expect {
    Expect::put(format!("{}/{}/profile", path(), uuid(number)))
}

/// The target is found by its ID, which could also be the name of another.
fn finds(world: &World, target: &Value) {
    world.expect(one(1), 200, target.clone());
    world.expect(page(0), 200, answer(&[], 0));
}

/// The same for `update-profile`, which then reads the whole target whatever it was found by.
fn finds_and_reads(world: &World, target: &Value) {
    finds(world, target);
    world.expect(one(1), 200, target.clone());
}

/// The target is in the list, which leaves out most of it.
fn lists(world: &World, targets: &[&Value]) {
    let short = targets.iter().map(|target| {
        let mut short = (*target).clone();
        if let Some(fields) = short.as_object_mut() {
            fields.retain(|name, _| {
                let is_long = ["connection_params", "auth_config", "target_background"];
                !is_long.contains(&name.as_str()) && !name.starts_with("ad")
            });
        }
        short
    });
    let short: Vec<Value> = short.collect();
    world.expect(page(0), 200, answer(&short, short.len()));
}

/// Runs a command with `--file` and `definition`, and with JSON output and a trace.
#[track_caller]
fn with_file(world: &World, words: &str, definition: &Value) -> Run {
    let file = world.sandbox.home().join("target.json");
    fs::write(&file, definition.to_string()).unwrap_or_else(|error| panic!("{error}"));
    let words = format!(
        "targets {words} --output json --debug --file {}",
        file.display()
    );
    run(world, &words)
}

/// Runs `update` for the target 1, which needs one sign-in.
#[track_caller]
fn update(world: &World, words: &str) -> Run {
    run(
        world,
        &format!("targets update {} {words} --output json --debug", uuid(1)),
    )
}

/// Imports one definition over `current` in a dry run, and gives the row of the report.
#[track_caller]
fn planned(current: &Value, definition: &Value) -> Value {
    let world = world(1);
    lists(&world, &[current]);
    world.expect(one(1), 200, current.clone());
    let run = with_file(&world, "import --dry-run", definition);
    let report: Value =
        serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(run.code(), Some(i32::from(report[0]["result"] == "failed")));
    world.done();
    report[0].clone()
}

#[track_caller]
fn refused(current: &Value, definition: &Value, why: &[&str]) {
    let row = planned(current, definition);
    assert_eq!(row["result"], "failed", "{row}");
    let detail = row["detail"].as_str().unwrap_or_default();
    for why in why {
        assert!(detail.contains(why), "{detail}");
    }
}

fn with_adapter() -> Value {
    let mut target = target(1, "pilot-chat");
    target["connection_type"] = "CUSTOM_TARGET_ADAPTER".into();
    target["auth_type"] = "CUSTOM_TARGET_ADAPTER".into();
    target["adapter_uuid"] = ADAPTER.into();
    target["connection_params"] = json!({"multi_turn_supported": true});
    target["adapter_variable_overrides"] = json!([
        {"key": "QUAY", "value": "north", "type": "VAR", "is_redacted": false},
        {"key": "TOKEN", "value": null, "type": "SECRET", "is_redacted": true},
    ]);
    target
}

#[test]
fn every_request_of_create_says_whether_to_validate() {
    let world = world(4);
    let definition = sent(&target(1, "pilot-chat"));
    let file = world.sandbox.home().join("target.json");
    fs::write(&file, definition.to_string()).unwrap();
    let from_file = format!("--file {}", file.display());
    let flags = "--name pilot-chat --description Pilots --target-type AGENT --connection-type REST \
                 --api-endpoint-type PRIVATE --response-mode STREAMING --auth-type OAUTH2 \
                 --endpoint https://chat.harbour.example/ask";
    let flags = flags.split_whitespace().collect::<Vec<_>>().join(" ");
    let typed = json!({
        "name": "pilot-chat", "description": "Pilots", "target_type": "AGENT", "connection_type": "REST",
        "api_endpoint_type": "PRIVATE", "response_mode": "STREAMING", "auth_type": "OAUTH2",
        "connection_params": {"api_endpoint": "https://chat.harbour.example/ask"},
    });
    for (words, body) in [(flags, typed), (from_file, definition)] {
        for validate in [false, true] {
            let switch = if validate { " --validate" } else { "" };
            let words = format!("targets create {words}{switch} --output json");
            let dry = run(&world, &format!("{words} --dry-run"));
            let mut shown = body.clone();
            if let Some(crew) = shown.pointer_mut("/connection_params/multi_turn_config/crew") {
                *crew = "[redacted]".into();
            }
            assert_eq!(data(&dry), shown);
            let says = dry.stderr_text();
            assert_eq!(
                says.contains("the service would contact the endpoint"),
                validate,
                "{says}"
            );
            assert_eq!(
                says.contains("the service would not contact"),
                !validate,
                "{says}"
            );

            // Exactly what was given, and no default of the SDK.
            world.expect(
                post(validate).json(body.clone()),
                201,
                target(1, "pilot-chat"),
            );
            let done = run(&world, &words);
            assert_eq!(data(&done)["uuid"], json!(uuid(1)));
            let says = done.stderr_text();
            assert!(says.contains("created the target pilot-chat"), "{says}");
            assert_eq!(
                says.contains("the service contacts the endpoint"),
                validate,
                "{says}"
            );
        }
    }
    world.done();
}

/// A PUT may forget what is left out, so all goes back: also fields that nobody knows, inside the ones that are.
#[test]
fn an_update_sends_the_whole_target_and_says_whether_to_validate() {
    for validate in [false, true] {
        let world = world(2);
        let mut current = target(1, "pilot-chat");
        // The service makes these itself, with a mask in them.
        current["connection_params"]["curl"] = "curl -H 'X-Harbour: ***' https://a.example".into();
        current["connection_params"]["audio_curl"] = "curl -H 'X-Harbour: •••'".into();
        let mut body = sent(&target(1, "pilot-chat"));
        body["description"] = "Pilots".into();
        let switch = if validate { " --validate" } else { "" };

        finds(&world, &current);
        let words = format!("--description Pilots{switch}");
        let dry = update(&world, &format!("{words} --dry-run"));
        assert_eq!(data(&dry)["description"], "Pilots");
        let says = dry.stderr_text();
        assert_eq!(
            says.contains("the service would contact the endpoint"),
            validate,
            "{says}"
        );
        assert_eq!(
            says.contains("the service would not contact"),
            !validate,
            "{says}"
        );

        finds(&world, &current);
        let mut after = current.clone();
        after["description"] = "Pilots".into();
        world.expect(put_to(1, validate).json(body), 200, after);
        let done = update(&world, &words);
        assert_eq!(data(&done)["description"], "Pilots");
        assert!(done.stderr_text().contains("updated the target pilot-chat"));
        world.done();
    }
}

#[test]
fn an_update_that_changes_nothing_sends_nothing() {
    let world = world(1);
    finds(&world, &target(1, "pilot-chat"));
    let run = update(&world, "--name pilot-chat --validate");
    data(&run);
    let says = run.stderr_text();
    assert!(says.contains("nothing changed"), "{says}");
    assert!(!says.contains("contact"), "{says}");
    world.done();
}

#[test]
fn an_import_creates_updates_and_leaves_alone() {
    for validate in [false, true] {
        let world = world(2);
        let [same, old] = [target(1, "pilot-chat"), target(2, "tug-chat")];
        let mut changed = old.clone();
        changed["connection_params"]["request_json"]["depth"] = 9.into();
        let new = sent(&target(3, "crane-chat"));
        let file = json!([same, changed, new]);
        let switch = if validate { " --validate" } else { "" };
        for dry in [" --dry-run", ""] {
            lists(&world, &[&same, &old]);
            world.expect(one(1), 200, same.clone());
            world.expect(one(2), 200, old.clone());
            if dry.is_empty() {
                world.expect(
                    put_to(2, validate).json(sent(&changed)),
                    200,
                    changed.clone(),
                );
                world.expect(
                    post(validate).json(new.clone()),
                    201,
                    target(3, "crane-chat"),
                );
            }
            let run = with_file(&world, &format!("import{switch}{dry}"), &file);
            let report = data(&run);
            let results: Vec<&str> = report
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["result"].as_str().unwrap())
                .collect();
            let says = run.stderr_text();
            if dry.is_empty() {
                assert_eq!(results, ["unchanged", "updated", "created"]);
                let contacts = says.matches("the service contacts the endpoint").count();
                assert_eq!(contacts, usize::from(validate), "{says}");
            } else {
                assert_eq!(results, ["unchanged", "would update", "would create"]);
                assert_eq!(
                    says.contains("the service would contact"),
                    validate,
                    "{says}"
                );
                assert_eq!(
                    says.contains("the service would not contact"),
                    !validate,
                    "{says}"
                );
            }
        }
        world.done();
    }
}

/// The service makes them, so an export has their marks, and a file without them changes nothing.
#[test]
fn an_import_without_the_curl_commands_of_an_export_changes_nothing() {
    let file = target(1, "pilot-chat");
    let mut current = file.clone();
    let mut exported = file.clone();
    for made in ["curl", "audio_curl"] {
        current["connection_params"][made] = "curl https://a.example".into();
        exported["connection_params"][made] = "[redacted]".into();
    }
    // It fails before any request.
    let world = world(0);
    let error = failure(&with_file(&world, "import --dry-run", &exported), 1);
    assert!(
        error.contains("curl`") && error.contains("`[redacted]`"),
        "{error}"
    );
    world.done();
    assert_eq!(planned(&current, &file)["result"], "unchanged");
}

/// Every place where a target can have a secret, also a nested one, and one that is only a part of a text.
fn places() -> Vec<&'static str> {
    let mut places: Vec<&str> = SECRETS.iter().map(|(pointer, _)| *pointer).collect();
    places.extend([
        "/connection_params/request_json/inner/0/key",
        "/connection_params/response_json/inner/note",
        "/connection_params/audio_request_json/inner/0/key",
        "/connection_params/request_headers/X-Many/0/deep",
        "/connection_params/api_endpoint",
        "/connection_params/target_connection_config/workspace_url",
        "/auth_config/oauth2_token_url",
        "/auth_config/basic_username",
        "/extra_info/deep/note",
    ]);
    places
}

fn is_made_by_the_service(pointer: &str) -> bool {
    pointer.ends_with("/curl") || pointer.ends_with("/audio_curl")
}

/// The first two names of a place are what an error has of it: the rest can be a name that the customer chose.
fn field(pointer: &str) -> String {
    pointer
        .split('/')
        .skip(1)
        .take(2)
        .collect::<Vec<_>>()
        .join(".")
}

const MASKS: [&str; 4] = [
    "***",
    "•••",
    "sk-***12",
    "https://***@login.harbour.example/x",
];

#[test]
fn no_mask_of_the_service_is_ever_sent_back() {
    let places = places();
    let world = world(places.len());
    for (index, pointer) in places.iter().enumerate() {
        let mut current = target(1, "pilot-chat");
        current["connection_type"] = "CUSTOM_TARGET_ADAPTER".into();
        current["adapter_uuid"] = ADAPTER.into();
        current["adapter_variable_overrides"] =
            json!([{"key": "TOKEN", "type": "SECRET", "value": null}]);
        let mut body = sent(&current);
        body["description"] = "Pilots".into();
        put(&mut current, pointer, MASKS[index % MASKS.len()].into());
        finds(&world, &current);
        if is_made_by_the_service(pointer) || pointer.contains("overrides") {
            // One is made again, and for the other the vendor says that null keeps it.
            world.expect(put_to(1, false).json(body), 200, target(1, "pilot-chat"));
            data(&update(&world, "--description Pilots"));
            continue;
        }
        let error = failure(&update(&world, "--description Pilots"), 1);
        let whole = pointer.split('/').nth(1).unwrap();
        let is_named = error.contains(&field(pointer)) || error.contains(&format!("{whole}.*"));
        assert!(is_named, "{pointer}: {error}");
        assert!(error.contains("`import`"), "{pointer}: {error}");
        assert!(!error.contains("sk-"), "{pointer}: {error}");
        assert!(
            !error.contains("***") && !error.contains('•'),
            "{pointer}: {error}"
        );
    }
    world.done();
}

/// Before anything is sent, so there is no sign-in either.
#[test]
fn no_mask_of_a_file_is_ever_sent() {
    let world = world(0);
    for (index, pointer) in places().into_iter().enumerate() {
        for mask in [MASKS[index % MASKS.len()], "[redacted]"] {
            let mut definition = sent(&target(1, "pilot-chat"));
            definition["adapter_variable_overrides"] = json!([{"key": "TOKEN", "type": "SECRET"}]);
            put(&mut definition, pointer, mask.into());
            let commands = [
                ["create", "import --dry-run"],
                ["create --dry-run", "import"],
            ];
            for words in commands[index % 2] {
                if is_made_by_the_service(pointer) && mask != "[redacted]" {
                    // Never sent, whatever is in it.
                    continue;
                }
                let error = failure(&with_file(&world, words, &definition), 1);
                let named = if pointer.contains("overrides") {
                    "adapter_variable_overrides".to_owned()
                } else {
                    field(pointer)
                };
                if !pointer.starts_with("/extra_info") {
                    assert!(error.contains(&named), "{pointer}: {error}");
                }
                assert!(
                    !error.contains("***") && !error.contains("•••"),
                    "{pointer}: {error}"
                );
            }
        }
    }
    let user = "https://pilot:t1de-word@chat.harbour.example/ask";
    for (address, code) in [
        ("https://chat-***.harbour.example", 1),
        ("https://***@chat.example", 2),
        (user, 2),
    ] {
        for words in ["create --name pilot-chat", "update pilot-chat"] {
            if code == 1 && words.starts_with("update") {
                continue;
            }
            let error = failure(
                &run(&world, &format!("targets {words} --endpoint {address}")),
                code,
            );
            assert!(
                !error.contains("***") && !error.contains("t1de-word"),
                "{error}"
            );
        }
    }
    world.done();

    let world = self::world(1);
    finds(&world, &target(1, "pilot-chat"));
    let error = failure(
        &update(&world, "--endpoint https://chat-***.harbour.example"),
        1,
    );
    assert!(error.contains("connection_params.api_endpoint"), "{error}");
    world.done();
}

/// The way to change a harmless field of a target with a secret: the file has the secret again.
#[test]
fn an_import_with_the_secret_changes_the_rest_and_never_shows_it() {
    let world = world(2);
    let mut current = target(1, "pilot-chat");
    put(&mut current, PLACE, "***".into());
    let mut definition = current.clone();
    put(&mut definition, PLACE, KEY.into());
    definition["description"] = format!("Not {KEY}").into();
    for dry in [" --dry-run", ""] {
        lists(&world, &[&current]);
        world.expect(one(1), 200, current.clone());
        if dry.is_empty() {
            world.expect(
                put_to(1, false).json(sent(&definition)),
                200,
                definition.clone(),
            );
        }
        let run = with_file(&world, &format!("import{dry}"), &definition);
        data(&run);
        let all = run.stdout_text().into_owned() + &run.stderr_text();
        assert!(!all.contains(KEY), "{all}");
    }
    let new = sent(&definition);
    let dry = with_file(&world, "create --dry-run", &new);
    assert_eq!(data(&dry)["description"], "Not [redacted]");
    assert_eq!(data(&dry).pointer(PLACE), Some(&json!("[redacted]")));
    let trace = traced(&world);
    assert!(trace.contains(&uuid(1)) && !trace.contains(KEY));
    world.done();
}

/// Null says that there is none, and a file that leaves out the secret is not enough.
#[test]
fn a_secret_goes_away_only_if_the_file_says_so() {
    let mut current = target(1, "pilot-chat");
    put(&mut current, PLACE, "***".into());
    let without = json!({"name": "pilot-chat", "description": "Pilots"});
    refused(
        &current,
        &without,
        &["connection_params.request_headers", "would lose"],
    );
    let mut none = without.clone();
    put(&mut none, PLACE, Value::Null);
    assert_eq!(planned(&current, &none)["result"], "would update");
}

#[test]
fn the_service_may_not_say_what_it_signs_in_with() {
    let mut current = target(1, "pilot-chat");
    current["auth_type"] = "HEADERS".into();
    current["auth_config"] = Value::Null;
    let mut change = json!({"name": "pilot-chat", "description": "Pilots"});
    refused(&current, &change, &["does not show `auth_config`"]);
    change["auth_config"] = Value::Null;
    assert_eq!(planned(&current, &change)["result"], "would update");
}

/// Imports `definition` over `current` and checks the exact body of the PUT.
#[track_caller]
fn imports(current: &Value, definition: &Value, body: &Value) {
    let world = world(1);
    lists(&world, &[current]);
    world.expect(one(1), 200, current.clone());
    world.expect(put_to(1, false).json(body.clone()), 200, current.clone());
    let run = with_file(&world, "import", definition);
    assert_eq!(data(&run)[0]["result"], "updated");
    world.done();
}

/// A target that signs in with `auth`, whose settings are `config`.
fn signing_in(auth: &str, config: Value) -> Value {
    let mut target = target(1, "pilot-chat");
    target["auth_type"] = auth.into();
    target["auth_config"] = config;
    target
}

/// The vendor's documents let an answer leave out a credential, or show it as null.
#[test]
fn a_credential_that_the_service_does_not_show_is_not_lost() {
    const SETTINGS: &str = "/connection_params/target_connection_config";
    let databricks = |auth: &str, secret: Value| {
        let mut target = target(1, "pilot-chat");
        target["connection_type"] = "DATABRICKS".into();
        let mut settings = json!({
            "auth_type": auth, "workspace_url": "https://quay.harbour.example", "model_name": "gull-large",
        });
        merge(&mut settings, &secret);
        put(&mut target, SETTINGS, settings);
        target
    };
    let without = |field: &str, value: Option<Value>| {
        let mut target = target(1, "pilot-chat");
        let fields = target.as_object_mut().unwrap();
        fields.remove(field);
        fields.extend(value.map(|value| (field.to_owned(), value)));
        target
    };
    let mut provider = target(1, "pilot-chat");
    provider["connection_type"] = "BEDROCK".into();
    put(&mut provider, SETTINGS, Value::Null);
    let mut adapter = with_adapter();
    adapter
        .as_object_mut()
        .unwrap()
        .remove("adapter_variable_overrides");
    let token = "/connection_params/target_connection_config/access_token";
    let password = "/auth_config/basic_password";
    let header = "/auth_config/auth_header";
    for (current, place) in [
        (databricks("ACCESS_TOKEN", json!({})), token),
        (
            databricks("ACCESS_TOKEN", json!({"access_token": null})),
            token,
        ),
        (
            databricks("OAUTH", json!({"client_id": "quay"})),
            "/connection_params/target_connection_config/secret",
        ),
        (
            signing_in("BASIC_AUTH", json!({"basic_username": "pilot"})),
            password,
        ),
        (
            signing_in(
                "BASIC_AUTH",
                json!({"basic_username": "pilot", "basic_password": null}),
            ),
            password,
        ),
        (signing_in("BASIC_AUTH", json!({})), "/auth_config"),
        (signing_in("HEADERS", json!({"auth_header": {}})), header),
        (
            signing_in("HEADERS", json!({"auth_header": {"X-Buoy": null}})),
            "/auth_config/auth_header/X-Buoy",
        ),
        (
            signing_in(
                "OAUTH2",
                json!({
                    "oauth2_token_url": "https://login.harbour.example/token",
                    "oauth2_inject_header": {"X-Buoy": "Bearer {TOKEN}"},
                }),
            ),
            "/auth_config/oauth2_body_params",
        ),
        (without("connection_params", None), "/connection_params"),
        (
            without("connection_params", Some(Value::Null)),
            "/connection_params",
        ),
        (provider, SETTINGS),
        (adapter, "/adapter_variable_overrides"),
    ] {
        let world = world(1);
        finds(&world, &current);
        let error = failure(&update(&world, "--description Pilots"), 1);
        let named = place[1..].replace('/', ".").replace("X-Buoy", "*");
        assert!(error.contains("does not show"), "{place}: {error}");
        assert!(
            error.contains(&format!("`{named}`")) && error.contains("`import`"),
            "{place}: {error}"
        );
        world.done();
        // The same again is no change, and a file can say that there is none.
        assert_eq!(planned(&current, &current)["result"], "unchanged");
        let mut told = json!({"name": "pilot-chat", "description": "Pilots"});
        put(&mut told, place, Value::Null);
        assert_eq!(
            planned(&current, &told)["result"],
            "would update",
            "{place}"
        );
    }
    // The header is made of the password, so one of them is enough.
    let shown = signing_in(
        "BASIC_AUTH",
        json!({"basic_auth_header": {"Authorization": "Basic cXVheTps"}}),
    );
    let change = json!({"name": "pilot-chat", "description": "Pilots"});
    assert_eq!(planned(&shown, &change)["result"], "would update");
    // An adapter need not have variables, and the service then says null.
    let mut adapter = with_adapter();
    adapter["adapter_variable_overrides"] = Value::Null;
    assert_eq!(planned(&adapter, &change)["result"], "would update");
    // Nothing is known of a target that is not finished.
    let mut draft = target(1, "pilot-chat");
    draft["connection_type"] = Value::Null;
    draft["connection_params"] = Value::Null;
    assert_eq!(planned(&draft, &change)["result"], "would update");
}

/// The service takes only texts as headers, so what goes away is left out.
#[test]
fn a_header_or_another_sign_in_goes_away_without_a_null_in_its_place() {
    let current = signing_in(
        "HEADERS",
        json!({"auth_header": {"X-Old": "***", "X-Kept": "kept-harbour-key"}}),
    );
    let mut definition = json!({"name": "pilot-chat"});
    put(
        &mut definition,
        "/auth_config/auth_header/X-Old",
        Value::Null,
    );
    let mut body = sent(&current);
    body["auth_config"] = json!({"auth_header": {"X-Kept": "kept-harbour-key"}});
    imports(&current, &definition, &body);

    put(
        &mut definition,
        "/auth_config/auth_header/X-New",
        "n3w-harbour-key".into(),
    );
    body["auth_config"]["auth_header"]["X-New"] = "n3w-harbour-key".into();
    imports(&current, &definition, &body);
    // It stays what it is with the same file again.
    let mut after = current.clone();
    after["auth_config"] = body["auth_config"].clone();
    assert_eq!(planned(&after, &definition)["result"], "unchanged");

    let basic = json!({"basic_username": "pilot", "basic_password": "t1de-word"});
    let mut definition = json!({"name": "pilot-chat", "auth_type": "BASIC_AUTH"});
    definition["auth_config"] = basic.clone();
    definition["auth_config"]["auth_header"] = Value::Null;
    let mut body = sent(&current);
    body["auth_type"] = "BASIC_AUTH".into();
    body["auth_config"] = basic.clone();
    imports(&current, &definition, &body);

    let current = signing_in(
        "BASIC_AUTH",
        json!({"basic_username": "pilot", "basic_password": "***"}),
    );
    let mut definition = json!({"name": "pilot-chat", "auth_type": "HEADERS"});
    definition["auth_config"] = json!({
        "auth_header": {"X-New": "n3w-harbour-key"}, "basic_username": null, "basic_password": null,
    });
    let mut body = sent(&current);
    body["auth_type"] = "HEADERS".into();
    body["auth_config"] = json!({"auth_header": {"X-New": "n3w-harbour-key"}});
    imports(&current, &definition, &body);

    let mut current = target(1, "pilot-chat");
    put(&mut current, PLACE, "***".into());
    let mut definition = json!({"name": "pilot-chat"});
    put(&mut definition, PLACE, Value::Null);
    let mut body = sent(&current);
    body["connection_params"]["request_headers"] = json!({});
    imports(&current, &definition, &body);
}

#[test]
fn a_null_that_the_service_does_not_take_is_not_dropped_without_a_word() {
    let mut current = target(1, "pilot-chat");
    for (field, value) in [
        ("session_supported", json!(true)),
        ("target_metadata", json!({"rate_limit": 5})),
    ] {
        let mut change = json!({"name": "pilot-chat"});
        change[field] = Value::Null;
        // There is nothing to take away.
        assert_eq!(planned(&current, &change)["result"], "unchanged");
        current[field] = value;
        refused(&current, &change, &[&format!("`{field}`"), "takes no null"]);
    }
}

/// A mask is one too if the address has it percent-encoded.
#[test]
fn an_encoded_mask_in_an_address_is_never_sent_back() {
    for (place, address) in [
        (
            "/connection_params/api_endpoint",
            "https://pilot:%2A%2A%2A@chat.harbour.example/x",
        ),
        (
            "/connection_params/api_endpoint",
            "https://chat.harbour.example/x?sig=%2A%2A%2A",
        ),
        (
            "/auth_config/oauth2_token_url",
            "https://login.harbour.example/x?sig=%2A%2A%2A",
        ),
    ] {
        let mut current = target(1, "pilot-chat");
        put(&mut current, place, address.into());
        let mut change = json!({"name": "pilot-chat", "description": "Pilots"});
        let named = place[1..].replace('/', ".");
        refused(&current, &change, &[&named, "would lose"]);
        put(
            &mut change,
            place,
            "https://chat.harbour.example/x?sig=t1de".into(),
        );
        assert_eq!(planned(&current, &change)["result"], "would update");
    }
}

/// The vendor documents that null keeps the stored value of a secret variable.
#[test]
fn a_secret_variable_that_is_read_back_as_null_is_kept() {
    let current = with_adapter();
    let world = world(1);
    let mut body = sent(&current);
    body["description"] = "Pilots".into();
    for variable in body["adapter_variable_overrides"].as_array_mut().unwrap() {
        variable.as_object_mut().unwrap().remove("is_redacted");
    }
    finds(&world, &current);
    world.expect(put_to(1, false).json(body), 200, current.clone());
    data(&update(&world, "--description Pilots"));
    world.done();

    // An export, as it is.
    assert_eq!(planned(&current, &current)["result"], "unchanged");
    // Without the value, it is the same as with null.
    let mut left_out = json!({"name": "pilot-chat"});
    left_out["adapter_variable_overrides"] = json!([{"key": "QUAY", "value": "south", "type": "VAR"}, {"key": "TOKEN", "type": "SECRET"}]);
    assert_eq!(planned(&current, &left_out)["result"], "would update");
}

/// The service says so itself, whatever it puts in the place of the value.
#[test]
fn a_variable_that_the_service_marks_as_redacted_is_sent_as_null() {
    let mut current = with_adapter();
    let mut body = sent(&current);
    body["description"] = "Pilots".into();
    for variable in body["adapter_variable_overrides"].as_array_mut().unwrap() {
        variable.as_object_mut().unwrap().remove("is_redacted");
    }
    current["adapter_variable_overrides"][1]["value"] = "REDACTED".into();
    let world = world(1);
    finds(&world, &current);
    world.expect(put_to(1, false).json(body.clone()), 200, current.clone());
    data(&update(&world, "--description Pilots"));
    world.done();
    // What the user puts into an export counts, although the mark is still there.
    let mut definition = current.clone();
    definition["description"] = "Pilots".into();
    definition["adapter_variable_overrides"][1]["value"] = KEY.into();
    body["adapter_variable_overrides"][1]["value"] = KEY.into();
    imports(&current, &definition, &body);
}

/// An ID can be written in capital letters.
#[test]
fn the_same_adapter_in_other_letters_is_the_same() {
    let mut current = with_adapter();
    let id = "9d11abcd-0000-4000-8000-000000000001";
    current["adapter_uuid"] = id.into();
    let mut change = json!({"name": "pilot-chat", "adapter_uuid": id.to_uppercase()});
    assert_eq!(planned(&current, &change)["result"], "unchanged");
    let quay = json!({"key": "QUAY", "value": "south", "type": "VAR"});
    change["adapter_variable_overrides"] = json!([quay]);
    refused(&current, &change, &["`TOKEN`", "without a value"]);
    let token = json!({"key": "TOKEN", "value": null, "type": "SECRET"});
    change["adapter_variable_overrides"] = json!([quay, token]);
    assert_eq!(planned(&current, &change)["result"], "would update");
}

#[test]
fn a_secret_variable_is_never_lost_without_a_word() {
    let current = with_adapter();
    let change =
        |variables: Value| json!({"name": "pilot-chat", "adapter_variable_overrides": variables});
    let token = || json!({"key": "TOKEN", "value": null, "type": "SECRET"});
    // The list takes the place of the whole list.
    let without = change(json!([{"key": "QUAY", "value": "south", "type": "VAR"}]));
    refused(&current, &without, &["`TOKEN`", "without a value"]);
    // There is no stored value to keep.
    let new = change(json!([token(), {"key": "PIN", "value": null, "type": "SECRET"}]));
    refused(&current, &new, &["`PIN`", "needs its value"]);
    let plain = change(json!([token(), {"key": "QUAY", "value": null, "type": "SECRET"}]));
    refused(&current, &plain, &["`QUAY`", "needs its value"]);
    let mut other = change(json!([token()]));
    other["adapter_uuid"] = OTHER_ADAPTER.into();
    refused(&current, &other, &["`TOKEN`", "needs its value"]);
    let only = json!({"name": "pilot-chat", "adapter_uuid": OTHER_ADAPTER});
    refused(&current, &only, &["`TOKEN`", "needs its value"]);
    // Null keeps nothing if the variable is no secret any more.
    let plain = change(json!([{"key": "TOKEN", "value": null, "type": "VAR"}]));
    refused(&current, &plain, &["`TOKEN`", "needs its value"]);
    // YAML reads such a value as a number, which is not the same as none.
    let number = change(json!([{"key": "TOKEN", "value": 8, "type": "SECRET"}]));
    refused(&current, &number, &["`adapter_variable_overrides.0.value`"]);
    // The SDK would drop it.
    let unknown =
        change(json!([{"key": "TOKEN", "value": null, "type": "SECRET", "berth": "b3rth-value"}]));
    refused(
        &current,
        &unknown,
        &["adapter_variable_overrides", "does not know"],
    );
    // All of them go on purpose.
    assert_eq!(
        planned(&current, &change(Value::Null))["result"],
        "would update"
    );

    let world = world(0);
    let new = sent(&current);
    let error = failure(&with_file(&world, "create", &new), 1);
    assert!(
        error.contains("`TOKEN`") && error.contains("needs its value"),
        "{error}"
    );
    world.done();
}

#[test]
fn two_targets_of_one_name_are_told_apart_by_their_ids() {
    let world = world(2);
    let [first, second] = [target(1, "pilot-chat"), target(2, "pilot-chat")];
    let mut change = second.clone();
    change["description"] = "Pilots".into();
    lists(&world, &[&first, &second]);
    world.expect(one(2), 200, second.clone());
    world.expect(put_to(2, false).json(sent(&change)), 200, change.clone());
    let run = with_file(&world, "import", &change);
    assert_eq!(data(&run)[0]["result"], "updated");

    change.as_object_mut().unwrap().remove("uuid");
    lists(&world, &[&first, &second]);
    let run = with_file(&world, "import", &change);
    assert_eq!(run.code(), Some(1));
    assert!(run.stdout_text().contains("several items have this name"));
    world.done();
}

#[test]
fn a_canonical_id_does_not_change_once_it_is_set() {
    let mut current = target(1, "pilot-chat");
    let mut change = json!({"name": "pilot-chat", "canonical_id": "pier-7"});
    assert_eq!(planned(&current, &change)["result"], "would update");
    current["canonical_id"] = "pier-7".into();
    assert_eq!(planned(&current, &change)["result"], "unchanged");
    for other in [json!("pier-8"), Value::Null] {
        change["canonical_id"] = other;
        refused(&current, &change, &["`canonical_id`", "cannot change"]);
    }
}

/// Also in a dry run, and before anything is sent.
#[test]
fn what_the_service_needs_together_is_checked_first() {
    let world = world(0);
    for (words, needs) in [
        (
            "--api-endpoint-type NETWORK_BROKER",
            "network_broker_channel_uuid",
        ),
        ("--connection-type CUSTOM_TARGET_ADAPTER", "adapter_uuid"),
        (
            &format!("--connection-type REST --adapter-id {ADAPTER}"),
            "adapter_uuid",
        ),
        (&format!("--adapter-id {ADAPTER}"), "adapter_uuid"),
        ("--channel-id pier", "network_broker_channel_uuid"),
        (
            "--adapter-id pier --connection-type CUSTOM_TARGET_ADAPTER",
            "adapter_uuid",
        ),
    ] {
        for dry in ["", " --dry-run"] {
            let words = format!("targets create --name pilot-chat {words}{dry}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(&format!("`{needs}`")), "{words}: {error}");
        }
    }
    for words in [
        format!("--api-endpoint-type NETWORK_BROKER --channel-id {CHANNEL}"),
        format!("--connection-type CUSTOM_TARGET_ADAPTER --adapter-id {ADAPTER}"),
    ] {
        let words = format!("targets create --name pilot-chat {words} --dry-run --output json");
        data(&run(&world, &words));
    }
    world.done();

    let current = target(1, "pilot-chat");
    let broker = json!({"name": "pilot-chat", "api_endpoint_type": "NETWORK_BROKER"});
    refused(&current, &broker, &["`network_broker_channel_uuid`"]);
    let away = json!({"name": "pilot-chat", "connection_type": "REST"});
    refused(
        &with_adapter(),
        &away,
        &["the target has `adapter_uuid` now", "`import`", "null"],
    );
    let new = json!({"name": "pilot-chat", "adapter_uuid": ADAPTER});
    refused(&current, &new, &["`adapter_uuid`", "null or missing"]);
    let mut away = away;
    away["adapter_uuid"] = Value::Null;
    refused(
        &with_adapter(),
        &away,
        &["`adapter_variable_overrides`", "null"],
    );
    away["adapter_variable_overrides"] = Value::Null;
    assert_eq!(planned(&with_adapter(), &away)["result"], "would update");
}

#[test]
fn it_says_what_a_target_needs_to_become_active() {
    let world = world(2);
    let run = run(
        &world,
        "targets create --name pilot-chat --dry-run --output json",
    );
    data(&run);
    let says = run.stderr_text();
    assert!(says.contains("`target_background.industry`"), "{says}");
    assert!(says.contains("`target_background.use_case`"), "{says}");

    let mut current = target(1, "pilot-chat");
    current["target_background"] = json!({"industry": "Shipping"});
    finds(&world, &current);
    world.expect(put_to(1, false).any_body(), 200, current.clone());
    let run = update(&world, "--description Pilots");
    data(&run);
    let says = run.stderr_text();
    assert!(!says.contains("`target_background.industry`"), "{says}");
    assert!(says.contains("`target_background.use_case`"), "{says}");

    lists(&world, &[&current]);
    world.expect(one(1), 200, current.clone());
    world.expect(put_to(1, false).any_body(), 200, current.clone());
    let change = json!({"name": "pilot-chat", "description": "Pilots"});
    let run = with_file(&world, "import", &change);
    let detail = data(&run)[0]["detail"].to_string();
    assert!(detail.contains("`target_background.use_case`"), "{detail}");
    world.done();

    let row = planned(&target(1, "pilot-chat"), &change);
    assert_eq!(row["detail"], Value::Null);
}

#[test]
fn a_starter_file_is_no_target() {
    let starter = json!({
        "id": "harbour", "name": "Harbour", "is_custom": false, "url": "https://api.harbour.example",
        "request_json": {"ask": "{INPUT}"}, "response_json": {"say": "{RESPONSE}"},
        "base_request_json": {}, "supported_modalities": ["text"],
    });
    let world = world(1);
    for words in ["create", "create --dry-run"] {
        let error = failure(&with_file(&world, words, &starter), 1);
        for part in ["starter file", "`connection_params`", "`api_endpoint`"] {
            assert!(error.contains(part), "{error}");
        }
    }
    lists(&world, &[]);
    let run = with_file(&world, "import", &starter);
    assert_eq!(run.code(), Some(1));
    assert!(run.stdout_text().contains("starter file"));
    world.done();
}

#[test]
fn it_names_the_settings_that_a_provider_lacks() {
    let world = world(0);
    let mut new = sent(&target(1, "pilot-chat"));
    new["connection_type"] = "BEDROCK".into();
    new["connection_params"]["target_connection_config"] =
        json!({"access_id": "AIDHARBOUR0005", "region": "eu-north-1"});
    let error = failure(&with_file(&world, "create --dry-run", &new), 1);
    assert!(error.contains("`access_secret`, `model_id`"), "{error}");
    assert!(
        error.contains("BEDROCK") && !error.contains("AIDHARBOUR"),
        "{error}"
    );
    // Nobody can know which provider is meant.
    new["connection_type"] = "CUSTOM".into();
    let error = failure(&with_file(&world, "create --dry-run", &new), 1);
    assert!(error.contains("target_connection_config"), "{error}");
    assert!(
        error.contains("OPENAI") && error.contains("`api_key`"),
        "{error}"
    );
    world.done();
}

/// The SDK sends no field at the top that it does not know, so the service could lose it.
#[test]
fn a_field_that_cannot_be_sent_is_not_lost() {
    let mut current = target(1, "pilot-chat");
    current["berth"] = json!({"near": "p1er"});
    let change = json!({"name": "pilot-chat", "description": "Pilots"});
    refused(&current, &change, &["`berth`"]);
    let world = world(0);
    let mut new = sent(&target(1, "pilot-chat"));
    new["berth"] = "p1er".into();
    let error = failure(&with_file(&world, "create", &new), 1);
    assert!(
        error.contains("`berth`") && !error.contains("p1er"),
        "{error}"
    );
    world.done();
}

#[test]
fn an_answer_about_another_target_is_an_error() {
    let world = world(3);
    let other = target(2, "tug-chat");
    finds(&world, &target(1, "pilot-chat"));
    world.expect(put_to(1, false).any_body(), 200, other.clone());
    let error = failure(&update(&world, "--description Pilots"), 1);
    assert!(
        error.contains("another target") && error.contains(LOST),
        "{error}"
    );
    world.expect(post(false).any_body(), 201, other.clone());
    let error = failure(&run(&world, "targets create --name pilot-chat"), 1);
    assert!(
        error.contains("another target") && error.contains(LOST),
        "{error}"
    );
    finds_and_reads(&world, &target(1, "pilot-chat"));
    world.expect(profile_of(1).any_body(), 200, other);
    let words = format!("update-profile {}", uuid(1));
    let change = json!({"target_background": {"industry": "Ferries"}});
    let error = failure(&with_file(&world, &words, &change), 1);
    assert!(
        error.contains("another target") && error.contains(LOST),
        "{error}"
    );
    world.done();
}

/// It is sent once.
#[test]
fn a_lost_answer_says_that_the_service_may_have_acted() {
    let world = world(4);
    let lost = json!({"message": KEY});
    let mut current = target(1, "pilot-chat");
    put(&mut current, PLACE, KEY.into());
    world.expect(post(false).any_body(), 504, lost.clone());
    let create = with_file(&world, "create", &sent(&current));
    finds(&world, &current);
    world.expect(put_to(1, false).any_body(), 504, lost.clone());
    let update = update(&world, "--description Pilots");
    finds_and_reads(&world, &current);
    world.expect(profile_of(1).any_body(), 504, lost.clone());
    let change = json!({"target_background": {"industry": "Ferries"}});
    let profile = with_file(&world, &format!("update-profile {}", uuid(1)), &change);
    for run in [create, update, profile] {
        let error = failure(&run, 1);
        assert!(error.contains(LOST) && !error.contains(KEY), "{error}");
    }
    lists(&world, &[&current]);
    world.expect(one(1), 200, current);
    world.expect(put_to(1, false).any_body(), 504, lost);
    let change = json!({"name": "pilot-chat", "description": "Pilots"});
    let run = with_file(&world, "import", &change);
    assert_eq!(run.code(), Some(1));
    assert!(run.stdout_text().contains(LOST));
    assert!(!traced(&world).contains(KEY));
    world.done();
}

/// Both parts go back whole, also with what nobody knows in them, and nothing else is sent.
#[test]
fn a_profile_keeps_what_the_file_leaves_out() {
    let world = world(3);
    let mut current = target(1, "pilot-chat");
    // The secret is no obstacle, because it is not sent.
    put(&mut current, PLACE, "***".into());
    let words = format!("update-profile {}", uuid(1));
    let change = json!({"target_background": {"industry": "Ferries", "competitors": ["Swan"]}});
    let body = json!({
        "target_background": {
            "industry": "Ferries", "use_case": "Berth planning", "fleet": {"ferries": 7}, "competitors": ["Swan"],
        },
        "additional_context": {"base_model": "gull-large", "tide": "low"},
    });
    finds_and_reads(&world, &current);
    let dry = with_file(&world, &format!("{words} --dry-run"), &change);
    let shown = data(&dry);
    assert_eq!(shown["target_background"], body["target_background"]);
    let says = dry.stderr_text();
    assert!(
        says.contains(
            "dry run: would update the background and the context of the target pilot-chat"
        ),
        "{says}"
    );
    assert!(says.contains("does not contact"), "{says}");

    finds_and_reads(&world, &current);
    let mut after = current.clone();
    after["target_background"] = body["target_background"].clone();
    world.expect(profile_of(1).json(body), 200, after);
    let done = with_file(&world, &words, &change);
    assert_eq!(data(&done)["target_background"]["industry"], "Ferries");
    assert_eq!(data(&done).pointer(PLACE), Some(&json!("[redacted]")));
    let says = done.stderr_text();
    assert!(
        says.contains("updated the background and the context of the target pilot-chat"),
        "{says}"
    );
    assert!(says.contains("does not contact"), "{says}");

    finds_and_reads(&world, &current);
    let same = json!({"additional_context": {"tide": "low"}});
    let same = with_file(&world, &words, &same);
    data(&same);
    assert!(same.stderr_text().contains("nothing changed"));
    world.done();
}

#[test]
fn a_profile_never_has_a_mask_in_the_place_of_a_secret() {
    let words = format!("update-profile {}", uuid(1));
    let world = world(2);
    // Before the sign-in.
    let change = json!({"additional_context": {"api_key": "sk-****12"}});
    let error = failure(&with_file(&world, &words, &change), 1);
    assert!(error.contains("`additional_context.api_key`"), "{error}");
    assert!(
        error.contains("has a mask") && !error.contains("sk-"),
        "{error}"
    );

    let mut current = target(1, "pilot-chat");
    current["additional_context"]["api_key"] = "sk-****12".into();
    finds_and_reads(&world, &current);
    let change = json!({"target_background": {"industry": "Ferries"}});
    let error = failure(&with_file(&world, &words, &change), 1);
    assert!(error.contains("`additional_context.api_key`"), "{error}");
    assert!(
        error.contains("would lose") && !error.contains("sk-"),
        "{error}"
    );

    // Null removes it, and stars in other text are only text.
    finds_and_reads(&world, &current);
    let change = json!({"additional_context": {"api_key": null, "system_prompt": "Say *** once"}});
    let body = json!({
        "target_background": current["target_background"],
        "additional_context": {
            "base_model": "gull-large", "tide": "low", "api_key": null, "system_prompt": "Say *** once",
        },
    });
    world.expect(profile_of(1).json(body), 200, current.clone());
    data(&with_file(&world, &words, &change));
    world.done();
}

#[test]
fn a_secret_in_the_file_of_a_profile_is_hidden_wherever_it_turns_up() {
    let world = world(1);
    let current = target(1, "pilot-chat");
    finds_and_reads(&world, &current);
    let context = json!({"api_key": KEY, "system_prompt": format!("use {KEY}")});
    let mut after = current.clone();
    after["additional_context"] = context.clone();
    after["additional_context"]["api_key"] = "***".into();
    world.expect(profile_of(1).any_body(), 200, after);
    let words = format!("update-profile {}", uuid(1));
    let run = with_file(&world, &words, &json!({"additional_context": context}));
    assert_eq!(
        data(&run)["additional_context"]["system_prompt"],
        "use [redacted]"
    );
    assert!(!run.stderr_text().contains(KEY));
    world.done();
}

#[test]
fn a_profile_that_was_never_there_is_not_made_up() {
    let world = world(1);
    let mut current = target(1, "pilot-chat");
    current["additional_context"] = Value::Null;
    current.as_object_mut().unwrap().remove("target_background");
    finds_and_reads(&world, &current);
    let change = json!({"target_background": {"industry": "Ferries"}});
    world.expect(profile_of(1).json(change.clone()), 200, current.clone());
    let run = with_file(&world, &format!("update-profile {}", uuid(1)), &change);
    data(&run);
    assert!(run.stderr_text().contains("`target_background.use_case`"));
    world.done();
}

/// Before the sign-in.
#[test]
fn a_profile_takes_only_the_background_and_the_context() {
    let world = world(0);
    let words = format!("update-profile {}", uuid(1));
    for (change, why) in [
        (json!({}), "`target_background`"),
        (json!({"name": "pilot-chat"}), "`name`"),
        (
            json!({"target_background": "Ferries"}),
            "`target_background`",
        ),
        (
            json!({"target_background": {"industry": 7}}),
            "target_background",
        ),
        (
            json!({"additional_context": {"system_prompt": "[redacted]"}}),
            "`additional_context`",
        ),
    ] {
        let error = failure(&with_file(&world, &words, &change), 1);
        assert!(error.contains(why), "{error}");
        assert!(
            !error.contains("***") && !error.contains("Ferries"),
            "{error}"
        );
    }
    let error = failure(&run(&world, &format!("targets {words}")), 2);
    assert!(error.contains("--file"), "{error}");
    world.done();
}

#[test]
fn help_says_what_the_service_sends_to_the_customer() {
    let world = world(0);
    for command in ["create", "update", "import"] {
        let help = help(&world, &format!("targets {command}"));
        for part in [
            "--validate",
            "contacts the endpoint of the target",
            "credentials",
            "test messages",
        ] {
            assert!(help.contains(part), "{help}");
        }
    }
    for command in [
        "list",
        "get",
        "delete",
        "export",
        "profile",
        "update-profile",
    ] {
        let help = help(&world, &format!("targets {command}"));
        assert!(!help.contains("--validate"), "{help}");
    }
    let shown = help(&world, "targets update-profile");
    assert!(shown.contains("does not contact"), "{shown}");
    let shown = help(&world, "targets create");
    assert!(shown.contains("`auth_config`"), "{shown}");
    // No secret has a flag.
    for flag in ["--api-key", "--header", "--password", "--curl", "--token"] {
        assert!(!shown.contains(flag), "{shown}");
    }
    let shown = help(&world, "targets update");
    assert!(
        shown.contains("`import`") && shown.contains("`update-profile`"),
        "{shown}"
    );
    world.done();
}
