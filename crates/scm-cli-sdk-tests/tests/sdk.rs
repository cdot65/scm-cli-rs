//! The whole path that `scm` will use: a child process, the real SDK client and the fixture.

use std::time::Duration;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::json;

const PROBE: &str = env!("CARGO_BIN_EXE_sdk-probe");

/// A probe that reads `/things` with the SDK, using the tenant's credentials.
fn sdk<'a>(sandbox: &'a Sandbox, tenant: &TestTenant, api: &str, token_url: &str) -> Runner<'a> {
    let credentials = json!({
        "tsg_id": tenant.tsg_id,
        "client_id": tenant.client_id,
        "client_secret": tenant.client_secret,
    });
    Runner::new(sandbox, PROBE)
        .args([api, token_url, "/things"])
        .stdin(credentials.to_string())
}

#[test]
fn the_sdk_signs_in_and_reads_from_the_fixture() {
    let sandbox = Sandbox::new().unwrap();
    let fixture = Fixture::start().unwrap();
    let tenant = fixture.tenant();
    fixture.expect_token(&tenant);
    fixture.expect(
        Expect::get("/things").bearer(&tenant.access_token),
        Reply::json(200, json!({"data": ["one"]})),
    );

    let run = sdk(&sandbox, &tenant, &fixture.url(), &fixture.token_url())
        .run()
        .unwrap();

    assert_eq!(run.code(), Some(0));
    assert_eq!(run.stdout_text(), "{\"data\":[\"one\"]}\n");
    assert_eq!(run.stderr(), b"");
    let seen: Vec<_> = fixture
        .requests()
        .iter()
        .map(|request| format!("{} {}", request.method(), request.path()))
        .collect();
    assert_eq!(seen, ["POST /oauth2/access_token", "GET /things"]);
    let shown = format!("{:?}", fixture.requests());
    assert!(!shown.contains(&tenant.client_secret) && !shown.contains(&tenant.access_token));
    fixture.verify().unwrap();
}

#[test]
fn wrong_credentials_are_refused_without_showing_them() {
    let sandbox = Sandbox::new().unwrap();
    let fixture = Fixture::start().unwrap();
    let (tenant, other) = (fixture.tenant(), fixture.tenant());
    fixture.expect_token(&tenant);

    let run = sdk(&sandbox, &other, &fixture.url(), &fixture.token_url())
        .run()
        .unwrap();

    assert_eq!(run.code(), Some(1));
    let report = fixture.verify().unwrap_err().to_string();
    assert!(report.contains("header authorization"), "{report}");
    assert!(!report.contains(&tenant.client_secret) && !report.contains(&other.client_secret));
}

#[test]
fn a_signal_ends_a_request_that_is_waiting_for_its_reply() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let sandbox = Sandbox::new().unwrap();
        let fixture = Fixture::start().unwrap();
        let tenant = fixture.tenant();
        fixture.expect_token(&tenant);
        fixture.expect(
            Expect::get("/things").bearer(&tenant.access_token),
            Reply::stall(),
        );

        let running = sdk(&sandbox, &tenant, &fixture.url(), &fixture.token_url())
            .start()
            .unwrap();
        fixture
            .wait_for_requests(2, Duration::from_secs(20))
            .unwrap();
        running.signal(signal).unwrap();
        let run = running.finish().unwrap();

        assert_eq!((run.code(), run.signal()), (Some(code), None));
        fixture.verify().unwrap();
    }
}

/// `Endpoint::loopback` refuses plain HTTP to another machine before anything is sent.
#[test]
fn the_sdk_refuses_a_plain_http_endpoint_that_is_not_loopback() {
    let sandbox = Sandbox::new().unwrap();
    let fixture = Fixture::start().unwrap();
    let tenant = fixture.tenant();
    for api in ["http://255.255.255.255", "http://scm-cli.invalid"] {
        let run = sdk(&sandbox, &tenant, api, &fixture.token_url())
            .run()
            .unwrap();
        assert_eq!(run.code(), Some(1), "{api}");
        assert!(run.stderr_text().contains("Configuration"), "{api}");
    }
    assert!(fixture.requests().is_empty());
    fixture.verify().unwrap();
}

/// `OriginPolicy` refuses an address the client was not set up for, even on loopback.
#[test]
fn the_sdk_refuses_an_origin_outside_its_policy() {
    let sandbox = Sandbox::new().unwrap();
    let (fixture, other) = (Fixture::start().unwrap(), Fixture::start().unwrap());
    let tenant = fixture.tenant();

    let run = sdk(&sandbox, &tenant, &fixture.url(), &other.token_url())
        .run()
        .unwrap();

    assert_eq!(run.code(), Some(1));
    assert!(run.stderr_text().contains("Destination"));
    fixture.verify().unwrap();
    other.verify().unwrap();
}

/// The SDK allows HTTPS to any host, so here only the guard stands in the way. The proxy trap
/// answers, so the name is never looked up.
#[test]
fn the_guard_catches_the_sdk_leaving_the_machine() {
    let sandbox = Sandbox::new().unwrap();
    let fixture = Fixture::start().unwrap();
    let tenant = fixture.tenant();
    let api = "https://scm-cli.invalid";

    let error = sdk(&sandbox, &tenant, api, &format!("{api}/token"))
        .run()
        .unwrap_err();

    match error {
        HarnessError::Network(hosts) => assert_eq!(hosts, ["scm-cli.invalid:443"]),
        other => panic!("{other}"),
    }
    fixture.verify().unwrap();
}
