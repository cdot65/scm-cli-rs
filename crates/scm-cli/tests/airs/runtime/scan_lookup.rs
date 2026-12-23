//! `scm airs runtime scan-results lookup` and `scan-reports lookup`: what the scanner has for some IDs. A part
//! must never be shown as the whole, and nothing that is unclear may look allowed. As for `scan`, every run
//! has a debug trace, and nothing may show what was scanned or a credential.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal};
use serde_json::{Value, json};

use super::super::{SCM, data, done, failure};
use super::scan::{BOTH, Hosts, KEY, ONLY_KEY, ONLY_TOKEN, TOKEN, twice};

const RESULTS: &str = "/v1/scan/results";
const REPORTS: &str = "/v1/scan/reports";
const FORMATS: [&str; 3] = ["json", "pretty", "table"];

fn scan_id(number: usize) -> String {
    format!("7d2e4c1a-90b3-4f6e-8a55-c0de0000000{number}")
}

fn report_id(number: usize) -> String {
    format!("R{}", scan_id(number))
}

fn scan_ids(numbers: &[usize]) -> Vec<String> {
    numbers.iter().copied().map(scan_id).collect()
}

fn report_ids(numbers: &[usize]) -> Vec<String> {
    numbers.iter().copied().map(report_id).collect()
}

/// A finished scan.
fn result(id: &str, request: u64, action: &str) -> Value {
    json!({
        "scan_id": id, "req_id": request, "status": "complete", "source": "AI-Runtime-API",
        "result": {
            "scan_id": id, "report_id": format!("R{id}"), "category": "benign", "action": action,
            "timeout": false, "error": false, "errors": [], "profile_name": "strict",
        },
    })
}

/// The same as `scm` shows it.
fn judged(mut row: Value, verdict: &str) -> Value {
    row["verdict"] = verdict.into();
    row
}

fn report(id: &str, request: u64) -> Value {
    json!({
        "report_id": id, "scan_id": scan_id(1), "req_id": request, "transaction_id": "T-5",
        "detection_results": [
            {"data_type": "prompt", "detection_service": "dlp", "verdict": "malicious", "action": "block"},
            {"data_type": "response", "detection_service": "uf", "verdict": "benign", "action": "allow"},
        ],
    })
}

fn asked(path: &str, ids: &[String]) -> Expect {
    let name = if path == RESULTS {
        "scan_ids"
    } else {
        "report_ids"
    };
    Expect::get(path)
        .query(name, ids.join(","))
        .bearer(TOKEN)
        .header("x-pan-token", KEY)
}

/// The command with a trace and a flag for each ID.
fn look_up<'a>(hosts: &'a Hosts, path: &str, ids: &[String], format: &str) -> Runner<'a> {
    let (resource, flag) = if path == RESULTS {
        ("scan-results", "--scan-id")
    } else {
        ("scan-reports", "--report-id")
    };
    Runner::new(&hosts.sandbox, SCM)
        .args(["airs", "runtime", resource, "lookup", "--debug"])
        .args(["--output", format])
        .args(ids.iter().flat_map(|id| [flag, id]))
}

/// One request, answered with `reply`.
#[track_caller]
fn once(path: &str, ids: &[String], format: &str, reply: Reply) -> Run {
    let hosts = done(Hosts::new(BOTH));
    hosts.scanner.expect(asked(path, ids), reply);
    let run = hosts.run(look_up(&hosts, path, ids, format));
    hosts.done();
    run
}

/// Five in the first request and one in the second. The rows are shown in the order of the flags, whatever the
/// order of the service.
#[test]
fn six_ids_take_two_requests() {
    let ids = scan_ids(&[6, 5, 4, 3, 2, 1]);
    let rows: Vec<_> = ids.iter().map(|id| result(id, 0, "allow")).collect();
    let hosts = Hosts::new(BOTH).unwrap();
    let first: Vec<_> = rows[..5].iter().rev().cloned().collect();
    hosts
        .scanner
        .expect(asked(RESULTS, &ids[..5]), Reply::json(200, first.into()));
    hosts.scanner.expect(
        asked(RESULTS, &ids[5..]),
        Reply::json(200, json!([rows[5]])),
    );
    let run = hosts.run(look_up(&hosts, RESULTS, &ids, "json"));
    let shown: Vec<_> = rows.into_iter().map(|row| judged(row, "allow")).collect();
    assert_eq!(data(&run), Value::from(shown));
    hosts.done();

    let ids = report_ids(&[6, 5, 4, 3, 2, 1]);
    let rows: Vec<_> = ids.iter().map(|id| report(id, 0)).collect();
    let hosts = Hosts::new(BOTH).unwrap();
    let first: Vec<_> = rows[..5].iter().rev().cloned().collect();
    hosts
        .scanner
        .expect(asked(REPORTS, &ids[..5]), Reply::json(200, first.into()));
    hosts.scanner.expect(
        asked(REPORTS, &ids[5..]),
        Reply::json(200, json!([rows[5]])),
    );
    let run = hosts.run(look_up(&hosts, REPORTS, &ids, "json"));
    assert_eq!(data(&run), Value::from(rows));
    hosts.done();
}

/// A UUID can be written in two ways. A report ID is any text, so only the same text is the same ID.
#[test]
fn an_id_that_is_given_twice_is_asked_for_once() {
    let id = scan_id(1).replace("c0de", "C0DE");
    for typed in [
        [scan_id(1), scan_id(1)],
        [scan_id(1), id.clone()],
        [id.clone(), scan_id(1)],
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        let row = result(&scan_id(1), 0, "allow");
        hosts
            .scanner
            .expect(asked(RESULTS, &typed[..1]), Reply::json(200, json!([row])));
        let run = hosts.run(look_up(&hosts, RESULTS, &typed, "json"));
        assert_eq!(data(&run), json!([judged(row, "allow")]));
        hosts.done();
    }

    let hosts = Hosts::new(BOTH).unwrap();
    let row = report(&report_id(1), 0);
    hosts.scanner.expect(
        asked(REPORTS, &report_ids(&[1])),
        Reply::json(200, json!([row])),
    );
    let run = hosts.run(look_up(&hosts, REPORTS, &report_ids(&[1, 1]), "json"));
    assert_eq!(data(&run), json!([row]));
    hosts.done();
}

/// Those of one ID stay in the order of the service, and none is dropped, also not one that looks the same.
#[test]
fn an_id_can_have_several_rows() {
    let ids = scan_ids(&[1, 2]);
    let (a, b) = (&ids[0], &ids[1]);
    let rows = [
        result(b, 3, "allow"),
        result(a, 9, "block"),
        result(b, 1, "block"),
        result(a, 2, "allow"),
        result(a, 2, "allow"),
    ];
    let order = [
        (1, "block"),
        (3, "allow"),
        (4, "allow"),
        (0, "allow"),
        (2, "block"),
    ];
    let shown: Vec<_> = order
        .iter()
        .map(|(index, verdict)| judged(rows[*index].clone(), verdict))
        .collect();
    let answer = Value::from(rows.to_vec());
    let run = once(RESULTS, &ids, "json", Reply::json(200, answer.clone()));
    assert_eq!(data(&run), Value::from(shown));

    let run = once(RESULTS, &ids, "table", Reply::json(200, answer));
    assert_eq!(run.code(), Some(0));
    let table = run.stdout_text().into_owned();
    let cells: Vec<Vec<&str>> = table
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(cells.len(), 6, "{table}");
    assert_eq!(cells[1][..5], [a, "9", "complete", "block", "-"], "{table}");
    assert_eq!(cells[4][..5], [b, "3", "complete", "allow", "-"], "{table}");

    let rows = json!([report(&report_id(1), 1), report(&report_id(1), 0)]);
    let run = once(
        REPORTS,
        &report_ids(&[1]),
        "json",
        Reply::json(200, rows.clone()),
    );
    assert_eq!(data(&run), rows);
}

/// Also one that does not say what it is about, and one that says two things.
#[test]
fn a_row_that_nobody_asked_for_is_an_error() {
    let ids = scan_ids(&[1]);
    let good = result(&ids[0], 0, "allow");
    let with = |pointer: &str, value: Value| {
        let mut row = good.clone();
        *row.pointer_mut(pointer).unwrap() = value;
        row
    };
    let without_ids = json!({"status": "complete", "req_id": 0});
    let mut empty_and_alone = with("/result/scan_id", "".into());
    empty_and_alone.as_object_mut().unwrap().remove("scan_id");
    for other in [
        result(&scan_id(2), 0, "allow"),
        with("/scan_id", scan_id(2).into()),
        with("/result/scan_id", scan_id(2).into()),
        with("/result/scan_id", "lichen".into()),
        without_ids,
        empty_and_alone,
    ] {
        for rows in [json!([good, other]), json!([other, good]), json!([other])] {
            let run = once(RESULTS, &ids, "json", Reply::json(200, rows));
            let stderr = failure(&run, 1);
            assert!(stderr.contains("nobody asked for"), "{stderr}");
            assert!(!stderr.contains(&scan_id(2)), "{stderr}");
        }
    }

    let ids = report_ids(&[1]);
    let mut nameless = report(&ids[0], 0);
    nameless.as_object_mut().unwrap().remove("report_id");
    for other in [report(&report_id(2), 0), report("lichen", 0), nameless] {
        let rows = json!([report(&ids[0], 0), other]);
        let run = once(REPORTS, &ids, "json", Reply::json(200, rows));
        assert!(failure(&run, 1).contains("nobody asked for"));
    }
}

/// The row still says which scan it is about.
#[test]
fn an_empty_scan_id_inside_a_result_says_nothing() {
    let ids = scan_ids(&[1]);
    let mut row = result(&ids[0], 0, "allow");
    row["result"]["scan_id"] = "".into();
    let run = once(RESULTS, &ids, "json", Reply::json(200, json!([row])));
    assert_eq!(data(&run), json!([judged(row, "allow")]));
}

/// The SDK reads an answer as a whole or not at all, and one with a field twice could mean either.
#[test]
fn a_result_that_is_no_verdict_hides_the_others() {
    let ids = scan_ids(&[1, 2]);
    let with = |field: &str, value: Value| {
        let mut row = result(&ids[1], 0, "allow");
        row["result"][field] = value;
        row
    };
    let mut without_action = result(&ids[1], 0, "allow");
    let fields = without_action["result"].as_object_mut().unwrap();
    fields.remove("action");
    let good = result(&ids[0], 0, "allow");
    let answer = |row| Reply::json(200, json!([good, row]));
    for reply in [
        answer(without_action),
        answer(with("timeout", Value::Null)),
        answer(with("errors", Value::Null)),
        twice(
            &json!([result(&ids[1], 0, "allow"), good]),
            "action",
            "\"block\"",
        ),
        twice(
            &json!([result(&ids[1], 0, "allow"), good]),
            "status",
            "\"pending\"",
        ),
    ] {
        for format in FORMATS {
            let stderr = failure(&once(RESULTS, &ids, format, reply.clone()), 1);
            assert!(stderr.contains("does not understand"), "{stderr}");
            assert!(stderr.contains("nothing is shown"), "{stderr}");
        }
    }

    let ids = report_ids(&[1]);
    let reply = twice(&json!([report(&ids[0], 0)]), "action", "\"allow\"");
    let stderr = failure(&once(REPORTS, &ids, "json", reply), 1);
    assert!(stderr.contains("nothing is shown"), "{stderr}");
}

/// The published API has an example of finished results without any of the three flags.
#[test]
fn a_result_names_the_flags_that_it_lacks() {
    let ids = scan_ids(&[1]);
    for missing in [
        &["timeout"][..],
        &["error"],
        &["errors"],
        &["timeout", "error", "errors"],
    ] {
        for action in ["allow", "block"] {
            let mut row = result(&ids[0], 0, action);
            for flag in missing {
                row["result"].as_object_mut().unwrap().remove(*flag);
            }
            let run = once(RESULTS, &ids, "json", Reply::json(200, json!([row])));
            let shown = data(&run);
            assert_eq!(shown[0]["verdict"], "unclear");
            let why = missing
                .iter()
                .map(|flag| format!("the scanner did not send `{flag}`"));
            let why = why.collect::<Vec<_>>().join(", ");
            assert_eq!(shown[0]["unclear_because"], why);
        }
    }
}

/// An ID of the first request does not explain a row in the second.
#[test]
fn a_row_belongs_to_the_request_that_asked_for_it() {
    let ids = scan_ids(&[1, 2, 3, 4, 5, 6]);
    let rows: Vec<_> = ids.iter().map(|id| result(id, 0, "allow")).collect();
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.scanner.expect(
        asked(RESULTS, &ids[..5]),
        Reply::json(200, rows[..5].to_vec().into()),
    );
    hosts.scanner.expect(
        asked(RESULTS, &ids[5..]),
        Reply::json(200, json!([rows[5], rows[0]])),
    );
    let stderr = failure(&hosts.run(look_up(&hosts, RESULTS, &ids, "json")), 1);
    assert!(stderr.contains("nobody asked for"), "{stderr}");
    hosts.done();
}

#[test]
fn an_id_without_a_row_is_named_and_nothing_is_shown() {
    let ids = scan_ids(&[1, 2, 3]);
    for format in FORMATS {
        let rows = json!([result(&ids[1], 0, "allow")]);
        let run = once(RESULTS, &ids, format, Reply::json(200, rows));
        let stderr = failure(&run, 1);
        assert!(
            stderr.contains(&ids[0]) && stderr.contains(&ids[2]),
            "{stderr}"
        );
        assert!(!stderr.contains(&ids[1]), "{stderr}");
    }
    let stderr = failure(&once(RESULTS, &ids, "json", Reply::json(200, json!([]))), 1);
    assert!(ids.iter().all(|id| stderr.contains(id)), "{stderr}");

    // The order of the rows says nothing, and a report ID in another spelling is another ID.
    let ids = report_ids(&[1, 2]);
    let rows = json!([report(&ids[1], 0)]);
    let stderr = failure(&once(REPORTS, &ids, "json", Reply::json(200, rows)), 1);
    assert!(
        stderr.contains(&ids[0]) && !stderr.contains(&ids[1]),
        "{stderr}"
    );
}

/// It could be anything that was pasted, such as a key, so the error says which one it was instead.
#[test]
fn a_report_id_that_does_not_look_like_one_is_not_repeated() {
    let ids = [report_id(1), "orange-7".to_owned(), report_id(2)];
    let rows = json!([report(&ids[0], 0), report(&ids[2], 0)]);
    let stderr = failure(&once(REPORTS, &ids, "json", Reply::json(200, rows)), 1);
    assert!(stderr.contains("ID number 2"), "{stderr}");
}

#[test]
fn a_part_is_never_shown_as_the_whole() {
    for (path, ids) in [
        (RESULTS, scan_ids(&[1, 2, 3, 4, 5, 6])),
        (REPORTS, report_ids(&[1, 2, 3, 4, 5, 6])),
    ] {
        let row = |id: &String| {
            if path == RESULTS {
                result(id, 0, "allow")
            } else {
                report(id, 0)
            }
        };
        let rows: Vec<_> = ids[..5].iter().map(row).collect();
        for (reply, why) in [
            (
                Reply::json(500, json!({"error": {"message": "lichen"}})),
                "HTTP 500",
            ),
            (Reply::json(404, json!({"message": "lichen"})), "HTTP 404"),
            (Reply::json(200, json!({"rows": []})), "does not understand"),
            (Reply::json(200, json!(["lichen"])), "does not understand"),
            (Reply::empty(200), "does not understand"),
        ] {
            let hosts = Hosts::new(BOTH).unwrap();
            hosts.scanner.expect(
                asked(path, &ids[..5]),
                Reply::json(200, rows.clone().into()),
            );
            hosts.scanner.expect(asked(path, &ids[5..]), reply);
            let stderr = failure(&hosts.run(look_up(&hosts, path, &ids, "json")), 1);
            assert!(stderr.contains(why), "{stderr}");
            assert!(stderr.contains("request 2 of 2 failed"), "{stderr}");
            assert!(stderr.contains("nothing is shown"), "{stderr}");
            // It only reads, so nothing is in doubt.
            assert!(!stderr.contains("nobody knows"), "{stderr}");
            hosts.done();
        }
    }
}

/// A look-up changes nothing, so it is tried again as every other read is.
#[test]
fn a_busy_scanner_is_asked_again() {
    let ids = scan_ids(&[1]);
    for status in [429, 503] {
        let hosts = Hosts::new(BOTH).unwrap();
        let busy = Reply::json(status, json!({})).header("retry-after", "0");
        hosts.scanner.expect(asked(RESULTS, &ids), busy);
        let rows = json!([result(&ids[0], 0, "allow")]);
        hosts
            .scanner
            .expect(asked(RESULTS, &ids), Reply::json(200, rows));
        data(&hosts.run(look_up(&hosts, RESULTS, &ids, "json")));
        hosts.done();
    }
}

#[test]
fn an_interrupted_look_up_shows_nothing() {
    let ids = scan_ids(&[1]);
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.scanner.expect(asked(RESULTS, &ids), Reply::stall());
    let running = look_up(&hosts, RESULTS, &ids, "json").start().unwrap();
    hosts
        .scanner
        .wait_for_requests(1, Duration::from_secs(20))
        .unwrap();
    running.signal(Signal::Interrupt).unwrap();
    failure(&done(running.finish()), 130);
    hosts.done();
}

/// Next to one that is clear, in every format. The words `allow` and `benign` are in the first row only.
#[test]
fn a_verdict_that_is_unclear_never_looks_allowed() {
    let ids = scan_ids(&[1, 2]);
    let with = |pointer: &str, value: Value| {
        let mut row = result(&ids[1], 4, "allow");
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        row.pointer_mut(parent).unwrap()[key] = value;
        row
    };
    let without = |key: &str| {
        let mut row = result(&ids[1], 4, "allow");
        row.as_object_mut().unwrap().remove(key);
        row
    };
    let without_flag = |flag: &str| {
        let mut row = result(&ids[1], 4, "allow");
        row["result"].as_object_mut().unwrap().remove(flag);
        row
    };
    let failed = json!([{"content_type": "prompt", "feature": "dlp", "status": "timeout"}]);
    let mut cases = vec![
        (with("/result/error", true.into()), "had an error"),
        (with("/result/timeout", true.into()), "timed out"),
        (with("/result/errors", failed), "did not finish"),
        (with("/result/category", "error".into()), "had an error"),
        (with("/result/category", "Timeout".into()), "timed out"),
        (with("/status", "pending".into()), "not complete"),
        (with("/status", "failed".into()), "not complete"),
        (with("/status", "".into()), "not complete"),
        (without("status"), "not complete"),
        // Nobody knows such a field of the row, but it must not say it either.
        (
            json!({"scan_id": ids[1], "status": "pending", "action": "allow", "category": "benign"}),
            "not complete",
        ),
        (without("result"), "no result"),
        (with("/result", Value::Null), "no result"),
        (with("/result", json!({})), "no result"),
        (
            json!({"scan_id": ids[1], "status": "pending", "result": null}),
            "not complete",
        ),
        (
            json!({"scan_id": ids[1], "status": "pending", "result": {}}),
            "not complete",
        ),
        (without_flag("timeout"), "did not send `timeout`"),
        (without_flag("error"), "did not send `error`"),
        (without_flag("errors"), "did not send `errors`"),
        (json!({"scan_id": ids[1], "status": "pending"}), "no result"),
    ];
    for action in ["", "Allow", "ALLOW", "allow ", "allowed", "alert"] {
        cases.push((
            with("/result/action", action.into()),
            "an action that scm does not know",
        ));
    }
    for (row, why) in cases {
        for format in FORMATS {
            let rows = json!([row, result(&ids[0], 0, "allow")]);
            let run = once(RESULTS, &ids, format, Reply::json(200, rows));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
            assert!(
                run.stderr_text()
                    .contains("1 of 2 results has no clear verdict"),
                "{}",
                run.stderr_text()
            );
            let shown = run.stdout_text().into_owned();
            let second = match format {
                "json" => data(&run)[1].to_string(),
                "pretty" => shown.split_once("\n\n").unwrap().1.to_owned(),
                _ => shown.lines().nth(2).unwrap().to_owned(),
            };
            assert!(second.contains(&ids[1]), "{second}");
            let lower = second.to_lowercase();
            for word in ["allow", "benign", "alert"] {
                assert!(!lower.contains(word), "{second}");
            }
            assert!(
                second.contains("unclear") && second.contains(why),
                "{second}"
            );
        }
    }
}

/// It says that something was found, but not that everything was looked at.
#[test]
fn a_block_with_a_problem_is_unclear_and_still_says_block() {
    let ids = scan_ids(&[1]);
    let mut row = result(&ids[0], 0, "block");
    row["result"]["category"] = "malicious".into();
    row["result"]["timeout"] = true.into();
    let shown = data(&once(RESULTS, &ids, "json", Reply::json(200, json!([row]))));
    assert_eq!(shown[0]["verdict"], "unclear");
    assert_eq!(shown[0]["result"]["action"], "block");
    assert_eq!(shown[0]["result"]["category"], "malicious");
}

#[test]
fn a_status_can_be_written_in_two_ways() {
    let ids = scan_ids(&[1]);
    for status in ["complete", "Completed", "COMPLETE"] {
        let mut row = result(&ids[0], 0, "allow");
        row["status"] = status.into();
        let run = once(RESULTS, &ids, "json", Reply::json(200, json!([row])));
        assert_eq!(data(&run), json!([judged(row, "allow")]));
        assert!(!run.stderr_text().contains("verdict"));
    }
}

#[test]
fn what_was_scanned_is_hidden_in_a_result() {
    let ids = scan_ids(&[1]);
    let mut row = result(&ids[0], 0, "allow");
    let private = json!({
        "prompt": "Which lichen is this?",
        "prompt_masked_data": {"data": "Which XXXXX is this?", "pattern_detections": []},
        "response_masked_data": {"data": "The orange one."},
        "tool_detected": {"input_detected": {"detection_entries": [
            {"tool_invoked": "atlas", "masked_data": {"data": "lichen near XXXXX"}},
        ]}},
        "metadata": {"app_user": "orange@example.com", "user_ip": "orange", "ai_model": "m-1"},
        "tool_event": {"input": "lichen", "output": "orange"},
        "user_id": "orange-3",
        "api_key": "made-up-lichen-key",
    });
    for (key, value) in private.as_object().unwrap() {
        row["result"][key] = value.clone();
    }
    for format in FORMATS {
        // `once` looks for each of these words in everything that is written.
        let run = once(
            RESULTS,
            &ids,
            format,
            Reply::json(200, json!([row.clone()])),
        );
        assert_eq!(run.code(), Some(0));
        assert!(
            run.stderr_text().contains("may be private"),
            "{}",
            run.stderr_text()
        );
        if format == "json" {
            let mut shown = judged(row.clone(), "allow");
            for pointer in [
                "/prompt",
                "/prompt_masked_data/data",
                "/response_masked_data/data",
                "/tool_detected/input_detected/detection_entries/0/masked_data/data",
                "/metadata/app_user",
                "/metadata/user_ip",
                "/tool_event/input",
                "/tool_event/output",
                "/user_id",
            ] {
                *shown["result"].pointer_mut(pointer).unwrap() = "[hidden]".into();
            }
            shown["result"]["api_key"] = "[redacted]".into();
            assert_eq!(data(&run), json!([shown]));
        }
    }
}

/// A report has pieces of the text: snippets, code, addresses of web pages and an explanation about it. The rest
/// of the details is as the scanner sent it, also an action.
#[test]
fn what_was_scanned_is_hidden_in_a_report() {
    let ids = report_ids(&[1]);
    let mut row = report(&ids[0], 0);
    row["detection_results"][0]["result_detail"] = json!({
        "dlp_snippets": {"meta": {"data_pattern": "Colour", "occurrence": 2}, "snippets": ["lichen"]},
        "dbs_snippets": ["orange"],
        "tc_snippets": ["lichen"],
        "pi_snippets": ["orange"],
        "urlf_report": [{"url": "http://lichen.example/orange", "action": "alert", "categories": ["plants"]}],
        "mc_report": {
            "all_code_blocks": ["let orange = 1;"],
            "command_injection_report": [{"code_block": "echo lichen", "verdict": "benign"}],
        },
        "cg_report": {"explanation": "It says orange, not XXXXX.", "category": "contradiction"},
    });
    for format in FORMATS {
        let run = once(
            REPORTS,
            &ids,
            format,
            Reply::json(200, json!([row.clone()])),
        );
        assert_eq!(run.code(), Some(0));
        assert!(
            run.stderr_text().contains("may be private"),
            "{}",
            run.stderr_text()
        );
        if format == "json" {
            let mut shown = row.clone();
            for pointer in [
                "/dlp_snippets/snippets",
                "/dbs_snippets",
                "/tc_snippets",
                "/pi_snippets",
                "/urlf_report/0/url",
                "/mc_report/all_code_blocks",
                "/mc_report/command_injection_report/0/code_block",
                "/cg_report/explanation",
            ] {
                let detail = &mut shown["detection_results"][0]["result_detail"];
                *detail.pointer_mut(pointer).unwrap() = "[hidden]".into();
            }
            assert_eq!(data(&run), json!([shown]));
        }
    }
}

/// A report has no verdict of its own, and one without detections still has a row.
#[test]
fn a_report_has_a_row_for_each_detection() {
    let ids = report_ids(&[1, 2, 3]);
    let mut odd = report(&ids[0], 0);
    odd["detection_results"][1]["action"] = "allowed".into();
    let mut empty = report(&ids[1], 0);
    empty["detection_results"] = json!([]);
    let mut without = report(&ids[2], 0);
    without.as_object_mut().unwrap().remove("detection_results");
    let rows = json!([odd, empty, without]);
    let run = once(REPORTS, &ids, "table", Reply::json(200, rows.clone()));
    assert_eq!(run.code(), Some(0));
    let table = run.stdout_text().into_owned();
    let lines: Vec<_> = table.lines().collect();
    assert_eq!(lines.len(), 5, "{table}");
    assert!(
        lines[1].contains("dlp") && lines[1].ends_with("block"),
        "{table}"
    );
    assert!(
        lines[2].contains("uf") && lines[2].ends_with("[unclear]"),
        "{table}"
    );
    for (line, id) in [(lines[3], &ids[1]), (lines[4], &ids[2])] {
        assert!(
            line.starts_with(id.as_str()) && line.ends_with('-'),
            "{table}"
        );
    }
    let shown = data(&once(REPORTS, &ids, "json", Reply::json(200, rows)));
    assert_eq!(shown[0]["detection_results"][1]["action"], "[unclear]");
    assert_eq!(shown[1]["detection_results"], json!([]));
}

/// The other host gets no request, not even for an access token.
#[test]
fn a_look_up_sends_only_the_credentials_of_the_scanner() {
    let ids = scan_ids(&[1]);
    for (credentials, own) in [
        (BOTH, &["authorization", "x-pan-token"][..]),
        (ONLY_KEY, &["x-pan-token"]),
        (ONLY_TOKEN, &["authorization"]),
    ] {
        let hosts = Hosts::new(credentials).unwrap();
        let mut expect = Expect::get(RESULTS).query("scan_ids", &ids[0]);
        if own.contains(&"x-pan-token") {
            expect = expect.header("x-pan-token", KEY);
        }
        if own.contains(&"authorization") {
            expect = expect.bearer(TOKEN);
        }
        let rows = json!([result(&ids[0], 0, "allow")]);
        hosts.scanner.expect(expect, Reply::json(200, rows));
        data(&hosts.run(look_up(&hosts, RESULTS, &ids, "json")));
        let mut names = hosts.scanner.requests()[0].header_names().to_vec();
        let usual = [
            "accept",
            "accept-encoding",
            "host",
            "service-name",
            "user-agent",
        ];
        names.retain(|name| !usual.contains(&name.as_str()));
        names.sort();
        assert_eq!(names, own);
        hosts.done();
    }

    let hosts = Hosts::new(BOTH).unwrap();
    let there = format!("{}{RESULTS}", hosts.others.url());
    hosts.scanner.expect(
        asked(RESULTS, &ids),
        Reply::empty(307).header("location", there),
    );
    let stderr = failure(&hosts.run(look_up(&hosts, RESULTS, &ids, "json")), 1);
    assert!(stderr.contains("redirect"), "{stderr}");
    hosts.done();
}

#[test]
fn a_refused_or_missing_credential_says_what_to_do() {
    let (scans, reports) = (scan_ids(&[1]), report_ids(&[1]));
    for (path, ids) in [(RESULTS, &scans), (REPORTS, &reports)] {
        for status in [401, 403] {
            let run = once(
                path,
                ids,
                "json",
                Reply::json(status, json!({"message": "lichen"})),
            );
            let stderr = failure(&run, 1);
            assert!(
                stderr.contains("did not accept the scanner API key or token"),
                "{stderr}"
            );
            assert!(stderr.contains("`scm tenant update`"), "{stderr}");
        }
        let hosts = Hosts::new("").unwrap();
        let stderr = failure(&hosts.run(look_up(&hosts, path, ids, "json")), 1);
        assert!(stderr.contains("`--scanner-api-key-prompt`"), "{stderr}");
        hosts.done();
    }
}

#[test]
fn an_id_that_was_typed_wrongly_is_refused_before_any_request() {
    let hosts = Hosts::new(BOTH).unwrap();
    let two = scan_ids(&[1, 2]).join(",");
    let two_reports = report_ids(&[1, 2]).join(",");
    let long = "lichen".repeat(200);
    for (path, id, why) in [
        (RESULTS, "", "`--scan-id` needs a value"),
        (RESULTS, "lichen", "`--scan-id` takes the ID of one scan"),
        (RESULTS, &*two, "`--scan-id` takes the ID of one scan"),
        (REPORTS, " ", "`--report-id` needs a value"),
        (
            REPORTS,
            &*two_reports,
            "`--report-id` takes the ID of one report",
        ),
        (
            REPORTS,
            "lichen\n",
            "`--report-id` takes the ID of one report",
        ),
        (REPORTS, &*long, "`--report-id` takes the ID of one report"),
    ] {
        // One that is fine does not help.
        let good = if path == RESULTS {
            scan_id(3)
        } else {
            report_id(3)
        };
        let run = hosts.run(look_up(&hosts, path, &[good, id.to_owned()], "json"));
        let stderr = failure(&run, 2);
        assert!(stderr.contains(why), "{stderr}");
        assert!(!stderr.contains(&scan_id(2)), "{stderr}");
    }
    for path in [RESULTS, REPORTS] {
        let stderr = failure(&hosts.run(look_up(&hosts, path, &[], "json")), 2);
        assert!(stderr.contains("is required"), "{stderr}");
    }
    hosts.done();
}
