//! The fixture server: matching, failure reports, redaction, concurrency and slow replies.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread;
use std::time::{Duration, Instant};

use scm_cli_test_harness::{Expect, Fixture, HarnessError, Reply};
use serde_json::json;

/// Sends raw bytes to the fixture and returns the whole answer.
fn send(fixture: &Fixture, request: &str) -> io::Result<String> {
    let mut stream = TcpStream::connect(fixture.address())?;
    stream.set_read_timeout(Some(Duration::from_secs(20)))?;
    stream.write_all(request.as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

fn get(fixture: &Fixture, target: &str) -> io::Result<String> {
    send(
        fixture,
        &format!("GET {target} HTTP/1.1\r\nhost: x\r\n\r\n"),
    )
}

fn post(fixture: &Fixture, target: &str, kind: &str, body: &str) -> io::Result<String> {
    let length = body.len();
    send(
        fixture,
        &format!(
            "POST {target} HTTP/1.1\r\ncontent-type: {kind}\r\ncontent-length: {length}\r\n\r\n{body}"
        ),
    )
}

/// Sends one request that differs from the expectation, and returns the failure report.
fn report(expect: Expect, request: impl FnOnce(&Fixture) -> io::Result<String>) -> String {
    let fixture = match Fixture::start() {
        Ok(fixture) => fixture,
        Err(error) => return error.to_string(),
    };
    fixture.expect(expect, Reply::json(200, json!({})));
    let answer = request(&fixture).unwrap_or_default();
    match fixture.verify() {
        Err(error) if answer.starts_with("HTTP/1.1 400 ") => error.to_string(),
        _ => "the fixture accepted the request".to_owned(),
    }
}

#[test]
fn an_expected_request_gets_its_reply_and_is_recorded() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(
        Expect::get("/things")
            .query("limit", "100")
            .query("name", "a b")
            .query_where("since", |time| time == "1 2"),
        Reply::json(200, json!({"data": []})).header("x-request-id", "one"),
    );
    let answer = get(&fixture, "/things?name=a+b&limit=100&since=1+2").unwrap();

    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
    assert!(answer.contains("x-request-id: one\r\n"));
    assert!(answer.contains("content-type: application/json\r\n"));
    assert!(answer.ends_with(r#"{"data":[]}"#));

    let requests = fixture.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        (requests[0].method(), requests[0].path()),
        ("GET", "/things")
    );
    assert_eq!(requests[0].query_names(), ["name", "limit", "since"]);
    assert_eq!(requests[0].header_names(), ["host"]);
    fixture.verify().unwrap();
}

#[test]
fn an_optional_request_need_not_come() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(Expect::get("/job").optional(), Reply::empty(202));
    fixture.verify().unwrap();
}

#[test]
fn equal_expectations_are_used_in_order() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(Expect::get("/job").times(2), Reply::empty(202));
    fixture.expect(Expect::get("/job"), Reply::empty(200));
    for status in ["202", "202", "200"] {
        let answer = get(&fixture, "/job").unwrap();
        assert!(
            answer.starts_with(&format!("HTTP/1.1 {status} ")),
            "{answer}"
        );
    }
    fixture.verify().unwrap();
}

#[test]
fn bodies_are_compared_by_meaning() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(
        Expect::post("/json").json(json!({"a": 1, "b": 2})),
        Reply::empty(204),
    );
    fixture.expect(
        Expect::post("/form").form([("a", "1"), ("b", "x y")]),
        Reply::empty(204),
    );
    fixture.expect(Expect::post("/bytes").bytes("raw"), Reply::empty(204));
    post(
        &fixture,
        "/json",
        "application/json",
        r#"{ "b": 2, "a": 1 }"#,
    )
    .unwrap();
    post(
        &fixture,
        "/form",
        "application/x-www-form-urlencoded",
        "b=x+y&a=1",
    )
    .unwrap();
    post(&fixture, "/bytes", "text/plain", "raw").unwrap();
    fixture.verify().unwrap();
}

#[test]
fn every_difference_is_refused_and_named() {
    let form = "application/x-www-form-urlencoded";
    let cases = [
        (report(Expect::get("/a"), |f| get(f, "/b")), "GET /b"),
        (
            report(Expect::get("/a"), |f| send(f, "DELETE /a HTTP/1.1\r\n\r\n")),
            "DELETE /a",
        ),
        (
            report(Expect::get("/a").query("limit", "1"), |f| {
                get(f, "/a?limit=2")
            }),
            "limit",
        ),
        (
            report(Expect::get("/a").query("limit", "1"), |f| get(f, "/a")),
            "limit",
        ),
        (
            report(Expect::get("/a").query_where("since", |_| false), |f| {
                get(f, "/a?since=1")
            }),
            "query parameter since",
        ),
        (
            report(Expect::get("/a").query_where("since", |_| true), |f| {
                get(f, "/a?since=1&since=2")
            }),
            "query parameter since",
        ),
        (
            report(Expect::get("/a").query_where("since", |_| true), |f| {
                get(f, "/a")
            }),
            "query parameter since",
        ),
        (
            report(Expect::get("/a"), |f| get(f, "/a?surprise=1")),
            "1 undeclared query parameter",
        ),
        (
            report(Expect::get("/a").header("X-Region", "eu"), |f| get(f, "/a")),
            "x-region",
        ),
        (
            report(Expect::post("/a").json(json!({"a": {"b": [1]}})), |f| {
                post(f, "/a", "application/json", r#"{"a": {"b": [2]}, "c": 1}"#)
            }),
            "/a/b/0, /c",
        ),
        (
            report(Expect::post("/a").json(json!({})), |f| {
                post(f, "/a", "application/json", "not json")
            }),
            "not JSON",
        ),
        (
            report(Expect::post("/a").form([("a", "1")]), |f| {
                post(f, "/a", form, "a=2")
            }),
            "body field a",
        ),
        (
            report(Expect::post("/a").form([("a", "1")]), |f| {
                post(f, "/a", form, "a=1&b=2&c=3")
            }),
            "2 undeclared body fields",
        ),
        (
            report(Expect::post("/a").form([("a", "1")]), |f| {
                post(f, "/a", "application/json", "a=1")
            }),
            "the body, which is not a form",
        ),
        (
            report(Expect::post("/a"), |f| post(f, "/a", "text/plain", "x")),
            "body",
        ),
        // Credentials the test did not ask for may be on their way to the wrong place.
        (
            report(Expect::get("/a"), |f| {
                send(f, "GET /a HTTP/1.1\r\nauthorization: Bearer abc\r\n\r\n")
            }),
            "authorization",
        ),
        (
            report(Expect::get("/a"), |f| send(f, "nonsense\r\n\r\n")),
            "not HTTP",
        ),
        (
            report(Expect::get("/a"), |f| send(f, "GET /a HTTP/1.1\r\n")),
            "closed too early",
        ),
    ];
    for (report, expected) in cases {
        assert!(
            report.contains(expected),
            "{expected:?} is not in: {report}"
        );
    }
}

#[test]
fn one_request_too_many_is_refused() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(Expect::get("/once"), Reply::empty(200));
    get(&fixture, "/once").unwrap();
    assert!(get(&fixture, "/once").unwrap().starts_with("HTTP/1.1 400 "));
    let error = fixture.verify().unwrap_err();
    assert!(matches!(error, HarnessError::Fixture(_)));
    assert!(error.to_string().contains("GET /once"), "{error}");
}

#[test]
fn requests_that_never_came_are_reported() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(Expect::delete("/things/1").times(2), Reply::empty(204));
    send(&fixture, "DELETE /things/1 HTTP/1.1\r\n\r\n").unwrap();
    let error = fixture.verify().unwrap_err().to_string();
    assert!(
        error.contains("DELETE /things/1") && error.contains("1 of 2"),
        "{error}"
    );
}

/// A test that forgets `verify` still fails.
#[test]
fn dropping_the_fixture_verifies_it() {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let fixture = Fixture::start().unwrap();
        fixture.expect(Expect::get("/never"), Reply::empty(200));
    }));
    let message = *result.unwrap_err().downcast::<String>().unwrap();
    assert!(message.contains("GET /never"), "{message}");
}

/// The reply was never read, but the request counts.
#[test]
fn a_request_sent_just_before_the_end_is_not_missed() {
    for _ in 0..50 {
        let fixture = Fixture::start().unwrap();
        let mut stream = TcpStream::connect(fixture.address()).unwrap();
        stream.write_all(b"GET /late HTTP/1.1\r\n\r\n").unwrap();
        drop(stream);
        let error = fixture.verify().unwrap_err().to_string();
        assert!(error.contains("GET /late"), "{error}");
    }
}

#[test]
fn secrets_never_appear_in_records_or_failures() {
    let fixture = Fixture::start().unwrap();
    let secret = "ex+mple/secret";
    fixture.secret(secret);
    fixture.expect(
        Expect::post("/a")
            .bearer("expected-token")
            .json(json!({"key": "expected-value"})),
        Reply::empty(200),
    );
    let body = json!({"key": secret, "other": "body-value"}).to_string();
    let requests = [
        format!(
            "POST /a/{secret}/ex%2Bmple%2Fsecret?key=query-value&{secret}=1 HTTP/1.1\r\n\
             authorization: Bearer sent-token\r\nx-api-key: header-value\r\n\
             content-length: {}\r\n\r\n{body}",
            body.len()
        ),
        // `basic-id:basic-secret`, with the secret in the path as well.
        "GET /basic-secret/sent-token HTTP/1.1\r\n\
         authorization: Basic YmFzaWMtaWQ6YmFzaWMtc2VjcmV0\r\n\r\n"
            .to_owned(),
        format!(
            "POST /a HTTP/1.1\r\nauthorization: Bearer sent-token\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        ),
    ];
    for request in &requests {
        send(&fixture, request).unwrap();
    }

    let mut shown = format!("{:?} {fixture:?}", fixture.requests());
    let error = fixture.verify().unwrap_err();
    shown.push_str(&format!("{error} {error:?}"));
    for value in [
        secret,
        "ex%2Bmple%2Fsecret",
        "sent-token",
        "expected-token",
        "expected-value",
        "query-value",
        "header-value",
        "body-value",
        "basic-secret",
        "YmFzaWM",
    ] {
        assert!(!shown.contains(value), "{value} is in: {shown}");
    }
    // What is left still says what went wrong.
    assert!(
        shown.contains("/key") && shown.contains("[redacted]"),
        "{shown}"
    );
}

/// Text that is not made of names and values may be a secret as a whole. The fixture was not told
/// about this one.
#[test]
fn misplaced_values_are_not_shown_as_names() {
    let form = "application/x-www-form-urlencoded";
    let json = r#"{"client_secret":"hunter2-value"}"#;
    let encoded = "aHVudGVyMi12YWx1ZQ";
    let sent = [
        ("/a".to_owned(), "application/json", json.to_owned()),
        ("/a".to_owned(), form, json.to_owned()),
        ("/a".to_owned(), form, "hunter2-value".to_owned()),
        ("/a?hunter2-value".to_owned(), form, "a=1".to_owned()),
        // The padding of Base64 is not a value.
        (format!("/a?{encoded}=="), form, format!("{encoded}==")),
    ];
    for (target, kind, body) in sent {
        let fixture = Fixture::start().unwrap();
        fixture.expect(Expect::post("/a").form([("a", "1")]), Reply::empty(200));
        post(&fixture, &target, kind, &body).unwrap();

        let recorded = format!("{:?}", fixture.requests());
        let shown = format!("{recorded} {}", fixture.verify().unwrap_err());
        assert!(
            !shown.contains("hunter2") && !shown.contains(encoded),
            "{shown}"
        );
        assert_eq!(recorded.contains("[no value]"), target.contains('?'));
    }
}

#[test]
fn concurrent_requests_are_answered_side_by_side() {
    let fixture = Fixture::start().unwrap();
    for index in 0..8 {
        fixture.expect(
            Expect::get(format!("/{index}")),
            Reply::json(200, json!(index)).after(Duration::from_millis(500)),
        );
    }
    let started = Instant::now();
    thread::scope(|scope| {
        for index in 0..8 {
            let fixture = &fixture;
            scope.spawn(move || {
                let answer = get(fixture, &format!("/{index}")).unwrap();
                assert!(answer.ends_with(&format!("\r\n\r\n{index}")), "{answer}");
            });
        }
    });
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_millis(500), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    fixture.verify().unwrap();
}

#[test]
fn a_stalled_reply_lasts_until_the_fixture_ends() {
    let fixture = Fixture::start().unwrap();
    fixture.expect(Expect::get("/stall"), Reply::stall());
    let mut stream = TcpStream::connect(fixture.address()).unwrap();
    stream.write_all(b"GET /stall HTTP/1.1\r\n\r\n").unwrap();
    fixture
        .wait_for_requests(1, Duration::from_secs(20))
        .unwrap();

    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let kind = stream.read(&mut [0]).unwrap_err().kind();
    assert!(matches!(
        kind,
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    ));

    let started = Instant::now();
    fixture.verify().unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn waiting_for_a_request_that_never_comes_fails() {
    let fixture = Fixture::start().unwrap();
    let error = fixture
        .wait_for_requests(1, Duration::from_millis(50))
        .unwrap_err();
    assert!(matches!(error, HarnessError::Timeout(_)));
}
