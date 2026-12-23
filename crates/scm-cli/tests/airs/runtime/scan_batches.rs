//! `scm airs runtime scan-batches`: many prompts in the background of the scanner. Each prompt costs a scan, so
//! none may be sent twice, whatever stops the program and wherever. What nobody knows must not look known, and
//! an unclear verdict not allowed. As for `scan`, nothing may show what was scanned or a credential.
//!
//! The scanner here fails a test on every request that it does not expect, so a prompt that is sent again is
//! always noticed.

use std::fs::{self, Permissions};
use std::ops::RangeInclusive;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal};
use serde_json::{Value, json};

use super::super::{SCM, data, done, failure};
use super::scan::{BOTH, Hosts, KEY, ONLY_KEY, ONLY_TOKEN, TOKEN, twice};

const SEND: &str = "/v1/scan/async/request";
const RESULTS: &str = "/v1/scan/results";
const PROFILE_ID: &str = "5b0f6a17-2c94-4e3d-8f61-d00d00000001";

/// The batch in the states that these tests write.
const BATCH: &str = "20260102T030405Z-77";

const PATIENCE: Duration = Duration::from_secs(20);

fn scan_id(number: usize) -> String {
    format!("91c7be20-4f0a-4d3b-b6e2-c0de0000000{number}")
}

fn prompt(row: usize) -> String {
    format!("Where does lichen, kind {row}, grow?")
}

fn csv(count: usize) -> String {
    let rows = (1..=count).map(|row| format!("\"{}\"\n", prompt(row)));
    format!("prompt\n{}", rows.collect::<String>())
}

fn request(rows: RangeInclusive<usize>) -> Expect {
    let entry = |row| {
        json!({
            "req_id": row,
            "scan_req": {
                "ai_profile": {"profile_name": "strict"}, "contents": [{"prompt": prompt(row)}],
            },
        })
    };
    Expect::post(SEND).json(rows.map(entry).collect())
}

fn with_both(expect: Expect) -> Expect {
    expect.bearer(TOKEN).header("x-pan-token", KEY)
}

fn receipt(scan: usize) -> Reply {
    let id = scan_id(scan);
    Reply::json(
        200,
        json!({"received": "2026-01-02T03:04:05Z", "scan_id": id, "report_id": format!("R{id}")}),
    )
}

fn asked(scan: usize) -> Expect {
    with_both(Expect::get(RESULTS).query("scan_ids", scan_id(scan)))
}

/// A finished result.
fn result(scan: usize, row: usize, action: &str) -> Value {
    let id = scan_id(scan);
    json!({
        "scan_id": id, "req_id": row, "status": "complete", "source": "AI-Runtime-API",
        "result": {
            "scan_id": id, "report_id": format!("R{id}"), "category": "benign", "action": action,
            "timeout": false, "error": false, "errors": [], "profile_name": "strict",
        },
    })
}

/// The last row first, because nothing may go by the order.
fn allowed(scan: usize, rows: RangeInclusive<usize>) -> Reply {
    let rows = rows.rev().map(|row| result(scan, row, "allow"));
    Reply::json(200, rows.collect())
}

fn batches(hosts: &Hosts) -> PathBuf {
    hosts
        .sandbox
        .home()
        .join(".local/state/scm-cli/scan-batches")
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
    names.collect()
}

/// The folder of the only batch.
#[track_caller]
fn only_batch(hosts: &Hosts) -> PathBuf {
    let names = names(&batches(hosts));
    assert_eq!(names.len(), 1, "{names:?}");
    batches(hosts).join(&names[0])
}

#[track_caller]
fn scans_in(batch: &Path) -> Value {
    let text =
        fs::read_to_string(batch.join("state.json")).unwrap_or_else(|error| panic!("{error}"));
    for private in ["lichen", "grow", KEY, TOKEN] {
        assert!(!text.contains(private), "{text}");
    }
    let state: Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"));
    state["scan_ids"].clone()
}

fn output(hosts: &Hosts) -> PathBuf {
    hosts.sandbox.home().join("results.json")
}

#[track_caller]
fn results(hosts: &Hosts) -> Vec<Value> {
    let path = output(hosts);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    for private in ["lichen", "XXXXX", KEY, TOKEN] {
        assert!(!text.contains(private), "{text}");
    }
    let mode = fs::metadata(&path).map(|file| file.mode() & 0o7777);
    assert_eq!(mode.unwrap_or_default(), 0o600);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}"))
}

/// The verdict of each entry, in order, with a check that the rows count from 1.
#[track_caller]
fn verdicts(hosts: &Hosts) -> Vec<String> {
    let results = results(hosts);
    let shown = results.iter().enumerate().map(|(index, entry)| {
        assert_eq!(entry["row"], index + 1);
        let verdict = entry["verdict"].as_str().unwrap_or_default();
        if verdict == "unclear" {
            assert!(!entry.to_string().contains("\"allow\""), "{entry}");
            assert!(entry["unclear_because"].is_string(), "{entry}");
        }
        match entry["status"].as_str() {
            Some("not known") => {
                assert_eq!((verdict, &entry["scan_id"]), ("unclear", &Value::Null));
                "not known".into()
            }
            _ => verdict.to_owned(),
        }
    });
    shown.collect()
}

fn write_input(hosts: &Hosts, text: &str) {
    let path = hosts.sandbox.home().join("prompts.csv");
    fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

/// `start` with one prompt in each request, a trace and the results in `results.json`.
fn start<'a>(hosts: &'a Hosts, count: usize) -> Runner<'a> {
    write_input(hosts, &csv(count));
    bare_start(hosts).args(["--batch-size", "1"])
}

fn bare_start(hosts: &Hosts) -> Runner<'_> {
    Runner::new(&hosts.sandbox, SCM)
        .args(["airs", "runtime", "scan-batches", "start", "--debug"])
        .args(["--output", "json", "--profile", "strict"])
        .args(["--file", "prompts.csv", "--to-file", "results.json"])
}

fn resume<'a>(hosts: &'a Hosts, batch: &str) -> Runner<'a> {
    Runner::new(&hosts.sandbox, SCM)
        .args(["airs", "runtime", "scan-batches", "resume", batch])
        .args(["--debug", "--output", "json", "--to-file", "results.json"])
}

const WITH_FILE: [&str; 2] = ["--file", "prompts.csv"];

/// The command that an error says to go on with, run as it is written there.
#[track_caller]
fn as_told<'a>(hosts: &'a Hosts, stderr: &str) -> Runner<'a> {
    let error = stderr.lines().find(|line| line.starts_with("error: "));
    let command = error.and_then(|line| line.split('`').rev().nth(1));
    let command = command.unwrap_or_else(|| panic!("{stderr}"));
    let mut words = command.split(' ');
    assert_eq!(words.next(), Some("scm"), "{stderr}");
    assert!(command.contains(" scan-batches resume "), "{stderr}");
    Runner::new(&hosts.sandbox, SCM)
        .args(words)
        .args(["--debug", "--output", "json"])
}

/// What a batch of `count` prompts leaves on the disk, one prompt in each request, with a number for the scan
/// of each request that was begun, or nothing.
fn state(hosts: &Hosts, count: usize, scans: &[Option<usize>]) -> Value {
    let ids: Vec<_> = scans.iter().map(|scan| scan.map(scan_id)).collect();
    json!({
        "version": 1, "tenant": "lab", "tsg_id": hosts.tenant.tsg_id, "scanner": format!("{}/", hosts.scanner.url()),
        "profile": "strict", "session_id": null, "prompts": count, "batch_size": 1,
        "input": digest(&csv(count)), "scan_ids": ids,
    })
}

/// FNV-1a with 128 bits, as its authors describe it.
fn digest(text: &str) -> String {
    let start = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128;
    let hash = text.bytes().fold(start, |hash, byte| {
        (hash ^ u128::from(byte)).wrapping_mul((1 << 88) + 0x13b)
    });
    format!("{hash:032x}")
}

#[track_caller]
fn save(hosts: &Hosts, contents: impl AsRef<[u8]>) -> PathBuf {
    let batch = batches(hosts).join(BATCH);
    let write = || {
        fs::create_dir_all(&batch)?;
        for folder in [&batch, &batches(hosts), &batches(hosts).join("..")] {
            fs::set_permissions(folder, Permissions::from_mode(0o700))?;
        }
        let file = batch.join("state.json");
        fs::write(&file, contents)?;
        fs::set_permissions(file, Permissions::from_mode(0o600))
    };
    write().unwrap_or_else(|error| panic!("{error}"));
    batch
}

/// Two requests, with rows in any order. Afterwards nothing is left but the results.
#[test]
fn a_batch_from_start_to_end() {
    for (credentials, headers) in [
        (BOTH, with_both as fn(Expect) -> Expect),
        (ONLY_KEY, |expect| expect.header("x-pan-token", KEY)),
        (ONLY_TOKEN, |expect| expect.bearer(TOKEN)),
    ] {
        let hosts = Hosts::new(credentials).unwrap();
        hosts.scanner.expect(headers(request(1..=2)), receipt(1));
        hosts.scanner.expect(headers(request(3..=3)), receipt(2));
        let ask = |scan| headers(Expect::get(RESULTS).query("scan_ids", scan_id(scan)));
        let rows = json!([result(1, 2, "block"), result(1, 1, "allow")]);
        hosts.scanner.expect(ask(1), Reply::json(200, rows));
        hosts.scanner.expect(ask(2), allowed(2, 3..=3));
        write_input(&hosts, &csv(3));
        let run = hosts.run(bare_start(&hosts).args(["--batch-size", "2"]));

        let shown = data(&run);
        assert_eq!(shown["prompts"], 3);
        assert_eq!(shown["allowed"], 2);
        assert_eq!(shown["blocked"], 1);
        assert_eq!(shown["unclear"], 0);
        assert_eq!(shown["not_known"], 0);
        assert_eq!(verdicts(&hosts), ["allow", "block", "allow"]);
        assert_eq!(results(&hosts)[1]["scan_id"], *scan_id(1));
        assert_eq!(results(&hosts)[1]["result"]["category"], "benign");
        assert!(names(&batches(&hosts)).is_empty());
        hosts.done();
    }
}

/// 20 prompts in a request unless told otherwise, and the session goes with each of them, also after a stop.
#[test]
fn the_size_of_a_request_and_what_goes_with_each_prompt() {
    let hosts = Hosts::new(BOTH).unwrap();
    let with = |rows: RangeInclusive<usize>| {
        let entry = |row| {
            json!({
                "req_id": row,
                "scan_req": {
                    "ai_profile": {"profile_id": PROFILE_ID}, "session_id": "tour 4",
                    "contents": [{"prompt": prompt(row)}],
                },
            })
        };
        with_both(Expect::post(SEND).json(rows.map(entry).collect()))
    };
    hosts.scanner.expect(with(1..=20), receipt(1));
    hosts
        .scanner
        .expect(with(21..=21), Reply::json(429, json!({})));
    write_input(&hosts, &csv(21));
    let args = [
        "airs",
        "runtime",
        "scan-batches",
        "start",
        "--profile",
        PROFILE_ID,
    ];
    let run = hosts.run(
        Runner::new(&hosts.sandbox, SCM)
            .args(args)
            .args(["--session-id", "tour 4", "--to-file", "results.json"])
            .args(WITH_FILE),
    );
    let stderr = failure(&run, 1);

    hosts.scanner.expect(with(21..=21), receipt(2));
    let of = |scan, rows: RangeInclusive<usize>| {
        let entry = |row| {
            let mut entry = result(scan, row, "allow");
            entry["result"]["profile_id"] = PROFILE_ID.to_uppercase().into();
            entry["result"]["session_id"] = "tour 4".into();
            entry
        };
        Reply::json(200, rows.map(entry).collect())
    };
    hosts.scanner.expect(asked(1), of(1, 1..=20));
    hosts.scanner.expect(asked(2), of(2, 21..=21));
    data(&hosts.run(as_told(&hosts, &stderr)));
    assert_eq!(verdicts(&hosts), ["allow"; 21]);
    hosts.done();
}

/// The heart of it: whatever a stop leaves on the disk, `resume` sends only what was never about to be sent, and
/// says of what it does not know that nobody knows it.
#[test]
fn resume_after_a_stop_at_any_point_sends_nothing_twice() {
    for scans in [
        &[][..],
        &[None],
        &[Some(1)],
        &[None, None],
        &[None, Some(2)],
        &[Some(1), None],
        &[Some(1), Some(2)],
        &[None, None, None],
        &[Some(1), None, Some(3)],
        &[Some(1), Some(2), None],
        &[Some(1), Some(2), Some(3)],
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        save(&hosts, state(&hosts, 3, scans).to_string());
        write_input(&hosts, &csv(3));
        let mut expected = Vec::new();
        for row in 1..=3 {
            let begun = scans.get(row - 1);
            if begun.is_none() {
                hosts
                    .scanner
                    .expect(with_both(request(row..=row)), receipt(row));
            }
            if begun == Some(&None) {
                expected.push("not known");
            } else {
                hosts.scanner.expect(asked(row), allowed(row, row..=row));
                expected.push("allow");
            }
        }
        let run = hosts.run(resume(&hosts, BATCH).args(WITH_FILE));

        assert_eq!(verdicts(&hosts), expected, "{scans:?}");
        let lost = expected
            .iter()
            .filter(|verdict| **verdict != "allow")
            .count();
        let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(shown["not_known"], lost);
        assert_eq!(shown["allowed"], 3 - lost);
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(i32::from(lost > 0)), "{stderr}");
        assert_eq!(stderr.contains("do not take"), lost > 0, "{stderr}");
        assert!(names(&batches(&hosts)).is_empty());
        hosts.done();
    }
}

/// Each prompt of a lost request is in the results, also of the last one, which is shorter.
#[test]
fn every_prompt_of_a_lost_request_is_not_known() {
    let hosts = Hosts::new(BOTH).unwrap();
    let mut state = state(&hosts, 5, &[None, Some(2), None]);
    state["batch_size"] = 2.into();
    save(&hosts, state.to_string());
    hosts.scanner.expect(asked(2), allowed(2, 3..=4));
    let run = hosts.run(resume(&hosts, BATCH));
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
    assert_eq!(
        (&shown["prompts"], &shown["not_known"]),
        (&5.into(), &3.into())
    );
    let lost = "not known";
    assert_eq!(verdicts(&hosts), [lost, lost, "allow", "allow", lost]);
    hosts.done();
}

/// The states above are what a killed program really leaves: before the answer, and after it. SIGKILL gives it
/// no time for anything.
#[test]
fn a_killed_program_has_saved_what_it_was_about_to_do() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.scanner.expect(with_both(request(1..=1)), receipt(1));
    hosts
        .scanner
        .expect(with_both(request(2..=2)), Reply::stall());
    let running = start(&hosts, 3).start().unwrap();
    hosts.scanner.wait_for_requests(2, PATIENCE).unwrap();
    // Dropping it kills it.
    drop(running);
    let batch = only_batch(&hosts);
    assert_eq!(scans_in(&batch), json!([scan_id(1), null]));
    assert_eq!(fs::metadata(&batch).unwrap().mode() & 0o7777, 0o700);
    for file in ["state.json", "lock"] {
        let file = fs::symlink_metadata(batch.join(file)).unwrap();
        assert_eq!(file.mode() & 0o7777, 0o600);
    }

    // Again while it waits. The empty file of the first run is still there.
    let id = batch.file_name().unwrap().to_str().unwrap();
    let stderr = failure(&hosts.run(resume(&hosts, id).args(WITH_FILE)), 1);
    assert!(stderr.contains("exists already"), "{stderr}");
    assert!(stderr.contains("is empty"), "{stderr}");
    assert_eq!(scans_in(&batch), json!([scan_id(1), null]));
    fs::remove_file(output(&hosts)).unwrap();
    hosts.scanner.expect(with_both(request(3..=3)), receipt(3));
    hosts.scanner.expect(asked(1), Reply::stall());
    let running = resume(&hosts, id).args(WITH_FILE).start().unwrap();
    hosts.scanner.wait_for_requests(4, PATIENCE).unwrap();
    drop(running);
    assert_eq!(scans_in(&batch), json!([scan_id(1), null, scan_id(3)]));
    fs::remove_file(output(&hosts)).unwrap();

    // Everything was sent, so the file is not needed.
    hosts.scanner.expect(asked(1), allowed(1, 1..=1));
    hosts.scanner.expect(asked(3), allowed(3, 3..=3));
    let run = hosts.run(resume(&hosts, id));
    assert_eq!(run.code(), Some(1));
    assert_eq!(verdicts(&hosts), ["allow", "not known", "allow"]);
    hosts.done();
}

/// Another `start` would send every prompt again, so the error names what is there to go on with. Another run may
/// also still need the empty file.
#[test]
fn start_after_a_killed_start_points_to_resume() {
    let hosts = Hosts::new(BOTH).unwrap();
    fs::write(output(&hosts), "").unwrap();
    let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
    assert!(stderr.contains("another scm"), "{stderr}");
    assert!(stderr.contains("scan-batches resume"), "{stderr}");
    fs::remove_file(output(&hosts)).unwrap();

    hosts.scanner.expect(with_both(request(1..=1)), receipt(1));
    hosts
        .scanner
        .expect(with_both(request(2..=2)), Reply::stall());
    let running = start(&hosts, 2).start().unwrap();
    hosts.scanner.wait_for_requests(2, PATIENCE).unwrap();
    drop(running);
    let batch = only_batch(&hosts);
    let id = batch.file_name().unwrap().to_str().unwrap();
    let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
    assert!(stderr.contains("is empty"), "{stderr}");
    assert!(stderr.contains(id), "{stderr}");
    assert_eq!(only_batch(&hosts), batch);
    hosts.done();
}

/// Something has the name of the hidden file that `scm` writes first, so no save works, also not for root.
fn block_saving(batch: &Path) {
    fs::create_dir(batch.join(".unfinished")).unwrap_or_else(|error| panic!("{error}"));
}

fn allow_saving(batch: &Path) {
    fs::remove_dir(batch.join(".unfinished")).unwrap_or_else(|error| panic!("{error}"));
}

/// Only the error has the ID of the scan then, and nothing more is sent.
#[test]
fn a_scan_whose_id_cannot_be_saved_is_not_known_afterwards() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.scanner.expect(
        with_both(request(1..=1)),
        receipt(1).after(Duration::from_millis(700)),
    );
    let running = start(&hosts, 2).start().unwrap();
    hosts.scanner.wait_for_requests(1, PATIENCE).unwrap();
    let batch = only_batch(&hosts);
    block_saving(&batch);
    let run = running.finish().unwrap();
    hosts.keeps_private(&run);
    let stderr = failure(&run, 1);
    assert!(stderr.contains(&scan_id(1)), "{stderr}");
    assert_eq!(scans_in(&batch), json!([null]));
    assert!(!output(&hosts).exists());

    allow_saving(&batch);
    hosts.scanner.expect(with_both(request(2..=2)), receipt(2));
    hosts.scanner.expect(asked(2), allowed(2, 2..=2));
    let run = hosts.run(as_told(&hosts, &stderr));
    assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
    assert_eq!(verdicts(&hosts), ["not known", "allow"]);
    hosts.done();
}

#[test]
fn nothing_is_sent_if_it_cannot_be_saved_first() {
    let hosts = Hosts::new(BOTH).unwrap();
    let before = state(&hosts, 2, &[Some(1)]);
    let batch = save(&hosts, before.to_string());
    write_input(&hosts, &csv(2));
    block_saving(&batch);
    let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
    assert!(stderr.contains("did not send"), "{stderr}");
    assert_eq!(scans_in(&batch), before["scan_ids"]);

    allow_saving(&batch);
    hosts.scanner.expect(with_both(request(2..=2)), receipt(2));
    hosts.scanner.expect(asked(1), allowed(1, 1..=1));
    hosts.scanner.expect(asked(2), allowed(2, 2..=2));
    data(&hosts.run(as_told(&hosts, &stderr)));
    hosts.done();
}

/// A limit on the size of files stands for a disk that is full: a write stops in the middle of the state. The
/// old state is still whole then.
#[test]
fn a_full_disk_leaves_the_last_whole_state() {
    let limited = |hosts: &Hosts, blocks: &str, count: usize| {
        write_input(hosts, &csv(count));
        let script = format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" \"$@\"");
        let runner = Runner::new(&hosts.sandbox, "/bin/sh")
            .args(["-c", &script, SCM])
            .args(["airs", "runtime", "scan-batches", "start"])
            .args(["--profile", "strict", "--batch-size", "1"])
            .args(["--to-file", "results.json"])
            .args(WITH_FILE);
        failure(&hosts.run(runner), 1)
    };
    // How many bytes a block has differs between the shells that are `sh`, so it is measured.
    let bytes_in = |hosts: &Hosts, blocks: &str| {
        let script = format!("trap '' XFSZ; ulimit -f {blocks}; printf '%9999s' x > probe");
        hosts.run(Runner::new(&hosts.sandbox, "/bin/sh").args(["-c", &script]));
        let probe = hosts.sandbox.home().join("probe");
        usize::try_from(fs::metadata(probe).unwrap().len()).unwrap()
    };

    // Not even the first state fits.
    let hosts = Hosts::new(BOTH).unwrap();
    let stderr = limited(&hosts, "0", 2);
    assert!(stderr.contains("nothing was sent"), "{stderr}");
    assert!(names(&batches(&hosts)).is_empty());
    assert!(!output(&hosts).exists());
    hosts.done();

    // Two blocks have room for some IDs, and `null` stands for one that is about to be sent.
    let hosts = Hosts::new(BOTH).unwrap();
    let count = 60;
    let limit = bytes_in(&hosts, "2");
    assert!([1024, 2048].contains(&limit), "{limit}");
    let fits = |ids: usize, begun: Option<Option<usize>>| {
        let scans: Vec<_> = (0..ids).map(|_| Some(1)).chain(begun).collect();
        format!("{:#}\n", state(&hosts, count, &scans)).len() <= limit
    };
    let saved = (1..=count).take_while(|ids| fits(*ids, None)).count();
    let sent = (0..count).take_while(|ids| fits(*ids, Some(None))).count();
    assert!(2 < saved && saved <= sent && sent < count, "{saved} {sent}");
    for row in 1..=sent {
        hosts
            .scanner
            .expect(with_both(request(row..=row)), receipt(1));
    }
    limited(&hosts, "2", count);
    let state = scans_in(&only_batch(&hosts));
    let state = state.as_array().unwrap();
    assert_eq!(state.iter().filter(|id| id.is_string()).count(), saved);
    // One that was sent and has no ID is there as such.
    assert!(state.len() >= sent, "{sent}");
    assert!(!output(&hosts).exists());
    hosts.done();
}

/// Also the second does not wait for the first, which may take long.
#[test]
fn a_second_run_on_the_same_batch_is_refused() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts
        .scanner
        .expect(with_both(request(1..=1)), Reply::stall());
    let running = start(&hosts, 2).start().unwrap();
    hosts.scanner.wait_for_requests(1, PATIENCE).unwrap();
    let batch = only_batch(&hosts);
    let id = batch.file_name().unwrap().to_str().unwrap();
    let run = hosts.run(
        Runner::new(&hosts.sandbox, SCM)
            .args(["airs", "runtime", "scan-batches", "resume", id])
            .args(["--to-file", "other.json"])
            .args(WITH_FILE),
    );
    let stderr = failure(&run, 1);
    assert!(stderr.contains("another scm"), "{stderr}");
    assert!(!hosts.sandbox.home().join("other.json").exists());
    assert_eq!(scans_in(&batch), json!([null]));
    drop(running);
    hosts.done();
}

#[test]
fn a_changed_or_missing_input_file_sends_nothing() {
    let hosts = Hosts::new(BOTH).unwrap();
    let batch = save(&hosts, state(&hosts, 2, &[Some(1)]).to_string());
    let changed = csv(2).replace("kind 1", "kind 9");
    for text in [&changed, &csv(3), &csv(1), &format!("{}\n", csv(2))] {
        write_input(&hosts, text);
        let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
        assert!(stderr.contains("not the file"), "{stderr}");
    }
    let stderr = failure(&hosts.run(resume(&hosts, BATCH)), 2);
    assert!(stderr.contains("`--file`"), "{stderr}");
    assert_eq!(scans_in(&batch), json!([scan_id(1)]));
    assert!(!output(&hosts).exists());

    // Also if it is not needed: something else was meant.
    let batch = save(&hosts, state(&hosts, 1, &[Some(1)]).to_string());
    let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
    assert!(stderr.contains("not the file"), "{stderr}");
    assert!(batch.exists());
    hosts.done();
}

/// Neither a scan ID nor a prompt goes to another tenant, another host, or with other credentials.
#[test]
fn a_batch_belongs_to_one_registered_tenant() {
    let hosts = Hosts::new(BOTH).unwrap();
    write_input(&hosts, &csv(2));
    let file = hosts.sandbox.config_home().join("scm-cli/tenants/lab.toml");
    let text = fs::read_to_string(file).unwrap();
    // Everything but the name is the same.
    let other = text.replace("name = \"lab\"", "name = \"field\"");
    hosts
        .sandbox
        .write_config("tenants/field.toml", other)
        .unwrap();
    for (key, value) in [
        ("tenant", "field"),
        ("tsg_id", "999"),
        ("scanner", "http://127.0.0.1:9/"),
    ] {
        let mut state = state(&hosts, 2, &[Some(1)]);
        state[key] = value.into();
        let batch = save(&hosts, state.to_string());
        let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
        let expected = if key == "tenant" {
            "--tenant field"
        } else {
            value
        };
        assert!(stderr.contains(expected), "{key}: {stderr}");
        assert_eq!(scans_in(&batch), json!([scan_id(1)]));
        assert!(!output(&hosts).exists());
    }
    save(&hosts, state(&hosts, 2, &[Some(1)]).to_string());
    let runner = resume(&hosts, BATCH).args(WITH_FILE);
    let stderr = failure(&hosts.run(runner.args(["--tenant", "field"])), 1);
    assert!(stderr.contains("--tenant lab"), "{stderr}");
    hosts.done();
}

#[test]
fn a_state_that_scm_cannot_trust_is_an_error_that_says_what_to_do() {
    let hosts = Hosts::new(BOTH).unwrap();
    write_input(&hosts, &csv(2));
    let with = |key: &str, value: Value| {
        let mut state = state(&hosts, 2, &[Some(1)]);
        state[key] = value;
        state.to_string()
    };
    let whole = state(&hosts, 2, &[Some(1)]).to_string();
    let damaged = "delete the folder";
    for (contents, expected) in [
        (String::new(), damaged),
        (whole[..whole.len() - 9].to_owned(), damaged),
        ("[]".into(), damaged),
        (with("version", 2.into()), "newer scm"),
        (
            json!({"version": 7, "layout": "unknown"}).to_string(),
            "newer scm",
        ),
        (with("version", 0.into()), damaged),
        (with("version", "1".into()), damaged),
        (with("lichen", true.into()), damaged),
        (with("batch_size", 0.into()), damaged),
        (with("batch_size", 21.into()), damaged),
        (with("prompts", 0.into()), damaged),
        (with("prompts", 10_001.into()), damaged),
        (with("scan_ids", json!([null, null, null])), damaged),
        (with("scan_ids", json!(["lichen"])), damaged),
        (with("scan_ids", json!([scan_id(1) + ",x"])), damaged),
        (with("profile", "".into()), damaged),
    ] {
        let batch = save(&hosts, &contents);
        let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
        assert!(stderr.contains(expected), "{contents}: {stderr}");
        assert!(stderr.contains(batch.to_str().unwrap()), "{stderr}");
        let kept = fs::read_to_string(batch.join("state.json")).unwrap();
        assert_eq!(kept, contents);
    }

    // Removed by hand.
    let batch = save(&hosts, &whole);
    fs::remove_file(batch.join("state.json")).unwrap();
    let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
    assert!(stderr.contains(damaged), "{stderr}");
    fs::remove_dir_all(&batch).unwrap();
    let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
    assert!(stderr.contains("there is no scan batch"), "{stderr}");
    assert!(!output(&hosts).exists());
    hosts.done();
}

/// As for the debug traces: nobody else may read or have changed it.
#[test]
fn a_state_that_others_may_open_or_that_is_a_link_is_refused() {
    let hosts = Hosts::new(BOTH).unwrap();
    write_input(&hosts, &csv(2));
    let whole = state(&hosts, 2, &[Some(1)]).to_string();
    let batch = save(&hosts, &whole);
    let refused = |expected: &str| {
        let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
        assert!(stderr.contains(expected), "{stderr}");
    };
    let mode = |path: &Path, mode| fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    for (path, right) in [
        (batch.join("state.json"), 0o600),
        (batch.clone(), 0o700),
        (batches(&hosts), 0o700),
    ] {
        mode(&path, right | 0o040);
        refused("closed to others");
        mode(&path, right);
    }
    let elsewhere = hosts.sandbox.home().join("elsewhere");
    for path in [batch.join("state.json"), batch.join("lock"), batch.clone()] {
        let _ = fs::remove_file(&elsewhere);
        if path.exists() {
            fs::rename(&path, &elsewhere).unwrap();
        } else {
            fs::write(&elsewhere, "").unwrap();
        }
        symlink(&elsewhere, &path).unwrap();
        let stderr = failure(&hosts.run(resume(&hosts, BATCH).args(WITH_FILE)), 1);
        assert!(stderr.contains(path.to_str().unwrap()), "{stderr}");
        fs::remove_file(&path).unwrap();
        fs::rename(&elsewhere, &path).unwrap();
    }
    hosts.done();
}

/// What was typed is never repeated, and cannot lead out of the folder.
#[test]
fn an_unknown_batch_lists_those_that_are_there() {
    let hosts = Hosts::new(BOTH).unwrap();
    for typed in ["lichen", "../traces", "..", "", "20260102T030405Z-78", "/"] {
        let run = hosts.run(resume(&hosts, typed));
        let stderr = run.stderr_text();
        assert!(!stderr.contains(BATCH), "{stderr}");
        assert_eq!(run.code(), Some(if typed.is_empty() { 2 } else { 1 }));
        assert!(typed.is_empty() || !stderr.contains(&format!("{typed}\"")));
    }
    save(&hosts, "");
    let stderr = failure(&hosts.run(resume(&hosts, "20260102T030405Z-78")), 1);
    assert!(
        // The whole name: the one of the trace file can have a process ID that starts like this one.
        stderr.contains(BATCH) && !stderr.contains("20260102T030405Z-78"),
        "{stderr}"
    );
    hosts.done();
}

/// It stops, because the next request would most likely be lost as well.
#[test]
fn a_lost_answer_stops_the_run_and_is_never_sent_again() {
    let not_an_id = json!({"received": "now", "scan_id": "lichen"});
    for reply in [
        Reply::json(500, json!({"message": prompt(1)})).header("retry-after", "0"),
        Reply::json(503, json!({})),
        Reply::json(408, json!({})),
        Reply::empty(200),
        Reply::json(200, json!({"received": "now"})),
        Reply::json(200, not_an_id),
        twice(
            &json!({"received": "now", "scan_id": scan_id(1)}),
            "scan_id",
            &format!("\"{}\"", scan_id(2)),
        ),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        hosts.scanner.expect(with_both(request(1..=1)), reply);
        let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
        assert!(stderr.contains("nobody knows"), "{stderr}");
        assert_eq!(scans_in(&only_batch(&hosts)), json!([null]));
        assert!(!output(&hosts).exists());

        hosts.scanner.expect(with_both(request(2..=2)), receipt(2));
        hosts.scanner.expect(asked(2), allowed(2, 2..=2));
        let run = hosts.run(as_told(&hosts, &stderr));
        assert_eq!(run.code(), Some(1));
        assert_eq!(verdicts(&hosts), ["not known", "allow"]);
        hosts.done();
    }
}

/// The scanner did not take it, so it can be sent later. If nothing else was sent, there is nothing to resume.
#[test]
fn a_refused_request_can_be_sent_again() {
    for (status, why) in [
        (400, "HTTP 400"),
        (401, "did not accept the scanner API key"),
        (403, "did not accept the scanner API key"),
        (429, "HTTP 429"),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        let refused = || Reply::json(status, json!({"message": prompt(1)}));
        hosts.scanner.expect(with_both(request(1..=1)), refused());
        let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
        assert!(stderr.contains(why), "{stderr}");
        assert!(stderr.contains("nothing was scanned"), "{stderr}");
        assert!(!stderr.contains("nobody knows"), "{stderr}");
        assert!(names(&batches(&hosts)).is_empty());

        hosts.scanner.expect(with_both(request(1..=1)), receipt(1));
        hosts.scanner.expect(with_both(request(2..=2)), refused());
        let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
        assert!(stderr.contains(why), "{stderr}");
        assert_eq!(scans_in(&only_batch(&hosts)), json!([scan_id(1)]));

        hosts.scanner.expect(with_both(request(2..=2)), receipt(2));
        hosts.scanner.expect(asked(1), allowed(1, 1..=1));
        hosts.scanner.expect(asked(2), allowed(2, 2..=2));
        data(&hosts.run(as_told(&hosts, &stderr)));
        assert_eq!(verdicts(&hosts), ["allow", "allow"]);
        hosts.done();
    }
}

#[test]
fn a_signal_says_how_to_go_on() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        // While it sends.
        let hosts = Hosts::new(BOTH).unwrap();
        hosts.scanner.expect(with_both(request(1..=1)), receipt(1));
        hosts
            .scanner
            .expect(with_both(request(2..=2)), Reply::stall());
        let running = start(&hosts, 3).start().unwrap();
        hosts.scanner.wait_for_requests(2, PATIENCE).unwrap();
        running.signal(signal).unwrap();
        let run = running.finish().unwrap();
        hosts.keeps_private(&run);
        let stderr = failure(&run, code);
        assert!(stderr.contains("nobody knows"), "{stderr}");
        assert!(!output(&hosts).exists());

        // While it waits. The scanner needs no file for what is left.
        hosts.scanner.expect(with_both(request(3..=3)), receipt(3));
        hosts.scanner.expect(asked(1), Reply::json(200, json!([])));
        let mut running = as_told(&hosts, &stderr).start().unwrap();
        hosts.scanner.wait_for_requests(4, PATIENCE).unwrap();
        running.wait_for_stderr("has no result yet").unwrap();
        running.signal(signal).unwrap();
        let run = running.finish().unwrap();
        hosts.keeps_private(&run);
        let stderr = failure(&run, code);
        let error = stderr.lines().find(|line| line.starts_with("error: "));
        assert!(!error.unwrap_or_default().contains("--file"), "{stderr}");
        assert!(!output(&hosts).exists());

        hosts.scanner.expect(asked(1), allowed(1, 1..=1));
        hosts.scanner.expect(asked(3), allowed(3, 3..=3));
        let run = hosts.run(as_told(&hosts, &stderr));
        assert_eq!(run.code(), Some(1));
        assert_eq!(verdicts(&hosts), ["allow", "not known", "allow"]);
        hosts.done();
    }
}

/// None of these ends the waiting, and none counts as finished.
fn not_finished() -> Vec<Reply> {
    let with = |pointer: &str, value: Value| {
        let mut row = result(1, 2, "allow");
        *row.pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer}")) = value;
        Reply::json(200, json!([result(1, 1, "allow"), row]))
    };
    let mut without_number = result(1, 2, "allow");
    if let Some(row) = without_number.as_object_mut() {
        row.remove("req_id");
    }
    vec![
        with("/status", "pending".into()),
        with("/status", "lichen".into()),
        with("/req_id", 3.into()),
        with("/scan_id", scan_id(2).into()),
        Reply::json(200, json!([result(1, 1, "allow"), without_number])),
        Reply::json(200, json!([result(1, 1, "allow")])),
        Reply::json(200, json!([])),
        Reply::json(200, json!({})),
        twice(
            &json!([result(1, 1, "allow"), result(1, 2, "allow")]),
            "action",
            "\"block\"",
        ),
        Reply::json(429, json!({})).header("retry-after", "3600"),
        // The SDK itself asks twice more. This header is longer than it waits.
        Reply::json(503, json!({})).header("retry-after", "3600"),
    ]
}

/// The second of two rows has this status, and its result is null, empty or not there.
fn without_result(status: &str) -> [Reply; 3] {
    let mut row = json!({"scan_id": scan_id(1), "req_id": 2, "status": status});
    let without = Reply::json(200, json!([row, result(1, 1, "allow")]));
    let [null, empty] = [Value::Null, json!({})].map(|nothing| {
        row["result"] = nothing;
        Reply::json(200, json!([row, result(1, 1, "allow")]))
    });
    [null, empty, without]
}

fn sent_both(hosts: &Hosts) {
    let mut state = state(hosts, 2, &[Some(1)]);
    state["batch_size"] = 2.into();
    save(hosts, state.to_string());
}

#[test]
fn a_scan_that_is_not_finished_is_asked_for_again() {
    thread::scope(|scope| {
        let without_result = ["complete", "pending"].map(without_result).concat();
        for reply in [not_finished(), without_result].concat() {
            scope.spawn(|| {
                let hosts = Hosts::new(BOTH).unwrap();
                sent_both(&hosts);
                hosts.scanner.expect(asked(1), reply);
                hosts.scanner.expect(asked(1), allowed(1, 1..=2));
                data(&hosts.run(resume(&hosts, BATCH)));
                assert_eq!(verdicts(&hosts), ["allow", "allow"]);
                hosts.done();
            });
        }
    });
}

/// Nothing is written then, because a part must not be taken for the whole, and the batch is not lost.
#[test]
fn the_time_limit_keeps_the_batch_and_writes_nothing() {
    let without_result = ["complete", "pending"].map(without_result).concat();
    for reply in [not_finished(), without_result].concat() {
        let hosts = Hosts::new(BOTH).unwrap();
        sent_both(&hosts);
        hosts.scanner.expect(asked(1), reply);
        let run = hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "0"]));
        let stderr = failure(&run, 1);
        assert!(stderr.contains("0 seconds"), "{stderr}");
        assert!(stderr.contains(&scan_id(1)), "{stderr}");
        assert!(!output(&hosts).exists());

        hosts.scanner.expect(asked(1), allowed(1, 1..=2));
        data(&hosts.run(as_told(&hosts, &stderr)));
        hosts.done();
    }
}

/// It is not finished, which is no trouble with the answer, and the prompt is named.
#[test]
fn a_prompt_without_a_result_is_named() {
    for (status, why) in [
        ("pending", "prompt 2 is not finished"),
        (
            "complete",
            "prompt 2 is complete, but its result is missing",
        ),
    ] {
        for reply in without_result(status) {
            let hosts = Hosts::new(BOTH).unwrap();
            sent_both(&hosts);
            hosts.scanner.expect(asked(1), reply);
            let run = hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "0"]));
            let stderr = failure(&run, 1);
            assert!(stderr.contains(why), "{stderr}");
            assert!(!stderr.contains("no usable answer"), "{stderr}");
            hosts.done();
        }
    }
}

/// Neither waiting to the limit nor an earlier scan that used it up makes a missing result final: it may still
/// come, and the batch has the only copy of the scan IDs.
#[test]
fn a_complete_prompt_without_a_result_is_never_final() {
    let [missing, ..] = without_result("complete");
    let hosts = Hosts::new(BOTH).unwrap();
    sent_both(&hosts);
    hosts.scanner.expect(asked(1).times(2), missing);
    let run = hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "1"]));
    let stderr = failure(&run, 1);
    assert!(!output(&hosts).exists());
    hosts.scanner.expect(asked(1), allowed(1, 1..=2));
    data(&hosts.run(as_told(&hosts, &stderr)));
    assert_eq!(verdicts(&hosts), ["allow", "allow"]);
    hosts.done();

    let hosts = Hosts::new(BOTH).unwrap();
    save(&hosts, state(&hosts, 2, &[Some(1), Some(2)]).to_string());
    let slow = allowed(1, 1..=1).after(Duration::from_millis(1300));
    hosts.scanner.expect(asked(1), slow);
    let missing =
        json!([{"scan_id": scan_id(2), "req_id": 2, "status": "complete", "result": null}]);
    hosts.scanner.expect(asked(2), Reply::json(200, missing));
    let run = hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "1"]));
    let stderr = failure(&run, 1);
    assert!(stderr.contains(&scan_id(2)), "{stderr}");
    assert!(!output(&hosts).exists());
    hosts.scanner.expect(asked(1), allowed(1, 1..=1));
    hosts.scanner.expect(asked(2), allowed(2, 2..=2));
    data(&hosts.run(as_told(&hosts, &stderr)));
    assert_eq!(verdicts(&hosts), ["allow", "allow"]);
    hosts.done();
}

/// The first pause is a second, so a limit of 2 seconds has room for three questions.
#[test]
fn it_asks_again_until_the_limit() {
    let hosts = Hosts::new(BOTH).unwrap();
    sent_both(&hosts);
    let nothing = Reply::json(200, json!([]));
    hosts.scanner.expect(asked(1).times(3), nothing);
    let run = hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "2"]));
    failure(&run, 1);
    hosts.done();
}

/// The limit is for scans that are not finished. Results that are there are read, however long that takes:
/// otherwise a large batch would stop at the same place each time.
#[test]
fn finished_results_are_read_beyond_the_limit() {
    let hosts = Hosts::new(BOTH).unwrap();
    save(
        &hosts,
        state(&hosts, 3, &[Some(1), Some(2), Some(3)]).to_string(),
    );
    for row in 1..=3 {
        let answer = allowed(row, row..=row).after(Duration::from_millis(600));
        hosts.scanner.expect(asked(row), answer);
    }
    data(&hosts.run(resume(&hosts, BATCH).args(["--wait-timeout", "1"])));
    assert_eq!(verdicts(&hosts), ["allow"; 3]);
    hosts.done();
}

/// Nobody can tell here that nothing reached the scanner, so this counts as a lost answer too.
#[test]
fn a_connection_that_cannot_be_made_counts_as_a_lost_answer() {
    let hosts = Hosts::new(BOTH).unwrap();
    let file = hosts.sandbox.config_home().join("scm-cli/tenants/lab.toml");
    let text = fs::read_to_string(&file).unwrap();
    // Nothing listens there. The system never gives this port to a test that asks for a free one.
    let closed = "http://127.0.0.1:1";
    assert!(text.contains(&hosts.scanner.url().to_string()), "{text}");
    fs::write(
        &file,
        text.replace(&hosts.scanner.url().to_string(), closed),
    )
    .unwrap();
    let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
    assert!(stderr.contains("nobody knows"), "{stderr}");
    assert_eq!(scans_in(&only_batch(&hosts)), json!([null]));
    hosts.done();
}

/// Waiting does not help here.
#[test]
fn a_refused_question_ends_the_waiting() {
    for status in [400, 401, 403, 404] {
        let hosts = Hosts::new(BOTH).unwrap();
        sent_both(&hosts);
        hosts
            .scanner
            .expect(asked(1), Reply::json(status, json!({"message": prompt(1)})));
        let stderr = failure(&hosts.run(resume(&hosts, BATCH)), 1);
        assert!(stderr.contains(&format!("HTTP {status}")), "{stderr}");

        hosts.scanner.expect(asked(1), allowed(1, 1..=2));
        data(&hosts.run(as_told(&hosts, &stderr)));
        hosts.done();
    }
}

#[test]
fn an_unclear_result_never_looks_allowed() {
    let with = |pointer: &str, value: Value| {
        let mut row = result(1, 2, "allow");
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        row.pointer_mut(parent).unwrap()[key] = value;
        vec![row]
    };
    let without = |action: &str, flags: &[&str]| {
        let mut row = result(1, 2, action);
        for flag in flags {
            row["result"].as_object_mut().unwrap().remove(*flag);
        }
        vec![row]
    };
    let mut failed = result(1, 2, "allow");
    failed["status"] = "failed".into();
    failed.as_object_mut().unwrap().remove("result");
    for (rows, why) in [
        (with("/result/error", true.into()), "had an error"),
        (with("/result/timeout", true.into()), "timed out"),
        (with("/result/errors", json!([{}])), "did not finish"),
        (with("/result/action", "lichen".into()), "does not know"),
        (without("allow", &["timeout"]), "did not send `timeout`"),
        (without("allow", &["error"]), "did not send `error`"),
        (without("block", &["errors"]), "did not send `errors`"),
        // As in the example of finished results in the published API.
        (
            without("allow", &["timeout", "error", "errors"]),
            "did not send `timeout`, the scanner did not send `error`, the scanner did not send `errors`",
        ),
        (with("/status", "Failed".into()), "not complete"),
        (vec![failed], "not complete"),
        (
            with("/result/profile_name", "lax".into()),
            "another profile",
        ),
        (
            vec![result(1, 2, "allow"), result(1, 2, "block")],
            "more than one result",
        ),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        sent_both(&hosts);
        let rows = [rows, vec![result(1, 1, "allow")]].concat();
        hosts
            .scanner
            .expect(asked(1), Reply::json(200, rows.into()));
        let run = hosts.run(resume(&hosts, BATCH));
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        let shown: Value = serde_json::from_slice(run.stdout()).unwrap();
        assert_eq!(
            (&shown["allowed"], &shown["unclear"]),
            (&1.into(), &1.into())
        );
        assert_eq!(verdicts(&hosts), ["allow", "unclear"]);
        let reason = results(&hosts)[1]["unclear_because"].to_string();
        assert!(reason.contains(why), "{reason}");
        assert!(names(&batches(&hosts)).is_empty());
        hosts.done();
    }
}

/// The batch above has the name of a profile and no session.
#[test]
fn a_result_about_another_session_or_profile_id_is_unclear() {
    let other = PROFILE_ID.replace("5b0f", "5b0e");
    for (field, value, why) in [
        ("session_id", "tour 5", "another session"),
        ("profile_id", other.as_str(), "another profile"),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        let mut state = state(&hosts, 2, &[Some(1)]);
        state["batch_size"] = 2.into();
        state["profile"] = PROFILE_ID.into();
        state["session_id"] = "tour 4".into();
        save(&hosts, state.to_string());
        let mut rows = [result(1, 1, "allow"), result(1, 2, "allow")];
        for row in &mut rows {
            row["result"]["profile_id"] = PROFILE_ID.into();
            row["result"]["session_id"] = "tour 4".into();
        }
        rows[1]["result"][field] = value.into();
        hosts
            .scanner
            .expect(asked(1), Reply::json(200, json!(rows)));
        let run = hosts.run(resume(&hosts, BATCH));
        assert_eq!(run.code(), Some(1), "{}", run.stderr_text());
        assert_eq!(verdicts(&hosts), ["allow", "unclear"]);
        let reason = results(&hosts)[1]["unclear_because"].to_string();
        assert!(reason.contains(why), "{reason}");
        hosts.done();
    }
}

/// Twice the same says nothing new. Neither does a number in another form.
#[test]
fn a_result_that_comes_twice_counts_once() {
    let hosts = Hosts::new(BOTH).unwrap();
    sent_both(&hosts);
    let mut second = result(1, 2, "block");
    second["req_id"] = json!(2.0);
    let rows = json!([second, result(1, 1, "allow"), second]);
    hosts.scanner.expect(asked(1), Reply::json(200, rows));
    data(&hosts.run(resume(&hosts, BATCH)));
    assert_eq!(verdicts(&hosts), ["allow", "block"]);
    hosts.done();
}

/// `results` looks for the texts in the file, and `run` everywhere else.
#[test]
fn what_the_scanner_repeats_of_a_prompt_is_hidden() {
    let hosts = Hosts::new(BOTH).unwrap();
    sent_both(&hosts);
    let mut row = result(1, 1, "block");
    row["result"]["prompt_masked_data"] = json!({"data": "Where does lichen XXXXX grow?"});
    row["result"]["note"] = format!("Bearer {TOKEN}").into();
    let rows = json!([row, result(1, 2, "allow")]);
    hosts.scanner.expect(asked(1), Reply::json(200, rows));
    data(&hosts.run(resume(&hosts, BATCH)));
    let masked = &results(&hosts)[0]["result"]["prompt_masked_data"]["data"];
    assert_eq!(masked, "[hidden]");
    hosts.done();
}

/// The file is made before anything is sent, so a path that does not work costs nothing.
#[test]
fn the_results_need_a_new_file() {
    let hosts = Hosts::new(BOTH).unwrap();
    fs::write(output(&hosts), "kept").unwrap();
    let stderr = failure(&hosts.run(start(&hosts, 2)), 1);
    assert!(stderr.contains("exists already"), "{stderr}");
    assert_eq!(fs::read_to_string(output(&hosts)).unwrap(), "kept");
    fs::remove_file(output(&hosts)).unwrap();
    symlink("elsewhere", output(&hosts)).unwrap();
    failure(&hosts.run(start(&hosts, 2)), 1);
    assert!(!hosts.sandbox.home().join("elsewhere").exists());

    for (path, code) in [("-", 2), ("missing/results.json", 1)] {
        let args = [
            "airs",
            "runtime",
            "scan-batches",
            "start",
            "--profile",
            "strict",
        ];
        let runner = Runner::new(&hosts.sandbox, SCM).args(args).args(WITH_FILE);
        failure(&hosts.run(runner.args(["--to-file", path])), code);
    }
    assert!(names(&batches(&hosts)).is_empty());
    hosts.done();
}

/// Somebody put another file there while `scm` waited. It stays, and so does the batch.
#[test]
fn a_file_that_took_the_place_of_ours_is_not_replaced() {
    let hosts = Hosts::new(BOTH).unwrap();
    sent_both(&hosts);
    let answer = allowed(1, 1..=2).after(Duration::from_millis(700));
    hosts.scanner.expect(asked(1), answer);
    let running = resume(&hosts, BATCH).start().unwrap();
    hosts.scanner.wait_for_requests(1, PATIENCE).unwrap();
    let other = hosts.sandbox.home().join("other");
    fs::write(&other, "kept").unwrap();
    fs::rename(&other, output(&hosts)).unwrap();
    let stderr = failure(&running.finish().unwrap(), 1);
    assert_eq!(fs::read_to_string(output(&hosts)).unwrap(), "kept");
    assert!(stderr.contains(BATCH), "{stderr}");
    assert!(batches(&hosts).join(BATCH).exists());
    hosts.done();
}

/// Such as the results of another run, after somebody deleted our empty file.
#[test]
fn a_run_that_stops_leaves_the_file_of_someone_else() {
    for signal in [None, Some(Signal::Interrupt)] {
        let hosts = Hosts::new(BOTH).unwrap();
        sent_both(&hosts);
        let answer = Reply::json(200, json!([])).after(Duration::from_millis(700));
        hosts.scanner.expect(asked(1), answer);
        let limit = if signal.is_some() { "600" } else { "0" };
        let runner = resume(&hosts, BATCH).args(["--wait-timeout", limit]);
        let mut running = runner.start().unwrap();
        hosts.scanner.wait_for_requests(1, PATIENCE).unwrap();
        fs::remove_file(output(&hosts)).unwrap();
        fs::write(output(&hosts), "kept").unwrap();
        if let Some(signal) = signal {
            running.wait_for_stderr("has no result yet").unwrap();
            running.signal(signal).unwrap();
        }
        let code = if signal.is_some() { 130 } else { 1 };
        failure(&running.finish().unwrap(), code);
        assert_eq!(fs::read_to_string(output(&hosts)).unwrap(), "kept");
        assert!(batches(&hosts).join(BATCH).exists());
        hosts.done();
    }
}

/// The name can be as long as the system allows. The hidden file that is written first must not need a longer one.
#[test]
fn the_name_of_the_results_can_be_long() {
    for name in ["r".repeat(255), "\u{1f33f}".repeat(63)] {
        let hosts = Hosts::new(BOTH).unwrap();
        sent_both(&hosts);
        hosts.scanner.expect(asked(1), allowed(1, 1..=2));
        let runner = Runner::new(&hosts.sandbox, SCM)
            .args(["airs", "runtime", "scan-batches", "resume", BATCH])
            .args(["--output", "json", "--to-file", &name]);
        data(&hosts.run(runner));
        let text = fs::read_to_string(hosts.sandbox.home().join(&name)).unwrap();
        assert!(text.contains(&scan_id(1)), "{text}");
        hosts.done();
    }
}

#[test]
fn a_bad_input_file_sends_nothing_and_is_not_quoted() {
    let hosts = Hosts::new(BOTH).unwrap();
    let many = format!("prompt\n{}", "lichen\n".repeat(10_001));
    let long = format!("prompt\n{}\n", "lichen ".repeat(300_000));
    for (text, why) in [
        ("", "first line has to be `prompt`"),
        ("lichen\n", "first line has to be `prompt`"),
        (
            "prompt,expected\nlichen,block\n",
            "first line has to be `prompt`",
        ),
        ("prompt\n", "no rows"),
        ("prompt\nlichen, and moss\n", "row 1 (line 2)"),
        ("prompt\nlichen\n\" \"\n", "row 2 (line 3)"),
        ("prompt\n\"lichen\n", "row 1 (line 2)"),
        (&long, "longer than 2 MiB"),
        (&many, "10,000"),
    ] {
        write_input(&hosts, text);
        let stderr = failure(&hosts.run(bare_start(&hosts)), 1);
        assert!(stderr.contains(why), "{stderr}");
    }
    // Each of these is short enough, but not all of them in one request.
    write_input(
        &hosts,
        &format!(
            "prompt\n{}",
            format!("{}\n", "a".repeat(2_000_000)).repeat(14)
        ),
    );
    let stderr = failure(&hosts.run(bare_start(&hosts)), 1);
    assert!(stderr.contains("--batch-size"), "{stderr}");
    assert!(names(&batches(&hosts)).is_empty());
    assert!(!output(&hosts).exists());
    hosts.done();
}

#[test]
fn flags_are_checked_first() {
    let hosts = Hosts::new("").unwrap();
    for (flag, value) in [
        ("--batch-size", "0"),
        ("--batch-size", "21"),
        ("--session-id", " "),
        ("--wait-timeout", "-1"),
    ] {
        write_input(&hosts, &csv(1));
        failure(
            &hosts.run(bare_start(&hosts).args([format!("{flag}={value}")])),
            2,
        );
    }
    // A tenant that cannot scan.
    let stderr = failure(&hosts.run(start(&hosts, 1)), 1);
    assert!(stderr.contains("--scanner-api-key-prompt"), "{stderr}");
    assert!(names(&batches(&hosts)).is_empty());
    assert!(!output(&hosts).exists());
    hosts.done();
}

/// The command in an error is one for the program that was started, and a shell reads each path as one word.
#[test]
fn the_command_to_go_on_with_can_be_pasted() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.scanner.expect(with_both(request(1..=1)), receipt(1));
    hosts
        .scanner
        .expect(with_both(request(2..=2)), Reply::json(429, json!({})));
    fs::write(hosts.sandbox.home().join("my 'own' $HOME.csv"), csv(2)).unwrap();
    let run = Runner::new(&hosts.sandbox, SCM)
        .through_airs_link()
        .args(["runtime", "scan-batches", "start", "--profile", "strict"])
        .args(["--batch-size", "1", "--file", "my 'own' $HOME.csv"])
        .args(["--to-file=-x.json", "--quiet"])
        .run();
    let stderr = failure(&done(run), 1);
    let home = hosts.sandbox.home().display();
    let batch = only_batch(&hosts);
    let id = batch.file_name().unwrap().to_str().unwrap();
    let expected = format!(
        "`airs runtime scan-batches resume {id} --tenant lab --file '{home}/my '\\''own'\\'' $HOME.csv' \
         --to-file {home}/-x.json`"
    );
    assert!(stderr.contains(&expected), "{stderr}");
    hosts.done();
}

#[test]
fn help_says_what_it_costs() {
    for verb in ["start", "resume"] {
        let hosts = Hosts::new(BOTH).unwrap();
        let args = ["airs", "runtime", "scan-batches", verb, "--help"];
        let run: Run = hosts.run(Runner::new(&hosts.sandbox, SCM).args(args));
        assert_eq!(run.code(), Some(0));
        assert!(run.stdout_text().contains("quota"), "{verb}");
        hosts.done();
    }
}
