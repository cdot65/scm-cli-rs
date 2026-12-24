//! `scm airs supplychain scan`: an archive goes to a storage that the service names, and then a scan starts that
//! may be billed. So most of these tests are about what is sent where, and about what is known of the scan when a
//! step fails.

use std::fs;
use std::os::unix::fs::symlink;
use std::time::Duration;

use scm_cli_test_harness::{Expect, Fixture, Reply, Run, Runner, Signal};

use super::super::{World, traced};
use super::groups::{PATH as GROUPS, group, in_list, member};
use super::workspace::{dock, looks_up, world};
use super::{Value, data, done, failure, help, hides, json, listed, page, path, print, uuid};

const SCANS: &str = "/aims/data/v1/artifact-scans";
const PATIENCE: Duration = Duration::from_secs(20);

/// The smallest file that looks like an archive with a file in it, and what the service wants to know of it.
const ARCHIVE: &[u8] = b"PK\x03\x04a small boatPK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
const CHECKSUM: &str = "UAcJeA==";

/// The path at the storage, the parts of the address, and a header. Nothing of them may show.
const SLIP: &str = "/slipway/knots.zip";
const SEAL: &str = "tar-pitch-88-under-the-keel";
const PASS: &str = "rope-ladder-9";
const SECRETS: [&str; 4] = ["slipway", "tar-pitch", "rope-ladder", "x-berth"];

/// The tenant with an archive `tide.zip`, and the storage.
struct Harbour {
    world: World,
    storage: Fixture,
}

impl Harbour {
    fn new() -> Self {
        let world = world(1);
        fs::write(world.sandbox.home().join("tide.zip"), ARCHIVE)
            .unwrap_or_else(|error| panic!("{error}"));
        let storage = done(Fixture::start());
        Self { world, storage }
    }

    fn url(&self) -> String {
        format!("{}{SLIP}?Seal={SEAL}", self.storage.url())
    }

    fn slot(&self) -> Value {
        json!({
            "scan_uuid": uuid(1), "upload_url": self.url(), "upload_expires_at": "2026-04-02T05:21:07Z",
            "upload_headers": {
                "x-berth-pass": PASS, "content-type": "application/zip",
                "Host": self.storage.address().to_string(),
            },
        })
    }

    /// Expects the look for a group: `convoy` alone has rules for skills.
    fn groups(&self) -> &Self {
        let all = [convoy(), without_rules(4, "raft")];
        let answer = listed("supply_chain_security_groups", &all, 2);
        self.world.expect(page(GROUPS, 0), 200, answer);
        self
    }

    fn slots(&self, answer: Value) -> &Self {
        self.world.expect(ask(), 200, answer);
        self
    }

    fn uploads(&self, reply: Reply) -> &Self {
        let put = Expect::put(SLIP)
            .query("Seal", SEAL)
            .header("x-berth-pass", PASS)
            .header("content-type", "application/zip")
            .bytes(ARCHIVE);
        self.storage.expect(put, reply);
        self
    }

    /// Expects everything up to the start of the scan.
    fn up_to_the_start(&self) -> &Self {
        self.groups().slots(self.slot()).uploads(Reply::empty(200))
    }

    fn starts(&self, reply: Reply) -> &Self {
        let start = start().bearer(&self.world.tenant.access_token);
        self.world.fixture.expect(start, reply);
        self
    }

    fn looks(&self, status: u16, answer: Value) -> &Self {
        self.world.expect(look(), status, answer);
        self
    }

    fn runner(&self, more: &str) -> Runner<'_> {
        let archive = path(&self.world, "tide.zip");
        let mut args = vec!["airs", "supplychain", "scan", &archive];
        args.extend(more.split_whitespace());
        self.world.runner(&args)
    }

    #[track_caller]
    fn run(&self, more: &str) -> Run {
        done(self.runner(more).run())
    }

    /// Stops the program with Ctrl-C after that many requests at the tenant and at the storage.
    #[track_caller]
    fn interrupted(&self, requests: usize, uploads: usize) -> String {
        let running = done(self.runner("").start());
        done(self.world.fixture.wait_for_requests(requests, PATIENCE));
        done(self.storage.wait_for_requests(uploads, PATIENCE));
        done(running.signal(Signal::Interrupt));
        failure(&done(running.finish()), 130)
    }

    #[track_caller]
    fn done(self) {
        self.world.done();
        done(self.storage.verify());
    }
}

fn convoy() -> Value {
    in_list(&group(3, "convoy", &[], &[member(12, "SKILL", "LOCAL")]))
}

fn without_rules(number: usize, name: &str) -> Value {
    let mut group = in_list(&group(number, name, &[], &[]));
    group["enabled_skill_rule_count"] = 0.into();
    group
}

fn ask() -> Expect {
    Expect::post(format!("{SCANS}/upload-url")).any_body()
}

fn body() -> Value {
    json!({
        "name": "tide", "artifact_type": "SKILL", "scsg_uuid": uuid(3),
        "upload": {"scan_uuid": uuid(1), "checksum_crc32c": CHECKSUM},
    })
}

fn start() -> Expect {
    Expect::post(SCANS).json(body())
}

fn look() -> Expect {
    Expect::get(format!("{SCANS}/{}", uuid(1)))
}

fn scan(status: &str, outcome: Option<&str>) -> Value {
    json!({
        "uuid": uuid(1), "tsg_id": "1", "created_at": "2026-04-02T05:06:07Z",
        "updated_at": "2026-04-02T05:09:00Z", "name": "tide", "source_type": "LOCAL", "channel": "API",
        "status": status, "artifact_type": "SKILL", "scsg_uuid": uuid(3), "scsg_name": "convoy",
        "fingerprint": print(7), "eval_outcome": outcome, "uri": null, "eval_summary": null,
    })
}

fn batch(status: &str, counts: [u32; 5]) -> Value {
    let mut scan = scan(status, None);
    let [total, completed, failed, blocked, allowed] = counts;
    scan["batch_summary"] = json!({
        "total": total, "completed": completed, "failed": failed, "blocked": blocked, "allowed": allowed,
    });
    scan
}

fn begun() -> Reply {
    Reply::json(201, scan("CLASSIFYING", None))
}

/// The command that every message about a scan names, once there can be one.
fn go_on() -> String {
    format!(
        "scm airs supplychain skill-scans get {} --tenant lab",
        uuid(1)
    )
}

/// The error of a run before the scan could start.
#[track_caller]
fn nothing_started(run: &Run) -> String {
    let error = failure(run, 1);
    assert!(error.contains("no scan was started"), "{error}");
    assert!(!error.contains("may already have acted"), "{error}");
    hides(&error, &SECRETS);
    error
}

// What is sent, and where.

#[test]
fn an_archive_is_uploaded_scanned_and_its_outcome_shown() {
    let harbour = Harbour::new();
    harbour.up_to_the_start().starts(begun());
    // So soon, the service need not find it.
    harbour.looks(404, json!({"detail": "mizzen"}));
    harbour.looks(200, scan("ANALYZING", Some("PENDING")));
    let ended = scan("COMPLETED", Some("ALLOWED"));
    harbour.looks(200, ended.clone());
    let run = harbour.run("--output json --debug");
    assert_eq!(data(&run), ended);
    let told = run.stderr_text();
    for text in [
        "the supply chain group convoy",
        "in the default workspace",
        "38 bytes",
        "ALLOWED",
        &go_on(),
    ] {
        assert!(told.contains(text), "{text}: {told}");
    }
    hides(&told, &SECRETS);
    let trace = traced(&harbour.world);
    hides(&trace, &SECRETS);
    let port = harbour.storage.address().port().to_string();
    assert!(!trace.contains(&port), "{trace}");
    harbour.done();
}

/// The service could repeat the address or a header in any field of the scan.
#[test]
fn an_address_that_the_service_repeats_is_hidden() {
    let harbour = Harbour::new();
    let repeats = |mut scan: Value| {
        scan["error_message"] = format!("moored at {} with {PASS}", harbour.url()).into();
        scan["uri"] = harbour.url().into();
        scan
    };
    let first = repeats(scan("CLASSIFYING", None));
    harbour.up_to_the_start().starts(Reply::json(201, first));
    harbour.looks(200, repeats(scan("COMPLETED", Some("ALLOWED"))));
    let run = harbour.run("--output json --debug");
    let shown = data(&run);
    assert_eq!(
        shown["error_message"],
        "moored at [redacted] with [redacted]"
    );
    // Of an address, only what is no secret is shown.
    hides(&shown.to_string(), &[SEAL, PASS]);
    hides(&run.stderr_text(), &SECRETS);
    hides(&traced(&harbour.world), &SECRETS);
    harbour.done();
}

/// The storage gets what the service signed and nothing of the tenant, and the service gets nothing of the address.
#[test]
fn the_storage_gets_no_credentials_and_no_workspace() {
    let harbour = Harbour::new();
    looks_up(&harbour.world, "dock", &[dock()]);
    let in_dock = |expect: Expect| expect.header("x-workspace-id", "dock_scope_7");
    let groups = listed("supply_chain_security_groups", &[convoy()], 1);
    harbour.world.expect(in_dock(page(GROUPS, 0)), 200, groups);
    harbour.world.expect(in_dock(ask()), 200, harbour.slot());
    harbour.uploads(Reply::empty(201));
    let first = scan("CLASSIFYING", None);
    harbour.world.expect(in_dock(start()), 201, first);
    let ended = scan("COMPLETED", Some("BLOCKED"));
    harbour.world.expect(in_dock(look()), 200, ended);

    let run = harbour.run("--workspace dock --output json");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let told = run.stderr_text();
    let command = format!("skill-scans get {} --workspace dock --tenant lab", uuid(1));
    assert!(told.contains(&command), "{told}");
    let violations = format!("--skill-scan-id {} --workspace dock --tenant lab", uuid(1));
    assert!(told.contains(&violations), "{told}");

    let uploads = harbour.storage.requests();
    assert_eq!(uploads.len(), 1);
    let mut headers = uploads[0].header_names().to_vec();
    headers.sort();
    let expected = [
        "accept",
        "accept-encoding",
        "content-length",
        "content-type",
        "host",
        "user-agent",
        "x-berth-pass",
    ];
    assert_eq!(headers, expected);
    for request in harbour.world.fixture.requests() {
        assert!(!request.path().contains("slipway"), "{}", request.path());
        let names = request.header_names();
        assert!(!names.iter().any(|name| name == "x-berth-pass"));
    }
    harbour.done();
}

#[test]
fn flags_name_the_scan_and_the_group() {
    let harbour = Harbour::new();
    let all = [convoy(), in_list(&group(5, "fleet", &[], &[]))];
    let answer = listed("supply_chain_security_groups", &all, 2);
    harbour.world.expect(page(GROUPS, 0), 200, answer);
    harbour.slots(harbour.slot()).uploads(Reply::empty(200));
    let mut sent = body();
    sent["name"] = "Tide-table".into();
    let mut started = scan("CLASSIFYING", None);
    started["name"] = "Tide-table".into();
    let request = Expect::post(SCANS).json(sent);
    harbour.world.expect(request, 201, started.clone());
    let run = harbour.run("--group convoy --scan-name Tide-table --no-wait --output json");
    assert_eq!(data(&run), started);
    assert!(
        run.stderr_text().contains(&go_on()),
        "{}",
        run.stderr_text()
    );
    harbour.done();
}

#[test]
fn a_dry_run_looks_up_and_uploads_nothing() {
    let harbour = Harbour::new();
    harbour.groups();
    let run = harbour.run("--dry-run --output table");
    let expected = json!({"name": "tide", "artifact_type": "SKILL", "scsg_uuid": uuid(3)});
    assert_eq!(data(&run), expected);
    let told = run.stderr_text();
    for text in [
        "dry run",
        "convoy",
        "in the default workspace",
        "nothing was sent",
    ] {
        assert!(told.contains(text), "{told}");
    }
    harbour.done();
}

// The file.

#[test]
fn a_file_that_cannot_be_an_archive_is_refused_before_anything_is_sent() {
    let world = world(0);
    let home = world.sandbox.home();
    let write = |name: &str, content: &[u8]| {
        fs::write(home.join(name), content).unwrap_or_else(|error| panic!("{error}"));
    };
    write("empty.zip", b"");
    write("text.zip", b"PKzip is a fine program, but this is a text");
    write("cut.zip", &ARCHIVE[..16]);
    write("no-files.zip", &ARCHIVE[16..]);
    let large = fs::File::create(home.join("large.zip"));
    let sized = large.and_then(|file| file.set_len(100 * 1024 * 1024 + 1));
    sized.unwrap_or_else(|error| panic!("{error}"));
    for (name, why) in [
        ("empty.zip", "is empty"),
        ("text.zip", "is not a ZIP archive"),
        ("cut.zip", "is not a ZIP archive"),
        ("no-files.zip", "is not a ZIP archive"),
        ("large.zip", "more than the 104857600 bytes"),
        ("missing.zip", "No such file"),
        (".", "is not a regular file"),
        ("/dev/null", "is not a regular file"),
        // It says that it is empty, and is not.
        ("/proc/version", "changed while scm read it"),
    ] {
        if name.starts_with("/proc") && !cfg!(target_os = "linux") {
            continue;
        }
        let file = home.join(name).display().to_string();
        for more in [&[][..], &["--dry-run"]] {
            let args = [
                &["airs", "supplychain", "scan", &file, "--scan-name", "x"],
                more,
            ]
            .concat();
            let error = failure(&done(world.runner(&args).run()), 1);
            assert!(error.contains(why), "{name}: {error}");
            assert!(error.contains("no scan was started"), "{name}: {error}");
        }
    }
    world.done();
}

/// What counts is the content, and a link is as good as the file.
#[test]
fn the_name_of_the_file_need_not_say_that_it_is_an_archive() {
    let harbour = Harbour::new();
    let home = harbour.world.sandbox.home();
    let linked = symlink(home.join("tide.zip"), home.join("knots.skill"));
    linked.unwrap_or_else(|error| panic!("{error}"));
    harbour.groups();
    let link = path(&harbour.world, "knots.skill");
    let args = ["airs", "supplychain", "scan", &link, "--dry-run"];
    let run = done(harbour.world.runner(&args).run());
    assert_eq!(data(&run)["name"], "knots.skill");
    harbour.done();
}

#[test]
fn a_file_name_that_is_no_name_for_a_scan_asks_for_one() {
    let world = world(0);
    let home = world.sandbox.home();
    // That of the harness can be no name of a file.
    let config = world.sandbox.config_home().join("scm-cli/tenants/lab.toml");
    let tenant = fs::read_to_string(config).unwrap_or_else(|error| panic!("{error}"));
    let secret = "herring-under-oak-31";
    let tenant = tenant.replace(&world.tenant.client_secret, secret);
    done(world.sandbox.write_config("tenants/lab.toml", tenant));
    for name in [
        "ti\u{1b}[31mde.zip",
        " tide.zip",
        ".zip",
        "of-herring-under-oak-31.zip",
    ] {
        fs::write(home.join(name), ARCHIVE).unwrap_or_else(|error| panic!("{error}"));
        let file = home.join(name).display().to_string();
        let args = ["airs", "supplychain", "scan", &file];
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("--scan-name"), "{error}");
        hides(&error, &[secret, "\u{1b}"]);
    }
    for name in ["", " tide", "ti\u{7}de", &"n".repeat(257)] {
        let args = ["airs", "supplychain", "scan", "x.zip", "--scan-name", name];
        let error = failure(&done(world.runner(&args).run()), 2);
        assert!(error.contains("--scan-name"), "{error}");
    }
    world.done();
}

#[test]
fn flags_that_do_not_fit_together_are_refused() {
    let harbour = Harbour {
        world: world(0),
        storage: done(Fixture::start()),
    };
    for more in ["--no-wait --fail-on-block", "--no-wait --wait-timeout 9"] {
        let error = failure(&harbour.run(more), 2);
        assert!(error.contains("cannot be used with"), "{error}");
    }
    harbour.done();
}

// The group.

#[test]
fn without_the_one_group_that_can_be_meant_nothing_is_uploaded() {
    let pending = || {
        let mut group = in_list(&group(6, "buoy", &[], &[]));
        group["state"] = "PENDING".into();
        group
    };
    let gone = || {
        let mut group = in_list(&group(7, "wreck", &[], &[]));
        group["is_tombstone"] = true.into();
        group
    };
    let twin = || in_list(&group(8, "convoy", &[], &[]));
    for (groups, names) in [
        (vec![], vec!["no supply chain group", "groups create"]),
        (
            vec![pending(), without_rules(4, "raft"), gone()],
            vec!["buoy", "PENDING", "raft", "--group"],
        ),
        (vec![convoy(), twin(), pending()], vec!["convoy", "--group"]),
    ] {
        let harbour = Harbour::new();
        let count = groups.len();
        let answer = listed("supply_chain_security_groups", &groups, count);
        harbour.world.expect(page(GROUPS, 0), 200, answer);
        let error = nothing_started(&harbour.run(""));
        for name in names {
            assert!(error.contains(name), "{name}: {error}");
        }
        if count == 3 && groups[0]["name"] == "convoy" {
            assert!(
                error.contains(&uuid(3)) && error.contains(&uuid(8)),
                "{error}"
            );
            assert!(!error.contains("buoy"), "{error}");
        }
        harbour.done();
    }
}

#[test]
fn a_named_group_that_cannot_judge_a_skill_is_refused() {
    let mut pending = convoy();
    pending["state"] = "PENDING".into();
    let mut gone = convoy();
    gone["is_tombstone"] = true.into();
    for (group, why) in [
        (pending, "PENDING"),
        (gone, "deleted"),
        (without_rules(3, "convoy"), "rules for skills"),
    ] {
        let harbour = Harbour::new();
        let answer = listed("supply_chain_security_groups", &[group], 1);
        harbour.world.expect(page(GROUPS, 0), 200, answer);
        let error = nothing_started(&harbour.run("--group convoy"));
        assert!(error.contains(why), "{error}");
        harbour.done();
    }
    let harbour = Harbour::new();
    let twins = [convoy(), in_list(&group(8, "convoy", &[], &[]))];
    let answer = listed("supply_chain_security_groups", &twins, 2);
    harbour.world.expect(page(GROUPS, 0), 200, answer);
    let error = nothing_started(&harbour.run("--group convoy"));
    assert!(error.contains(&uuid(8)), "{error}");
    harbour.done();
}

/// With an ID, the group comes from `get`, which has its members in the place of the number of rules.
#[test]
fn a_group_named_by_its_id_needs_a_member_for_skills_with_rules() {
    let silent = || {
        let mut member = member(12, "SKILL", "LOCAL");
        member["enabled_rule_count"] = 0.into();
        member
    };
    for (skills, is_fine) in [
        (vec![member(12, "SKILL", "LOCAL")], true),
        (vec![silent()], false),
        (vec![], false),
    ] {
        let harbour = Harbour::new();
        // An ID could be the name of a group.
        let nothing = listed("supply_chain_security_groups", &[], 0);
        harbour.world.expect(page(GROUPS, 0), 200, nothing);
        let found = group(3, "convoy", &[member(11, "MODEL", "S3")], &skills);
        let get = Expect::get(format!("{GROUPS}/{}", uuid(3)));
        harbour.world.expect(get, 200, found);
        let named = format!("--group {}", uuid(3));
        if is_fine {
            harbour.slots(harbour.slot()).uploads(Reply::empty(200));
            harbour.starts(begun());
            let run = harbour.run(&format!("{named} --no-wait --output json"));
            assert_eq!(data(&run)["uuid"], uuid(1));
        } else {
            let error = nothing_started(&harbour.run(&named));
            assert!(error.contains("has no rules for skills"), "{error}");
        }
        harbour.done();
    }
}

// Each step, refused and with a lost answer.

#[test]
fn a_failed_look_for_the_groups_starts_nothing() {
    for (status, answer) in [(400, json!({})), (500, json!({})), (200, json!({}))] {
        let harbour = Harbour::new();
        harbour.world.expect(page(GROUPS, 0), status, answer);
        nothing_started(&harbour.run(""));
        harbour.done();
    }
}

#[test]
fn a_failed_request_for_the_address_starts_nothing() {
    for (status, answer) in [
        (403, json!({"detail": "mizzen"})),
        (502, json!({})),
        (200, json!({})),
    ] {
        let harbour = Harbour::new();
        harbour.groups();
        harbour.world.expect(ask(), status, answer);
        let error = nothing_started(&harbour.run(""));
        assert!(!error.contains("mizzen"), "{error}");
        harbour.done();
    }
}

/// The answer of the storage is for whoever signed the address, and can repeat it.
#[test]
fn a_failed_upload_starts_nothing_and_does_not_show_the_answer() {
    for status in [400, 403, 412, 500, 503] {
        let harbour = Harbour::new();
        let xml = format!(
            "<Error><Code>Barnacle</Code><At>{}</At></Error>",
            harbour.url()
        );
        let reply = Reply::empty(status)
            .body(xml)
            .header("x-why", harbour.url());
        harbour.groups().slots(harbour.slot()).uploads(reply);
        let run = harbour.run("--debug");
        let error = nothing_started(&run);
        assert!(error.contains(&format!("HTTP {status}")), "{error}");
        hides(&error, &["barnacle", "127.0.0.1"]);
        hides(&traced(&harbour.world), &["barnacle", SEAL, "slipway"]);
        harbour.done();
    }
}

/// The address is good for one place only, and the archive goes nowhere else.
#[test]
fn a_redirect_of_the_upload_is_not_followed() {
    for status in [301, 302, 303, 307, 308] {
        let harbour = Harbour::new();
        let elsewhere = format!("{}/elsewhere", harbour.storage.url());
        let reply = Reply::empty(status).header("location", elsewhere);
        harbour.groups().slots(harbour.slot()).uploads(reply);
        let error = nothing_started(&harbour.run(""));
        assert!(error.contains(&format!("HTTP {status}")), "{error}");
        assert!(!error.contains("elsewhere"), "{error}");
        assert_eq!(harbour.storage.requests().len(), 1);
        harbour.done();
    }
}

#[test]
fn a_storage_that_is_not_there_starts_nothing() {
    let harbour = Harbour::new();
    let gone = done(Fixture::start());
    let mut slot = harbour.slot();
    slot["upload_url"] = format!("{}{SLIP}?Seal={SEAL}", gone.url()).into();
    slot["upload_headers"] = json!({"x-berth-pass": PASS});
    done(gone.verify());
    harbour.groups().slots(slot);
    let error = nothing_started(&harbour.run(""));
    assert!(error.contains("cannot be reached"), "{error}");
    assert!(!error.contains("127.0.0.1"), "{error}");
    harbour.done();
}

#[test]
fn an_address_or_a_header_that_scm_should_not_use_gets_nothing() {
    let cases: [fn(&mut Value, &Harbour); 18] = [
        |slot, _| slot["upload_url"] = "http://locker.example/slipway".into(),
        |slot, _| slot["upload_url"] = "https://127.0.0.1/slipway".into(),
        |slot, _| slot["upload_url"] = "https://[::1]/slipway".into(),
        |slot, _| slot["upload_url"] = "https://localhost/slipway".into(),
        |slot, _| slot["upload_url"] = "https://10.0.0.7/slipway".into(),
        |slot, _| slot["upload_url"] = "https://a:b@locker.example/slipway".into(),
        |slot, _| slot["upload_url"] = "file:///slipway".into(),
        |slot, _| slot["upload_url"] = "slipway".into(),
        |slot, at| {
            let token = &at.world.tenant.access_token;
            slot["upload_url"] = format!("{}/slipway?t={token}", at.storage.url()).into();
        },
        |slot, at| {
            let token = &at.world.tenant.access_token;
            slot["upload_headers"]["x-berth-pass"] = format!("Bearer {token}").into();
        },
        |slot, _| slot["upload_headers"]["Authorization"] = "rope-ladder-9".into(),
        |slot, _| slot["upload_headers"]["cookie"] = "rope-ladder-9".into(),
        |slot, _| slot["upload_headers"]["Content-Length"] = "4".into(),
        |slot, _| slot["upload_headers"]["transfer-encoding"] = "chunked".into(),
        |slot, _| slot["upload_headers"]["host"] = "slipway.example".into(),
        |slot, _| slot["upload_headers"]["x-berth-pass"] = "a\r\nx-b: 1".into(),
        |slot, _| slot["upload_headers"]["x-berth-pass"] = 4.into(),
        |slot, _| slot["scan_uuid"] = "rope-ladder".into(),
    ];
    for (number, change) in cases.iter().enumerate() {
        let harbour = Harbour::new();
        let mut slot = harbour.slot();
        change(&mut slot, &harbour);
        harbour.groups().slots(slot);
        let run = harbour.run("--debug");
        let error = nothing_started(&run);
        assert!(!error.contains(".example"), "{number}: {error}");
        hides(&traced(&harbour.world), &["slipway", "rope-ladder"]);
        assert!(harbour.storage.requests().is_empty(), "{number}");
        harbour.done();
    }
}

/// The harness puts a proxy between the program and every other machine, and says who was asked for.
#[test]
fn an_upload_to_another_machine_goes_through_the_proxy_of_the_system() {
    let harbour = Harbour::new();
    let mut slot = harbour.slot();
    slot["upload_url"] = format!("https://locker.example{SLIP}?Seal={SEAL}").into();
    slot["upload_headers"] = json!({"host": "locker.example"});
    harbour.groups().slots(slot);
    let Err(asked) = harbour.runner("").run() else {
        panic!("the proxy was not asked");
    };
    let asked = asked.to_string();
    assert!(asked.contains("locker.example"), "{asked}");
    assert!(!asked.contains("slipway"), "{asked}");
    harbour.done();
}

#[test]
fn a_refused_start_starts_nothing() {
    for status in [400, 403, 409, 422] {
        let harbour = Harbour::new();
        let reply = Reply::json(status, json!({"detail": "mizzen"}));
        harbour.up_to_the_start().starts(reply);
        let error = nothing_started(&harbour.run(""));
        assert!(error.contains(&format!("HTTP {status}")), "{error}");
        harbour.done();
    }
}

/// There may be a scan, and its ID is that of the upload.
#[test]
fn a_lost_answer_to_the_start_says_how_to_look_and_starts_no_second_scan() {
    let other = |field: &str, value: Value| {
        let mut scan = scan("CLASSIFYING", None);
        scan[field] = value;
        Reply::json(201, scan)
    };
    for reply in [
        Reply::json(500, json!({})),
        Reply::json(504, json!({})),
        Reply::json(408, json!({})),
        Reply::json(201, json!({})),
        other("uuid", Value::Null),
        other("name", "ebb".into()),
        other("scsg_uuid", uuid(9).into()),
    ] {
        let harbour = Harbour::new();
        harbour.up_to_the_start().starts(reply);
        let error = failure(&harbour.run(""), 1);
        let acted = "may already have acted on it in the default workspace";
        for text in [acted, &go_on(), "billed"] {
            assert!(error.contains(text), "{text}: {error}");
        }
        assert!(!error.contains("no scan was started"), "{error}");
        hides(&error, &SECRETS);
        harbour.done();
    }
}

/// The vendor's documents call the ID of the upload that of the scan, but only the answer is sure.
#[test]
fn a_scan_with_an_id_of_its_own_is_followed() {
    let own = |status: &str, outcome: Option<&str>| {
        let mut scan = scan(status, outcome);
        scan["uuid"] = uuid(2).into();
        scan
    };
    let harbour = Harbour::new();
    let begun = Reply::json(201, own("CLASSIFYING", None));
    harbour.up_to_the_start().starts(begun);
    let ended = own("COMPLETED", Some("ALLOWED"));
    let look = Expect::get(format!("{SCANS}/{}", uuid(2)));
    harbour.world.expect(look, 200, ended.clone());
    assert_eq!(data(&harbour.run("--output json")), ended);
    harbour.done();
}

/// Only for a group that nobody named does it matter that this is not known.
#[test]
fn a_named_group_need_not_say_how_many_rules_it_has() {
    let mut silent = convoy();
    if let Some(fields) = silent.as_object_mut() {
        fields.remove("enabled_skill_rule_count");
    }
    for (more, code) in [("--dry-run --group convoy", 0), ("--dry-run", 1)] {
        let harbour = Harbour::new();
        let answer = listed("supply_chain_security_groups", &[silent.clone()], 1);
        harbour.world.expect(page(GROUPS, 0), 200, answer);
        let run = harbour.run(more);
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        harbour.done();
    }
}

#[test]
fn a_look_that_is_refused_names_the_scan() {
    let harbour = Harbour::new();
    harbour.up_to_the_start().starts(begun());
    harbour.looks(400, json!({"detail": "mizzen"}));
    let error = failure(&harbour.run(""), 1);
    for text in ["HTTP 400", "scm did not stop the scan", &go_on()] {
        assert!(error.contains(text), "{error}");
    }
    harbour.done();
}

#[test]
fn a_look_without_an_answer_is_repeated_until_the_time_is_up() {
    for (status, answer) in [
        (500, json!({})),
        (404, json!({})),
        (200, scan("ANALYZING", None)),
        (200, scan("PARTIALLY_COMPLETED", Some("PENDING"))),
    ] {
        let harbour = Harbour::new();
        harbour.up_to_the_start().starts(begun());
        harbour.looks(status, answer);
        let error = failure(&harbour.run("--wait-timeout 0"), 1);
        for text in ["not finished after 0 seconds", &go_on()] {
            assert!(error.contains(text), "{status}: {error}");
        }
        harbour.done();
    }
}

// Ctrl-C.

#[test]
fn ctrl_c_before_the_start_starts_nothing() {
    let harbour = Harbour::new();
    harbour
        .groups()
        .slots(harbour.slot())
        .uploads(Reply::stall());
    // The sign-in, the groups and the address.
    let error = harbour.interrupted(3, 1);
    assert!(error.contains("no scan was started"), "{error}");
    hides(&error, &SECRETS);
    harbour.done();
}

#[test]
fn ctrl_c_after_the_start_names_the_scan() {
    let starting = Harbour::new();
    starting.up_to_the_start().starts(Reply::stall());
    let error = starting.interrupted(4, 1);
    for text in ["may already have acted", &go_on()] {
        assert!(error.contains(text), "{error}");
    }
    starting.done();

    let waiting = Harbour::new();
    waiting.up_to_the_start().starts(begun());
    let look = look().bearer(&waiting.world.tenant.access_token);
    waiting.world.fixture.expect(look, Reply::stall());
    let error = waiting.interrupted(5, 1);
    for text in ["scm did not stop the scan", &go_on()] {
        assert!(error.contains(text), "{error}");
    }
    waiting.done();
}

// The outcome.

#[test]
fn a_blocked_skill_is_a_result_unless_it_is_to_fail() {
    for (ended, more) in [
        (
            scan("COMPLETED", Some("BLOCKED")),
            "skill-scan-violations list --skill-scan-id",
        ),
        (
            scan("PARTIALLY_COMPLETED", Some("BLOCKED")),
            "has not reported",
        ),
        (
            batch("COMPLETED", [3, 3, 0, 1, 2]),
            "skill-scans list --parent-id",
        ),
        (
            batch("COMPLETED", [3, 2, 1, 1, 1]),
            "skill-scans list --parent-id",
        ),
    ] {
        for (flag, code) in [("", 0), (" --fail-on-block", 1)] {
            let harbour = Harbour::new();
            harbour.up_to_the_start().starts(begun());
            harbour.looks(200, ended.clone());
            let run = harbour.run(&format!("--output json{flag}"));
            assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
            let shown: Value =
                serde_json::from_slice(run.stdout()).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(shown, ended);
            let told = run.stderr_text();
            assert!(told.contains("BLOCKED") && told.contains(more), "{told}");
            assert_eq!(
                told.contains("error: the skill is blocked"),
                code == 1,
                "{told}"
            );
            harbour.done();
        }
    }
}

#[test]
fn an_allowed_skill_is_a_success_with_and_without_the_flag() {
    for ended in [
        scan("COMPLETED", Some("ALLOWED")),
        scan("PARTIALLY_COMPLETED", Some("ALLOWED")),
        batch("COMPLETED", [2, 2, 0, 0, 2]),
    ] {
        let harbour = Harbour::new();
        harbour.up_to_the_start().starts(begun());
        harbour.looks(200, ended.clone());
        assert_eq!(data(&harbour.run("--fail-on-block --output json")), ended);
        harbour.done();
    }
}

#[test]
fn an_end_without_a_clear_outcome_is_a_failure() {
    let mut other = scan("COMPLETED", Some("ALLOWED"));
    other["uuid"] = uuid(2).into();
    for (ended, why) in [
        (scan("FAILED", None), "FAILED"),
        (scan("FAILED", Some("ALLOWED")), "FAILED"),
        (scan("COMPLETED", None), "without a clear outcome"),
        (scan("COMPLETED", Some("PENDING")), "PENDING"),
        (scan("COMPLETED", Some("ERROR")), "ERROR"),
        (scan("COMPLETED", Some("DRIFTING")), "DRIFTING"),
        (scan("ADRIFT", Some("ALLOWED")), "ADRIFT"),
        (other, "another scan"),
        (batch("COMPLETED", [3, 2, 1, 0, 2]), "1 failed"),
        (batch("COMPLETED", [3, 3, 0, 0, 2]), "2 of 3"),
        (batch("COMPLETED", [0, 0, 0, 0, 0]), "0 of 0"),
    ] {
        let harbour = Harbour::new();
        harbour.up_to_the_start().starts(begun());
        harbour.looks(200, ended);
        let error = failure(&harbour.run(""), 1);
        for text in [why, &go_on()] {
            assert!(error.contains(text), "{text}: {error}");
        }
        // Only what may go on can be stopped.
        assert_eq!(
            error.contains("did not stop"),
            !error.contains("the scan has ended"),
            "{error}"
        );
        assert_eq!(
            error.contains("the scan has ended"),
            !["ADRIFT", "another scan"].contains(&why),
            "{error}"
        );
        harbour.done();
    }
}

#[test]
fn the_help_says_what_leaves_the_machine_and_what_it_costs() {
    let world = world(0);
    let help = help(&world, "scan");
    for text in [
        "billed",
        "storage",
        "need not",
        "default workspace",
        "--fail-on-block",
    ] {
        assert!(help.contains(text), "{text}: {help}");
    }
    world.done();
}
