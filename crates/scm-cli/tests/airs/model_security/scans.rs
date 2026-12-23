//! `scm airs model-security scans`: what an outcome and a list say, the secrets in a model URI, and a scan that
//! may be billed.

use std::fs;
use std::time::Duration;

use scm_cli_test_harness::{Reply, Signal};

use super::*;

const PATH: &str = "/aims/data/v1/scans";
const LIST: &str = "scans list --output json";

/// A user name, a password with an encoded character, and values of a signed query. Some are too short to be
/// hidden everywhere.
const URI: &str =
    "https://tern-user:wade%2Fing-5@depot.example/hulls/kestrel.onnx?X-Sig=3f9a-ebbtide&n=Qz#Jx";
const SHOWN: &str =
    "https://[redacted]@depot.example/hulls/kestrel.onnx?X-Sig=[redacted]&n=[redacted]#[redacted]";
const SECRETS: [&str; 6] = [
    "tern-user",
    "wade%2Fing-5",
    "wade/ing-5",
    "3f9a-ebbtide",
    "Qz",
    "Jx",
];

fn scan(number: usize, outcome: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "model_uri": "s3://quay/kestrel.onnx", "owner": "pilot",
        "scan_origin": "MODEL_SECURITY_API", "security_group_uuid": uuid(900),
        "security_group_name": "lighthouse", "eval_outcome": outcome, "source_type": "S3",
        "channel": "API", "eval_summary": {"rules_failed": 2, "rules_passed": 5, "total_rules": 7},
        "tide": {"height": 3},
    })
}

/// The scan with something else in one field.
fn with(mut scan: Value, field: &str, value: impl Into<Value>) -> Value {
    scan[field] = value.into();
    scan
}

/// A scan whose message repeats what its URI has.
fn scan_with_secrets() -> Value {
    let scan = with(scan(1, "ERROR"), "model_uri", URI);
    let scan = with(scan, "error_code", "ACCESS_DENIED");
    with(
        scan,
        "error_message",
        "depot.example refused tern-user with wade/ing-5 and 3f9a-ebbtide",
    )
}

#[track_caller]
fn hides(text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
}

/// The debug traces of all runs.
pub(super) fn traced(world: &World) -> String {
    let folder = world.sandbox.home().join(".local/state/scm-cli/traces");
    let files = fs::read_dir(folder).unwrap_or_else(|error| panic!("{error}"));
    let texts = files.map(|file| {
        let path = file.unwrap_or_else(|error| panic!("{error}")).path();
        fs::read_to_string(path).unwrap_or_else(|error| panic!("{error}"))
    });
    texts.collect()
}

fn file(world: &World, body: &Value) -> String {
    let path = world.sandbox.home().join("scan.json");
    fs::write(&path, body.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path.to_string_lossy().into_owned()
}

fn answer(scans: &[Value], total: impl Into<Value>, capped: impl Into<Value>) -> Value {
    let mut answer = listed("scans", scans, total);
    let capped = capped.into();
    if !capped.is_null() {
        answer["count_capped"] = capped;
    }
    answer
}

fn new_scan() -> Value {
    json!({"model_uri": "s3://quay/kestrel.onnx", "security_group_uuid": uuid(900)})
}

fn flags() -> String {
    format!(
        "--model-uri s3://quay/kestrel.onnx --group-id {}",
        uuid(900)
    )
}

#[test]
fn a_scan_is_shown_with_its_outcome() {
    let world = world(3);
    let one = scan(1, "BLOCKED");
    world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, one.clone());
    let shown = data(&run(
        &world,
        &format!("scans get {} --output json", uuid(1)),
    ));
    assert_eq!(shown, one);
    world.expect(
        page(PATH, 0),
        200,
        answer(std::slice::from_ref(&one), 1, false),
    );
    assert_eq!(data(&run(&world, LIST)), json!([one]));
    world.expect(page(PATH, 0), 200, answer(&[one], 1, false));
    let table = run(&world, "scans list --output table");
    let table = table.stdout_text();
    for text in [
        "BLOCKED",
        "s3://quay/kestrel.onnx",
        "lighthouse",
        "2026-04-02T05:06:07Z",
    ] {
        assert!(table.contains(text), "{table}");
    }
    world.done();
}

#[test]
fn a_count_that_the_service_did_not_send_is_not_shown_as_0() {
    for summary in [json!({}), json!({"rules_passed": 5}), Value::Null] {
        let world = world(3);
        let one = with(scan(1, "ALLOWED"), "eval_summary", summary);
        let path = format!("{PATH}/{}", uuid(1));
        world.expect(Expect::get(&*path), 200, one.clone());
        let get = format!("scans get {}", uuid(1));
        assert_eq!(data(&run(&world, &format!("{get} --output json"))), one);
        world.expect(Expect::get(&*path), 200, one.clone());
        let pretty = run(&world, &get);
        let pretty = pretty.stdout_text();
        let failed = pretty.lines().find(|line| line.starts_with("Rules failed"));
        assert!(
            failed.is_some_and(|line| line.trim_end().ends_with('-')),
            "{pretty}"
        );
        world.expect(
            page(PATH, 0),
            200,
            answer(std::slice::from_ref(&one), 1, false),
        );
        assert_eq!(data(&run(&world, LIST)), json!([one]));
        world.done();
    }
}

#[test]
fn a_capped_total_is_not_taken_for_the_number_of_scans() {
    let scans: Vec<Value> = (0..103).map(|number| scan(number, "ALLOWED")).collect();
    // The first page may have no total, and the second may leave out that it is a cap, or what the cap is.
    for (cap, total, capped) in [
        (json!(100), Value::Null, json!(true)),
        (json!(100), Value::Null, Value::Null),
        (json!(100), json!(100), json!(true)),
        (json!(100), json!(100), json!(false)),
        (json!(100), json!(100), Value::Null),
        (Value::Null, json!(102), Value::Null),
        (Value::Null, json!(100), json!(false)),
    ] {
        let world = world(1);
        let why = format!("{cap}, then {total} and {capped}");
        world.expect(page(PATH, 0), 200, answer(&scans[..100], cap, true));
        world.expect(
            page(PATH, 100),
            200,
            answer(&scans[100..102], total, capped),
        );
        world.expect(
            page(PATH, 102),
            200,
            answer(&scans[102..], Value::Null, false),
        );
        world.expect(page(PATH, 103), 200, answer(&[], Value::Null, false));
        let run = run(&world, &format!("{LIST} --all"));
        assert_eq!(run.code(), Some(0), "{why}: {}", run.stderr_text());
        assert_eq!(data(&run).as_array().map(Vec::len), Some(103), "{why}");
        world.done();
    }
}

#[test]
fn a_part_of_the_scans_is_never_shown_as_the_whole() {
    let (a, b) = (scan(1, "ALLOWED"), scan(2, "BLOCKED"));
    let one = [a.clone()];
    for (why, pages) in [
        (
            "ends before its total",
            vec![answer(&one, 2, false), answer(&[], 2, false)],
        ),
        (
            "ends before its cap",
            vec![answer(&one, 2, true), answer(&[], 2, true)],
        ),
        ("sends more than its total", vec![answer(&[a, b], 1, false)]),
        ("has a cap that is no number", vec![answer(&one, 1.5, true)]),
        (
            "has no scans",
            vec![json!({"pagination": {"total_items": 0}})],
        ),
    ] {
        let world = world(1);
        for (skip, answer) in pages.into_iter().enumerate() {
            world.expect(page(PATH, skip), 200, answer);
        }
        let run = run(&world, &format!("{LIST} --all"));
        assert_eq!(run.code(), Some(1), "{why}: {}", run.stdout_text());
        assert_eq!(run.stdout_text(), "", "{why}");
        world.done();
    }
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(2);
    let request = page(PATH, 0)
        .query("eval_outcomes", "BLOCKED")
        .query("eval_outcomes", "ERROR")
        .query("source_types", "S3")
        .query("source_types", "GCS")
        .query("security_group_uuid", uuid(900))
        .query("supply_chain_security_group_uuid", uuid(901))
        .query("model_uuid", uuid(902))
        .query("model_version_uuid", uuid(903))
        .query("start_time", "2026-04-01T22:00:00Z")
        .query("end_time", "2026-04-03T00:00:00Z")
        .query("labels_query", "deck=upper");
    world.expect(request, 200, answer(&[], 0, false));
    let words = format!(
        "{LIST} --outcome BLOCKED --outcome ERROR --source-type S3 --source-type GCS --group-id {} \
         --supply-chain-group-id {} --model-id {} --model-version-id {} \
         --start 2026-04-02T00:00:00+02:00 --end 2026-04-03T00:00:00Z --labels-query deck=upper",
        uuid(900),
        uuid(901),
        uuid(902),
        uuid(903),
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    for (flag, value) in [
        ("--outcome", "FINE"),
        ("--source-type", "FTP"),
        ("--group-id", "lighthouse"),
        ("--supply-chain-group-id", "x"),
        ("--model-id", "x"),
        ("--model-version-id", "x"),
        ("--start", "2026-04-02"),
    ] {
        let error = failure(&run(&world, &format!("{LIST} {flag} {value}")), 2);
        assert!(error.contains(flag), "{error}");
    }
    world.expect(page(PATH, 0), 200, answer(&[], 0, false));
    assert_eq!(data(&run(&world, LIST)), json!([]));
    world.done();
}

#[test]
fn no_output_and_no_trace_has_the_secrets_of_a_model_uri() {
    let world = world(6);
    let one = scan_with_secrets();
    for format in ["json", "pretty", "table"] {
        world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, one.clone());
        world.expect(
            page(PATH, 0),
            200,
            answer(std::slice::from_ref(&one), 1, false),
        );
        for words in [format!("scans get {}", uuid(1)), "scans list".into()] {
            let run = run(&world, &format!("{words} --debug --output {format}"));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            hides(&run.stdout_text());
            hides(&run.stderr_text());
            assert!(run.stdout_text().contains(SHOWN), "{}", run.stdout_text());
        }
    }
    hides(&traced(&world));
    world.done();
}

/// What a list shows of the scans.
fn shown(scans: &[Value]) -> Value {
    let world = world(1);
    world.expect(page(PATH, 0), 200, answer(scans, scans.len(), false));
    let shown = data(&run(&world, LIST));
    world.done();
    shown
}

#[test]
fn ordinary_values_in_a_uri_do_not_change_what_other_fields_say() {
    let mut other = scan(1, "ALLOWED");
    other["uuid"] = "7c0d3600-0000-4000-8000-000000000001".into();
    other["model_uri"] = "https://pier.example/file/model.onnx".into();
    other["total_files_scanned"] = 736_001.into();
    other["file"] = "main".into();
    for uri in [
        "https://harbour.example/m.onnx?sv=2026-04-02&spr=https&sr=b&sig=Yx7ebbtide",
        "https://harbour.example/m.onnx?X-Amz-Expires=3600&X-Amz-Date=20260402T050607Z&x=ALLOWED",
        "https://harbour.example/m.onnx?type=model&response=uuid&path=file&n=2026#main",
        "https://harbour.example/m.onnx?st=2026-04-02T05%3A06%3A07Z&a=security_group&b=lighthouse",
    ] {
        let scans = shown(&[with(scan(2, "ALLOWED"), "model_uri", uri), other.clone()]);
        assert_eq!(scans[1], other, "{uri}");
        let uri = scans[0]["model_uri"].as_str().unwrap();
        assert!(uri.starts_with("https://harbour.example/m.onnx?"), "{uri}");
        assert!(uri.contains("=[redacted]"), "{uri}");
    }
}

#[test]
fn a_message_that_repeats_a_part_of_a_uri_does_not_show_a_secret() {
    for (uri, message, expected) in [
        // Too short, or too ordinary, to be hidden by itself.
        (
            "https://a.example/m?sig=Qz1",
            "no https://a.example/m?sig=Qz1",
            "no [redacted]",
        ),
        (
            "https://a.example/m?k=tide",
            "no https://a.example/m?k=tide",
            "no [redacted]",
        ),
        (
            "https://a.example/m?k=a%20b",
            "no https://a.example/m?k=a b",
            "no [redacted]",
        ),
        // The name says that it is a secret, or it looks like one.
        ("https://a.example/m?sig=tide", "no tide", "no [redacted]"),
        (
            "https://a.example/m?X-Amz-Signature=tide",
            "no tide",
            "no [redacted]",
        ),
        (
            "https://a.example/m?api_key=1234",
            "no 1234",
            "no [redacted]",
        ),
        (
            "https://a.example/m?x=ebb7tide",
            "no ebb7tide",
            "no [redacted]",
        ),
        (
            "https://a.example/m#ebb7tide",
            "no ebb7tide",
            "no [redacted]",
        ),
        // A short password, whatever is around it.
        (
            "https://wade:hunter2@h.example/k?by=a@b.example",
            "wade or hunter2",
            "[redacted] or [redacted]",
        ),
        (
            "https://wade:hunter2@h.example/k?by=a%40b.example",
            "wade or hunter2",
            "[redacted] or [redacted]",
        ),
        (
            " https://wade:hunter2@h.example/k",
            "wade or hunter2",
            "[redacted] or [redacted]",
        ),
        (
            " https://wade:hunter2@h.example/k",
            "https://h.example",
            "https://h.example",
        ),
        (
            "https://h.example/k?src=https://wade:hunter2@i.example",
            "wade or hunter2",
            "[redacted] or [redacted]",
        ),
        (
            "https://h.example/k?src=https%3A%2F%2Fwade%3Ahunter2%40i.example",
            "wade or hunter2",
            "[redacted] or [redacted]",
        ),
        (
            "https://wade:hun//ter2@h.example/k",
            "wade or hun//ter2",
            "[redacted] or [redacted]",
        ),
    ] {
        let one = with(scan(1, "ERROR"), "model_uri", uri);
        let scans = shown(&[with(one, "error_message", message)]);
        assert_eq!(scans[0]["error_message"], expected, "{uri}");
    }
}

#[test]
fn a_path_can_have_an_ampersand() {
    let world = world(0);
    let uri = "s3://quay/r&d/kestrel.onnx";
    let scans = shown(&[with(scan(1, "ALLOWED"), "model_uri", uri)]);
    assert_eq!(scans[0]["model_uri"], uri);
    let words = format!(
        "scans create --dry-run --output json --model-uri {uri} --group-id {}",
        uuid(900)
    );
    assert_eq!(data(&run(&world, &words))["model_uri"], uri);
    world.done();
}

#[test]
fn a_new_scan_can_have_a_uri_with_secrets_only_in_a_file() {
    let world = world(1);
    let body = with(new_scan(), "model_uri", URI);
    let body = with(body, "model_name", "kestrel");
    world.expect(
        Expect::post(PATH).json(body.clone()),
        201,
        scan_with_secrets(),
    );
    let file = file(&world, &body);
    for more in ["--dry-run", ""] {
        for format in ["json", "pretty", "table"] {
            if more.is_empty() && format != "json" {
                continue;
            }
            let words = format!("scans create --debug --file {file} --output {format} {more}");
            let run = run(&world, words.trim_end());
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(run.stdout_text().contains(SHOWN), "{}", run.stdout_text());
            hides(&run.stdout_text());
            hides(&run.stderr_text());
        }
    }
    hides(&traced(&world));

    let words = format!("scans create --group-id {} --model-uri {URI}", uuid(900));
    let error = failure(&run(&world, &words), 2);
    assert!(
        error.contains("`--model-uri`") && error.contains("`--file`"),
        "{error}"
    );
    hides(&error);
    world.done();
}

#[test]
fn the_hidden_form_of_a_uri_is_never_sent() {
    let world = world(0);
    for uri in [
        SHOWN,
        "https://%5Bredacted%5D@depot.example/a",
        "https://a:****@depot.example/a",
    ] {
        let file = file(&world, &with(new_scan(), "model_uri", uri));
        let error = failure(&run(&world, &format!("scans create --file {file}")), 1);
        assert!(error.contains("`model_uri`"), "{error}");
    }
    world.done();
}

#[test]
fn a_refused_scan_does_not_show_the_secrets_of_its_uri() {
    let world = world(1);
    let body = with(new_scan(), "model_uri", URI);
    let refused = json!({"detail": [{"msg": "no", "input": URI}]});
    world.expect(Expect::post(PATH).json(body.clone()), 422, refused);
    let words = format!("scans create --debug --file {}", file(&world, &body));
    let error = failure(&run(&world, &words), 1);
    assert!(error.contains("HTTP 422"), "{error}");
    assert!(!error.contains("scans list"), "{error}");
    hides(&error);
    hides(&traced(&world));
    world.done();
}

#[test]
fn a_scan_is_started_once() {
    let world = world(1);
    let started = with(scan(1, "PENDING"), "eval_summary", Value::Null);
    let body = with(new_scan(), "model_name", "kestrel");
    let body = with(body, "model_author", "yard");
    let body = with(body, "model_version", "7");
    let body = with(body, "allow_patterns", json!(["*.onnx", "*.json"]));
    let body = with(body, "ignore_patterns", json!(["old/*"]));
    world.expect(Expect::post(PATH).json(body.clone()), 201, started.clone());
    let words = format!(
        "scans create --output json {} --model-name kestrel --model-author yard --model-version 7 \
         --allow-pattern *.onnx --allow-pattern *.json --ignore-pattern old/*",
        flags()
    );
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(data(&dry), body);
    assert!(dry.stderr_text().contains("nothing changed"));
    assert_eq!(data(&run(&world, &words)), started);
    world.done();
}

#[test]
fn a_scan_that_may_have_started_is_not_tried_again() {
    for (status, answer) in [
        (500, "{}".to_owned()),
        (502, "{}".to_owned()),
        (503, "{}".to_owned()),
        (201, "{\"uuid\":".to_owned()),
        // It says that there is a scan, but not which one.
        (201, "{}".to_owned()),
    ] {
        let world = world(1);
        let request = Expect::post(PATH)
            .json(new_scan())
            .bearer(&world.tenant.access_token);
        let reply = Reply::empty(status).header("content-type", "application/json");
        let reply = reply.header("retry-after", "0").body(answer);
        world.fixture.expect(request, reply);
        let error = failure(&run(&world, &format!("scans create {}", flags())), 1);
        for text in [
            "may already have acted on it",
            "`scans list`",
            "may be billed",
        ] {
            assert!(error.contains(text), "{status}: {error}");
        }
        world.done();
    }
}

#[test]
fn an_interrupted_create_says_that_there_may_be_a_scan() {
    let world = world(1);
    let request = Expect::post(PATH)
        .json(new_scan())
        .bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let words = format!("airs model-security scans create {}", flags());
    let words: Vec<&str> = words.split(' ').collect();
    let running = done(world.runner(&words).start());
    // The first one was for the token.
    done(world.fixture.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let error = failure(&done(running.finish()), 130);
    assert!(error.contains("`scans list`"), "{error}");
    world.done();
}

#[test]
fn what_the_service_would_not_take_is_refused_before_it_is_sent() {
    let world = world(0);
    let details = json!({"scanner_version": "1", "time_started": "2026-04-02T05:06:07Z"});
    for (body, field) in [
        (
            with(new_scan(), "security_group_uuid", "lighthouse"),
            "`security_group_uuid`",
        ),
        (
            with(new_scan(), "ignore_paterns", json!(["a"])),
            "`ignore_paterns`",
        ),
        (with(new_scan(), "scan_origin", "BOAT"), "`scan_origin`"),
        (
            with(new_scan(), "labels", json!([{"key": "deck"}])),
            "`labels.0.value`",
        ),
        (
            with(new_scan(), "model_name", "k".repeat(257)),
            "`model_name`",
        ),
        (with(new_scan(), "scan_details", details), "`scan_details."),
        (with(new_scan(), "model_uri", ""), "`model_uri`"),
    ] {
        let file = file(&world, &body);
        for more in ["", " --dry-run"] {
            let error = failure(
                &run(&world, &format!("scans create --file {file}{more}")),
                1,
            );
            assert!(error.contains(field), "{error}");
        }
    }
    let error = failure(&run(&world, "scans create --model-uri s3://quay/a"), 2);
    assert!(error.contains("--group-id"), "{error}");
    world.done();
}

#[test]
fn help_says_what_a_scan_costs_and_what_its_answer_is_not() {
    let world = world(0);
    let create = help(&world, "scans create");
    for text in [
        "can be billed",
        "`PENDING`",
        "`--dry-run` starts none",
        "`--file`",
    ] {
        assert!(create.contains(text), "{create}");
    }
    let list = help(&world, "scans list");
    assert!(
        list.contains("failed before their model was known"),
        "{list}"
    );
    world.done();
}
