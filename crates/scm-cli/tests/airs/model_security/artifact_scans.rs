//! `scm airs model-security artifact-scans`: scans that are started once, a lookup that starts one too, and the
//! signed URL for an upload, of which nothing may show.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use scm_cli_test_harness::{Reply, Runner, Signal};

use super::scans::traced;
use super::*;

const PATH: &str = "/aims/data/v1/artifact-scans";
const LIST: &str = "artifact-scans list --output json";

/// An address with a user name, a password and a signed query.
const URI: &str = "https://cormorant-4:rigging%2F61@chandler.example/knots.git?sig=halyard-733";
const SHOWN: &str = "https://[redacted]@chandler.example/knots.git?sig=[redacted]";
const URI_SECRETS: [&str; 4] = ["cormorant-4", "rigging%2F61", "rigging/61", "halyard-733"];

/// Where the archive goes. Everything in it is secret, and so are the headers.
const URL: &str =
    "https://locker.example/slipway/knots.zip?Holder=barnacle-55&Seal=tar%2Fpitch-88&w=Qz";
const URL_SECRETS: [&str; 15] = [
    "locker",
    "slipway",
    "knots.zip",
    "Holder",
    "barnacle",
    "Seal",
    "tar%2Fpitch",
    "tar/pitch",
    "pitch-88",
    "Qz",
    "x-berth",
    "rope-ladder",
    "104857600",
    "application/zip",
    "https",
];
const EXPIRES: &str = "2026-04-02T05:21:07Z";

fn scan(number: usize, status: &str) -> Value {
    json!({
        "uuid": uuid(number), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "name": "knots", "source_type": "LOCAL",
        "channel": "API", "status": status, "artifact_type": "SKILL", "scsg_uuid": uuid(901),
        "scsg_name": "harbour watch", "fingerprint": print(7), "eval_outcome": "BLOCKED",
        "eval_summary": {"rules_failed": 2, "rules_passed": 5, "total_rules": 7},
        "uri": null, "tide": {"height": 3},
    })
}

/// A scan that has just been started, about which the service does not know much.
fn started() -> Value {
    let mut scan = scan(1, "CLASSIFYING");
    for field in [
        "artifact_type",
        "scsg_uuid",
        "scsg_name",
        "fingerprint",
        "eval_outcome",
        "eval_summary",
    ] {
        scan[field] = Value::Null;
    }
    scan
}

fn with(mut value: Value, pointer: &str, new: impl Into<Value>) -> Value {
    let (parent, field) = pointer.rsplit_once('/').unwrap_or_default();
    match value.pointer_mut(parent) {
        Some(parent) => parent[field] = new.into(),
        None => panic!("there is no {pointer}"),
    }
    value
}

fn answer(scans: &[Value], total: impl Into<Value>, capped: bool) -> Value {
    let mut answer = listed("scans", scans, total);
    answer["count_capped"] = capped.into();
    answer
}

/// What is sent for the flags of [`flags`].
fn new_scan() -> Value {
    json!({
        "name": "knots", "scsg_uuid": uuid(901), "artifact_type": "SKILL",
        "upload": {"scan_uuid": uuid(1), "checksum_crc32c": "7Kq0Zg=="},
    })
}

fn flags() -> String {
    format!(
        "--scan-name knots --supply-chain-group-id {} --upload-id {} --checksum 7Kq0Zg==",
        uuid(901),
        uuid(1)
    )
}

fn lookup() -> String {
    format!(
        "artifact-scans lookup --output json --fingerprint {} --supply-chain-group-id {}",
        print(7),
        uuid(901)
    )
}

fn looked_up() -> Value {
    json!({"fingerprint": print(7), "scsg_uuid": uuid(901)})
}

fn upload() -> Value {
    json!({
        "scan_uuid": uuid(1), "upload_url": URL, "upload_expires_at": EXPIRES,
        "upload_headers": {
            "x-berth-range": "0,104857600", "x-berth-pass": "rope-ladder-9",
            "content-type": "application/zip",
        },
    })
}

pub(super) fn path(world: &World, name: &str) -> String {
    world
        .sandbox
        .home()
        .join(name)
        .to_string_lossy()
        .into_owned()
}

fn file(world: &World, body: &Value) -> String {
    let path = path(world, "scan.json");
    fs::write(&path, body.to_string()).unwrap_or_else(|error| panic!("{error}"));
    path
}

#[track_caller]
pub(super) fn hides(text: &str, secrets: &[&str]) {
    let text = text.to_lowercase();
    for secret in secrets {
        assert!(!text.contains(&secret.to_lowercase()), "{secret}: {text}");
    }
}

/// Interrupts the program after it has sent `request`, which is never answered, and returns its error.
#[track_caller]
pub(super) fn interrupted(world: &World, request: Expect, words: &str) -> String {
    let request = request.bearer(&world.tenant.access_token);
    world.fixture.expect(request, Reply::stall());
    let words = format!("airs model-security {words}");
    let words: Vec<&str> = words.split(' ').collect();
    let running = done(world.runner(&words).start());
    // The first one was for the token.
    done(world.fixture.wait_for_requests(2, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    failure(&done(running.finish()), 130)
}

/// Answers from which nobody can tell what the service did.
fn unclear() -> [Reply; 4] {
    let reply = |status, body: &str| {
        let reply = Reply::empty(status).header("content-type", "application/json");
        reply.header("retry-after", "0").body(body)
    };
    [
        reply(500, "{}"),
        reply(503, "{}"),
        reply(201, "{\"uuid\":"),
        reply(201, "{}"),
    ]
}

// Lists.

#[test]
fn a_scan_of_a_skill_is_shown_with_its_verdict() {
    let world = world(4);
    let one = scan(1, "COMPLETED");
    let get = format!("artifact-scans get {}", uuid(1));
    world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, one.clone());
    assert_eq!(data(&run(&world, &format!("{get} --output json"))), one);
    // Nothing is invented for what the service does not know yet.
    world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, started());
    let pretty = run(&world, &get);
    let pretty = pretty.stdout_text();
    for heading in ["Outcome", "Rules failed"] {
        let mut lines = pretty.lines();
        let line = lines.find(|line| line.starts_with(heading));
        assert!(
            line.is_some_and(|line| line.trim_end().ends_with('-')),
            "{pretty}"
        );
    }
    for format in ["json", "table"] {
        let answer = answer(std::slice::from_ref(&one), 1, false);
        world.expect(page(PATH, 0), 200, answer);
        let list = run(&world, &format!("artifact-scans list --output {format}"));
        let list = list.stdout_text();
        for text in ["knots", "COMPLETED", "BLOCKED", "harbour watch"] {
            assert!(list.contains(text), "{list}");
        }
    }
    world.done();
}

#[test]
fn a_capped_total_is_not_taken_for_the_number_of_scans() {
    let scans: Vec<Value> = (0..103).map(|number| scan(number, "COMPLETED")).collect();
    let world = world(2);
    world.expect(page(PATH, 0), 200, answer(&scans[..100], 100, true));
    world.expect(page(PATH, 100), 200, answer(&scans[100..], 100, true));
    world.expect(page(PATH, 103), 200, answer(&[], Value::Null, false));
    let run_all = run(&world, &format!("{LIST} --all"));
    assert_eq!(data(&run_all).as_array().map(Vec::len), Some(103));

    world.expect(page(PATH, 0), 200, answer(&scans[..1], 2, true));
    world.expect(page(PATH, 1), 200, answer(&[], 2, true));
    failure(&run(&world, &format!("{LIST} --all")), 1);
    world.done();
}

#[test]
fn the_service_applies_the_filters() {
    let world = world(1);
    let request = page(PATH, 0)
        .query("parent_uuid", uuid(9))
        .query("statuses", "COMPLETED")
        .query("statuses", "FAILED")
        .query("fingerprint", print(7))
        .query("start_time", "2026-04-01T22:00:00Z")
        .query("end_time", "2026-04-03T00:00:00Z");
    world.expect(request, 200, answer(&[], 0, false));
    let words = format!(
        "{LIST} --parent-id {} --status COMPLETED --status FAILED --fingerprint {} \
         --start 2026-04-02T00:00:00+02:00 --end 2026-04-03T00:00:00Z",
        uuid(9),
        print(7),
    );
    assert_eq!(data(&run(&world, &words)), json!([]));
    for (flag, value) in [
        ("--parent-id", "knots"),
        ("--status", "DONE"),
        ("--fingerprint", "abc"),
    ] {
        let error = failure(&run(&world, &format!("{LIST} {flag} {value}")), 2);
        assert!(error.contains(flag), "{error}");
    }
    world.done();
}

#[test]
fn the_list_says_that_it_leaves_out_a_batch() {
    let world = world(1);
    let list = help(&world, "artifact-scans list");
    for text in ["the batch itself is in no list", "`get` with its ID"] {
        assert!(list.contains(text), "{list}");
    }

    let batch = with(
        scan(9, "ANALYZING"),
        "/batch_summary",
        json!({
            "total": 6, "completed": 4, "failed": 1, "blocked": 2, "allowed": 2,
        }),
    );
    world.expect(Expect::get(format!("{PATH}/{}", uuid(9))), 200, batch);
    let shown = run(&world, &format!("artifact-scans get {}", uuid(9)));
    let shown = shown.stdout_text();
    for (heading, count) in [("Scans in the batch", '6'), ("Blocked in the batch", '2')] {
        let mut lines = shown.lines();
        let line = lines.find(|line| line.starts_with(heading));
        assert!(
            line.is_some_and(|line| line.trim_end().ends_with(count)),
            "{shown}"
        );
    }
    world.done();
}

#[test]
fn no_output_and_no_trace_has_the_secrets_of_a_uri() {
    let world = world(6);
    let one = with(scan(1, "FAILED"), "/uri", URI);
    let one = with(
        one,
        "/error_message",
        "no rigging/61 for cormorant-4, halyard-733",
    );
    for format in ["json", "pretty", "table"] {
        world.expect(Expect::get(format!("{PATH}/{}", uuid(1))), 200, one.clone());
        let list = answer(std::slice::from_ref(&one), 1, false);
        world.expect(page(PATH, 0), 200, list);
        for words in [format!("get {}", uuid(1)), "list".into()] {
            let run = run(
                &world,
                &format!("artifact-scans {words} --debug --output {format}"),
            );
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            hides(&run.stdout_text(), &URI_SECRETS);
            hides(&run.stderr_text(), &URI_SECRETS);
            // People see it only with one scan.
            if format == "json" || words != "list" {
                assert!(run.stdout_text().contains(SHOWN), "{}", run.stdout_text());
            }
        }
    }
    hides(&traced(&world), &URI_SECRETS);
    world.done();
}

// Create.

#[test]
fn a_scan_of_an_upload_is_started_once() {
    let world = world(1);
    let body = with(new_scan(), "/channel", "CI_CD");
    let body = with(body, "/upload/uri", "https://chandler.example/knots.git");
    world.expect(
        Expect::post(PATH).json(body.clone()),
        201,
        with(started(), "/channel", "CI_CD"),
    );
    let words = format!(
        "artifact-scans create --output json {} --channel CI_CD \
         --source-uri https://chandler.example/knots.git",
        flags()
    );
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(data(&dry), body);
    assert!(dry.stderr_text().contains("nothing changed"));
    // The service does not know the type and the group yet, and that is no other scan.
    assert_eq!(data(&run(&world, &words))["uuid"], uuid(1));
    world.done();
}

/// There is only one type, so a file that leaves it open means that one.
#[test]
fn a_null_for_the_type_is_like_no_type() {
    let world = world(1);
    let file = file(&world, &with(new_scan(), "/artifact_type", Value::Null));
    let create = format!("artifact-scans create --output json --file {file}");
    let dry = run(&world, &format!("{create} --dry-run"));
    assert_eq!(data(&dry), new_scan());
    let there = scan(1, "COMPLETED");
    world.expect(Expect::post(PATH).json(new_scan()), 200, there.clone());
    assert_eq!(data(&run(&world, &create)), there);
    world.done();
}

/// The service answers with the scan that is there, and nothing in the answer tells it from a new one.
#[test]
fn the_same_upload_again_shows_its_scan_and_does_not_claim_a_new_one() {
    let world = world(2);
    for (status, answer) in [(201, started()), (200, scan(1, "COMPLETED"))] {
        world.expect(Expect::post(PATH).json(new_scan()), status, answer.clone());
        let run = run(
            &world,
            &format!("artifact-scans create --output json {}", flags()),
        );
        assert_eq!(data(&run), answer);
        let status = run.stderr_text();
        assert!(
            status.contains("unless this upload already had one"),
            "{status}"
        );
    }
    world.done();
}

#[test]
fn the_same_upload_with_something_else_is_an_error() {
    for (pointer, value, field) in [
        ("/name", json!("bends"), "`name`"),
        ("/scsg_uuid", json!(uuid(902)), "`scsg_uuid`"),
        ("/channel", json!("API"), "`channel`"),
    ] {
        let world = world(1);
        let there = with(scan(1, "COMPLETED"), "/channel", "CI_CD");
        let there = with(there, pointer, value);
        let body = with(new_scan(), "/channel", "CI_CD");
        world.expect(Expect::post(PATH).json(body), 200, there);
        let words = format!("artifact-scans create {} --channel CI_CD", flags());
        let error = failure(&run(&world, &words), 1);
        assert!(error.contains(&uuid(1)) && error.contains(field), "{error}");
        assert!(error.contains("not what was sent"), "{error}");
        assert!(!error.contains("created"), "{error}");
        world.done();
    }
}

/// Nothing that the service sends in the place of an ID is shown.
#[test]
fn another_scan_without_an_id_is_an_error_that_does_not_show_what_came() {
    for id in [URI, ""] {
        let world = world(1);
        let there = with(scan(1, "COMPLETED"), "/uuid", id);
        let there = with(there, "/name", "bends");
        world.expect(Expect::post(PATH).json(new_scan()), 200, there);
        let words = format!("artifact-scans create {}", flags());
        let error = failure(&run(&world, &words), 1);
        for text in ["no ID", "`name`", "may already have acted on it"] {
            assert!(error.contains(text), "{error}");
        }
        hides(&error, &URI_SECRETS);
        world.done();
    }
}

#[test]
fn a_scan_that_may_have_started_is_not_tried_again() {
    let create = format!("artifact-scans create {}", flags());
    let request = || Expect::post(PATH).json(new_scan());
    let mut errors = Vec::new();
    for reply in unclear() {
        let world = world(1);
        world
            .fixture
            .expect(request().bearer(&world.tenant.access_token), reply);
        errors.push(failure(&run(&world, &create), 1));
        world.done();
    }
    let world = world(1);
    errors.push(interrupted(&world, request(), &create));
    world.done();
    for error in errors {
        for text in [
            "may already have acted on it",
            "may be billed",
            "same upload ID",
        ] {
            assert!(error.contains(text), "{error}");
        }
    }
}

#[test]
fn a_uri_with_secrets_belongs_in_a_file() {
    let world = world(2);
    let body = with(new_scan(), "/upload/uri", URI);
    let file = file(&world, &body);
    let create = format!("artifact-scans create --debug --output json --file {file}");
    let dry = run(&world, &format!("{create} --dry-run"));
    assert_eq!(data(&dry)["upload"]["uri"], SHOWN);
    hides(&dry.stdout_text(), &URI_SECRETS);
    hides(&dry.stderr_text(), &URI_SECRETS);
    world.expect(
        Expect::post(PATH).json(body.clone()),
        201,
        with(started(), "/uri", URI),
    );
    let made = run(&world, &create);
    assert_eq!(data(&made)["uri"], SHOWN);
    hides(&made.stdout_text(), &URI_SECRETS);
    let refused = json!({"detail": [{"msg": "no", "input": URI}]});
    world.expect(Expect::post(PATH).json(body), 422, refused);
    let error = failure(&run(&world, &create), 1);
    assert!(!error.contains("same upload ID"), "{error}");
    hides(&error, &URI_SECRETS);
    hides(&traced(&world), &URI_SECRETS);

    let words = format!("artifact-scans create {} --source-uri {URI}", flags());
    let error = failure(&run(&world, &words), 2);
    assert!(error.contains("`--source-uri`"), "{error}");
    hides(&error, &URI_SECRETS);
    let hidden = self::file(&world, &with(new_scan(), "/upload/uri", SHOWN));
    let error = failure(
        &run(&world, &format!("artifact-scans create --file {hidden}")),
        1,
    );
    assert!(error.contains("`upload.uri`"), "{error}");
    world.done();
}

#[test]
fn what_the_service_would_not_take_is_refused_before_it_is_sent() {
    let world = world(0);
    for (pointer, value, says) in [
        ("/scsg_uuid", json!("harbour watch"), "`scsg_uuid`"),
        ("/scsg_uuid", Value::Null, "`scsg_uuid`"),
        ("/label", json!("x"), "`label`"),
        ("/artifact_type", json!("MODEL"), "`artifact_type`"),
        ("/name", json!("k".repeat(257)), "`name`"),
        ("/upload/scan_uuid", json!("knots"), "`upload.scan_uuid`"),
        (
            "/upload/checksum_crc32c",
            json!("7Kq0Zg"),
            "`upload.checksum_crc32c`",
        ),
        (
            "/upload/checksum_crc32c",
            json!("7Kq0Zh=="),
            "`upload.checksum_crc32c`",
        ),
        ("/upload/url", json!("x"), "`upload.url`"),
        ("/upload", json!("x"), "`upload"),
    ] {
        let file = file(&world, &with(new_scan(), pointer, value));
        for more in ["", " --dry-run"] {
            let words = format!("artifact-scans create --file {file}{more}");
            let error = failure(&run(&world, &words), 1);
            assert!(error.contains(says), "{pointer}: {error}");
        }
    }
    for flag in [
        "--scan-name",
        "--supply-chain-group-id",
        "--upload-id",
        "--checksum",
    ] {
        let flags = flags();
        let mut words: Vec<&str> = flags.split(' ').collect();
        let place = words.iter().position(|word| *word == flag).unwrap();
        words.drain(place..place + 2);
        let words = format!("artifact-scans create {}", words.join(" "));
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains(flag), "{error}");
    }
    world.done();
}

#[test]
fn help_says_what_a_scan_costs() {
    let world = world(0);
    let create = help(&world, "artifact-scans create");
    for text in [
        "may be billed",
        "daily limit",
        "`--dry-run` starts none",
        "same upload ID",
        "another name, group or channel",
        "`upload-url`",
    ] {
        assert!(create.contains(text), "{create}");
    }
    let lookup = help(&world, "artifact-scans lookup");
    for text in [
        "starts a scan each time",
        "may be billed",
        "`--dry-run` starts none",
    ] {
        assert!(lookup.contains(text), "{lookup}");
    }
    let upload = help(&world, "artifact-scans upload-url");
    for text in ["15 minutes", "100 MB", "starts no scan"] {
        assert!(upload.contains(text), "{upload}");
    }
    world.done();
}

// Lookup.

#[test]
fn a_lookup_starts_one_scan() {
    let world = world(1);
    let body = with(looked_up(), "/channel", "CI_CD");
    let found = with(scan(3, "COMPLETED"), "/uri", URI);
    let found = with(found, "/note", "from cormorant-4");
    let request = Expect::post(format!("{PATH}/lookup")).json(body);
    world.expect(request, 201, found.clone());
    let words = format!("{} --channel CI_CD --debug", lookup());
    let dry = run(&world, &format!("{words} --dry-run"));
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr_text());
    assert_eq!(dry.stdout_text(), "");
    let status = dry.stderr_text();
    for text in ["dry run", &print(7), "start a scan", "nothing changed"] {
        assert!(status.contains(text), "{status}");
    }
    let run = run(&world, &words);
    let shown = with(with(found, "/uri", SHOWN), "/note", "from [redacted]");
    assert_eq!(data(&run), shown);
    let status = run.stderr_text();
    assert!(
        status.contains("started") && status.contains(&uuid(3)),
        "{status}"
    );
    hides(&run.stdout_text(), &URI_SECRETS);
    hides(&traced(&world), &URI_SECRETS);
    world.done();
}

#[test]
fn a_lookup_without_a_match_says_what_to_do() {
    let world = world(1);
    let request = Expect::post(format!("{PATH}/lookup")).json(looked_up());
    world.expect(request, 404, json!({"detail": "mizzen"}));
    let error = failure(&run(&world, &lookup()), 1);
    for text in [
        "HTTP 404",
        "no scan was started",
        "`artifact-scans upload-url`",
        "`artifact-scans create`",
    ] {
        assert!(error.contains(text), "{error}");
    }
    assert!(
        !error.contains("mizzen") && !error.contains("may already have acted"),
        "{error}"
    );
    world.done();
}

#[test]
fn a_lookup_that_may_have_started_a_scan_is_not_tried_again() {
    let request = || Expect::post(format!("{PATH}/lookup")).json(looked_up());
    let mut errors = Vec::new();
    for reply in unclear() {
        let world = world(1);
        world
            .fixture
            .expect(request().bearer(&world.tenant.access_token), reply);
        errors.push(failure(&run(&world, &lookup()), 1));
        world.done();
    }
    let world = world(1);
    errors.push(interrupted(&world, request(), &lookup()));
    world.done();
    for error in errors {
        for text in [
            "may already have acted on it",
            "may be billed",
            "`artifact-scans list --fingerprint`",
        ] {
            assert!(error.contains(text), "{error}");
        }
    }
}

#[test]
fn a_lookup_that_answers_with_another_skill_is_an_error() {
    for (pointer, value) in [("/fingerprint", print(8)), ("/scsg_uuid", uuid(902))] {
        let world = world(1);
        let request = Expect::post(format!("{PATH}/lookup")).json(looked_up());
        world.expect(request, 201, with(scan(3, "COMPLETED"), pointer, value));
        let error = failure(&run(&world, &lookup()), 1);
        assert!(error.contains("may already have acted on it"), "{error}");
        assert!(error.contains(&format!("`{}`", &pointer[1..])), "{error}");
        world.done();
    }
}

/// Nothing that the service sends in the place of an ID is shown.
#[test]
fn a_lookup_without_an_id_is_an_error() {
    let world = world(1);
    let request = Expect::post(format!("{PATH}/lookup")).json(looked_up());
    let found = with(scan(3, "COMPLETED"), "/uuid", URI);
    world.expect(request, 201, with(found, "/fingerprint", print(8)));
    let error = failure(&run(&world, &lookup()), 1);
    for text in [
        "no ID",
        "may already have acted on it",
        "`artifact-scans list --fingerprint`",
    ] {
        assert!(error.contains(text), "{error}");
    }
    hides(&error, &URI_SECRETS);
    world.done();
}

#[test]
fn a_lookup_needs_a_fingerprint_and_a_group() {
    let world = world(0);
    let upper = print(7).replace('0', "A");
    for (words, says) in [
        (lookup().replace(&print(7), &upper), "--fingerprint"),
        (
            lookup().replace(&uuid(901), "harbour"),
            "--supply-chain-group-id",
        ),
        (
            format!("artifact-scans lookup --fingerprint {}", print(7)),
            "--supply-chain-group-id",
        ),
        (format!("{} --channel BOAT", lookup()), "--channel"),
    ] {
        let error = failure(&run(&world, &words), 2);
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

// Upload URL.

#[test]
fn an_upload_url_and_its_headers_go_to_their_file_and_nowhere_else() {
    let world = world(3);
    // The service may repeat a secret, or have a field that nobody knows.
    let answer = with(upload(), "/hint", format!("PUT {URL} with rope-ladder-9"));
    let answer = with(answer, "/x-berth-copy", json!({"seal": "tar/pitch-88"}));
    for format in ["json", "pretty", "table"] {
        let path = path(&world, format);
        world.expect(
            Expect::post(format!("{PATH}/upload-url")),
            200,
            answer.clone(),
        );
        let run = run(
            &world,
            &format!("artifact-scans upload-url --secret-output {path} --debug --output {format}"),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        for text in [run.stdout_text(), run.stderr_text()] {
            hides(&text, &URL_SECRETS);
        }
        for text in [uuid(1), EXPIRES.into()] {
            assert!(run.stdout_text().contains(&text), "{}", run.stdout_text());
        }
        if format == "json" {
            let expected = json!({"scan_uuid": uuid(1), "upload_expires_at": EXPIRES});
            assert_eq!(data(&run), expected);
        }
        assert!(run.stderr_text().contains(&path), "{}", run.stderr_text());
        let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved, upload());
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    hides(&traced(&world), &URL_SECRETS);
    world.done();
}

/// The ID and the end are no secrets, also if the URL or a header has them.
#[test]
fn an_upload_url_does_not_hide_the_id_of_the_upload() {
    let world = world(1);
    let url = format!(
        "https://locker.example/{0}.zip?id={0}&until={EXPIRES}&key=u/{0}",
        uuid(1)
    );
    let answer = with(upload(), "/upload_url", url);
    let answer = with(answer, "/upload_headers/x-berth-id", uuid(1));
    world.expect(Expect::post(format!("{PATH}/upload-url")), 200, answer);
    let path = path(&world, "upload.json");
    let words = format!("artifact-scans upload-url --output json --secret-output {path}");
    let expected = json!({"scan_uuid": uuid(1), "upload_expires_at": EXPIRES});
    assert_eq!(data(&run(&world, &words)), expected);
    world.done();
}

#[test]
fn nothing_is_asked_for_if_the_file_cannot_be_written() {
    let world = world(0);
    let taken = path(&world, "taken");
    fs::write(&taken, "mine").unwrap();
    for (more, code, says) in [
        (String::new(), 2, "--secret-output"),
        (" --secret-output -".into(), 2, "standard output"),
        (format!(" --secret-output {taken}"), 1, "exists already"),
        (
            format!(" --secret-output {}", path(&world, "no/file")),
            1,
            "folder does not exist",
        ),
    ] {
        let error = failure(
            &run(&world, &format!("artifact-scans upload-url{more}")),
            code,
        );
        assert!(error.contains(says), "{error}");
    }
    assert_eq!(fs::read_to_string(&taken).unwrap(), "mine");
    world.done();
}

#[test]
fn an_upload_url_that_cannot_be_saved_is_reported_as_lost() {
    let world = world(1);
    let path = path(&world, "upload.json");
    world.expect(Expect::post(format!("{PATH}/upload-url")), 200, upload());
    // The file can be created, but nothing can be written to it.
    let script = "trap '' XFSZ; ulimit -f 0; exec \"$0\" \"$@\"";
    let runner = Runner::new(&world.sandbox, "/bin/sh").args(["-c", script, super::super::SCM]);
    let words = [
        "airs",
        "model-security",
        "artifact-scans",
        "upload-url",
        "--secret-output",
        &path,
    ];
    let error = failure(&done(runner.args(words).run()), 1);
    for text in [
        "is lost",
        "`--secret-output`",
        "no scan was started",
        "`artifact-scans upload-url`",
    ] {
        assert!(error.contains(text), "{error}");
    }
    hides(&error, &URL_SECRETS);
    assert!(!fs::exists(&path).unwrap());
    world.done();
}

#[test]
fn an_upload_url_that_is_not_one_is_not_saved_and_not_shown() {
    for (pointer, value, says) in [
        ("/upload_url", json!(""), "`upload_url`"),
        ("/upload_url", json!("****"), "`upload_url`"),
        (
            "/upload_url",
            json!(URL.replace("https", "http")),
            "`upload_url`",
        ),
        ("/upload_url", json!(format!("{URL}\n")), "`upload_url`"),
        (
            "/upload_headers/x-berth-pass",
            json!("rope-ladder-9\r\nHost: slipway"),
            "`upload_headers`",
        ),
        (
            "/upload_headers/x-berth-pass",
            json!("[redacted]"),
            "`upload_headers`",
        ),
        // The URL in the place of what is shown.
        ("/scan_uuid", json!(URL), "is lost"),
        ("/upload_expires_at", json!(URL), "is lost"),
        ("/upload_url", Value::Null, "is lost"),
        ("/upload_headers", Value::Null, "is lost"),
    ] {
        let world = world(1);
        let path = path(&world, "upload.json");
        let answer = with(upload(), pointer, value);
        world.expect(Expect::post(format!("{PATH}/upload-url")), 200, answer);
        let words = format!("artifact-scans upload-url --debug --secret-output {path}");
        let error = failure(&run(&world, &words), 1);
        assert!(
            error.contains(says) && error.contains("is lost"),
            "{pointer}: {error}"
        );
        assert!(error.contains("no scan was started"), "{pointer}: {error}");
        hides(&error, &URL_SECRETS);
        hides(&traced(&world), &URL_SECRETS);
        assert!(!fs::exists(&path).unwrap());
        world.done();
    }
}

#[test]
fn an_upload_url_that_does_not_come_leaves_no_file() {
    let request = || Expect::post(format!("{PATH}/upload-url"));
    let mut errors = Vec::new();
    for reply in unclear() {
        let world = world(1);
        let path = path(&world, "upload.json");
        world
            .fixture
            .expect(request().bearer(&world.tenant.access_token), reply);
        let words = format!("artifact-scans upload-url --secret-output {path}");
        errors.push(failure(&run(&world, &words), 1));
        assert!(!fs::exists(&path).unwrap());
        world.done();
    }
    let interrupt = world(1);
    let file = path(&interrupt, "upload.json");
    let words = format!("artifact-scans upload-url --secret-output {file}");
    errors.push(interrupted(&interrupt, request(), &words));
    assert!(!fs::exists(&file).unwrap());
    interrupt.done();
    for error in errors {
        for text in [
            "may already have acted on it",
            "is lost",
            "no scan was started",
        ] {
            assert!(error.contains(text), "{error}");
        }
    }

    let world = world(1);
    let file = path(&world, "upload.json");
    world.expect(request(), 403, upload());
    let words = format!("artifact-scans upload-url --secret-output {file}");
    let error = failure(&run(&world, &words), 1);
    assert!(!error.contains("lost"), "{error}");
    hides(&error, &URL_SECRETS);
    assert!(!fs::exists(&file).unwrap());
    world.done();
}

#[test]
fn the_old_flags_name_the_new_ones() {
    let world = world(0);
    for (words, says) in [
        (
            "list --artifact-type s3cret",
            "--artifact-type` was dropped",
        ),
        (
            "list --parent-uuid s3cret",
            "artifact-scans list --parent-id`",
        ),
        ("create --config s3cret", "artifact-scans create --file`"),
        (
            "lookup --config s3cret",
            "artifact-scans lookup --fingerprint`",
        ),
        (
            "lookup --scsg-uuid s3cret",
            "artifact-scans lookup --supply-chain-group-id`",
        ),
    ] {
        let error = failure(&run(&world, &format!("artifact-scans {words}")), 2);
        assert!(error.contains(says), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }
    world.done();
}
