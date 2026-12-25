//! `jobs`: the configuration jobs, and the waiting for one and for those below it. The words of the service are those
//! of real jobs. All else is invented.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Running, Signal};
use serde_json::{Value, json};

use crate::{DOMAINS, SCM, World, data, done, failure, page};

const PATH: &str = "/config/operations/v1/jobs";
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

/// A job as the list has it. `below` is the ID of its parent, `0` for none.
pub(crate) fn job(id: &str, below: &str, status: &str, result: &str) -> Value {
    json!({
        "id": id, "parent_id": below, "status_str": status, "result_str": result, "device_name": format!("fw-{id}"),
        "type_str": "CommitAndPush", "job_type": "53", "job_status": "2", "job_result": "2", "percent": "40",
        "start_ts": "2026-03-01 10:00:00", "uname": "admin@example.com", "summary": "s3cret summary",
        "description": "s3cret description",
    })
}

/// The same as `get` has it.
pub(crate) fn whole(id: &str, status: &str, result: &str) -> Value {
    let mut job = job(id, "0", status, result);
    for (field, value) in [
        ("details", "{\"errors\": [\"s3cret detail\"]}"),
        ("insert_ts", "2026-03-01 10:00:00"),
        ("last_update", "2026-03-01 10:00:00"),
        ("owner", "admin"),
        ("result_i", "2"),
        ("status_i", "2"),
        ("type_i", "53"),
    ] {
        job[field] = value.into();
    }
    job
}

pub(crate) fn one(id: &str) -> Expect {
    Expect::get(format!("{PATH}/{id}"))
}

pub(crate) fn listed(offset: &str) -> Expect {
    let list = Expect::get(PATH).query("limit", "200");
    list.query("offset", offset)
}

pub(crate) fn expect_job(world: &World, status: &str, result: &str) {
    world.expect(one("7"), json!({"data": [whole("7", status, result)]}));
}

/// The list has these jobs and the job 7 itself.
pub(crate) fn expect_list(world: &World, jobs: &[Value]) {
    let jobs = [jobs, &[job("7", "0", "FIN", "OK")]].concat();
    world.expect(listed("0"), page(0, &jobs, jobs.len()));
}

pub(crate) fn start<'a>(world: &'a World, words: &str) -> Running<'a> {
    done(
        Runner::new(&world.sandbox, SCM)
            .args(words.split(' '))
            .start(),
    )
}

/// The last line of standard error. No text of a job is in any line.
#[track_caller]
pub(crate) fn error_of(run: &Run, code: i32) -> String {
    let stderr = failure(run, code);
    assert!(!stderr.contains("s3cret"), "{stderr}");
    stderr.lines().last().unwrap_or_default().to_owned()
}

#[track_caller]
pub(crate) fn assert_has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part:?} is not in: {text}");
    }
}

pub(crate) const GO_ON: &str = "`scm firewalls jobs wait 7 --tenant lab`";

#[test]
fn both_domains_list_the_same_jobs() {
    let world = done(World::new(2));
    let jobs: Vec<Value> = (0..201)
        .map(|n| job(&n.to_string(), "0", "FIN", "OK"))
        .collect();
    for domain in DOMAINS {
        world.expect(listed("0"), page(0, &jobs[..200], 201));
        world.expect(listed("200"), page(200, &jobs[200..], 201));
        let list = world.run(&format!("{domain} jobs list --all --output json"));
        assert_eq!(data(&list), json!(jobs), "{domain}");
    }
    world.done();
}

#[test]
fn a_table_shows_the_words_as_they_came() {
    let world = done(World::new(1));
    let list = Expect::get(PATH).query("limit", "100").query("offset", "0");
    world.expect(list, page(0, &[job("7", "3", "Gulls", "PARTLY")], 1));
    let run = world.run("sase jobs ls --output table");
    assert_has(
        &run.stdout_text(),
        &["7", "3", "Gulls", "PARTLY", "fw-7", "CommitAndPush"],
    );
    world.done();
}

/// The filter of the SDK would look at one page and change the total.
#[test]
fn the_filter_for_a_parent_looks_at_every_page() {
    let world = done(World::new(1));
    let jobs: Vec<Value> = (1..=201)
        .map(|n| {
            job(
                &n.to_string(),
                if n % 100 == 1 { "7" } else { "70" },
                "FIN",
                "OK",
            )
        })
        .collect();
    world.expect(listed("0"), page(0, &jobs[..200], 201));
    world.expect(listed("200"), page(200, &jobs[200..], 201));
    let run = world.run("firewalls jobs list --parent-id 7 --output json");
    let found = data(&run);
    let ids: Vec<&Value> = found.as_array().unwrap().iter().map(|j| &j["id"]).collect();
    assert_eq!(ids, ["1", "101", "201"]);
    world.done();
}

#[test]
fn an_empty_parent_is_a_usage_error() {
    let world = done(World::new(0));
    let words = ["firewalls", "jobs", "list", "--parent-id", ""];
    let error = error_of(&world.run_words(&words), 2);
    assert!(error.contains("`--parent-id` needs a value"), "{error}");
    world.done();
}

#[test]
fn a_list_without_a_total_or_with_too_low_a_one_is_an_error() {
    let jobs = [job("7", "0", "FIN", "OK"), job("8", "7", "FIN", "OK")];
    let world = done(World::new(2));
    for (answer, says) in [
        (
            json!({"data": jobs, "offset": 0, "limit": 200}),
            "does not understand",
        ),
        (page(0, &jobs, 1), "more items than it announced"),
    ] {
        let list = Expect::get(PATH).query("limit", "100").query("offset", "0");
        world.expect(list, answer);
        let error = error_of(&world.run("firewalls jobs list"), 1);
        assert!(error.contains(says), "{error}");
    }
    world.done();
}

/// `details` is a text with JSON in it.
#[test]
fn get_shows_the_details_as_data_without_what_looks_like_a_secret() {
    let world = done(World::new(2));
    let mut job = whole("7", "FIN", "FAIL");
    job["details"] = json!(
        "{\"errors\": [\"no route to https://ann:gulls-9@example.com/x\"], \"api_key\": \"hidden-gull-1\"}"
    );
    job["session_id"] = "hidden-gull-2".into();
    job["owner"] = "hidden-gull-2".into();
    job["description"] = "ticket 12".into();
    job["new_field"] = "kept".into();
    for output in ["json", "pretty"] {
        world.expect(one("7"), json!({"data": [job]}));
        let run = world.run(&format!("firewalls jobs get 7 --output {output}"));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        assert_has(&shown, &["no route to https://", "ticket 12", "FAIL"]);
        for secret in ["gulls-9", "hidden-gull"] {
            assert!(!shown.contains(secret), "{shown}");
        }
        if output == "json" {
            let shown = data(&run);
            assert_eq!(shown["details"]["api_key"], "[redacted]");
            assert_eq!(shown["session_id"], "[redacted]");
            assert_eq!(shown["new_field"], "kept");
        }
    }
    world.done();
}

#[test]
fn details_that_are_no_json_are_shown_as_they_are() {
    let world = done(World::new(1));
    let mut job = whole("7", "FIN", "OK");
    job["details"] = "Configuration committed".into();
    world.expect(one("7"), json!({"data": [job]}));
    let run = world.run("firewalls jobs get 7 --output json");
    assert_eq!(data(&run)["details"], "Configuration committed");
    world.done();
}

/// The SDK takes the first entry, whatever its ID is.
#[test]
fn an_answer_without_the_job_that_was_asked_for_is_an_error() {
    let world = done(World::new(6));
    let answers = [json!([]), json!([whole("8", "FIN", "OK")])];
    for answer in &answers {
        for words in ["get 7", "wait 7"] {
            world.expect(one("7"), json!({"data": answer}));
            let error = error_of(&world.run(&format!("firewalls jobs {words}")), 1);
            assert!(error.contains("without the job"), "{error}");
        }
        // Later too.
        expect_job(&world, "ACT", "PEND");
        world.expect(one("7"), json!({"data": answer}));
        let error = error_of(&world.run("firewalls jobs wait 7"), 1);
        assert_has(&error, &["without the job", GO_ON]);
    }
    world.done();
}

/// Of several entries, the one with the ID counts.
#[test]
fn the_entry_with_the_id_is_taken() {
    let world = done(World::new(1));
    let entries = [whole("8", "ACT", "PEND"), whole("7", "FIN", "OK")];
    world.expect(one("7"), json!({"data": entries}));
    let run = world.run("firewalls jobs get 7 --output json");
    assert_eq!(data(&run)["id"], "7");
    world.done();
}

#[test]
fn a_job_that_is_not_there_is_an_error() {
    for words in ["get 7", "wait 7"] {
        let world = done(World::new(1));
        world.expect_status(one("7"), 404, json!({}));
        let error = error_of(&world.run(&format!("firewalls jobs {words}")), 1);
        assert!(
            error.contains("no configuration job with that ID"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn only_a_job_that_ended_with_ok_with_all_below_it_is_a_success() {
    for domain in DOMAINS {
        let world = done(World::new(1));
        expect_job(&world, "ACT", "PEND");
        expect_job(&world, "FIN", "OK");
        // 9 is below 8, and 20 below another job.
        let jobs = [
            job("9", "8", "FIN", "OK"),
            job("20", "70", "FIN", "FAIL"),
            job("8", "7", "FIN", "OK"),
        ];
        expect_list(&world, &jobs);
        let run = world.run(&format!("{domain} jobs wait 7 --output json"));
        assert_eq!(data(&run)["id"], "7");
        let told = run.stderr_text();
        assert_has(
            &told,
            &[
                &format!("`scm {domain} jobs wait 7 --tenant lab`"),
                "job 7 and the 2 jobs below it have ended with OK",
            ],
        );
        assert!(!told.contains("s3cret"), "{told}");
        world.done();
    }
}

/// Only `FIN` with `OK`, written like that, is a good end.
#[test]
fn any_other_result_is_a_failure_that_shows_the_word() {
    for (result, says) in [
        ("FAIL", "the result FAIL"),
        ("ok", "the result ok"),
        ("PEND", "the result PEND"),
        ("", "no result"),
        ("s3cret text of a job", "a result that is no single word"),
    ] {
        let world = done(World::new(1));
        expect_job(&world, "FIN", result);
        expect_job(&world, "FIN", result);
        let error = error_of(&world.run("firewalls jobs wait 7"), 1);
        assert_has(
            &error,
            &["job 7", says, "`scm firewalls jobs get 7 --tenant lab`"],
        );
        assert!(!error.contains("jobs wait"), "{error}");
        world.done();
    }
}

#[test]
fn a_status_that_is_not_fin_is_shown_and_waited_for() {
    for status in ["Gulls", "fin", "DONE"] {
        let world = done(World::new(1));
        // Even with a result that says OK.
        expect_job(&world, status, "OK");
        expect_job(&world, status, "OK");
        let run = world.run("firewalls jobs wait 7 --wait-timeout 0");
        let error = error_of(&run, 1);
        assert_has(
            &error,
            &[
                "not finished after 0 seconds",
                &format!("the status {status}"),
                "does not mean that it failed",
                "do not push again",
                GO_ON,
            ],
        );
        world.done();
    }
}

#[test]
fn a_job_below_that_failed_is_another_error_than_one_that_still_runs() {
    let running = [job("8", "7", "ACT", "PEND"), job("9", "7", "FIN", "OK")];
    let failed = [job("8", "7", "FIN", "FAIL"), job("9", "7", "FIN", "OK")];
    let both = [job("8", "7", "FIN", "FAIL"), job("9", "7", "ACT", "PEND")];

    let look = |jobs: &[Value]| {
        let world = done(World::new(1));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        expect_list(&world, jobs);
        let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 0"), 1);
        world.done();
        error
    };
    let error = look(&running);
    assert_has(
        &error,
        &[
            "still run: 8 (fw-8) with the status ACT",
            "does not mean that it failed",
            GO_ON,
        ],
    );
    assert!(!error.contains("fw-9"), "{error}");

    let error = look(&failed);
    assert_has(
        &error,
        &[
            "not delivered by every job below it",
            "8 (fw-8) with the result FAIL",
            "`scm firewalls jobs get 8 --tenant lab`",
        ],
    );
    for other in ["fw-9", "still run", "jobs wait"] {
        assert!(!error.contains(other), "{error}");
    }

    let error = look(&both);
    assert_has(
        &error,
        &[
            "still run: 9 (fw-9) with the status ACT",
            "failed already: 8 (fw-8) with the result FAIL",
            GO_ON,
        ],
    );
    assert_eq!(error.matches("fw-8").count(), 1, "{error}");
    assert!(!error.contains("does not mean that it failed"), "{error}");
}

/// A real delivery ended like the first of these. The others are what is left if one of the two words is another.
const FAILED: [(&str, &str, &str); 4] = [
    (
        "PUSHFAIL",
        "FAIL",
        "the status PUSHFAIL and the result FAIL",
    ),
    ("PUSHFAIL", "OK", "the status PUSHFAIL and the result OK"),
    ("PUSHFAIL", "", "the status PUSHFAIL and no result"),
    ("ACT", "FAIL", "the status ACT and the result FAIL"),
];

/// Without `--wait-timeout 0`: that it ends at all shows that nothing waits for the job.
#[test]
fn a_job_that_failed_without_fin_has_ended_too() {
    for (status, result, says) in FAILED {
        let world = done(World::new(1));
        expect_job(&world, status, result);
        expect_job(&world, status, result);
        let error = error_of(&world.run("firewalls jobs wait 7"), 1);
        assert_has(
            &error,
            &[
                &format!("the job 7 has ended with {says}"),
                "`scm firewalls jobs get 7 --tenant lab`",
            ],
        );
        for other in ["push again", "still run", "jobs wait"] {
            assert!(!error.contains(other), "{error}");
        }
        world.done();
    }
}

#[test]
fn a_delivery_that_failed_ends_the_waiting_and_names_the_command_that_shows_why() {
    for (status, result, says) in FAILED {
        let world = done(World::new(1));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        let jobs = [job("8", "7", status, result), job("9", "7", "FIN", "OK")];
        expect_list(&world, &jobs);
        let error = error_of(&world.run("sase jobs wait 7"), 1);
        assert_has(
            &error,
            &[
                "the job 7 was committed, but not delivered by every job below it",
                &format!("8 (fw-8) with {says}"),
                "`scm sase jobs get 8 --tenant lab` shows why",
            ],
        );
        for other in ["fw-9", "push again", "still run", "jobs wait"] {
            assert!(!error.contains(other), "{error}");
        }
        world.done();
    }
}

/// The ID would be typed into a shell, and one command cannot name several.
#[test]
fn the_command_names_a_failed_job_only_if_there_is_one_with_a_plain_id() {
    let failed = |id: &str| job(id, "7", "PUSHFAIL", "FAIL");
    for jobs in [
        vec![failed("8"), failed("9")],
        vec![failed("$(gulls)")],
        vec![failed("-gulls")],
    ] {
        let world = done(World::new(1));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        expect_list(&world, &jobs);
        let error = error_of(&world.run("firewalls jobs wait 7"), 1);
        assert_has(&error, &["`scm firewalls jobs get <ID> --tenant lab`"]);
        world.done();
    }
}

/// Neither hides the other, and the failure stays known if a later list lacks the job.
#[test]
fn a_failed_delivery_does_not_hide_one_that_still_runs() {
    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    let failed = job("8", "7", "PUSHFAIL", "FAIL");
    expect_list(&world, &[failed, job("9", "7", "ACT", "")]);
    expect_list(&world, &[job("9", "7", "FIN", "OK")]);
    let run = world.run("firewalls jobs wait 7");
    let error = error_of(&run, 1);
    assert_has(
        &run.stderr_text(),
        &["still run: 9 (fw-9) with the status ACT; these have failed already: 8 (fw-8) with"],
    );
    assert_has(&error, &["not delivered", "8 (fw-8) with", "jobs get 8"]);
    assert!(!error.contains("fw-9"), "{error}");
    world.done();

    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    let failed = job("8", "7", "PUSHFAIL", "FAIL");
    expect_list(&world, &[failed, job("9", "7", "PEND", "")]);
    let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 0"), 1);
    assert_has(
        &error,
        &[
            "still run: 9 (fw-9) with the status PEND",
            "failed already: 8 (fw-8) with the status PUSHFAIL",
            "do not push again",
            GO_ON,
        ],
    );
    world.done();
}

/// Such a job is not known to have ended, whatever else it says, such as the time of its end.
#[test]
fn a_job_below_with_unknown_words_is_waited_for() {
    for (status, result) in [
        ("PUSHOK", "OK"),
        ("PUSHFAILED", ""),
        ("pushfail", "fail"),
        ("ACT", "OK"),
        ("", ""),
    ] {
        let world = done(World::new(1));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        let mut below = job("8", "7", status, result);
        below["end_ts"] = "2026-03-01 10:01:00".into();
        below["percent"] = "100".into();
        expect_list(&world, &[below]);
        let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 0"), 1);
        assert_has(
            &error,
            &[
                "still run: 8 (fw-8) with",
                status,
                "does not mean that it failed",
                GO_ON,
            ],
        );
        world.done();
    }
}

/// The end of the others is worth waiting for: only then is it known which ones failed.
#[test]
fn it_waits_for_the_others_below_after_one_has_failed() {
    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    let failed = job("8", "7", "FIN", "FAIL");
    expect_list(&world, &[failed.clone(), job("9", "7", "ACT", "PEND")]);
    expect_list(&world, &[failed, job("9", "7", "FIN", "")]);
    let error = error_of(&world.run("firewalls jobs wait 7"), 1);
    assert_has(
        &error,
        &["8 (fw-8) with the result FAIL", "9 (fw-9) with no result"],
    );
    world.done();
}

/// A list can lose a job. What was seen of it before still counts, for those below it too.
#[test]
fn a_job_below_that_is_gone_from_the_list_is_not_forgotten() {
    // It had failed.
    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    expect_list(
        &world,
        &[job("8", "7", "FIN", "FAIL"), job("9", "7", "ACT", "PEND")],
    );
    expect_list(&world, &[job("9", "7", "FIN", "OK")]);
    let error = error_of(&world.run("firewalls jobs wait 7"), 1);
    assert_has(&error, &["8 (fw-8) with the result FAIL"]);
    world.done();

    // It was still running, and so was one below it, which is still in the list.
    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    let below = job("9", "8", "ACT", "PEND");
    expect_list(&world, &[job("8", "7", "ACT", "PEND"), below]);
    expect_list(&world, &[job("9", "8", "FIN", "OK")]);
    let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 1"), 1);
    assert_has(
        &error,
        &["of the 2 jobs below it", "still run: 8 (fw-8)", GO_ON],
    );
    assert!(!error.contains("9 (fw-9)"), "{error}");
    world.done();
}

/// Such a list is not the whole one, so a job below could be missing too.
#[test]
fn a_list_without_the_job_itself_is_not_enough() {
    for jobs in [vec![], vec![job("99", "0", "FIN", "OK")]] {
        let world = done(World::new(2));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        world.expect(listed("0"), page(0, &jobs, jobs.len()));
        let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 0"), 1);
        assert_has(
            &error,
            &[
                "job 7 has ended with OK",
                "below it could not be checked: the list of jobs does not have the job 7 itself",
                "does not mean that it failed",
                GO_ON,
            ],
        );

        // A later list can have it.
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        world.expect(listed("0"), page(0, &jobs, jobs.len()));
        expect_list(&world, &[]);
        let run = world.run("firewalls jobs wait 7 --output json");
        assert_eq!(data(&run)["id"], "7");
        assert!(run.stderr_text().contains("no job is below it"));
        world.done();
    }
}

#[test]
fn a_job_below_on_a_later_page_counts() {
    let world = done(World::new(1));
    expect_job(&world, "FIN", "OK");
    expect_job(&world, "FIN", "OK");
    let mut jobs = vec![job("7", "0", "FIN", "OK")];
    jobs.extend((1000..1199).map(|n| job(&n.to_string(), "7", "FIN", "OK")));
    jobs.push(job("8", "7", "FIN", "FAIL"));
    world.expect(listed("0"), page(0, &jobs[..200], 201));
    world.expect(listed("200"), page(200, &jobs[200..], 201));
    let error = error_of(&world.run("firewalls jobs wait 7"), 1);
    assert_has(&error, &["8 (fw-8) with the result FAIL"]);
    world.done();
}

/// With `--quiet`, the error is all that the user sees.
#[test]
fn a_known_failure_is_named_if_the_list_cannot_be_read_again() {
    for status in [403, 500] {
        // After a 403, the SDK signs in and asks once more.
        let asks = 1 + usize::from(status == 403);
        let world = done(World::new(asks));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        let jobs = [job("8", "7", "FIN", "FAIL"), job("9", "7", "ACT", "PEND")];
        expect_list(&world, &jobs);
        world.expect_status(listed("0").times(asks), status, json!({}));
        let run = world.run("firewalls jobs wait 7 --quiet --wait-timeout 1");
        let error = error_of(&run, 1);
        assert_has(
            &error,
            &[
                "below it could not be checked",
                &format!("HTTP {status}"),
                "failed already: 8 (fw-8) with the result FAIL",
                GO_ON,
            ],
        );
        assert!(!error.contains("does not mean that it failed"), "{error}");
        world.done();
    }
}

#[test]
fn a_failed_read_does_not_end_the_waiting() {
    let world = done(World::new(1));
    expect_job(&world, "ACT", "PEND");
    world.expect_status(one("7"), 500, json!({}));
    expect_job(&world, "FIN", "OK");
    world.expect_status(listed("0"), 500, json!({}));
    expect_list(&world, &[job("8", "7", "FIN", "OK")]);
    let run = world.run("firewalls jobs wait 7 --output json");
    assert_eq!(data(&run)["id"], "7");
    let told = run.stderr_text();
    assert_eq!(told.matches("HTTP 500").count(), 2, "{told}");
    assert!(told.contains("job 7 and the 1 job below it"), "{told}");
    world.done();
}

/// HTTP 403 will not pass by itself, and 500 may.
#[test]
fn a_list_that_cannot_be_read_says_that_only_the_job_itself_is_known() {
    for status in [403, 500] {
        // After a 403, the SDK signs in and asks once more.
        let asks = 1 + usize::from(status == 403);
        let world = done(World::new(asks));
        expect_job(&world, "FIN", "OK");
        expect_job(&world, "FIN", "OK");
        world.expect_status(listed("0").times(asks), status, json!({}));
        let error = error_of(&world.run("firewalls jobs wait 7 --wait-timeout 0"), 1);
        assert_has(
            &error,
            &[
                "job 7 has ended with OK",
                "below it could not be checked",
                &format!("HTTP {status}"),
                "`scm firewalls jobs list --parent-id 7 --tenant lab`",
                GO_ON,
            ],
        );
        world.done();
    }
}

#[test]
fn an_error_that_stays_ends_the_waiting_and_names_the_way_on() {
    let world = done(World::new(2));
    expect_job(&world, "ACT", "PEND");
    let answer = json!({"_errors": [{"code": "E007", "message": "Invalid Command"}]});
    world.expect_status(one("7").times(2), 403, answer);
    let error = error_of(&world.run("firewalls jobs wait 7"), 1);
    let reason = "(HTTP 403): Invalid Command; its code is E007";
    assert_has(&error, &[reason, "does not mean that it failed", GO_ON]);
    world.done();
}

/// Nothing is known of the job yet, not even that there is one, so the error claims nothing.
#[test]
fn a_first_read_that_fails_says_nothing_about_the_job() {
    let world = done(World::new(1));
    world.expect_status(one("7"), 500, json!({}));
    let error = error_of(&world.run("firewalls jobs wait 7"), 1);
    assert!(error.contains("HTTP 500"), "{error}");
    assert!(!error.contains("job"), "{error}");
    world.done();
}

/// The help promises the way on only once the job was found.
#[test]
fn a_signal_during_the_first_read_says_nothing_about_the_job() {
    let world = done(World::new(1));
    let first = one("7").bearer(&world.tenant.access_token);
    world.fixture.expect(first, Reply::stall());
    let running = start(&world, "firewalls jobs wait 7");
    done(world.fixture.wait_for_requests(2, PATIENCE));
    done(running.signal(Signal::Interrupt));
    let error = error_of(&done(running.finish()), 130);
    assert!(error.contains("interrupted"), "{error}");
    assert!(!error.contains("job"), "{error}");
    world.done();

    let help = done(World::new(0)).run("firewalls jobs wait --help");
    assert_has(&help.stdout_text(), &["Once `scm` has found the job"]);
}

#[test]
fn a_signal_ends_the_waiting_and_not_the_job() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        // During a request, also for the list, and in the pause between two.
        for (is_below, stalls) in [(false, true), (true, true), (false, false)] {
            let world = done(World::new(1));
            let result = if is_below { "FIN" } else { "ACT" };
            expect_job(&world, result, "OK");
            if is_below || !stalls {
                expect_job(&world, result, "OK");
            }
            let mut running = start(&world, "firewalls jobs wait 7");
            if stalls {
                let next = if is_below { listed("0") } else { one("7") };
                let next = next.bearer(&world.tenant.access_token);
                world.fixture.expect(next, Reply::stall());
                let requests = if is_below { 4 } else { 3 };
                done(world.fixture.wait_for_requests(requests, PATIENCE));
            } else {
                done(running.wait_for_stderr("the status ACT"));
            }
            done(running.signal(signal));
            let error = error_of(&done(running.finish()), code);
            assert_has(
                &error,
                &[
                    "interrupted",
                    "goes on in the service",
                    "do not push",
                    GO_ON,
                ],
            );
            world.done();
        }
    }
}

#[test]
fn a_quiet_run_still_names_the_job_if_it_does_not_end() {
    let world = done(World::new(1));
    expect_job(&world, "ACT", "PEND");
    expect_job(&world, "ACT", "PEND");
    let stderr = failure(
        &world.run("firewalls jobs wait 7 --quiet --wait-timeout 0"),
        1,
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains(GO_ON), "{stderr}");
    world.done();
}

/// A job has its text, and the trace has none of it.
#[test]
fn no_text_of_a_job_is_in_a_trace() {
    let world = done(World::new(1));
    expect_job(&world, "FIN", "FAIL");
    expect_job(&world, "FIN", "FAIL");
    let stderr = failure(&world.run("firewalls jobs wait 7 --debug"), 1);
    assert!(!stderr.contains("s3cret"), "{stderr}");
    let folder = world.sandbox.home().join(".local/state/scm-cli/traces");
    let traces: Vec<_> = std::fs::read_dir(folder).unwrap().collect();
    assert_eq!(traces.len(), 1);
    for trace in traces {
        let text = std::fs::read_to_string(trace.unwrap().path()).unwrap();
        assert!(!text.contains("s3cret"), "{text}");
    }
    world.done();
}
