//! `scm airs runtime scan-results search`: scans that the dashboard lists in sessions, with what the scanner has
//! for each. It joins two services, so each must get only its own credentials, and a failure of either shows
//! nothing. As for `scan`, every run has a debug trace, and nothing may show what was scanned or a credential.

use std::time::Duration;

use scm_cli_test_harness::{Expect, Reply, Run, Runner, Signal};
use serde_json::{Value, json};

use super::super::{SCM, data, done, failure};
use super::scan::{BOTH, Hosts, KEY, ONLY_KEY, TOKEN, twice};

const SESSIONS: &str = "/aisec/v1/mgmt/dashboard/v2/sessions";
const FORMATS: [&str; 3] = ["json", "pretty", "table"];

fn scan_id(number: usize) -> String {
    format!("5b1f7e20-3c4d-4a6b-9e8f-feed000000{number:02}")
}

/// Session `s-1` belongs to the application with the ID `a-1`, and so on.
fn session(number: usize, application: &str) -> Value {
    json!({
        "session_id": format!("s-{number}"), "application_id": format!("a-{number}"),
        "application_name": application, "last_session_activity": "2026-12-05T06:07:08Z",
        "violation_status": "violating", "violation_breakdown": {"total": 1},
        "detection_type_violation_breakdown": [],
    })
}

/// A scan as the dashboard lists it in a session.
fn entry(session: &Value, scan: usize, sub_request: usize) -> Value {
    json!({
        "application_id": session["application_id"], "application_name": session["application_name"],
        "session_id": session["session_id"], "scan_id": scan_id(scan), "scan_sub_req_id": sub_request,
        "status": "completed", "start_time": format!("2026-12-05T06:07:{scan:02}Z"),
        "detection_type_violation_breakdown": [], "violation_breakdown": {"total": 0},
        "user_id": "orange-3", "prompt": "Which lichen?",
    })
}

fn entries(session: &Value, scans: &[usize]) -> Vec<Value> {
    scans.iter().map(|scan| entry(session, *scan, 0)).collect()
}

/// What the scanner has for a scan.
fn result(scan: usize, action: &str) -> Value {
    let id = scan_id(scan);
    json!({
        "scan_id": id, "req_id": 0, "status": "complete",
        "result": {
            "scan_id": id, "report_id": format!("R{id}"), "category": "benign", "action": action,
            "timeout": false, "error": false, "errors": [], "profile_name": "strict",
        },
    })
}

/// A result as `scm` shows it.
fn shown(mut row: Value, verdict: &str, session: &Value, scan: usize) -> Value {
    row["verdict"] = verdict.into();
    row["dashboard"] = json!({
        "application_id": session["application_id"], "application_name": session["application_name"],
        "session_id": session["session_id"], "start_time": format!("2026-12-05T06:07:{scan:02}Z"),
    });
    row
}

/// A page of a list of the dashboard, which starts at `offset`. `scm` asks for 100 items, however few it needs.
#[derive(Clone, Copy)]
struct Page {
    days: &'static str,
    offset: usize,
}

const FIRST: Page = Page {
    days: "1",
    offset: 0,
};

trait Dashboard {
    fn ask(&self, path: &str, page: Page) -> Expect;
    fn lists(&self, page: Page, sessions: &[Value], total: usize);
    fn asked_about(&self, page: Page, session: &Value) -> Expect;
    fn has(&self, page: Page, session: &Value, entries: &[Value], total: usize);
    fn scanner_has(&self, scans: &[usize], rows: &[Value]);
}

impl Dashboard for Hosts {
    fn ask(&self, path: &str, page: Page) -> Expect {
        let unit = if page.days == "1" { "day" } else { "days" };
        Expect::get(format!("{SESSIONS}/{path}"))
            .query("time_interval", page.days)
            .query("time_unit", unit)
            .query("offset", page.offset.to_string())
            .query("limit", "100")
            .header("x-tsg-id", &self.tenant.tsg_id)
            .bearer(&self.tenant.access_token)
    }

    fn lists(&self, page: Page, sessions: &[Value], total: usize) {
        let answer = json!({"items": sessions, "pagination": {"total_items": total}});
        self.others
            .expect(self.ask("sessionsoverview", page), Reply::json(200, answer));
    }

    fn asked_about(&self, page: Page, session: &Value) -> Expect {
        let text = |key: &str| session[key].as_str().unwrap_or_default().to_owned();
        self.ask("session", page)
            .query("session_id", text("session_id"))
            .query("app_id", text("application_id"))
            .query("app_name", text("application_name"))
    }

    fn has(&self, page: Page, session: &Value, entries: &[Value], total: usize) {
        let answer = json!({
            "id": session["session_id"],
            "application": {"id": session["application_id"], "name": session["application_name"]},
            "session_actions": entries, "pagination": {"total_items": total},
        });
        self.others
            .expect(self.asked_about(page, session), Reply::json(200, answer));
    }

    fn scanner_has(&self, scans: &[usize], rows: &[Value]) {
        self.scanner
            .expect(results_of(scans), Reply::json(200, rows.to_vec().into()));
    }
}

fn results_of(scans: &[usize]) -> Expect {
    let ids: Vec<_> = scans.iter().copied().map(scan_id).collect();
    Expect::get("/v1/scan/results")
        .query("scan_ids", ids.join(","))
        .bearer(TOKEN)
        .header("x-pan-token", KEY)
}

#[track_caller]
fn hosts() -> Hosts {
    let hosts = done(Hosts::new(BOTH));
    hosts.others.expect_token(&hosts.tenant);
    hosts
}

fn search<'a>(hosts: &'a Hosts, format: &str, words: &[&str]) -> Runner<'a> {
    Runner::new(&hosts.sandbox, SCM)
        .args([
            "airs",
            "runtime",
            "scan-results",
            "search",
            "--debug",
            "--output",
            format,
        ])
        .args(words)
}

/// Runs it as JSON and ends the test.
#[track_caller]
fn run(hosts: Hosts, words: &[&str]) -> Run {
    let run = hosts.run(search(&hosts, "json", words));
    hosts.done();
    run
}

/// Which scan each row is about, and its verdict.
#[track_caller]
fn verdicts(run: &Run) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let rows = data(run);
    let rows = rows.as_array().into_iter().flatten();
    rows.map(|row| (text(&row["scan_id"]), text(&row["verdict"])))
        .collect()
}

fn expected(rows: &[(usize, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(scan, verdict)| (scan_id(*scan), (*verdict).to_owned()))
        .collect()
}

/// The window is that of the sessions and of the scans in each. The scanner is asked for five at a time,
/// whatever session they are from.
#[test]
fn the_scans_of_every_session_are_joined_with_their_results() {
    for (words, days) in [(&[][..], "1"), (&["--days", "9"], "9")] {
        let hosts = hosts();
        let page = Page { days, ..FIRST };
        let sessions = [session(1, "Moss atlas"), session(2, "Fern guide")];
        hosts.lists(page, &sessions, 2);
        hosts.has(page, &sessions[0], &entries(&sessions[0], &[4, 2, 6, 1]), 4);
        hosts.has(page, &sessions[1], &entries(&sessions[1], &[5, 3]), 2);
        let mut rows = [5, 1, 6, 2, 4].map(|scan| result(scan, "allow"));
        hosts.scanner_has(&[4, 2, 6, 1, 5], &rows);
        hosts.scanner_has(&[3], &[result(3, "block")]);

        let run = run(hosts, words);
        rows.reverse();
        let mut all: Vec<_> = [4, 2, 6, 1]
            .iter()
            .map(|scan| shown(result(*scan, "allow"), "allow", &sessions[0], *scan))
            .collect();
        all.push(shown(result(5, "allow"), "allow", &sessions[1], 5));
        all.push(shown(result(3, "block"), "block", &sessions[1], 3));
        assert_eq!(data(&run), Value::from(all));
        assert!(!run.stderr_text().contains("--limit"));
    }
}

#[test]
fn people_see_where_a_scan_comes_from() {
    let hosts = hosts();
    let moss = session(1, "Moss atlas");
    hosts.lists(FIRST, std::slice::from_ref(&moss), 1);
    hosts.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    hosts.scanner_has(&[1], &[result(1, "block")]);
    let run = hosts.run(search(&hosts, "table", &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let table = run.stdout_text();
    for text in [
        "Moss atlas",
        "s-1",
        "2026-12-05T06:07:01Z",
        &scan_id(1),
        "block",
        "strict",
    ] {
        assert!(table.contains(text), "{table}");
    }
    hosts.done();
}

/// `Expect` compares the values. This looks for a header that should not be there at all.
#[test]
fn each_host_gets_only_its_own_credentials() {
    let hosts = done(Hosts::new(ONLY_KEY));
    hosts.others.expect_token(&hosts.tenant);
    let moss = session(1, "Moss atlas");
    hosts.lists(FIRST, std::slice::from_ref(&moss), 1);
    hosts.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    let ask = Expect::get("/v1/scan/results")
        .query("scan_ids", scan_id(1))
        .header("x-pan-token", KEY);
    let answer = json!([result(1, "allow")]);
    hosts.scanner.expect(ask, Reply::json(200, answer));
    data(&hosts.run(search(&hosts, "json", &[])));

    let has = |names: &[String], name: &str| names.iter().any(|own| own == name);
    let scanner = hosts.scanner.requests();
    assert_eq!(scanner.len(), 1);
    for name in ["authorization", "x-tsg-id", "cookie"] {
        assert!(!has(scanner[0].header_names(), name), "{name}");
    }
    let others = hosts.others.requests();
    assert_eq!(others.len(), 3);
    for request in &others {
        assert!(!has(request.header_names(), "x-pan-token"));
        // Never the old call, whose empty answer looks as if nothing had happened.
        assert!(!request.path().contains("scanlog"), "{}", request.path());
    }
    hosts.done();
}

/// Neither service is asked for anything.
#[test]
fn a_missing_credential_is_named_before_any_request() {
    let hosts = done(Hosts::new(""));
    let stderr = failure(&hosts.run(search(&hosts, "json", &[])), 1);
    assert!(
        stderr.contains("no API key or token for the scanner"),
        "{stderr}"
    );
    assert!(stderr.contains("`--scanner-api-key-prompt`"), "{stderr}");
    let file = "name = \"lab\"\ntsg_id = \"1234567890\"\nclient_id = \"moss\"\n\
                scanner.api_key = \"made-up-scan-key\"\n";
    done(hosts.sandbox.write_config("tenants/lab.toml", file));
    let stderr = failure(&hosts.run(search(&hosts, "json", &[])), 1);
    assert!(stderr.contains("client_secret"), "{stderr}");
    hosts.done();
}

/// A limit counts scans, and no page is read that it does not need: no second one of the sessions, no second
/// session, and no second one of a session.
#[test]
fn a_limit_ends_the_search_and_says_so() {
    let (moss, fern) = (session(1, "Moss atlas"), session(2, "Fern guide"));
    let both = [moss.clone(), fern.clone()];

    // In the middle of a session, and of the list of sessions.
    let host = hosts();
    host.lists(FIRST, &both, 9);
    host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 7);
    host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
    let cut = run(host, &["--limit", "2"]);
    assert_eq!(
        verdicts(&cut),
        expected(&[(1, "allow"), (2, "allow")]),
        "{}",
        cut.stderr_text()
    );
    let status = cut.stderr_text();
    assert!(
        status.contains("showing 2 scans, because `--limit` ended the search"),
        "{status}"
    );
    assert!(status.contains("there may be more"), "{status}");

    // Only the session has more.
    let host = hosts();
    host.lists(FIRST, &both[..1], 1);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 2);
    host.scanner_has(&[1], &[result(1, "allow")]);
    assert!(
        run(host, &["--limit", "1"])
            .stderr_text()
            .contains("there may be more")
    );

    // Only the answer of the scanner has more, because five are asked for together.
    let host = hosts();
    host.lists(FIRST, &both[..1], 1);
    host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
    host.scanner_has(&[1, 2], &[result(1, "block"), result(2, "block")]);
    let cut = run(host, &["--limit", "1", "--action", "block"]);
    assert_eq!(verdicts(&cut), expected(&[(1, "block")]));
    assert!(cut.stderr_text().contains("there may be more"));

    // At the end of a session, but not of the sessions on the page.
    let host = hosts();
    host.lists(FIRST, &both, 2);
    host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
    host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
    assert!(
        run(host, &["--limit", "2"])
            .stderr_text()
            .contains("there may be more")
    );

    // At the end of the page, but not of the list.
    let host = hosts();
    host.lists(FIRST, &both[..1], 2);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow")]);
    assert!(
        run(host, &["--limit", "1"])
            .stderr_text()
            .contains("there may be more")
    );

    // A service that sends more than it was asked for.
    let host = hosts();
    host.lists(FIRST, &both[..1], 1);
    host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
    host.scanner_has(&[1], &[result(1, "allow")]);
    let cut = run(host, &["--limit", "1"]);
    assert_eq!(verdicts(&cut), expected(&[(1, "allow")]));
    assert!(cut.stderr_text().contains("there may be more"));

    // Just enough is everything.
    let host = hosts();
    host.lists(FIRST, &both, 2);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    host.has(FIRST, &fern, &entries(&fern, &[2]), 1);
    host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
    assert!(
        !run(host, &["--limit", "2"])
            .stderr_text()
            .contains("--limit")
    );
}

/// A session without scans does not count. Then all sessions are listed, from the start: the list can have
/// changed since, and going on in the middle of it would be an error.
#[test]
fn the_search_goes_on_until_it_has_enough_scans() {
    let sessions = [1, 2, 3, 4].map(|number| session(number, "Moss atlas"));
    let [first, second, third, fourth] = &sessions;
    for words in [
        &["--limit", "2"][..],
        &["--limit", "2", "--action", "allow"],
    ] {
        let host = hosts();
        host.lists(FIRST, &[first.clone(), second.clone()], 3);
        host.has(FIRST, first, &entries(first, &[1]), 1);
        host.has(FIRST, second, &[], 0);
        // The first session is gone, and there is a new one.
        host.lists(FIRST, &[fourth.clone(), second.clone()], 3);
        host.lists(Page { offset: 2, ..FIRST }, std::slice::from_ref(third), 3);
        host.has(FIRST, fourth, &[], 0);
        host.has(FIRST, third, &entries(third, &[2]), 1);
        host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
        let run = run(host, words);
        assert_eq!(verdicts(&run), expected(&[(1, "allow"), (2, "allow")]));
        assert!(!run.stderr_text().contains("--limit"));
    }
}

#[test]
fn a_limit_of_nothing_asks_for_nothing() {
    let run = run(done(Hosts::new(BOTH)), &["--limit", "0"]);
    assert_eq!(data(&run), json!([]));
    assert!(run.stderr_text().contains("there may be more"));
}

/// The dashboard lists each sub-request, and could list a scan in two sessions. The scanner can have several
/// results for it, which are all shown and count as one scan.
#[test]
fn a_scan_counts_once() {
    let (moss, fern) = (session(1, "Moss atlas"), session(2, "Fern guide"));
    let host = hosts();
    host.lists(FIRST, &[moss.clone(), fern.clone()], 2);
    let mut upper = entry(&fern, 1, 0);
    upper["scan_id"] = scan_id(1).to_uppercase().into();
    host.has(FIRST, &moss, &[entry(&moss, 1, 0), entry(&moss, 1, 1)], 2);
    host.has(FIRST, &fern, &[upper, entry(&fern, 2, 0)], 2);
    let mut second = result(1, "block");
    second["req_id"] = 1.into();
    let rows = [result(1, "allow"), result(2, "allow"), second];
    host.scanner_has(&[1, 2], &rows);
    let run = run(host, &["--limit", "3"]);
    assert_eq!(
        verdicts(&run),
        expected(&[(1, "allow"), (1, "block"), (2, "allow")])
    );
    assert_eq!(data(&run)[1]["dashboard"]["session_id"], "s-1");
    assert!(!run.stderr_text().contains("--limit"));
}

/// The name is compared exactly, and several applications can have it.
#[test]
fn only_the_sessions_of_one_application_are_read() {
    let sessions = [
        session(1, "Moss atlas"),
        session(2, "Fern guide"),
        session(3, "moss atlas"),
        session(4, "Moss atlas"),
    ];
    let host = hosts();
    // Nobody knows how many sessions it takes to find enough of them.
    host.lists(FIRST, &sessions[..2], 4);
    host.lists(Page { offset: 2, ..FIRST }, &sessions[2..], 4);
    host.has(FIRST, &sessions[0], &entries(&sessions[0], &[1]), 1);
    host.has(FIRST, &sessions[3], &entries(&sessions[3], &[2]), 1);
    host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
    let found = host.run(search(
        &host,
        "json",
        &["--app-name", "Moss atlas", "--limit", "2"],
    ));
    // Nothing comes between the pages of the list, because it can change.
    let asked = host.others.requests();
    let asked: Vec<_> = asked
        .iter()
        .filter_map(|request| request.path().strip_prefix(SESSIONS))
        .collect();
    let (list, one) = ("/sessionsoverview", "/session");
    assert_eq!(asked, [list, list, one, one]);
    host.done();
    assert_eq!(verdicts(&found), expected(&[(1, "allow"), (2, "allow")]));
    assert!(!found.stderr_text().contains("--limit"));

    // What is left on the page is of another application, so nothing is missing.
    let host = hosts();
    host.lists(FIRST, &sessions[..2], 2);
    host.has(FIRST, &sessions[0], &entries(&sessions[0], &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow")]);
    let found = run(host, &["--app-name", "Moss atlas", "--limit", "1"]);
    assert!(!found.stderr_text().contains("--limit"));

    let host = hosts();
    host.lists(FIRST, &sessions, 4);
    let none = run(host, &["--app-name", "Moss"]);
    assert_eq!(data(&none), json!([]));
    let status = none.stderr_text();
    assert!(
        status.contains("no session of an application with exactly that name in the last 1 day"),
        "{status}"
    );
    assert!(status.contains("`--days`"), "{status}");
}

#[test]
fn a_search_that_finds_nothing_names_the_window() {
    let host = hosts();
    host.lists(Page { days: "4", ..FIRST }, &[], 0);
    let none = run(host, &["--days", "4"]);
    assert_eq!(data(&none), json!([]));
    let status = none.stderr_text();
    assert!(
        status.contains("the dashboard has no scans in sessions of the last 4 days"),
        "{status}"
    );
}

/// The scanner's verdict counts. What is left out is counted, and above all what is unclear.
#[test]
fn an_action_leaves_out_the_others_and_says_so() {
    let answers = || {
        let host = hosts();
        let moss = session(1, "Moss atlas");
        host.lists(FIRST, std::slice::from_ref(&moss), 1);
        let scans = [1, 2, 3, 4, 5, 6, 7];
        host.has(FIRST, &moss, &entries(&moss, &scans), 7);
        let mut failed = result(3, "allow");
        failed["result"]["timeout"] = true.into();
        // Nothing for 4.
        let rows = [
            result(1, "allow"),
            result(2, "block"),
            failed,
            result(5, "allow"),
        ];
        host.scanner_has(&scans[..5], &rows);
        host.scanner_has(&scans[5..], &[result(6, "block"), result(7, "alert")]);
        host
    };
    for (action, found, left_out) in [
        (
            "block",
            &[(2, "block"), (6, "block")][..],
            "left out 5 results",
        ),
        ("allow", &[(1, "allow"), (5, "allow")], "left out 5 results"),
        (
            "unclear",
            &[(3, "unclear"), (4, "unclear"), (7, "unclear")],
            "left out 4 results",
        ),
    ] {
        let run = run(answers(), &["--action", action]);
        assert_eq!(verdicts(&run), expected(found));
        let status = run.stderr_text();
        assert!(status.contains(left_out), "{status}");
        assert_eq!(
            status.contains("3 of them have no clear verdict"),
            action != "unclear",
            "{status}"
        );
        assert!(!status.contains("--limit"), "{status}");
    }
}

/// The filter comes before the limit, so the search goes on past what is left out. It asks for five scans at a
/// time, and for no more once it has enough.
#[test]
fn an_action_is_searched_for_until_there_are_enough() {
    let sessions = [1, 2, 3].map(|number| session(number, "Moss atlas"));
    let host = hosts();
    host.lists(FIRST, &sessions[..2], 3);
    host.has(FIRST, &sessions[0], &entries(&sessions[0], &[1, 2, 3]), 3);
    let second = entries(&sessions[1], &[4, 5, 6, 7, 8, 9, 10, 11]);
    host.has(FIRST, &sessions[1], &second, 8);
    let rows = [1, 2, 3, 4, 5].map(|scan| result(scan, "allow"));
    host.scanner_has(&[1, 2, 3, 4, 5], &rows);
    let rows = [6, 7, 8, 9, 10].map(|scan| result(scan, if scan == 7 { "allow" } else { "block" }));
    host.scanner_has(&[6, 7, 8, 9, 10], &rows);
    let run = run(host, &["--action", "block", "--limit", "2"]);
    assert_eq!(verdicts(&run), expected(&[(6, "block"), (8, "block")]));
    let status = run.stderr_text();
    assert!(status.contains("left out 6 results"), "{status}");
    assert!(
        status.contains("showing 2 scans, because `--limit` ended the search"),
        "{status}"
    );
}

/// A scan with one allowed and one blocked result was not allowed as a whole.
#[test]
fn a_scan_that_is_shown_in_part_says_so() {
    let host = hosts();
    let moss = session(1, "Moss atlas");
    host.lists(FIRST, std::slice::from_ref(&moss), 1);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow"), result(1, "block")]);
    let run = run(host, &["--action", "allow"]);
    assert_eq!(verdicts(&run), expected(&[(1, "allow")]));
    let status = run.stderr_text();
    assert!(status.contains("left out 1 result;"), "{status}");
    assert!(
        status.contains("a scan that is shown has other results too"),
        "{status}"
    );
}

#[test]
fn a_search_that_leaves_everything_out_does_not_say_that_there_is_nothing() {
    let host = hosts();
    let moss = session(1, "Moss atlas");
    host.lists(FIRST, std::slice::from_ref(&moss), 1);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow")]);
    let run = run(host, &["--action", "block"]);
    assert_eq!(data(&run), json!([]));
    let status = run.stderr_text();
    assert!(status.contains("left out 1 result"), "{status}");
    assert!(!status.contains("has no scans"), "{status}");
}

/// `lookup` fails for such a scan, because somebody asked for it by its ID.
#[test]
fn a_scan_without_a_result_stays_and_never_looks_allowed() {
    let moss = session(1, "Moss atlas");
    for format in FORMATS {
        let hosts = hosts();
        hosts.lists(FIRST, std::slice::from_ref(&moss), 1);
        hosts.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
        hosts.scanner_has(&[1, 2], &[result(2, "allow")]);
        let run = hosts.run(search(&hosts, format, &[]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let status = run.stderr_text();
        assert!(
            status.contains("the scanner has no result for 1 of these scans"),
            "{status}"
        );
        assert!(status.contains("no clear verdict"), "{status}");
        let text = run.stdout_text().into_owned();
        let first = match format {
            "json" => {
                let row = json!({
                    "scan_id": scan_id(1),
                    "unclear_because": "the scanner has no result for this scan",
                });
                assert_eq!(data(&run)[0], shown(row, "unclear", &moss, 1));
                data(&run)[0].to_string()
            }
            "pretty" => text.split_once("\n\n").unwrap().0.to_owned(),
            _ => text.lines().nth(1).unwrap().to_owned(),
        };
        assert!(first.contains(&scan_id(1)), "{first}");
        assert!(first.contains("the scanner has no result"), "{first}");
        assert!(!first.contains("allow"), "{first}");
        hosts.done();
    }
}

#[test]
fn an_unclear_result_never_looks_allowed() {
    let moss = session(1, "Moss atlas");
    for format in FORMATS {
        let hosts = hosts();
        hosts.lists(FIRST, std::slice::from_ref(&moss), 1);
        hosts.has(FIRST, &moss, &entries(&moss, &[1]), 1);
        let mut row = result(1, "allow");
        row["status"] = "pending".into();
        hosts.scanner_has(&[1], &[row]);
        let run = hosts.run(search(&hosts, format, &[]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let text = run.stdout_text();
        assert!(
            !text.contains("allow") && !text.contains("benign"),
            "{text}"
        );
        assert!(text.contains("its status is not complete"), "{text}");
        assert!(
            run.stderr_text()
                .contains("1 of 1 results has no clear verdict"),
            "{}",
            run.stderr_text()
        );
        hosts.done();
    }
}

/// Neither a result without its flags nor one that is not there yet hides the others, and `--action allow` finds
/// neither of them.
#[test]
fn a_result_that_lacks_something_stays_and_never_looks_allowed() {
    let moss = session(1, "Moss atlas");
    let with = |status: &str, answer: Value| {
        let mut row = result(1, "allow");
        row["status"] = status.into();
        row["result"] = answer;
        row
    };
    let mut without_flags = result(1, "allow")["result"].clone();
    for flag in ["timeout", "error", "errors"] {
        without_flags.as_object_mut().unwrap().remove(flag);
    }
    for (row, why) in [
        (with("complete", without_flags), "did not send `timeout`"),
        (with("complete", Value::Null), "it has no result"),
        (with("pending", Value::Null), "its status is not complete"),
        (with("pending", json!({})), "its status is not complete"),
    ] {
        for action in ["unclear", "allow"] {
            let host = hosts();
            host.lists(FIRST, std::slice::from_ref(&moss), 1);
            host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
            host.scanner_has(&[1, 2], &[row.clone(), result(2, "allow")]);
            let run = run(host, &["--action", action]);
            if action == "allow" {
                assert_eq!(verdicts(&run), expected(&[(2, "allow")]));
                assert!(run.stderr_text().contains("no clear verdict"));
            } else {
                assert_eq!(verdicts(&run), expected(&[(1, "unclear")]));
                let because = data(&run)[0]["unclear_because"].to_string();
                assert!(because.contains(why), "{because}");
            }
        }
    }
}

#[test]
fn an_answer_with_a_field_twice_shows_nothing() {
    let moss = session(1, "Moss atlas");
    let host = hosts();
    host.lists(FIRST, std::slice::from_ref(&moss), 1);
    host.has(FIRST, &moss, &entries(&moss, &[1, 2]), 2);
    let rows = json!([result(1, "allow"), result(2, "allow")]);
    host.scanner
        .expect(results_of(&[1, 2]), twice(&rows, "action", "\"block\""));
    let stderr = failure(&run(host, &[]), 1);
    assert!(stderr.contains("the scanner: "), "{stderr}");
    assert!(stderr.contains("nothing is shown"), "{stderr}");
}

/// `Hosts::run` looks for these words in all that is written.
#[test]
fn what_was_scanned_is_hidden() {
    let moss = session(1, "Moss atlas");
    for format in FORMATS {
        let hosts = hosts();
        let mut with_user = moss.clone();
        with_user["user_ip"] = "orange".into();
        hosts.lists(FIRST, &[with_user], 1);
        hosts.has(FIRST, &moss, &entries(&moss, &[1]), 1);
        let mut row = result(1, "allow");
        row["result"]["prompt_masked_data"] = json!({"data": "Which XXXXX?"});
        row["result"]["user_id"] = "orange-3".into();
        row["result"]["tool_event"] = json!({"input": "lichen"});
        hosts.scanner_has(&[1], &[row]);
        let run = hosts.run(search(&hosts, format, &[]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(
            run.stderr_text().contains("may be private"),
            "{}",
            run.stderr_text()
        );
        hosts.done();
    }
}

/// What was found before is not shown, and the error says which service it was.
#[test]
fn a_failure_of_either_service_shows_nothing() {
    let (moss, fern) = (session(1, "Moss atlas"), session(2, "Fern guide"));
    let error = || json!({"message": "lichen"});
    for (reply, why) in [
        (Reply::json(500, error()), "HTTP 500"),
        (Reply::json(404, error()), "HTTP 404"),
        (Reply::json(200, json!({"rows": []})), "does not understand"),
        (Reply::empty(200), "does not understand"),
    ] {
        // The second session, after results for the first.
        let host = hosts();
        host.lists(FIRST, &[moss.clone(), fern.clone()], 2);
        host.has(FIRST, &moss, &entries(&moss, &[1, 2, 3, 4, 5]), 5);
        let rows = [1, 2, 3, 4, 5].map(|scan| result(scan, "block"));
        host.scanner_has(&[1, 2, 3, 4, 5], &rows);
        host.others
            .expect(host.asked_about(FIRST, &fern), reply.clone());
        let stderr = failure(&run(host, &["--action", "block"]), 1);
        assert!(stderr.contains(why), "{stderr}");
        assert!(stderr.contains("the dashboard: "), "{stderr}");
        assert!(stderr.contains("nothing is shown"), "{stderr}");

        // The second page of a session. The scanner is not asked before the session is read.
        let next = Page { offset: 5, ..FIRST };
        let host = hosts();
        host.lists(FIRST, std::slice::from_ref(&moss), 1);
        host.has(FIRST, &moss, &entries(&moss, &[1, 2, 3, 4, 5]), 6);
        host.others
            .expect(host.asked_about(next, &moss), reply.clone());
        let stderr = failure(&run(host, &["--action", "block"]), 1);
        assert!(stderr.contains("the dashboard: "), "{stderr}");

        // The second page of the sessions.
        let next = Page { offset: 1, ..FIRST };
        let host = hosts();
        host.lists(FIRST, std::slice::from_ref(&moss), 2);
        host.others
            .expect(host.ask("sessionsoverview", next), reply.clone());
        let stderr = failure(&run(host, &[]), 1);
        assert!(stderr.contains("the dashboard: "), "{stderr}");

        // The second request to the scanner, at the end or, with an action, before the second session.
        for words in [&[][..], &["--action", "block"]] {
            let host = hosts();
            host.lists(FIRST, &[moss.clone(), fern.clone()], 2);
            let scans = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
            host.has(FIRST, &moss, &entries(&moss, &scans), 10);
            if words.is_empty() {
                host.has(FIRST, &fern, &[], 0);
            }
            host.scanner_has(&scans[..5], &rows);
            host.scanner.expect(results_of(&scans[5..]), reply.clone());
            let stderr = failure(&run(host, words), 1);
            assert!(stderr.contains(why), "{stderr}");
            assert!(
                stderr.contains("the scanner: a request failed, so nothing is shown"),
                "{stderr}"
            );
            assert!(!stderr.contains("the dashboard: "), "{stderr}");
        }
    }
}

/// Fewer sessions or scans than announced, or an answer about something else.
#[test]
fn an_answer_that_does_not_add_up_shows_nothing() {
    let (moss, fern) = (session(1, "Moss atlas"), session(2, "Fern guide"));
    let one = |entries: &[Value], total| {
        let host = hosts();
        host.lists(FIRST, std::slice::from_ref(&moss), 1);
        host.has(FIRST, &moss, entries, total);
        host
    };
    let nothing_at = |offset| Page { offset, ..FIRST };

    let host = one(&entries(&moss, &[1]), 2);
    host.has(nothing_at(1), &moss, &[], 2);
    let stderr = failure(&run(host, &[]), 1);
    assert!(stderr.contains("cannot be read to its end"), "{stderr}");

    let host = hosts();
    host.lists(FIRST, std::slice::from_ref(&moss), 2);
    host.lists(nothing_at(1), &[], 2);
    let stderr = failure(&run(host, &[]), 1);
    assert!(stderr.contains("cannot be read to its end"), "{stderr}");

    let stderr = failure(&run(one(&entries(&fern, &[1]), 1), &[]), 1);
    assert!(stderr.contains("another session"), "{stderr}");

    let mut odd = entry(&moss, 1, 0);
    odd["scan_id"] = "lichen".into();
    let stderr = failure(&run(one(&[odd], 1), &[]), 1);
    assert!(
        stderr.contains("an ID that the scanner does not take"),
        "{stderr}"
    );

    let host = one(&entries(&moss, &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow"), result(2, "allow")]);
    let stderr = failure(&run(host, &[]), 1);
    assert!(stderr.contains("nobody asked for"), "{stderr}");
}

/// The dashboard cannot be asked about such a session, and leaving it out silently could hide a scan.
#[test]
fn a_session_without_an_application_name_fails_and_the_error_says_what_helps() {
    let (moss, nameless) = (session(1, "Moss atlas"), session(2, ""));
    let host = hosts();
    host.lists(FIRST, &[moss.clone(), nameless.clone()], 2);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    let stderr = failure(&run(host, &[]), 1);
    assert!(stderr.contains("the dashboard: "), "{stderr}");
    assert!(
        stderr.contains("nothing is shown; `--app-name` searches"),
        "{stderr}"
    );

    let host = hosts();
    host.lists(FIRST, &[moss.clone(), nameless], 2);
    host.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    host.scanner_has(&[1], &[result(1, "allow")]);
    let found = run(host, &["--app-name", "Moss atlas"]);
    assert_eq!(verdicts(&found), expected(&[(1, "allow")]));
}

/// The dashboard lists each sub-request, so many entries can be few scans. They come in full pages.
#[test]
fn many_sub_requests_take_no_more_requests() {
    let moss = session(1, "Moss atlas");
    let mut list: Vec<_> = (0..40).map(|number| entry(&moss, 1, number)).collect();
    list.push(entry(&moss, 2, 0));
    let host = hosts();
    host.lists(FIRST, std::slice::from_ref(&moss), 1);
    host.has(FIRST, &moss, &list, 41);
    host.scanner_has(&[1, 2], &[result(1, "allow"), result(2, "allow")]);
    let found = run(host, &["--limit", "2"]);
    assert_eq!(verdicts(&found), expected(&[(1, "allow"), (2, "allow")]));
}

#[test]
fn an_interrupted_search_shows_nothing() {
    let hosts = hosts();
    let moss = session(1, "Moss atlas");
    hosts.lists(FIRST, std::slice::from_ref(&moss), 1);
    hosts.has(FIRST, &moss, &entries(&moss, &[1]), 1);
    hosts.scanner.expect(results_of(&[1]), Reply::stall());
    let running = done(search(&hosts, "json", &[]).start());
    done(hosts.scanner.wait_for_requests(1, Duration::from_secs(20)));
    done(running.signal(Signal::Interrupt));
    let run = done(running.finish());
    hosts.keeps_private(&run);
    failure(&run, 130);
    hosts.done();
}

#[test]
fn a_flag_that_was_typed_wrongly_is_refused_before_any_request() {
    let hosts = done(Hosts::new(BOTH));
    for words in [
        ["--days", "0"],
        ["--action", "alert"],
        ["--action", ""],
        ["--app-name", " "],
        ["--limit", "ten"],
    ] {
        let stderr = failure(&hosts.run(search(&hosts, "json", &words)), 2);
        assert!(stderr.contains(words[0]), "{stderr}");
        assert!(!stderr.contains("unrecognized"), "{stderr}");
    }
    hosts.done();
}
