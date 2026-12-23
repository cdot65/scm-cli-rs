//! `scm airs redteam devices`: the service has no call that shows a device, and it answers for each one apart.

use scm_cli_test_harness::{Expect, Reply, Run};
use serde_json::{Value, json};

use super::super::{World, traced};
use super::instances::{ID, hides, instance, path as instance_path, with_file};
use super::{failure, help, run, world};

const AUTH_CODE: &str = "limpets7";
const FIRST: &str = "0070070070";
const SECOND: &str = "SN&2/b";
const THIRD: &str = "SN-3";

fn path() -> String {
    format!("{}/devices", instance_path())
}

fn look(world: &World) {
    world.expect(Expect::get(instance_path()), 200, instance(world));
}

/// The instance in the body of a request, as the service has it.
fn owner(world: &World) -> Value {
    json!({
        "app_id": "tidewatch", "region": "north-quay", "tenant_id": ID, "tsg_id": world.tenant.tsg_id,
    })
}

fn three() -> Value {
    json!([
        {
            "serial_number": FIRST, "device_name": "beacon",
            "licenses": [{"authorizationCode": AUTH_CODE, "partNumber": "LAMP"}],
        },
        {"serial_number": SECOND},
        {"serial_number": THIRD},
    ])
}

/// Creates the three devices, for which the service sends `answer`.
#[track_caller]
fn create(world: &World, answer: Value, more: &str) -> Run {
    look(world);
    let sent = three();
    let body = json!({"instance": owner(world), "devices": sent});
    world.expect(Expect::post(path()).json(body), 200, answer);
    with_file(
        world,
        &format!("devices create --instance-id {ID}{more}"),
        &sent,
    )
}

fn report(run: &Run) -> Value {
    serde_json::from_slice(run.stdout())
        .unwrap_or_else(|error| panic!("{error}: {}", run.stderr_text()))
}

fn row(serial: &str, result: &str, status: Value, detail: Value) -> Value {
    json!({"serial_number": serial, "result": result, "status": status, "detail": detail})
}

fn status(serial: &str, status: &str) -> Value {
    json!({"serial_number": serial, "status": status})
}

#[test]
fn all_devices_of_a_file_go_in_one_request() {
    let world = world(6);
    for format in ["json", "pretty", "table"] {
        let answer = json!({"devices": [
            status(THIRD, "CREATED"), status(FIRST, "CREATED"),
            {"serial_number": SECOND, "status": "created", "error": "", "tide": AUTH_CODE},
        ]});
        let run = create(&world, answer, &format!(" --debug --output {format}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(
            run.stderr_text().contains("created 3 devices"),
            "{}",
            run.stderr_text()
        );
        assert!(run.stdout_text().contains(FIRST));
        hides(&run, &[AUTH_CODE]);
        if format == "json" {
            assert_eq!(
                report(&run),
                json!([
                    row(FIRST, "created", json!("CREATED"), Value::Null),
                    row(SECOND, "created", json!("created"), Value::Null),
                    row(THIRD, "created", json!("CREATED"), Value::Null),
                ])
            );
        }
    }
    assert!(!traced(&world).contains(AUTH_CODE));
    world.done();
}

/// Each device has a row that is true, and the exit code is that of the worst one.
#[test]
fn a_mixed_answer_is_reported_for_each_device() {
    let world = world(2);
    let answer = json!({"devices": [
        status(FIRST, "CREATED"),
        {"serial_number": SECOND, "status": "REJECTED", "error": format!("no licence {AUTH_CODE}\u{1b}[2J")},
        status("SN-9", "CREATED"),
    ]});
    let run = create(&world, answer, " --output json");
    assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
    let shown = report(&run);
    assert_eq!(
        shown[0],
        row(FIRST, "created", json!("CREATED"), Value::Null)
    );
    assert_eq!(shown[1]["result"], "failed");
    assert_eq!(shown[1]["detail"], "no licence [redacted]\u{1b}[2J");
    assert_eq!(shown[2]["result"], "not known");
    assert_eq!(shown[2]["status"], Value::Null);
    assert!(
        shown[2]["detail"]
            .as_str()
            .unwrap()
            .contains("did not mention")
    );
    assert_eq!(shown[3]["serial_number"], "SN-9");
    assert_eq!(shown[3]["result"], "not asked for");
    assert_eq!(shown.as_array().map(Vec::len), Some(4));
    let error = run.stderr_text();
    assert!(error.contains("1 of 3 devices"), "{error}");
    assert!(error.contains("no call that shows a device"), "{error}");
    assert!(!run.stdout_text().contains('\u{1b}'));
    world.done();
}

#[test]
fn a_new_missing_or_contradicting_status_is_no_success() {
    let all = |first: Value| json!([first, status(SECOND, "CREATED"), status(THIRD, "CREATED")]);
    let cases = [
        // New.
        json!({"devices": all(status(FIRST, "ACCEPTED"))}),
        json!({"devices": all(status(FIRST, ""))}),
        // That of another command.
        json!({"devices": all(status(FIRST, "DELETED"))}),
        // Contradicting.
        json!({"devices": all(json!({"serial_number": FIRST, "status": "CREATED", "error": "no berth"}))}),
        json!({"devices": [
            status(FIRST, "CREATED"), status(FIRST, "FAILED"), status(SECOND, "CREATED"),
            status(THIRD, "CREATED"),
        ]}),
        json!({"status": "FAILED", "devices": all(status(FIRST, "CREATED"))}),
        // Not about any device, or about nobody knows which.
        json!({"devices": all(json!({"status": "CREATED"}))}),
        json!({"devices": []}),
        json!({"status": "CREATED"}),
        json!({}),
    ];
    let world = world(2 * cases.len());
    for answer in cases {
        let run = create(&world, answer.clone(), " --output json");
        assert_eq!(run.code(), Some(1), "{answer}");
        let shown = report(&run);
        assert_eq!(shown[0]["serial_number"], FIRST, "{answer}");
        assert_eq!(shown[0]["result"], "not known", "{answer}: {shown}");
        assert!(shown[0]["detail"].is_string(), "{answer}: {shown}");
        let error = run.stderr_text();
        assert!(error.contains("may already have acted on it"), "{error}");
        assert!(!error.contains("created 3"), "{error}");
    }
    world.done();
}

/// Without an answer that can be read, nothing is said of any device.
#[test]
fn a_lost_or_unreadable_answer_is_no_report() {
    let world = world(12);
    for (verb, request) in [
        ("create", Expect::post(path()).any_body()),
        ("update", Expect::patch(path()).any_body()),
        (
            "delete",
            Expect::delete(path()).query("serial_numbers", THIRD),
        ),
    ] {
        for reply in [
            Reply::empty(502),
            // Without its status, which the SDK insists on.
            Reply::json(200, json!({"devices": [{"serial_number": THIRD}]})),
        ] {
            look(&world);
            let request = request.clone().bearer(&world.tenant.access_token);
            world.fixture.expect(request, reply);
            let error = failure(&send(&world, verb), 1);
            assert!(error.contains("may already have acted on it"), "{error}");
            assert!(error.contains("no call that shows a device"), "{error}");
        }
    }
    world.done();
}

#[track_caller]
fn send(world: &World, verb: &str) -> Run {
    let one = json!({"serial_number": THIRD, "device_name": "beacon"});
    match verb {
        "create" => with_file(world, &format!("devices create --instance-id {ID}"), &one),
        "update" => with_file(
            world,
            &format!("devices update {THIRD} --instance-id {ID}"),
            &one,
        ),
        _ => run(
            world,
            &format!("devices delete {THIRD} --instance-id {ID} --force"),
        ),
    }
}

#[test]
fn one_device_is_changed_and_deleted_at_a_time() {
    let world = world(4);
    look(&world);
    let body = json!({
        "instance": owner(&world), "devices": [{"serial_number": SECOND, "device_name": "beacon"}],
    });
    world.expect(
        Expect::patch(path()).json(body),
        200,
        json!({"devices": [status(SECOND, "UPDATED")]}),
    );
    // The file need not repeat the serial number.
    let words = format!("devices update {SECOND} --instance-id {ID} --output json");
    let run = with_file(&world, &words, &json!({"device_name": "beacon"}));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(report(&run)[0]["result"], "updated");

    look(&world);
    world.expect(
        Expect::delete(path()).query("serial_numbers", SECOND),
        200,
        json!({"devices": [status(SECOND, "DELETED")]}),
    );
    let words = format!("devices delete {SECOND} --instance-id {ID} --force --output json");
    let run = super::run(&world, &words);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(report(&run)[0]["result"], "deleted");
    world.done();
}

/// The service takes several serial numbers with commas between them.
#[test]
fn a_serial_number_is_never_two() {
    let world = world(0);
    for typed in ["SN-1,SN-2", "SN-1\u{a0}", "SN\u{1b}1", ""] {
        for verb in ["delete", "update"] {
            let home = world.sandbox.home().join("one.json");
            std::fs::write(&home, r#"{"device_name": "beacon"}"#).unwrap();
            let home = home.display().to_string();
            let mut args = vec![
                "airs",
                "redteam",
                "devices",
                verb,
                typed,
                "--instance-id",
                ID,
            ];
            match verb {
                "delete" => args.push("--force"),
                _ => args.extend(["--file", &home]),
            }
            let run = world.runner(&args).run().unwrap();
            let error = failure(&run, 1);
            assert!(error.contains("serial number"), "{error}");
            assert!(typed.is_empty() || !error.contains(typed), "{error}");
        }
    }
    world.done();
}

#[test]
fn a_wrong_file_is_refused_before_anything_is_sent() {
    let world = world(0);
    let cases: &[(Value, &str)] = &[
        (json!([]), "no devices"),
        (json!([{"device_name": "beacon"}]), "`serial_number`"),
        // YAML and JSON would drop its zeros.
        (json!([{"serial_number": 70_070_070}]), "`serial_number`"),
        (json!([{"serial_number": "SN-1,SN-2"}]), "`serial_number`"),
        (
            json!([{"serial_number": "SN-1"}, {"serial_number": "SN-1"}]),
            "twice",
        ),
        (
            json!([{"serial_number": "SN-1", "device_nmae": "x"}]),
            "`device_nmae`",
        ),
        (
            json!([{"serial_number": "SN-1", "model": 7}]),
            "`devices.0.model`",
        ),
        (
            json!([{"serial_number": "SN-1", "licenses": [{"authCode": "s3cret-code"}]}]),
            "`licenses.authCode`",
        ),
        (
            json!([{"serial_number": "SN-1", "licenses": [{"authorizationCode": "[redacted]"}]}]),
            "put in the secret",
        ),
        // Too short to be hidden in what the service answers.
        (
            json!([{"serial_number": "SN-1"}, {"serial_number": "SN-2", "licenses": [{"authorizationCode": "z7Q"}]}]),
            "fewer than 4 characters",
        ),
        (
            json!([{"serial_number": "SN-1", "licenses": [{"licensePanDbIdentification": "z7Q"}]}]),
            "fewer than 4 characters",
        ),
    ];
    for (definition, expected) in cases {
        for more in ["", " --dry-run"] {
            let words = format!("devices create --instance-id {ID}{more}");
            let error = failure(&with_file(&world, &words, definition), 1);
            assert!(error.contains(expected), "{definition}: {error}");
            assert!(!error.contains("s3cret-code"), "{error}");
        }
    }
    for (definition, expected) in [
        (
            json!({"serial_number": "SN-4", "device_name": "x"}),
            "another device",
        ),
        (json!({"serial_number": THIRD}), "nothing to change"),
        (three(), "exactly one"),
    ] {
        let words = format!("devices update {THIRD} --instance-id {ID}");
        let error = failure(&with_file(&world, &words, &definition), 1);
        assert!(error.contains(expected), "{error}");
    }
    world.done();
}

#[test]
fn a_dry_run_only_looks_at_the_instance() {
    let world = world(3);
    // Nobody says whether the second one is a secret.
    let one = json!({"serial_number": THIRD, "licenses": [
        {"authorizationCode": AUTH_CODE, "licensePanDbIdentification": "pandb-0f-gulls"},
    ]});
    for (verb, words) in [
        (
            "create",
            format!("devices create --instance-id {ID} --dry-run"),
        ),
        (
            "update",
            format!("devices update {THIRD} --instance-id {ID} --dry-run"),
        ),
    ] {
        look(&world);
        let run = with_file(&world, &words, &one);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(said.contains(&format!("would {verb}")), "{said}");
        assert!(said.contains("nothing changed"), "{said}");
        assert!(run.stdout_text().contains(THIRD));
        hides(&run, &[AUTH_CODE, "pandb-0f-gulls"]);
    }
    look(&world);
    let run = run(
        &world,
        &format!("devices delete {THIRD} --instance-id {ID} --dry-run"),
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let said = run.stderr_text();
    for part in ["would delete", THIRD, ID, "no call that shows a device"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    world.done();
}

#[test]
fn a_device_goes_to_no_other_tenant() {
    let world = world(4);
    let mut other = instance(&world);
    other["tsg_id"] = "4400000044".into();
    for verb in ["create", "update", "delete"] {
        world.expect(Expect::get(instance_path()), 200, other.clone());
        let error = failure(&send(&world, verb), 1);
        assert!(error.contains("`--instance-id`: "), "{error}");
        assert!(error.contains("another tenant"), "{error}");
    }
    look(&world);
    let device = json!({"serial_number": THIRD, "tsg_id": "4400000044"});
    let words = format!("devices create --instance-id {ID}");
    let error = failure(&with_file(&world, &words, &device), 1);
    assert!(error.contains("another tenant"), "{error}");
    world.done();
}

#[test]
fn help_says_what_nobody_can_see() {
    let world = world(0);
    for verb in ["create", "update", "delete"] {
        let help = help(&world, &format!("devices {verb}"));
        assert!(help.contains("no call that shows a device"), "{help}");
    }
    assert!(self::help(&world, "devices rm").contains("devices delete"));
    for verb in ["list", "get"] {
        let error = failure(&run(&world, &format!("devices {verb}")), 2);
        assert!(error.contains("unknown command"), "{error}");
    }
    world.done();
}
