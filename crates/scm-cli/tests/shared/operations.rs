//! `firewalls operations`: the saved configurations of firewalls, and the questions to them. The answers have the form
//! of the vendor's specification, or the one that a real firewall gave, with made-up values.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::thread;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{Expect, Reply, Run, Signal};
use serde_json::{Value, json};

use crate::jobs::{PATIENCE, assert_has, start};
use crate::{World, data, done, failure};

const VERSIONS: &str = "/operations/v1/local-config/versions";
const DOWNLOAD: &str = "/operations/v1/local-config/download";
const FW: &str = "007951000012345";
const OTHER: &str = "00795100001234";
const JOB: &str = "550e8400-e29b-41d4-a716-446655440000";
const GO_ON: &str =
    "`scm firewalls operations device jobs wait 550e8400-e29b-41d4-a716-446655440000 --tenant lab`";
const LOOK: &str =
    "`scm firewalls operations device jobs get 550e8400-e29b-41d4-a716-446655440000 --tenant lab`";
/// Each question, and the end of its path.
const QUESTIONS: [(&str, &str); 7] = [
    ("route-table", "route-table"),
    ("fib-table", "fib-table"),
    ("dns-proxy", "dns-proxy"),
    ("interfaces", "device-interfaces"),
    ("rules", "device-rules"),
    ("bgp-policy-export", "bgp-policy-export"),
    (
        "logging-service-status",
        "logging-service-forwarding-status",
    ),
];

fn version(id: u32, serial: &str) -> Value {
    json!({
        "id": id, "serial": serial, "local_version": format!("{id}00"), "timestamp": "2026-03-01T10:00:00Z",
        "xfmed_version": format!("{id}.0-transformed"),
    })
}

/// As `scm` shows it.
fn shown(id: u32) -> Value {
    let mut version = version(id, FW);
    version["device"] = FW.into();
    version
}

fn versions() -> Expect {
    Expect::get(VERSIONS).query("device", FW)
}

fn expect_download(world: &World, reply: Reply) {
    world.expect(versions(), json!([version(1, FW), version(2, FW)]));
    let download = Expect::get(DOWNLOAD)
        .query("device", FW)
        .query("version", "2");
    world
        .fixture
        .expect(download.bearer(&world.tenant.access_token), reply);
}

fn download(world: &World, version: &str, file: &str) -> Run {
    world.run(&format!(
        "firewalls operations local-config download {version} --device {FW} --to-file {file} --debug"
    ))
}

/// Everything that a run left where somebody else could read it.
fn traced(run: &Run) -> String {
    let stderr = run.stderr_text();
    let trace = stderr
        .lines()
        .find_map(|line| line.split_once("debug trace: "))
        .map(|(_, path)| fs::read_to_string(path).unwrap_or_default());
    format!("{}{stderr}{}", run.stdout_text(), trace.unwrap_or_default())
}

fn result(device: &str, state: &str) -> Value {
    json!({
        "device": device, "state": state, "created_ts": "2026-03-02 19:00:04", "updated_ts": "2026-03-02 19:00:05",
        "details": {"msg": "s3cret message", "result": {"router_global": {"192.0.2.0/24": [{"metric": 7}]}}},
    })
}

fn job(state: &str, results: &[Value]) -> Value {
    json!({
        "jobId": JOB, "progress": 50, "state": state, "results": results,
        "request": {"command": "show-routing-route", "devices": [FW]},
    })
}

/// An answer that the SDK cannot read, because `results` is null and `progress` is missing. What a real job sends that
/// has just started was not seen.
fn just_started() -> Value {
    json!({
        "jobId": JOB, "state": "pending", "results": null,
        "request": {"command": "show-routing-route", "devices": [FW]},
    })
}

fn one() -> Expect {
    Expect::get(format!("/operations/v1/device/jobs/{JOB}"))
}

fn ask(path: &str, devices: &[&str]) -> Expect {
    Expect::post(format!("/operations/v1/jobs/{path}")).json(json!({"devices": devices}))
}

fn expect_started(world: &World, devices: &[&str]) {
    world.expect_status(ask("route-table", devices), 201, json!({"job_id": JOB}));
}

/// The last line of standard error. No text of a firewall is in any line.
#[track_caller]
fn error_of(run: &Run, code: i32) -> String {
    let stderr = failure(run, code);
    assert!(!stderr.contains("s3cret"), "{stderr}");
    stderr.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn the_versions_of_a_firewall_are_listed() {
    let world = done(World::new(2));
    let answer = json!([version(1, FW), version(2, FW)]);
    world.expect(versions(), answer.clone());
    let list = world.run(&format!(
        "firewalls operations local-config list --device {FW} --output json"
    ));
    assert_eq!(data(&list), json!([shown(1), shown(2)]));
    world.expect(versions(), answer);
    let table = world.run(&format!(
        "ngfw operations local-config ls --device {FW} --output table"
    ));
    assert_has(
        &table.stdout_text(),
        &["ID", FW, "Local version", "200", "2026-03-01T10:00:00Z"],
    );
    world.done();
}

/// The service answers the same for a firewall that it does not know.
#[test]
fn an_empty_list_says_what_that_can_mean() {
    let world = done(World::new(2));
    let list = format!("firewalls operations local-config list --device {FW} --output json");
    world.expect(versions(), json!([]));
    let run = world.run(&list);
    assert_eq!(data(&run), json!([]));
    assert_has(
        &run.stderr_text(),
        &["no saved configurations", "does not know"],
    );
    // Here it has some.
    world.expect(versions(), json!([version(1, FW)]));
    let run = world.run(&format!("{list} --search gull"));
    assert_eq!(data(&run), json!([]));
    assert!(!run.stderr_text().contains("does not know"), "{run:?}");
    world.done();
}

/// It says nothing of the firewall, so it does not mean that there are none.
#[test]
fn an_answer_without_a_list_is_an_error() {
    let world = done(World::new(6));
    let file = world.sandbox.home().join("saved.xml");
    let download = format!("download 1 --to-file {}", file.display());
    for words in ["list", &download] {
        for reply in [
            Reply::empty(200),
            Reply::empty(204),
            Reply::empty(200).body(" \n"),
        ] {
            let list = versions().bearer(&world.tenant.access_token);
            world.fixture.expect(list, reply);
            let run = world.run(&format!(
                "firewalls operations local-config {words} --device {FW}"
            ));
            let error = error_of(&run, 1);
            assert!(error.contains("does not understand"), "{error}");
            assert!(!file.exists());
        }
    }
    world.done();
}

/// `scm` asks for the list without the SDK's client.
#[test]
fn a_refused_list_has_the_reason_that_the_vendor_documents() {
    let world = done(World::new(1));
    let answer = json!({"_errors": [{"code": "E005", "message": "Object Not Present"}]});
    world.expect_status(versions(), 400, answer);
    let list = format!("firewalls operations local-config list --device {FW}");
    let error = failure(&world.run(&list), 1);
    assert!(
        error.contains("(HTTP 400): Object Not Present; its code is E005"),
        "{error}"
    );
    world.done();
}

#[test]
fn versions_of_another_firewall_are_an_error() {
    let world = done(World::new(2));
    let file = world.sandbox.home().join("saved.xml");
    let download = format!("download 1 --to-file {}", file.display());
    for words in ["list", &download] {
        world.expect(versions(), json!([version(1, OTHER)]));
        let run = world.run(&format!(
            "firewalls operations local-config {words} --device {FW}"
        ));
        let error = error_of(&run, 1);
        assert!(error.contains("another firewall"), "{error}");
    }
    world.done();
}

#[test]
fn a_serial_number_is_checked_before_any_request() {
    let world = done(World::new(0));
    let file = world.sandbox.home().join("saved.xml");
    for device in [
        "fw-1",
        "0079510000123",
        "0079510000123456",
        "00795100001234x",
    ] {
        for words in [
            "local-config list".to_owned(),
            format!("local-config download 1 --to-file {}", file.display()),
            "device route-table".to_owned(),
        ] {
            let run = world.run(&format!("firewalls operations {words} --device {device}"));
            let error = error_of(&run, 2);
            assert_has(&error, &["`--device`", "14 or 15 digits"]);
            assert!(!error.contains(device), "{error}");
        }
    }
    assert!(!file.exists());
    for words in ["local-config list", "device route-table"] {
        let error = failure(&world.run(&format!("firewalls operations {words}")), 2);
        assert!(error.contains("--device"), "{error}");
    }
    world.done();
}

#[test]
fn a_download_goes_only_to_a_new_file_that_nobody_else_can_read() {
    let world = done(World::new(1));
    // Not even UTF-8.
    let config = b"<config>\xff<phash>gull-hash-1</phash></config>\r\n";
    expect_download(&world, Reply::empty(200).body(&config[..]));
    let file = world.sandbox.home().join("saved.xml");
    let run = download(&world, "2", &file.display().to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(run.stdout_text(), "");
    assert_eq!(fs::read(&file).unwrap(), config);
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let traced = traced(&run);
    assert!(traced.contains(DOWNLOAD), "{traced}");
    assert!(!traced.contains("gull-hash"), "{traced}");
    world.done();
}

/// More than the SDK takes by default.
#[test]
fn a_large_configuration_can_be_downloaded() {
    let world = done(World::new(1));
    let config = vec![b'x'; 9 * 1024 * 1024];
    expect_download(&world, Reply::empty(200).body(config.clone()));
    let file = world.sandbox.home().join("saved.xml");
    let run = download(&world, "2", &file.display().to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(fs::read(&file).unwrap() == config);
    world.done();
}

#[test]
fn no_file_is_overwritten_and_standard_output_gets_nothing() {
    let world = done(World::new(0));
    let file = world.sandbox.home().join("saved.xml");
    fs::write(&file, "mine").unwrap();
    let error = error_of(&download(&world, "2", &file.display().to_string()), 1);
    assert_has(&error, &["`--to-file`", "exists already"]);
    assert_eq!(fs::read(&file).unwrap(), b"mine");
    let error = error_of(&download(&world, "2", "-"), 2);
    assert!(
        error.contains("never written to standard output"),
        "{error}"
    );
    let run = world.run(&format!(
        "firewalls operations local-config download 2 --device {FW}"
    ));
    let error = failure(&run, 2);
    assert!(error.contains("--to-file"), "{error}");
    world.done();
}

/// `local_version` looks like an ID too, and could be that of another version.
#[test]
fn only_the_id_of_a_version_names_it() {
    let world = done(World::new(1));
    world.expect(versions(), json!([version(1, FW), version(2, FW)]));
    let file = world.sandbox.home().join("saved.xml");
    let error = error_of(&download(&world, "200", &file.display().to_string()), 1);
    assert!(error.contains("with that ID"), "{error}");
    assert!(!file.exists());
    world.done();
}

#[test]
fn a_download_that_fails_leaves_no_file() {
    for (reply, says) in [
        (
            Reply::json(404, json!({"error": "gull-hash-1"})),
            "HTTP 404",
        ),
        (Reply::empty(200), "empty"),
    ] {
        let world = done(World::new(1));
        expect_download(&world, reply);
        let file = world.sandbox.home().join("saved.xml");
        let run = download(&world, "2", &file.display().to_string());
        let error = error_of(&run, 1);
        assert!(error.contains(says), "{error}");
        assert!(!traced(&run).contains("gull-hash"));
        assert!(!file.exists());
        world.done();
    }
}

/// Not even under another name.
#[test]
fn a_signal_while_a_configuration_is_written_leaves_no_file() {
    let config = vec![b'x'; 200 * 1024 * 1024];
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let world = done(World::new(1));
        expect_download(&world, Reply::empty(200).body(config.clone()));
        let folder = world.sandbox.home().join("saved");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("saved.xml");
        let run = start(
            &world,
            &format!(
                "firewalls operations local-config download 2 --device {FW} --to-file {}",
                file.display()
            ),
        );
        let end = Instant::now() + PATIENCE;
        while fs::metadata(&file).map_or(0, |file| file.len()) == 0 {
            assert!(Instant::now() < end, "nothing was written");
            thread::sleep(Duration::from_millis(1));
        }
        done(run.signal(signal));
        let error = error_of(&done(run.finish()), code);
        assert!(error.contains("interrupted"), "{error}");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        world.done();
    }
}

#[test]
fn each_question_starts_one_job_and_waits_for_it() {
    for (question, path) in QUESTIONS {
        let world = done(World::new(1));
        world.expect_status(ask(path, &[FW, OTHER]), 201, json!({"job_id": JOB}));
        world.expect(one(), job("in_progress", &[]));
        let ended = job(
            "complete",
            &[result(FW, "complete"), result(OTHER, "complete")],
        );
        world.expect(one(), ended.clone());
        let run = world.run(&format!(
            "firewalls operations device {question} --device {FW} --device {OTHER} --output json"
        ));
        assert_eq!(data(&run), ended, "{question}");
        let told = run.stderr_text();
        assert_has(&told, &[JOB, GO_ON, "the state in_progress"]);
        assert!(!told.contains("s3cret"), "{told}");
        world.done();
    }
}

#[test]
fn a_table_has_a_row_for_each_firewall_and_says_where_the_rest_is() {
    let world = done(World::new(2));
    expect_started(&world, &[FW]);
    world.expect(one(), job("complete", &[result(FW, "complete")]));
    let run = world.run(&format!(
        "firewalls operations device route-table --device {FW} --output table"
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let table = run.stdout_text();
    assert_has(&table, &["show-routing-route", FW, "s3cret message"]);
    assert!(!table.contains("router_global"), "{table}");
    // Asking again would start another job.
    let whole = LOOK.replace(" --tenant", " --output json --tenant");
    assert_has(&run.stderr_text(), &[&whole]);
    world.expect(one(), job("complete", &[result(FW, "complete")]));
    let run = world.run(&format!(
        "firewalls operations device jobs get {JOB} --output table"
    ));
    assert_has(&run.stderr_text(), &[&whole]);
    world.done();
}

/// A job can be complete although a firewall in it failed.
#[test]
fn only_a_complete_answer_of_every_firewall_is_a_success() {
    let good = || result(FW, "complete");
    for (answer, says) in [
        (
            job("complete", &[good(), result(OTHER, "failed")]),
            &["00795100001234 has the state failed"][..],
        ),
        (
            job("failed", &[good(), result(OTHER, "complete")]),
            &["the job itself has the state failed"],
        ),
        (
            // The word of a real job, with a firewall that has advanced routing.
            job("fail", &[good(), result(OTHER, "fail")]),
            &["the job itself has the state fail, 00795100001234 has the state fail;"],
        ),
        (
            job("complete", &[good()]),
            &["not well: 00795100001234 has no result;"],
        ),
        (
            job("complete", &[]),
            &["007951000012345 has no result, 00795100001234 has no result"],
        ),
        (
            job("complete", &[good(), result(OTHER, "s3cret word")]),
            &["a state that is no single word"],
        ),
    ] {
        let world = done(World::new(1));
        expect_started(&world, &[FW, OTHER]);
        world.expect(one(), answer);
        let run = world.run(&format!(
            "firewalls operations device route-table --device {FW} --device {OTHER} --wait-timeout 5"
        ));
        let error = error_of(&run, 1);
        assert_has(&error, says);
        assert_has(&error, &[LOOK]);
        assert!(!error.contains("jobs wait"), "{error}");
        world.done();
    }
}

#[test]
fn without_waiting_only_the_id_is_shown() {
    let world = done(World::new(1));
    expect_started(&world, &[FW]);
    let run = world.run(&format!(
        "firewalls operations device route-table --device {FW} --no-wait --output json"
    ));
    assert_eq!(data(&run), json!({"id": JOB}));
    assert_has(&run.stderr_text(), &[GO_ON]);
    world.done();
}

#[test]
fn one_to_five_firewalls_are_asked_each_once() {
    let world = done(World::new(0));
    let six: String = (0..6)
        .map(|n| format!(" --device 00795100001234{n}"))
        .collect();
    for (devices, says) in [
        (six, "at most 5"),
        (format!(" --device {FW} --device {FW}"), "twice"),
    ] {
        let run = world.run(&format!("firewalls operations device route-table{devices}"));
        let error = error_of(&run, 2);
        assert!(error.contains(says), "{error}");
        assert!(!error.contains("0079"), "{error}");
    }
    world.done();
}

/// A question is never sent again by itself.
#[test]
fn after_a_lost_answer_the_user_can_ask_again() {
    let question = format!("firewalls operations device route-table --device {FW}");
    let world = done(World::new(3));
    world.expect_status(ask("route-table", &[FW]), 503, json!({}));
    let error = error_of(&world.run(&question), 1);
    assert_has(&error, &["may already have acted", "ask again"]);
    // The service surely did nothing.
    world.expect_status(ask("route-table", &[FW]), 403, json!({}));
    let error = error_of(&world.run(&question), 1);
    assert!(!error.contains("ask again"), "{error}");
    // Somebody would type it into a shell.
    world.expect_status(
        ask("route-table", &[FW]),
        201,
        json!({"job_id": "s3cret; id"}),
    );
    let error = error_of(&world.run(&question), 1);
    assert_has(&error, &["ID", "ask again"]);
    world.done();
}

#[test]
fn a_job_that_goes_on_is_no_failure() {
    let world = done(World::new(1));
    expect_started(&world, &[FW]);
    // `Complete` is a word that nobody knows.
    world.expect(one(), job("Complete", &[result(FW, "complete")]));
    let run = world.run(&format!(
        "firewalls operations device route-table --device {FW} --wait-timeout 0"
    ));
    let error = error_of(&run, 1);
    assert_has(
        &error,
        &["not finished after 0 seconds", "the state Complete", GO_ON],
    );
    world.done();
}

/// Right after the question the service may not know the job yet, or send an answer that the SDK cannot read. The
/// first such answer is no fault.
#[test]
fn a_job_that_was_just_started_may_not_be_ready() {
    let world = done(World::new(1));
    expect_started(&world, &[FW]);
    world.expect_status(one(), 404, json!({}));
    world.expect(one(), just_started());
    world.expect(one(), job("complete", &[result(FW, "complete")]));
    let run = world.run(&format!(
        "firewalls operations device route-table --device {FW} --output json"
    ));
    assert_eq!(data(&run)["state"], "complete");
    let told = run.stderr_text();
    assert_has(&told, &[&format!("the device job {JOB} is not ready yet")]);
    assert!(!told.contains("does not understand"), "{told}");
    world.done();
}

/// Only the first one is taken calmly, and the error at the limit always says why.
#[test]
fn an_answer_that_stays_unreadable_is_an_error_that_says_why() {
    for (limit, looks) in [(0, 1), (1, 2)] {
        let world = done(World::new(1));
        expect_started(&world, &[FW]);
        for _ in 0..looks {
            world.expect(one(), just_started());
        }
        let run = world.run(&format!(
            "firewalls operations device route-table --device {FW} --wait-timeout {limit}"
        ));
        assert_has(
            &error_of(&run, 1),
            &["not finished after", "does not understand", GO_ON],
        );
        let told = run.stderr_text();
        assert_eq!(told.matches("is not ready yet").count(), 1, "{told}");
        // Once in the error, and before it for each look after the first.
        let faults = told.matches("does not understand").count();
        assert_eq!(faults, looks, "{told}");
        world.done();
    }
}

#[test]
fn an_unreadable_answer_after_a_good_one_is_not_taken_calmly() {
    let world = done(World::new(1));
    expect_started(&world, &[FW]);
    world.expect(one(), job("pending", &[]));
    world.expect(one(), just_started());
    world.expect(one(), job("complete", &[result(FW, "complete")]));
    let run = world.run(&format!(
        "firewalls operations device route-table --device {FW} --output json"
    ));
    assert_eq!(data(&run)["state"], "complete");
    let told = run.stderr_text();
    assert_has(&told, &["no usable answer", "does not understand"]);
    assert!(!told.contains("not ready yet"), "{told}");
    world.done();
}

/// As a script does it: `--no-wait`, and at once the command that its message names.
#[test]
fn a_job_can_be_waited_for_right_after_it_was_started() {
    let world = done(World::new(2));
    expect_started(&world, &[FW]);
    let start = world.run(&format!(
        "firewalls operations device route-table --device {FW} --no-wait"
    ));
    assert_eq!(start.code(), Some(0), "{}", start.stderr_text());
    let ended = job("complete", &[result(FW, "complete")]);
    world.expect(one(), just_started());
    world.expect(one(), ended.clone());
    world.expect(one(), ended.clone());
    let wait = world.run(&format!(
        "firewalls operations device jobs wait {JOB} --output json"
    ));
    assert_eq!(data(&wait), ended);
    let told = wait.stderr_text();
    assert_has(&told, &["the device job may not be ready yet", GO_ON]);
    assert!(!told.contains("does not understand"), "{told}");
    world.done();
}

/// The limit holds for the first look too. Until a job was found, no message has what was typed.
#[test]
fn a_job_that_stays_unreadable_ends_the_waiting_at_the_limit() {
    for (limit, looks) in [(0, 1), (1, 2)] {
        let world = done(World::new(1));
        for _ in 0..looks {
            world.expect(one(), just_started());
        }
        let run = world.run(&format!(
            "firewalls operations device jobs wait {JOB} --wait-timeout {limit}"
        ));
        assert_has(
            &error_of(&run, 1),
            &[
                "not finished after",
                "does not understand",
                "run the same command again",
            ],
        );
        let told = run.stderr_text();
        assert_eq!(told.matches("may not be ready yet").count(), 1, "{told}");
        // Once in the error, and before it for each look after the first.
        let faults = told.matches("does not understand").count();
        assert_eq!(faults, looks, "{told}");
        assert!(!told.contains(JOB), "{told}");
        world.done();
    }
}

/// What cannot pass still ends it, also after an answer that could not be read.
#[test]
fn a_job_that_is_not_there_after_all_ends_the_waiting() {
    let world = done(World::new(1));
    world.expect(one(), just_started());
    world.expect_status(one(), 404, json!({}));
    let run = world.run(&format!("firewalls operations device jobs wait {JOB}"));
    let error = error_of(&run, 1);
    assert_has(&error, &["no device job with that ID"]);
    assert!(!error.contains("again"), "{error}");
    world.done();
}

/// A real firewall answered `route-table` so, with nothing beside the message.
#[test]
fn an_answer_without_data_says_so() {
    const NO_DATA: &str = "gave no data, which may or may not mean that there is none";
    let bare = json!({"msg": "Command completed successfully."});
    let with = |result: Value| json!({"msg": "Command completed successfully.", "result": result});
    let interfaces = json!({"hw": {"entry": [{"name": "ethernet1/1"}]}, "ifnet": {"entry": []}});
    let no_interfaces = json!({"hw": {"entry": []}, "ifnet": {"entry": []}});
    let rules = json!([{"gull-rule": {"index": 1}}]);
    let logging = json!({"lcaas_status": {"enabled": "yes"}});
    for (details, has_data) in [
        (bare.clone(), false),
        (with(json!({})), false),
        (with(json!({"status": "success"})), false),
        (with(json!({"status": "success", "result": null})), false),
        (with(json!({"status": "RESP_SUCCESS", "result": []})), false),
        // The forms of real answers, with nothing in them.
        (
            with(json!({"status": "success", "result": no_interfaces})),
            false,
        ),
        (with(json!({"result": {"lcaas_status": {}}})), false),
        (with(json!({"result": [{"entry": null}, ""]})), false),
        (
            with(json!({"status": "success", "result": interfaces})),
            true,
        ),
        (
            with(json!({"status": "RESP_SUCCESS", "result": rules})),
            true,
        ),
        (with(json!({"result": logging})), true),
        (with(json!({"router_global": {}, "count": 0})), true),
    ] {
        let world = done(World::new(2));
        let mut answer = result(FW, "complete");
        answer["details"] = details;
        let ended = job("complete", &[answer, result(OTHER, "complete")]);
        expect_started(&world, &[FW, OTHER]);
        world.expect(one(), ended.clone());
        let ask = world.run(&format!(
            "firewalls operations device route-table --device {FW} --device {OTHER} --output json"
        ));
        world.expect(one(), ended.clone());
        let get = world.run(&format!(
            "firewalls operations device jobs get {JOB} --output json"
        ));
        for run in [&ask, &get] {
            assert_eq!(data(run), ended);
            let told = run.stderr_text();
            let of_one = told.contains(&format!("{FW} {NO_DATA}"));
            assert_eq!(of_one, !has_data, "{ended}: {told}");
            assert!(!told.contains(&format!("{OTHER} gave")), "{told}");
        }
        world.done();
    }
    // One that has not answered yet, or failed, is something else. Its state says so.
    for state in ["in_progress", "failed"] {
        let world = done(World::new(1));
        let mut answer = result(FW, state);
        answer["details"] = bare.clone();
        world.expect(one(), job(state, &[answer]));
        let get = world.run(&format!("firewalls operations device jobs get {JOB}"));
        assert_eq!(get.code(), Some(0), "{}", get.stderr_text());
        assert!(!get.stderr_text().contains("no data"), "{get:?}");
        world.done();
    }
}

#[test]
fn what_cannot_pass_ends_the_waiting() {
    let mut other = job("complete", &[result(FW, "complete")]);
    other["jobId"] = "another".into();
    for (status, answer, says) in [(410, json!({}), "HTTP 410"), (200, other, "another job")] {
        let world = done(World::new(1));
        expect_started(&world, &[FW]);
        world.expect_status(one(), status, answer);
        let run = world.run(&format!(
            "firewalls operations device route-table --device {FW}"
        ));
        assert_has(&error_of(&run, 1), &[says, GO_ON]);
        world.done();
    }
}

#[test]
fn a_signal_leaves_the_job_and_says_how_to_go_on() {
    let world = done(World::new(1));
    expect_started(&world, &[FW]);
    world.expect(one(), job("pending", &[]));
    let mut run = start(
        &world,
        &format!("firewalls operations device route-table --device {FW}"),
    );
    done(run.wait_for_stderr("the state pending"));
    done(world.fixture.wait_for_requests(3, PATIENCE));
    done(run.signal(Signal::Interrupt));
    let error = error_of(&done(run.finish()), 130);
    assert_has(&error, &["interrupted", GO_ON]);
    world.done();
}

#[test]
fn a_device_job_can_be_looked_at_and_waited_for_later() {
    let world = done(World::new(5));
    let running = job("in_progress", &[]);
    world.expect(one(), running.clone());
    let get = world.run(&format!(
        "firewalls operations device jobs get {JOB} --output json"
    ));
    assert_eq!(data(&get), running);

    let ended = job("complete", &[result(FW, "complete")]);
    world.expect(one(), running);
    world.expect(one(), ended.clone());
    let wait = world.run(&format!(
        "firewalls operations device jobs wait {JOB} --output json"
    ));
    assert_eq!(data(&wait), ended);

    // `get` only shows it.
    let failed = job("failed", &[result(FW, "failed")]);
    world.expect(one(), failed.clone());
    let get = world.run(&format!(
        "firewalls operations device jobs get {JOB} --output json"
    ));
    assert_eq!(data(&get), failed);
    // The job says which firewalls were asked, and that need not be a serial number.
    let mut missing = ended.clone();
    missing["request"]["devices"] = json!([FW, OTHER, "s3cret"]);
    world.expect(one(), missing.clone());
    world.expect(one(), missing);
    let wait = world.run(&format!("firewalls operations device jobs wait {JOB}"));
    assert_has(
        &error_of(&wait, 1),
        &["not well: 00795100001234 has no result, a firewall has no result;"],
    );
    // Without the firewalls that were asked, nobody can say that all have answered.
    let mut unknown = ended;
    unknown["request"]["devices"] = json!([]);
    world.expect(one(), unknown.clone());
    world.expect(one(), unknown);
    let wait = world.run(&format!("firewalls operations device jobs wait {JOB}"));
    assert_has(&error_of(&wait, 1), &["does not say which firewalls", LOOK]);
    world.done();
}

#[test]
fn a_device_job_that_is_not_there_is_an_error() {
    let world = done(World::new(4));
    for words in ["get", "wait"] {
        world.expect_status(one(), 404, json!({}));
        let run = world.run(&format!("firewalls operations device jobs {words} {JOB}"));
        assert_has(&error_of(&run, 1), &["no device job with that ID"]);
        let mut other = job("complete", &[]);
        other["jobId"] = "another".into();
        world.expect(one(), other);
        let run = world.run(&format!("firewalls operations device jobs {words} {JOB}"));
        assert_has(&error_of(&run, 1), &["another job"]);
        let run = world.run(&format!(
            "firewalls operations device jobs {words} s3cret/7"
        ));
        assert_has(&error_of(&run, 2), &["ID of a device job"]);
    }
    world.done();
}

#[test]
fn what_looks_like_a_secret_in_an_answer_is_hidden() {
    let mut result = result(FW, "complete");
    result["details"] = json!({
        "msg": "see https://ann:gull-code-1@example.com/x",
        "result": {"peer": {"auth_password": "gull-code-2", "note": "gull-code-2", "metric": 7}},
    });
    for output in ["json", "pretty", "table"] {
        let world = done(World::new(2));
        expect_started(&world, &[FW]);
        let ended = job("complete", std::slice::from_ref(&result));
        world.expect(one(), ended.clone());
        let ask = world.run(&format!(
            "firewalls operations device route-table --device {FW} --debug --output {output}"
        ));
        world.expect(one(), ended);
        let get = world.run(&format!(
            "firewalls operations device jobs get {JOB} --debug --output {output}"
        ));
        for run in [&ask, &get] {
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            let shown = traced(run);
            assert!(!shown.contains("gull-code"), "{shown}");
            if output == "json" {
                let peer = &data(run)["results"][0]["details"]["result"]["peer"];
                assert_eq!(peer["auth_password"], "[redacted]");
                assert_eq!(peer["metric"], 7);
            }
        }
        world.done();
    }
}

/// More than the SDK takes by default.
#[test]
fn a_large_answer_can_be_read() {
    let world = done(World::new(1));
    let mut result = result(FW, "complete");
    result["details"]["result"]["text"] = "x".repeat(9 * 1024 * 1024).into();
    world.expect(one(), job("complete", &[result]));
    let run = world.run(&format!(
        "firewalls operations device jobs get {JOB} --output table"
    ));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn help_says_what_was_tried_and_that_a_question_starts_a_job() {
    let world = done(World::new(0));
    for (words, says) in [
        ("", "were tried with a real firewall"),
        (" local-config", "Both were tried with a real firewall"),
        (" device", "The questions about routing gave none"),
        (" device route-table", "came without data"),
        (
            " device interfaces",
            "This was tried with one real firewall",
        ),
        (" device rules", "A disabled rule is left out"),
        (" device rules", "an enabled NAT rule was not in the answer"),
        (" device fib-table", "The job failed"),
        (" device bgp-policy-export", "The answer was only a text"),
        (" device dns-proxy", "and gave data"),
        (" device jobs", "were tried with a real firewall"),
    ] {
        let help = world.run(&format!("firewalls operations{words} --help"));
        let help = help.stdout_text().replace('\n', " ");
        assert!(help.contains(says), "{words}: {help}");
        if !words.contains("local-config") {
            assert_has(&help, &["changes nothing on a firewall", "starts a job"]);
        }
    }
    let error = failure(&world.run("sase operations device rules"), 2);
    assert!(error.contains("use `scm firewalls operations`"), "{error}");
    world.done();
}
