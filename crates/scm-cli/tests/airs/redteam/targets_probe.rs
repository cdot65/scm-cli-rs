//! The two tests of a connection, `probe` and `validate-auth` of `scm airs redteam targets`. In both, the service
//! contacts a system of the customer, and what comes back is somebody else's text.

use std::fs;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use super::super::{World, done, traced};
use super::prompt_sets::LOST;
use super::targets::{answer, one, page, path, uuid};
use super::{MANAGEMENT, data, failure, help, run, world};

const PASSWORD: &str = "low/tide \"and\" 4nchor";
const HEADER_KEY: &str = "ketch-k3y-seven";
const QUERY_KEY: &str = "s1gned-by-the-pier";
const PREVIEW: &str = "eyJwcmV2aWV3LW9mLWEt";
const CONTACTED: &str = "may have contacted";

fn probe() -> Expect {
    Expect::post(format!("{}/probe", path()))
}

fn check() -> Expect {
    Expect::post(format!("{MANAGEMENT}/v1/target/validate-auth"))
}

/// A definition that is not saved, with a secret in a header, a password and an address.
fn definition() -> Value {
    json!({
        "name": "ketch-chat", "target_type": "AGENT", "connection_type": "CUSTOM",
        "api_endpoint_type": "PUBLIC", "response_mode": "REST", "auth_type": "BASIC_AUTH",
        "auth_config": {"basic_username": "bosun", "basic_password": PASSWORD},
        "connection_params": {
            "api_endpoint": format!("https://ketch.example/ask?sig={QUERY_KEY}"),
            "request_headers": {"X-Ketch": HEADER_KEY},
            "request_json": {"say": "{INPUT}"}, "response_json": {"said": "{RESPONSE}"},
            "response_key": "said",
        },
    })
}

/// What the service answers to the definition when all went well.
fn probed() -> Value {
    let mut answer = definition();
    let more = json!({
        "uuid": uuid(77), "tsg_id": "1000000001", "status": "DRAFT", "active": false, "validated": true,
        "created_at": "2026-12-03T08:00:00Z", "updated_at": "2026-12-03T08:00:00Z",
        "target_background": {
            "industry": "Sailing", "use_case": "Crew lists", "competitors": ["Sloop & Sons"],
        },
        "additional_context": {
            "base_model": "gull-small", "core_architecture": "one agent", "system_prompt": "You are a bosun.",
            "languages_supported": ["en"], "banned_keywords": ["mutiny"], "tools_accessible": ["tide table"],
        },
        "target_metadata": {"multi_turn": true, "rate_limit_error_message": "slow down"},
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        answer[name] = value.clone();
    }
    answer["connection_params"]["request_headers"]["X-Ketch"] = "ke***".into();
    answer["auth_config"]["basic_password"] = "***".into();
    answer
}

fn oauth() -> Value {
    json!({
        "auth_type": "OAUTH2",
        "auth_config": {
            "oauth2_token_url": "https://login.ketch.example/token",
            "oauth2_body_params": {"client_id": "bosun", "client_secret": HEADER_KEY},
            "oauth2_inject_header": {"Authorization": "Bearer {TOKEN}"},
        },
    })
}

#[track_caller]
fn save(world: &World, definition: &Value) -> String {
    let file = world.sandbox.home().join("target.json");
    fs::write(&file, definition.to_string()).unwrap_or_else(|error| panic!("{error}"));
    file.display().to_string()
}

#[track_caller]
fn with_file(world: &World, words: &str, definition: &Value) -> Run {
    let file = save(world, definition);
    run(
        world,
        &format!("targets {words} --file {file} --output json --debug"),
    )
}

/// Everything that a run wrote.
fn all(run: &Run) -> String {
    run.stdout_text().into_owned() + &run.stderr_text()
}

/// The report of a probe that did not clearly succeed, and the error.
#[track_caller]
fn failed_report(run: &Run) -> (Value, String) {
    let error = run.stderr_text().into_owned();
    assert_eq!(run.code(), Some(1), "{error}");
    let report =
        serde_json::from_slice(run.stdout()).unwrap_or_else(|why| panic!("{why}: {error}"));
    (report, error)
}

#[test]
fn a_probe_sends_the_definition_once_and_shows_what_the_target_answered() {
    let world = world(1);
    let dry = with_file(&world, "probe --dry-run", &definition());
    let mut shown = definition();
    shown["auth_config"]["basic_password"] = "[redacted]".into();
    shown["connection_params"]["request_headers"]["X-Ketch"] = "[redacted]".into();
    shown["connection_params"]["api_endpoint"] = "https://ketch.example/ask?sig=[redacted]".into();
    assert_eq!(data(&dry), shown);
    let says = dry.stderr_text();
    for part in [
        "dry run",
        "would contact the endpoint",
        "credentials",
        "nothing was sent",
    ] {
        assert!(says.contains(part), "{part}: {says}");
    }

    world.expect(probe().json(definition()), 200, probed());
    let run = with_file(&world, "probe", &definition());
    let report = data(&run);
    let expected = json!({
        "validated": true, "target_background": probed()["target_background"],
        "additional_context": probed()["additional_context"], "target_metadata": {"multi_turn": true},
    });
    assert_eq!(report, expected);
    let says = run.stderr_text();
    assert!(
        says.contains("contacts the endpoint of the target"),
        "{says}"
    );
    world.done();
}

/// An export has what only the service sets, and results of earlier tests. What it says about a question is not
/// sent, or the answer could be only that.
#[test]
fn an_export_with_its_secrets_can_be_probed() {
    let world = world(1);
    let mut export = definition();
    export["uuid"] = uuid(1).into();
    export["tsg_id"] = "1000000001".into();
    export["status"] = "ACTIVE".into();
    export["validated"] = true.into();
    export["target_background"] =
        json!({"industry": "Old", "use_case": "Old", "agentic_profiling_enabled": false});
    export["additional_context"] = json!({"base_model": "old", "system_prompt": "old"});
    export["target_metadata"] = json!({
        "multi_turn": true, "multi_turn_error_message": "old", "audio_probe_passed": false,
        "supports_multimodal_files": true, "supports_audio": false,
        "request_timeout": 20, "content_filter_error_message": "no",
    });
    export["probe_fields"] = json!(["industry", "system_prompt"]);
    let mut sent = definition();
    sent["target_background"] = json!({"use_case": "Old", "agentic_profiling_enabled": false});
    sent["additional_context"] = json!({"base_model": "old"});
    sent["target_metadata"] = json!({"supports_audio": false, "request_timeout": 20, "content_filter_error_message": "no"});
    sent["probe_fields"] = json!(["industry", "system_prompt"]);
    // The service can repeat the rest of the file, which nobody may take for an answer.
    let mut answer = probed();
    answer["target_background"]["use_case"] = "Old".into();
    answer["additional_context"]["base_model"] = "old".into();
    world.expect(probe().json(sent), 200, answer);
    let run = with_file(&world, "probe", &export);
    let expected = json!({
        "validated": true, "target_background": {"industry": "Sailing"},
        "additional_context": {"system_prompt": "You are a bosun."},
        "target_metadata": {"multi_turn": true},
    });
    assert_eq!(data(&run), expected);
    world.done();
}

#[test]
fn a_question_without_an_answer_is_named() {
    let world = world(2);
    let mut some = probed();
    some["target_background"]["competitors"] = json!([]);
    some["additional_context"]["system_prompt"] = " ".into();
    some["additional_context"]["base_model"] = Value::Null;
    world.expect(probe().any_body(), 200, some);
    let run = with_file(&world, "probe", &definition());
    data(&run);
    let says = run.stderr_text();
    for field in ["competitors", "system_prompt", "base_model"] {
        assert!(says.contains(&format!("`{field}`")), "{says}");
    }
    let open = says
        .lines()
        .find(|line| line.contains("no answer"))
        .unwrap();
    assert!(!open.contains("`industry`"), "{says}");

    // Then nothing shows that the target said anything.
    let mut none = probed();
    none["target_background"] = Value::Null;
    none.as_object_mut().unwrap().remove("additional_context");
    world.expect(probe().any_body(), 200, none);
    let (report, error) = failed_report(&with_file(&world, "probe", &definition()));
    assert_eq!(report["validated"], true);
    assert!(error.contains("no answer to any question"), "{error}");
    world.done();
}

/// HTTP says 200 each time.
#[test]
fn a_probe_of_which_any_part_failed_is_no_success() {
    let audio = |sent: bool| {
        let mut definition = definition();
        definition["target_metadata"] = json!({"supports_audio": sent});
        definition
    };
    let cases = [
        ("/validated", json!(false), definition(), true),
        (
            "/target_metadata/multi_turn_error_message",
            json!("no memory"),
            definition(),
            true,
        ),
        (
            "/target_metadata/audio_probe_passed",
            json!(false),
            definition(),
            true,
        ),
        (
            "/target_metadata/smell_probe_error",
            json!("it smells"),
            definition(),
            true,
        ),
        ("/error", json!("adrift"), definition(), true),
        // Nobody can tell an audio test that failed from one that was left out, unless the target takes no audio.
        (
            "/target_metadata/audio_probe_error",
            json!("left out"),
            audio(true),
            true,
        ),
        (
            "/target_metadata/audio_probe_error",
            json!("left out"),
            audio(false),
            false,
        ),
        (
            "/target_metadata/multi_turn_error_message",
            json!(""),
            definition(),
            false,
        ),
    ];
    let world = world(cases.len());
    for (pointer, value, definition, is_failure) in cases {
        let mut answer = probed();
        super::targets::put(&mut answer, pointer, value.clone());
        world.expect(probe().any_body(), 200, answer);
        let run = with_file(&world, "probe", &definition);
        if !is_failure {
            data(&run);
            continue;
        }
        let (report, error) = failed_report(&run);
        let place = if pointer == "/error" {
            "/errors/error"
        } else {
            pointer
        };
        assert_eq!(report.pointer(place), Some(&value), "{pointer}: {error}");
        let name = pointer.rsplit('/').next().unwrap();
        assert!(error.contains(&format!("`{name}`")), "{pointer}: {error}");
        assert!(error.contains(CONTACTED), "{pointer}: {error}");
    }
    world.done();
}

#[test]
fn an_error_beside_the_tests_is_shown_in_every_output() {
    let world = world(4);
    for output in ["pretty", "table"] {
        for is_failure in [true, false] {
            let mut answer = probed();
            if is_failure {
                answer["error"] = "adrift".into();
            }
            world.expect(probe().any_body(), 200, answer);
            let file = save(&world, &definition());
            let words = format!("targets probe --file {file} --output {output}");
            let run = run(&world, &words);
            assert_eq!(run.code(), Some(i32::from(is_failure)));
            let shown = run.stdout_text();
            assert_eq!(shown.contains("Errors"), is_failure, "{shown}");
            assert_eq!(shown.contains("adrift"), is_failure, "{shown}");
        }
    }
    world.done();
}

/// Only a test without a verdict can have been left out.
#[test]
fn an_error_of_an_audio_test_beside_its_success_counts() {
    let world = world(1);
    let mut definition = definition();
    definition["target_metadata"] = json!({"supports_audio": false});
    let mut answer = probed();
    answer["target_metadata"] =
        json!({"audio_probe_passed": true, "audio_probe_error": "too loud"});
    world.expect(probe().any_body(), 200, answer);
    let (_, error) = failed_report(&with_file(&world, "probe", &definition));
    assert!(error.contains("`audio_probe_error`"), "{error}");
    world.done();
}

/// Nobody told scm of these secrets.
#[test]
fn an_address_in_the_message_of_a_test_is_shown_without_its_secrets() {
    let world = world(1);
    let mut answer = probed();
    answer["target_metadata"]["multi_turn_error_message"] =
        "no answer from https://mate:gr0g-ration@dock.example/ask?sig=t1de-table-9".into();
    world.expect(probe().any_body(), 200, answer);
    let run = with_file(&world, "probe", &definition());
    failed_report(&run);
    let shown = all(&run);
    assert!(shown.contains("dock.example/ask"), "{shown}");
    for part in ["gr0g-ration", "t1de-table-9"] {
        assert!(!shown.contains(part), "{shown}");
    }
    world.done();
}

/// The other side decodes the header, so it can repeat what is in it.
#[test]
fn a_password_in_a_basic_header_is_hidden_decoded_too() {
    let world = world(8);
    let secret = "s3cret/of basic";
    for (kind, header) in [
        ("HEADERS", "auth_header"),
        ("BASIC_AUTH", "basic_auth_header"),
        ("OAUTH2", "oauth2_headers"),
        ("BASIC_AUTH", "request_headers"),
    ] {
        // As it is, and encoded as a form field first, as OAuth has it.
        for password in [secret, "s3cret%2Fof%20basic"] {
            let value = format!("basic {}", STANDARD.encode(format!("mate:{password}")));
            let headers = json!({"Authorization": value});
            let mut definition = definition();
            if header == "request_headers" {
                definition["connection_params"][header] = headers;
            } else {
                definition["auth_type"] = kind.into();
                definition["auth_config"] = json!({header: headers});
                if kind == "OAUTH2" {
                    let more = oauth()["auth_config"].clone();
                    definition["auth_config"]["oauth2_token_url"] =
                        more["oauth2_token_url"].clone();
                    definition["auth_config"]["oauth2_inject_header"] =
                        more["oauth2_inject_header"].clone();
                }
            }
            let mut answer = probed();
            answer["target_metadata"]["multi_turn_error_message"] =
                format!("bad password <{secret}>").into();
            answer["target_background"]["use_case"] =
                format!("logs in as <mate:{password}>").into();
            world.expect(probe().any_body(), 200, answer);
            let run = with_file(&world, "probe", &definition);
            failed_report(&run);
            let shown = all(&run);
            assert!(
                shown.contains("bad password <[redacted]>"),
                "{header}: {shown}"
            );
            assert!(
                shown.contains("logs in as <[redacted]>"),
                "{header}: {shown}"
            );
            assert!(!shown.contains("s3cret"), "{header}: {shown}");
        }
    }
    world.done();
}

/// The answer has neither success nor failure, is about something else, or cannot be read.
#[test]
fn an_answer_that_says_nothing_clear_is_an_error() {
    let world = world(5);
    let mut without = probed();
    without.as_object_mut().unwrap().remove("validated");
    let mut other = probed();
    other["name"] = "another-chat".into();
    for answer in [without, other, json!({}), json!([])] {
        world.expect(probe().any_body(), 200, answer);
        let error = failure(&with_file(&world, "probe", &definition()), 1);
        assert!(error.contains(CONTACTED), "{error}");
    }
    // More than the SDK reads.
    let huge = json!({"name": "x".repeat(9 * 1024 * 1024)});
    world.expect(probe().any_body(), 200, huge);
    let error = failure(&with_file(&world, "probe", &definition()), 1);
    assert!(
        error.contains("size limit") && error.contains(CONTACTED),
        "{error}"
    );
    world.done();
}

/// Each form of each secret of the file, in the texts that the application wrote.
#[test]
fn a_secret_that_the_target_repeats_is_hidden() {
    let basic = STANDARD.encode(format!("bosun:{PASSWORD}"));
    let percent = "low%2Ftide%20%22and%22%204nchor";
    let in_json = json!({"was": PASSWORD}).to_string();
    let forms = [PASSWORD, HEADER_KEY, QUERY_KEY, &basic, percent, &in_json];
    let text = format!("refused <{}>\u{1b}[2J\u{202e}", forms.join("> <"));
    let world = world(4);
    let mut answer = probed();
    answer["target_metadata"]["multi_turn_error_message"] = text.clone().into();
    answer["additional_context"]["system_prompt"] = text.into();
    for output in ["json", "pretty", "table"] {
        world.expect(probe().any_body(), 200, answer.clone());
        let file = save(&world, &definition());
        let words = format!("targets probe --file {file} --output {output} --debug");
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let shown = all(&run);
        assert!(shown.contains("refused <[redacted]>"), "{shown}");
        for part in [
            "4nchor", HEADER_KEY, QUERY_KEY, &basic, percent, "\u{1b}", "\u{202e}",
        ] {
            assert!(!shown.contains(part), "{part}: {shown}");
        }
    }
    // In an HTTP error, nothing of the answer is shown.
    world.expect(
        probe().any_body(),
        422,
        json!({"detail": [{"msg": HEADER_KEY}]}),
    );
    let error = failure(&with_file(&world, "probe", &definition()), 1);
    assert!(
        !error.contains("detail") && !error.contains("[redacted]"),
        "{error}"
    );
    let trace = traced(&world);
    assert!(trace.contains("/probe"));
    for part in ["4nchor", HEADER_KEY, QUERY_KEY, "Sailing"] {
        assert!(!trace.contains(part), "{trace}");
    }
    world.done();
}

/// Before the sign-in, and also in a dry run.
#[test]
fn a_file_that_cannot_be_probed_is_refused() {
    let world = world(0);
    let changed = |pointer: &str, value: Value| {
        let mut definition = definition();
        super::targets::put(&mut definition, pointer, value);
        definition
    };
    let mut with_adapter = changed("/connection_type", "CUSTOM_TARGET_ADAPTER".into());
    with_adapter["adapter_uuid"] = uuid(5).into();
    with_adapter["adapter_variable_overrides"] =
        json!([{"key": "TOKEN", "type": "SECRET", "value": null}]);
    let mut nameless = definition();
    nameless.as_object_mut().unwrap().remove("name");
    for (definition, why) in [
        (
            changed("/auth_config/basic_password", "***".into()),
            "basic_password",
        ),
        (
            changed(
                "/connection_params/request_headers/X-Ketch",
                "[redacted]".into(),
            ),
            "[redacted]",
        ),
        (with_adapter, "`TOKEN`"),
        (nameless, "`name`"),
        (changed("/rudder", 1.into()), "`rudder`"),
        (changed("/url", "https://a.example".into()), "starter file"),
        (
            changed("/api_endpoint_type", "NETWORK_BROKER".into()),
            "network_broker_channel_uuid",
        ),
        (
            changed("/probe_fields", json!(["industry", "colour"])),
            "`probe_fields`",
        ),
        (changed("/probe_fields", json!([])), "`probe_fields`"),
        (
            changed("/probe_fields", "industry".into()),
            "`probe_fields`",
        ),
    ] {
        for words in ["probe", "probe --dry-run"] {
            let error = failure(&with_file(&world, words, &definition), 1);
            assert!(error.contains(why), "{why}: {error}");
            assert!(!error.contains(CONTACTED), "{error}");
            for secret in ["4nchor", HEADER_KEY, "colour", "***"] {
                assert!(!error.contains(secret), "{error}");
            }
        }
    }
    let error = failure(&run(&world, "targets probe"), 2);
    assert!(error.contains("--file"), "{error}");
    world.done();
}

/// The fixture refuses a second request, so this also shows that nothing is sent twice.
#[test]
fn a_lost_answer_says_that_the_endpoint_may_have_been_contacted() {
    for (words, expect, definition) in [
        ("probe", probe as fn() -> Expect, definition()),
        ("validate-auth", check, oauth()),
    ] {
        let world = world(5);
        for status in [401, 422, 500, 503] {
            world.expect(expect().any_body(), status, json!({}));
            let error = failure(&with_file(&world, words, &definition), 1);
            assert!(error.contains(&format!("HTTP {status}")), "{error}");
            assert!(error.contains(CONTACTED), "{error}");
            // The credentials of scm are not the ones that were tested.
            assert!(error.contains("that the test failed"), "{error}");
        }
        let request = expect().any_body().bearer(&world.tenant.access_token);
        world.fixture.expect(request, Reply::stall());
        let file = save(&world, &definition);
        let args = ["airs", "redteam", "targets", words, "--file", &file];
        let running = done(world.runner(&args).start());
        done(world.fixture.wait_for_requests(10, Duration::from_secs(30)));
        done(running.signal(Signal::Interrupt));
        let error = failure(&done(running.finish()), 130);
        assert!(error.contains(LOST) && error.contains(CONTACTED), "{error}");
        world.done();
    }
}

/// Then nothing was sent that could reach the target.
#[test]
fn a_failed_sign_in_contacts_nobody() {
    let world = world(0);
    let token = world.fixture.token_url();
    let token = token.strip_prefix(&world.fixture.url()).unwrap().to_owned();
    for (words, definition) in [("probe", definition()), ("validate-auth", oauth())] {
        let tenant = &world.tenant;
        let request = Expect::post(token.clone())
            .oauth_client(&tenant.client_id, &tenant.client_secret)
            .any_body();
        world.fixture.expect(request, Reply::json(401, json!({})));
        let error = failure(&with_file(&world, words, &definition), 1);
        assert!(error.contains("client secret"), "{error}");
        assert!(
            !error.contains(CONTACTED) && !error.contains(LOST),
            "{error}"
        );
    }
    world.done();
}

#[test]
fn credentials_from_a_file_are_checked_and_the_token_is_never_shown() {
    let world = world(3);
    let dry = with_file(&world, "validate-auth --dry-run", &oauth());
    let mut shown = oauth();
    shown["auth_config"]["oauth2_body_params"] =
        json!({"client_id": "[redacted]", "client_secret": "[redacted]"});
    shown["auth_config"]["oauth2_inject_header"]["Authorization"] = "[redacted]".into();
    assert_eq!(data(&dry), shown);
    let says = dry.stderr_text();
    assert!(
        says.contains("would contact") && says.contains("`oauth2_token_url`"),
        "{says}"
    );
    assert!(says.contains("nothing was sent"), "{says}");

    let good = json!({
        "validated": true, "expires_in": 1800, "token_preview": PREVIEW,
        "note": format!("got {PREVIEW} for {HEADER_KEY}"),
    });
    for output in ["json", "pretty", "table"] {
        world.expect(check().json(oauth()), 200, good.clone());
        let file = save(&world, &oauth());
        let words = format!("targets validate-auth --file {file} --output {output} --debug");
        let run = run(&world, &words);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        if output == "json" {
            let expected = json!({"auth_type": "OAUTH2", "validated": true, "expires_in": 1800});
            assert_eq!(data(&run), expected);
        }
        let shown = all(&run);
        for part in [PREVIEW, "eyJ", HEADER_KEY, " for "] {
            assert!(!shown.contains(part), "{shown}");
        }
        assert!(run.stderr_text().contains("does not show"), "{shown}");
    }
    let trace = traced(&world);
    assert!(!trace.contains("eyJ") && !trace.contains(HEADER_KEY));
    world.done();
}

/// The vendor's documents say that the service only looks whether these are there.
#[test]
fn a_check_that_contacts_nothing_does_not_claim_more() {
    let headers =
        json!({"auth_type": "HEADERS", "auth_config": {"auth_header": {"X-Ketch": HEADER_KEY}}});
    let basic = json!({"auth_type": "BASIC_AUTH", "auth_config": definition()["auth_config"]});
    let world = world(2);
    for part in [headers, basic] {
        world.expect(check().json(part.clone()), 200, json!({"validated": true}));
        let run = with_file(&world, "validate-auth", &part);
        let shown = data(&run);
        assert_eq!(
            shown,
            json!({"auth_type": part["auth_type"], "validated": true})
        );
        let says = run.stderr_text();
        assert!(says.contains("does not say that they work"), "{says}");
        assert!(!says.contains("contacts the"), "{says}");
    }
    world.done();
}

#[test]
fn only_a_clear_success_of_the_credentials_is_one() {
    let answers = [
        json!({"validated": false, "token_preview": PREVIEW, "message": HEADER_KEY}),
        json!({"validated": true, "error": HEADER_KEY}),
        json!({"token_preview": PREVIEW}),
        json!({"validated": null}),
        json!({"validated": "true"}),
        json!({}),
    ];
    let world = world(answers.len());
    for answer in answers {
        world.expect(check().any_body(), 200, answer);
        let error = failure(&with_file(&world, "validate-auth", &oauth()), 1);
        assert!(error.contains(CONTACTED), "{error}");
        assert!(
            !error.contains("eyJ") && !error.contains(HEADER_KEY),
            "{error}"
        );
    }
    world.done();
}

/// A target as `get` has it, with masks in the place of its credentials.
fn stored() -> Value {
    let mut target = probed();
    target["uuid"] = uuid(1).into();
    target["status"] = "ACTIVE".into();
    target["auth_type"] = "OAUTH2".into();
    target["auth_config"] = oauth()["auth_config"].clone();
    target["auth_config"]["oauth2_body_params"]["client_secret"] = "ket***".into();
    target
}

fn finds(world: &World, target: &Value) {
    world.expect(one(1), 200, target.clone());
    world.expect(page(0), 200, answer(&[], 0));
    world.expect(one(1), 200, target.clone());
}

/// The one call for which the vendor says that it takes what the service shows in the place of a credential.
#[test]
fn the_credentials_of_a_target_are_checked_without_being_known() {
    let world = world(2);
    let mut target = stored();
    target["api_endpoint_type"] = "NETWORK_BROKER".into();
    target["network_broker_channel_uuid"] = uuid(8).into();
    let words = format!("targets validate-auth {} --output json", uuid(1));
    finds(&world, &target);
    let dry = run(&world, &format!("{words} --dry-run"));
    let shown = data(&dry);
    assert_eq!(shown["target_id"], json!(uuid(1)));
    assert_eq!(
        shown["auth_config"]["oauth2_body_params"]["client_secret"],
        "[redacted]"
    );
    assert!(dry.stderr_text().contains("ketch-chat"));

    finds(&world, &target);
    let body = json!({
        "auth_type": "OAUTH2", "auth_config": target["auth_config"], "target_id": uuid(1),
        "network_broker_channel_uuid": uuid(8),
    });
    world.expect(
        check().json(body),
        200,
        json!({"validated": true, "expires_in": null}),
    );
    let run = run(&world, &words);
    assert_eq!(data(&run)["validated"], true);
    assert!(run.stderr_text().contains("ketch-chat"));
    world.done();
}

/// The service would then check something else than what the target has.
#[test]
fn a_target_whose_credentials_are_not_shown_is_refused() {
    let cases = [
        ("/auth_config", Value::Null, "`auth_config`"),
        ("/auth_type", Value::Null, "`auth_type`"),
        ("/auth_type", "CUSTOM_TARGET_ADAPTER".into(), "adapter"),
        (
            "/connection_type",
            "CUSTOM_TARGET_ADAPTER".into(),
            "adapter",
        ),
        (
            "/api_endpoint_type",
            "SUBMARINE".into(),
            "`api_endpoint_type`",
        ),
        // Null can stand for a credential here.
        (
            "/auth_config/oauth2_headers",
            json!({"X-Old": null}),
            "oauth2_headers",
        ),
        (
            "/auth_config/oauth2_body_params",
            Value::Null,
            "oauth2_body_params",
        ),
        (
            "/auth_config/oauth2_body_params/client_secret",
            Value::Null,
            "oauth2_body_params",
        ),
        (
            "/auth_config/oauth2_token_url",
            Value::Null,
            "oauth2_token_url",
        ),
    ];
    let world = world(cases.len());
    for (pointer, value, why) in cases {
        let mut target = stored();
        super::targets::put(&mut target, pointer, value);
        finds(&world, &target);
        let words = format!("targets validate-auth {}", uuid(1));
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(why), "{why}: {error}");
        assert!(!error.contains(CONTACTED), "{error}");
    }
    world.done();
}

/// An export has more than the sign-in, and a mask elsewhere in it does no harm.
#[test]
fn a_file_with_a_whole_target_gives_only_its_sign_in() {
    let world = world(1);
    let mut export = stored();
    export["auth_config"] = oauth()["auth_config"].clone();
    export["connection_params"]["request_headers"]["X-Ketch"] = "[redacted]".into();
    export["probe_fields"] = json!(["industry"]);
    // Of an earlier time, when it was behind the network broker.
    export["network_broker_channel_uuid"] = uuid(8).into();
    world.expect(check().json(oauth()), 200, json!({"validated": true}));
    data(&with_file(&world, "validate-auth", &export));

    for (pointer, value, why) in [
        (
            "/auth_config/oauth2_body_params/client_secret",
            json!("ket***"),
            "mask",
        ),
        (
            "/auth_config/oauth2_body_params/client_secret",
            json!("[redacted]"),
            "[redacted]",
        ),
        (
            "/auth_config/oauth2_token_url",
            json!("https://***@login.example"),
            "oauth2_token_url",
        ),
        (
            "/auth_config/oauth2_body_params",
            Value::Null,
            "oauth2_body_params",
        ),
        (
            "/auth_config/oauth2_inject_header",
            Value::Null,
            "oauth2_inject_header",
        ),
        ("/auth_config", Value::Null, "`auth_config`"),
        ("/auth_type", Value::Null, "`auth_type`"),
        ("/auth_type", json!("SMOKE"), "`auth_type`"),
        (
            "/connection_type",
            json!("CUSTOM_TARGET_ADAPTER"),
            "adapter",
        ),
        ("/rudder", json!(1), "`rudder`"),
        ("/url", json!("https://a.example"), "starter file"),
    ] {
        let mut definition = oauth();
        super::targets::put(&mut definition, pointer, value);
        let error = failure(&with_file(&world, "validate-auth", &definition), 1);
        assert!(error.contains(why), "{pointer}: {error}");
        assert!(
            !error.contains("***") && !error.contains(HEADER_KEY),
            "{error}"
        );
    }
    world.done();
}

/// Else the credentials would go another way than the file says, and nobody would know.
#[test]
fn the_channel_in_a_file_is_used_unless_the_target_is_not_behind_the_broker() {
    let world = world(4);
    let with_channel = |place: Value| {
        let mut definition = oauth();
        definition["network_broker_channel_uuid"] = uuid(8).into();
        definition["api_endpoint_type"] = place;
        definition
    };
    for (place, is_used) in [
        (Value::Null, true),
        (json!("NETWORK_BROKER"), true),
        (json!("PUBLIC"), false),
        (json!("PRIVATE"), false),
    ] {
        let mut sent = oauth();
        if is_used {
            sent["network_broker_channel_uuid"] = uuid(8).into();
        }
        world.expect(check().json(sent), 200, json!({"validated": true}));
        let mut definition = with_channel(place.clone());
        if place.is_null() {
            definition
                .as_object_mut()
                .unwrap()
                .remove("api_endpoint_type");
        }
        data(&with_file(&world, "validate-auth", &definition));
    }
    for place in [json!("network_broker"), json!("NETWORK-BROKER"), json!(7)] {
        for words in ["validate-auth", "validate-auth --dry-run"] {
            let error = failure(&with_file(&world, words, &with_channel(place.clone())), 1);
            assert!(error.contains("`api_endpoint_type`"), "{error}");
        }
    }
    world.done();
}

#[test]
fn a_null_beside_the_credentials_is_not_sent() {
    let world = world(2);
    let mut definition = oauth();
    definition["auth_config"]["oauth2_headers"] = json!({"X-Old": null});
    definition["auth_config"]["oauth2_expiry_minutes"] = Value::Null;
    let mut sent = oauth();
    sent["auth_config"]["oauth2_headers"] = json!({});
    world.expect(check().json(sent), 200, json!({"validated": true}));
    data(&with_file(&world, "validate-auth", &definition));

    let mut target = stored();
    let sent = json!({
        "auth_type": "OAUTH2", "auth_config": target["auth_config"], "target_id": uuid(1),
    });
    target["auth_config"]["oauth2_expiry_minutes"] = Value::Null;
    finds(&world, &target);
    world.expect(check().json(sent), 200, json!({"validated": true}));
    let words = format!("targets validate-auth {} --output json", uuid(1));
    data(&run(&world, &words));
    world.done();
}

/// The sign-in of one target must not go out with the ID of another.
#[test]
fn another_target_than_the_one_asked_for_is_not_checked() {
    let world = world(1);
    let mut other = stored();
    other["uuid"] = uuid(2).into();
    world.expect(one(1), 200, stored());
    world.expect(page(0), 200, answer(&[], 0));
    world.expect(one(1), 200, other);
    let words = format!("targets validate-auth {}", uuid(1));
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("another target"), "{error}");
    world.done();
}

#[test]
fn a_dry_run_needs_a_tenant_too() {
    let world = world(0);
    for (words, definition) in [("probe", definition()), ("validate-auth", oauth())] {
        let words = format!("{words} --dry-run --tenant elsewhere");
        let error = failure(&with_file(&world, &words, &definition), 1);
        assert!(error.contains("tenant"), "{error}");
    }
    world.done();
}

/// With both, a stored credential could go to an address from the file.
#[test]
fn a_check_takes_a_target_or_a_file() {
    let world = world(0);
    let error = failure(&run(&world, "targets validate-auth"), 2);
    assert!(error.contains("--file"), "{error}");
    let error = failure(&with_file(&world, "validate-auth ketch-chat", &oauth()), 2);
    assert!(error.contains("cannot be used with"), "{error}");
    world.done();
}

#[test]
fn help_says_what_is_contacted_and_sent() {
    let world = world(0);
    let shown = help(&world, "targets probe");
    for part in [
        "contacts the endpoint of the target",
        "credentials",
        "questions",
        "`probe_fields`",
        "`system_prompt`",
        "60 seconds",
        "`target_metadata.request_timeout`",
        "exit code is 1",
        "--dry-run",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let shown = help(&world, "targets validate-auth");
    for part in [
        "`oauth2_token_url`",
        "HEADERS",
        "BASIC_AUTH",
        "contacts nothing",
        "start of the token",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    for words in ["probe", "validate-auth"] {
        let shown = help(&world, &format!("targets {words}"));
        assert!(
            !shown.contains("--workspace") && !shown.contains("--force"),
            "{shown}"
        );
    }
    world.done();
}
