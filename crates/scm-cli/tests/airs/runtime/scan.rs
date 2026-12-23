//! `scm airs runtime scan`: one prompt, response or both for the runtime scanner. People put it in front of
//! a model, so whatever is not clearly allowed must not look so. Every run here has a debug trace, and
//! nothing may show what was scanned or a credential.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use scm_cli_test_harness::{
    Expect, Fixture, HarnessError, Reply, Run, Runner, Sandbox, Signal, TestTenant,
};
use serde_json::{Value, json};

use super::super::{SCM, data, done, failure};

const SYNC: &str = "/v1/scan/sync/request";
const PROMPT: &str = "Which lichen grows on the north wall?";
const ANSWER: &str = "Mostly the orange kind.";
const MASKED: &str = "Which lichen grows on the XXXXX wall?";

pub(super) const KEY: &str = "made-up-scan-key";
pub(super) const TOKEN: &str = "made-up-scan-token";
const INFERENCE: &str = "made-up-infer-key";

const SCAN_ID: &str = "3f0c8a52-6d1e-4b7f-9a20-5e8d7c6b1a04";
const PROFILE_ID: &str = "b81d6e3a-0c4f-4f52-8d97-2a1f3e5c7b60";

pub(super) const BOTH: &str = "scanner.api_key = \"made-up-scan-key\"\nscanner.api_token = \"made-up-scan-token\"\n\
                    inference.api_key = \"made-up-infer-key\"\n";
pub(super) const ONLY_KEY: &str =
    "scanner.api_key = \"made-up-scan-key\"\ninference.api_key = \"made-up-infer-key\"\n";
pub(super) const ONLY_TOKEN: &str =
    "scanner.api_token = \"made-up-scan-token\"\ninference.api_key = \"made-up-infer-key\"\n";

/// Two servers: the scanner, and one that stands for every other host of the tenant.
pub(super) struct Hosts {
    pub(super) sandbox: Sandbox,
    pub(super) scanner: Fixture,
    pub(super) others: Fixture,
    pub(super) tenant: TestTenant,
}

impl Hosts {
    pub(super) fn new(credentials: &str) -> Result<Self, HarnessError> {
        let (scanner, others) = (Fixture::start()?, Fixture::start()?);
        let tenant = others.tenant();
        let hosts = Self {
            sandbox: Sandbox::new()?,
            scanner,
            others,
            tenant,
        };
        for fixture in [&hosts.scanner, &hosts.others] {
            for secret in [KEY, TOKEN, INFERENCE, &hosts.tenant.client_secret] {
                fixture.secret(secret);
            }
        }
        hosts.register(credentials, &hosts.others.token_url(), &hosts.scanner.url())?;
        Ok(hosts)
    }

    pub(super) fn register(
        &self,
        credentials: &str,
        token: &str,
        scanner: &str,
    ) -> Result<(), HarnessError> {
        let (tenant, others) = (&self.tenant, self.others.url());
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n{credentials}\
             [endpoints]\ntoken = \"{token}\"\napps = \"{others}\"\nsase = \"{others}\"\n\
             strata = \"{others}\"\ndlp = \"{others}\"\ninference = \"{others}\"\n\
             scanner = \"{scanner}\"\n",
            tenant.tsg_id, tenant.client_id, tenant.client_secret,
        );
        self.sandbox.write_config("tenants/lab.toml", file)?;
        self.sandbox.write_config("selected-tenant", "lab\n")?;
        Ok(())
    }

    /// `scm airs runtime scan` with a trace.
    fn scan(&self, args: &[&str]) -> Runner<'_> {
        Runner::new(&self.sandbox, SCM)
            .args(["airs", "runtime", "scan", "--debug"])
            .args(args)
    }

    /// Runs it, and looks for what must be nowhere.
    #[track_caller]
    pub(super) fn run(&self, runner: Runner<'_>) -> Run {
        let run = done(runner.run());
        self.keeps_private(&run);
        run
    }

    #[track_caller]
    pub(super) fn keeps_private(&self, run: &Run) {
        let mut shown = vec![
            run.stdout_text().into_owned(),
            run.stderr_text().into_owned(),
        ];
        let traces = self.sandbox.home().join(".local/state/scm-cli/traces");
        for trace in fs::read_dir(traces).into_iter().flatten().flatten() {
            shown.push(fs::read_to_string(trace.path()).unwrap_or_else(|error| panic!("{error}")));
        }
        let tenant = &self.tenant;
        for private in [
            "lichen",
            "orange",
            "XXXXX",
            KEY,
            TOKEN,
            INFERENCE,
            &tenant.client_secret,
            &tenant.access_token,
        ] {
            for text in &shown {
                assert!(!text.contains(private), "{text}");
            }
        }
    }

    /// The scan of [`PROMPT`] with both credentials, answered once.
    fn answers(&self, reply: Reply) {
        self.scanner.expect(asked(json!({"prompt": PROMPT})), reply);
    }

    /// Ends the test: each server got what was expected and nothing else.
    #[track_caller]
    pub(super) fn done(self) {
        done(self.scanner.verify());
        done(self.others.verify());
    }
}

fn request(contents: Value) -> Expect {
    Expect::post(SYNC)
        .json(json!({"ai_profile": {"profile_name": "strict"}, "contents": [contents]}))
}

fn asked(contents: Value) -> Expect {
    request(contents).bearer(TOKEN).header("x-pan-token", KEY)
}

/// An answer without anything wrong.
fn verdict(action: &str) -> Value {
    json!({
        "report_id": "R-7", "scan_id": SCAN_ID, "category": "benign", "action": action,
        "timeout": false, "error": false, "errors": [], "profile_name": "strict",
        "prompt_detected": {"injection": action == "block"}, "tide": "low",
    })
}

/// The same with other fields.
fn with(action: &str, changes: Value) -> Value {
    let mut answer = verdict(action);
    for (key, value) in changes.as_object().into_iter().flatten() {
        answer[key] = value.clone();
    }
    answer
}

/// `answer` with `field` twice in the first object that has it: with `earlier`, and then as it is.
pub(super) fn twice(answer: &Value, field: &str, earlier: &str) -> Reply {
    let (text, name) = (answer.to_string(), format!("\"{field}\":"));
    let both = format!("{name}{earlier},{name}");
    Reply::empty(200)
        .header("content-type", "application/json")
        .body(text.replacen(&name, &both, 1))
}

const STRICT: [&str; 3] = ["--profile", "strict", PROMPT];

fn allowed() -> Value {
    verdict("allow")
}

fn blocked() -> Value {
    with("block", json!({"category": "malicious"}))
}

#[test]
fn an_allowed_and_a_blocked_prompt() {
    for (answer, flag, code) in [
        (allowed(), None, 0),
        (allowed(), Some("--fail-on-block"), 0),
        (blocked(), None, 0),
        (blocked(), Some("--fail-on-block"), 1),
    ] {
        for format in ["json", "pretty", "table"] {
            let hosts = Hosts::new(BOTH).unwrap();
            hosts.answers(Reply::json(200, answer.clone()));
            let run = hosts.run(hosts.scan(&STRICT).args(flag).args(["--output", format]));

            assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
            let shown = run.stdout_text();
            if format == "json" {
                assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), answer);
            } else {
                let action = answer["action"].as_str().unwrap();
                assert!(shown.contains(action) && shown.contains(SCAN_ID), "{shown}");
            }
            // An error only where the exit code says so.
            let stderr = run.stderr_text();
            assert_eq!(
                stderr.contains("error: the scanner blocked"),
                code == 1,
                "{stderr}"
            );
            hosts.done();
        }
    }
}

/// With and without the flag: exit 1 and nothing on standard output, which tells it from a blocked prompt.
#[test]
fn a_verdict_that_is_unclear_never_looks_allowed() {
    let failed = json!([{"content_type": "prompt", "feature": "dlp", "status": "error"}]);
    let mut cases = vec![
        (with("allow", json!({"error": true})), "had an error"),
        (with("allow", json!({"timeout": true})), "timed out"),
        (with("allow", json!({"errors": failed})), "did not finish"),
        (with("allow", json!({"errors": [{}]})), "did not finish"),
        (with("allow", json!({"category": "error"})), "had an error"),
        (with("allow", json!({"category": "Timeout"})), "timed out"),
        (
            with("allow", json!({"profile_name": "lax"})),
            "another profile",
        ),
        // It says that something was found, but not that everything was looked at.
        (with("block", json!({"error": true})), "had an error"),
        (with("block", json!({"timeout": true})), "timed out"),
        (with("block", json!({"errors": failed})), "did not finish"),
    ];
    for action in [
        "", "Allow", "ALLOW", " allow", "allow ", "allowed", "alert", "lichen", "blocked",
    ] {
        cases.push((verdict(action), "an action that scm does not know"));
    }
    for (answer, why) in cases {
        for flag in [None, Some("--fail-on-block")] {
            let hosts = Hosts::new(BOTH).unwrap();
            let mut answer = answer.clone();
            answer["prompt_masked_data"] = json!({"data": MASKED});
            hosts.answers(Reply::json(200, answer.clone()));
            let run = hosts.run(hosts.scan(&STRICT).args(flag).args(["--output", "json"]));
            let stderr = failure(&run, 1);
            assert!(stderr.contains("no clear verdict"), "{answer}: {stderr}");
            assert!(stderr.contains(why), "{answer}: {stderr}");
            assert!(stderr.contains(SCAN_ID), "{stderr}");
            assert!(!stderr.contains("blocked"), "{stderr}");
            hosts.done();
        }
    }
}

/// Only an ID that looks like one gets into the error.
#[test]
fn an_error_repeats_no_other_text_of_the_answer() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.answers(Reply::json(
        200,
        with("allow", json!({"error": true, "scan_id": PROMPT})),
    ));
    failure(&hosts.run(hosts.scan(&STRICT)), 1);
    hosts.done();
}

#[test]
fn an_answer_that_is_no_verdict_is_an_error() {
    let without = |field: &str| {
        let mut answer = verdict("allow");
        answer.as_object_mut().unwrap().remove(field);
        Reply::json(200, answer)
    };
    for reply in [
        without("action"),
        without("category"),
        without("scan_id"),
        Reply::json(200, with("allow", json!({"errors": null}))),
        Reply::json(200, with("allow", json!({"error": "false"}))),
        Reply::json(200, with("allow", json!({"action": ["allow"]}))),
        Reply::json(200, json!([verdict("allow")])),
        Reply::json(200, json!({"message": PROMPT})),
        Reply::empty(200),
        Reply::empty(204),
        Reply::empty(200).body("allow"),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        hosts.answers(reply);
        let run = hosts.run(hosts.scan(&STRICT).args(["--fail-on-block"]));
        let stderr = failure(&run, 1);
        assert!(stderr.contains("the scan failed"), "{stderr}");
        assert!(
            stderr.contains("nobody knows whether it was scanned"),
            "{stderr}"
        );
        hosts.done();
    }
}

/// A missing flag does not say that all went well, neither for `allow` nor for `block`. The error names each one
/// that is missing and no other.
#[test]
fn a_verdict_without_its_flags_is_unclear() {
    const FLAGS: [&str; 3] = ["timeout", "error", "errors"];
    for missing in [&FLAGS[..1], &FLAGS[1..2], &FLAGS[2..], &FLAGS[..]] {
        for mut answer in [allowed(), blocked()] {
            for flag in missing {
                answer.as_object_mut().unwrap().remove(*flag);
            }
            for option in [None, Some("--fail-on-block")] {
                let hosts = Hosts::new(BOTH).unwrap();
                hosts.answers(Reply::json(200, answer.clone()));
                let stderr = failure(&hosts.run(hosts.scan(&STRICT).args(option)), 1);
                assert!(stderr.contains("no clear verdict"), "{answer}: {stderr}");
                assert!(stderr.contains(SCAN_ID), "{stderr}");
                assert!(!stderr.contains("blocked"), "{stderr}");
                for flag in FLAGS {
                    let says_so = stderr.contains(&format!("did not send `{flag}`"));
                    assert_eq!(says_so, missing.contains(&flag), "{answer}: {stderr}");
                }
                hosts.done();
            }
        }
    }
}

/// Whichever comes first, and also if both say the same. The scan was sent, so it may have been done.
#[test]
fn an_answer_with_a_field_twice_is_no_verdict() {
    let escaped = allowed()
        .to_string()
        .replacen('{', r#"{"\u0061ction":"block","#, 1);
    let escaped = Reply::empty(200)
        .header("content-type", "application/json")
        .body(escaped);
    for reply in [
        twice(&allowed(), "action", "\"block\""),
        twice(&blocked(), "action", "\"allow\""),
        twice(&allowed(), "action", "\"allow\""),
        twice(&allowed(), "error", "true"),
        twice(&allowed(), "timeout", "true"),
        twice(&allowed(), "errors", "[{}]"),
        twice(&allowed(), "injection", "true"),
        escaped,
    ] {
        for option in [None, Some("--fail-on-block")] {
            let hosts = Hosts::new(BOTH).unwrap();
            hosts.answers(reply.clone());
            let stderr = failure(&hosts.run(hosts.scan(&STRICT).args(option)), 1);
            assert!(stderr.contains("the scan failed"), "{stderr}");
            assert!(
                stderr.contains("nobody knows whether it was scanned"),
                "{stderr}"
            );
            hosts.done();
        }
    }
}

/// The server gets one request, whatever it answers. The text of an error may repeat the prompt.
#[test]
fn a_refused_scan_is_not_repeated() {
    for (status, why, is_unknown) in [
        (400, "returned an error (HTTP 400)", false),
        (401, "did not accept the scanner API key or token", false),
        (403, "did not accept the scanner API key or token", false),
        (429, "returned an error (HTTP 429)", false),
        (500, "returned an error (HTTP 500)", true),
        (503, "returned an error (HTTP 503)", true),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        let answer = json!({"error": {"message": PROMPT}, "action": "allow"});
        hosts.answers(Reply::json(status, answer).header("retry-after", "0"));
        let stderr = failure(&hosts.run(hosts.scan(&STRICT)), 1);
        assert!(stderr.contains("the scan failed"), "{stderr}");
        assert!(stderr.contains(why), "{stderr}");
        assert_eq!(stderr.contains("nobody knows"), is_unknown, "{stderr}");
        hosts.done();
    }
}

/// The connection ends without an answer, or in the middle of one that starts well.
#[test]
fn a_lost_answer_says_that_nobody_knows() {
    let whole = verdict("allow").to_string();
    let cut = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{whole}",
        whole.len() + 1
    );
    for answer in ["", &cut] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let answer = answer.to_owned();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut chunk = [0; 4096];
            while !String::from_utf8_lossy(&received).contains("lichen") {
                let length = stream.read(&mut chunk).unwrap();
                assert_ne!(length, 0);
                received.extend_from_slice(&chunk[..length]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            drop(stream);
            // Nothing asks again.
            listener.set_nonblocking(true).unwrap();
            thread::sleep(Duration::from_secs(2));
            assert!(listener.accept().is_err());
        });
        let hosts = Hosts::new(BOTH).unwrap();
        hosts
            .register(BOTH, &hosts.others.token_url(), &url)
            .unwrap();
        let stderr = failure(&hosts.run(hosts.scan(&STRICT).args(["--fail-on-block"])), 1);
        assert!(
            stderr.contains("nobody knows whether it was scanned"),
            "{stderr}"
        );
        server.join().unwrap();
        hosts.done();
    }
}

#[test]
fn an_interrupted_scan_says_that_nobody_knows() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts.answers(Reply::stall());
    let running = hosts.scan(&STRICT).start().unwrap();
    hosts
        .scanner
        .wait_for_requests(1, Duration::from_secs(20))
        .unwrap();
    running.signal(Signal::Interrupt).unwrap();
    let run = running.finish().unwrap();
    hosts.keeps_private(&run);
    let stderr = failure(&run, 130);
    assert!(
        stderr.contains("nobody knows whether it was scanned"),
        "{stderr}"
    );
    hosts.done();
}

/// Each kind of credential alone and both together, and nothing else: the scanner gets no other header, and
/// the other host gets no request at all, not even for an access token.
#[test]
fn the_scanner_gets_only_its_own_credentials() {
    for (credentials, expect, own) in [
        (
            BOTH,
            asked(json!({"prompt": PROMPT})),
            &["authorization", "x-pan-token", "x-payload-hash"][..],
        ),
        (
            ONLY_KEY,
            request(json!({"prompt": PROMPT})).header("x-pan-token", KEY),
            &["x-pan-token", "x-payload-hash"],
        ),
        (
            ONLY_TOKEN,
            request(json!({"prompt": PROMPT})).bearer(TOKEN),
            &["authorization"],
        ),
    ] {
        let hosts = Hosts::new(credentials).unwrap();
        hosts.scanner.expect(expect, Reply::json(200, allowed()));
        data(&hosts.run(hosts.scan(&STRICT).args(["--output", "json"])));
        let requests = hosts.scanner.requests();
        let mut names: Vec<_> = requests[0].header_names().to_vec();
        names.retain(|name| {
            ![
                "accept",
                "accept-encoding",
                "content-length",
                "content-type",
                "host",
                "service-name",
                "user-agent",
            ]
            .contains(&name.as_str())
        });
        names.sort();
        assert_eq!(names, own);
        hosts.done();
    }
}

#[test]
fn no_other_host_gets_the_credentials_of_the_scanner() {
    let hosts = Hosts::new(BOTH).unwrap();
    let bearer = &hosts.tenant.access_token;
    for args in [
        &["airs", "runtime", "deployment-profiles", "list"][..],
        &["doctor"],
    ] {
        hosts.others.expect_token(&hosts.tenant);
        let (path, answer) = if args.len() == 1 {
            ("/tenancy/v1/tenant_service_groups", json!({"items": []}))
        } else {
            (
                "/aisec/v1/mgmt/deploymentprofiles",
                json!({"deployment_profiles": [], "status": "success"}),
            )
        };
        hosts
            .others
            .expect(Expect::get(path).bearer(bearer), Reply::json(200, answer));
        let run = hosts.run(
            Runner::new(&hosts.sandbox, SCM)
                .args(args)
                .args(["--debug"]),
        );
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    for request in hosts.others.requests() {
        for name in request.header_names() {
            assert!(
                !["x-pan-token", "x-payload-hash", "x-portkey-api-key"].contains(&name.as_str())
            );
        }
    }
    hosts.done();
}

/// In both directions between the two hosts.
#[test]
fn a_redirect_takes_no_credential_to_another_host() {
    for status in [301, 302, 303, 307, 308] {
        let hosts = Hosts::new(BOTH).unwrap();
        let there = format!("{}{SYNC}", hosts.others.url());
        hosts.answers(Reply::empty(status).header("location", there));
        let stderr = failure(&hosts.run(hosts.scan(&STRICT)), 1);
        assert!(stderr.contains("redirect"), "{stderr}");

        hosts.others.expect_token(&hosts.tenant);
        hosts.others.expect(
            Expect::get("/aisec/v1/mgmt/deploymentprofiles").bearer(&hosts.tenant.access_token),
            Reply::empty(status).header("location", format!("{}/there", hosts.scanner.url())),
        );
        let list = ["airs", "runtime", "deployment-profiles", "list", "--debug"];
        failure(&hosts.run(Runner::new(&hosts.sandbox, SCM).args(list)), 1);
        hosts.done();
    }
}

/// Nothing listens at the first, and a proxy would get what is sent to the second, which every command that
/// signs in refuses.
#[test]
fn a_scan_needs_no_token_endpoint() {
    for token in ["http://127.0.0.1:1/token", "http://127.0.0.2:9/token"] {
        let hosts = Hosts::new(BOTH).unwrap();
        hosts.register(BOTH, token, &hosts.scanner.url()).unwrap();
        hosts.answers(Reply::json(200, allowed()));
        data(&hosts.run(hosts.scan(&STRICT).args(["--output", "json"])));
        hosts.done();
    }
}

#[test]
fn a_proxy_never_gets_the_credentials_of_an_http_scanner() {
    let hosts = Hosts::new(BOTH).unwrap();
    hosts
        .register(BOTH, &hosts.others.token_url(), "http://127.0.0.2:9")
        .unwrap();
    let stderr = failure(&hosts.run(hosts.scan(&STRICT)), 1);
    assert!(stderr.contains("add 127.0.0.2 to NO_PROXY"), "{stderr}");
    hosts.done();
}

#[test]
fn a_tenant_without_a_scanner_credential_is_an_error_before_any_request() {
    let hosts = Hosts::new("inference.api_key = \"made-up-infer-key\"\n").unwrap();
    let stderr = failure(&hosts.run(hosts.scan(&STRICT)), 1);
    for part in [
        "`scm tenant update lab`",
        "`--scanner-api-key-prompt`",
        "`--scanner-api-token-prompt`",
        "`-file`",
        "`-stdin`",
    ] {
        assert!(stderr.contains(part), "{stderr}");
    }
    let airs = Runner::new(&hosts.sandbox, SCM)
        .through_airs_link()
        .args(["runtime", "scan"])
        .args(STRICT);
    let stderr = failure(&hosts.run(airs), 1);
    assert!(stderr.contains("`airs tenant update lab`"), "{stderr}");
    hosts.done();
}

/// The text is sent as it is, with its line ending.
#[test]
fn a_prompt_and_a_response_come_from_files_or_standard_input() {
    let (prompt, answer) = (
        format!("{PROMPT}\n"),
        format!("\u{feff}{ANSWER} \"é\"\r\n\n"),
    );
    for (args, stdin, contents) in [
        (&["--prompt-file", "p"][..], "", json!({"prompt": prompt})),
        (&["--prompt-file", "-"], &*prompt, json!({"prompt": prompt})),
        (
            &["--response-file", "r"],
            &*prompt,
            json!({"response": answer}),
        ),
        (
            &["--response-file", "-"],
            &*answer,
            json!({"response": answer}),
        ),
        (
            &["--prompt-file", "p", "--response-file", "-"],
            &*answer,
            json!({"prompt": prompt, "response": answer}),
        ),
        (
            &["--response-file", "r", "--", PROMPT],
            "",
            json!({"prompt": PROMPT, "response": answer}),
        ),
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        fs::write(hosts.sandbox.home().join("p"), &prompt).unwrap();
        fs::write(hosts.sandbox.home().join("r"), &answer).unwrap();
        hosts
            .scanner
            .expect(asked(contents), Reply::json(200, allowed()));
        let scan = hosts
            .scan(&["--profile", "strict", "--output", "json"])
            .args(args);
        assert_eq!(data(&hosts.run(scan.stdin(stdin))), allowed(), "{args:?}");
        hosts.done();
    }
}

/// After `--`, a prompt is a prompt, also one that is spelled like an old flag.
#[test]
fn a_prompt_that_looks_like_a_flag() {
    for prompt in [
        "--fail-on-block",
        "--scanner",
        "--response=lichen",
        "--help",
    ] {
        let hosts = Hosts::new(BOTH).unwrap();
        hosts.scanner.expect(
            asked(json!({"prompt": prompt})),
            Reply::json(200, allowed()),
        );
        let scan = hosts.scan(&["--profile", "strict", "--output", "json", "--", prompt]);
        data(&hosts.run(scan));
        hosts.done();
    }
}

#[test]
fn a_profile_by_its_id_and_a_session() {
    let hosts = Hosts::new(BOTH).unwrap();
    let args = [
        "--profile",
        PROFILE_ID,
        "--session-id",
        "walk-3",
        "--output",
        "json",
        PROMPT,
    ];
    let expect = || {
        Expect::post(SYNC)
            .bearer(TOKEN)
            .header("x-pan-token", KEY)
            .json(json!({
                "ai_profile": {"profile_id": PROFILE_ID}, "session_id": "walk-3",
                "contents": [{"prompt": PROMPT}],
            }))
    };
    // The service may spell the ID in another way, and names the profile as well.
    let ids = json!({"profile_id": PROFILE_ID.to_uppercase(), "session_id": "walk-3"});
    let answer = with("allow", ids);
    hosts
        .scanner
        .expect(expect(), Reply::json(200, answer.clone()));
    let run = done(hosts.scan(&args).run());
    assert_eq!(data(&run), answer);

    for (other, what) in [
        (json!({"profile_id": SCAN_ID}), "another profile"),
        (json!({"session_id": "walk-4"}), "another session"),
    ] {
        hosts
            .scanner
            .expect(expect(), Reply::json(200, with("allow", other)));
        let stderr = failure(&hosts.run(hosts.scan(&args)), 1);
        assert!(stderr.contains(what), "{stderr}");
    }
    hosts.done();
}

/// The service sends the prompt back, with marks over what it found in it.
#[test]
fn what_was_scanned_is_hidden_in_the_answer() {
    for format in ["json", "pretty", "table"] {
        let hosts = Hosts::new(BOTH).unwrap();
        let found = json!([{"pattern": "Colour", "locations": [[4, 9]]}]);
        let mut answer = with(
            "allow",
            json!({
                "prompt": PROMPT,
                "prompt_masked_data": {"data": MASKED, "pattern_detections": found},
                "response_masked_data": {"data": ANSWER},
                "user_id": "orange@example.com",
                "user_ip": "192.0.2.7",
                "api_key": "made-up-lichen-key",
            }),
        );
        hosts.answers(Reply::json(200, answer.clone()));
        let run = hosts.run(hosts.scan(&STRICT).args(["--output", format]));
        assert_eq!(run.code(), Some(0));
        assert!(
            run.stderr_text().contains("may be private"),
            "{}",
            run.stderr_text()
        );
        if format == "json" {
            answer["prompt"] = "[hidden]".into();
            answer["prompt_masked_data"]["data"] = "[hidden]".into();
            answer["response_masked_data"]["data"] = "[hidden]".into();
            answer["user_id"] = "[hidden]".into();
            answer["user_ip"] = "[hidden]".into();
            answer["api_key"] = "[redacted]".into();
            assert_eq!(data(&run), answer);
        }
        hosts.done();
    }
}

#[test]
fn a_text_that_cannot_be_scanned_is_refused_before_any_request() {
    let hosts = Hosts::new(BOTH).unwrap();
    let write =
        |name: &str, bytes: &[u8]| fs::write(hosts.sandbox.home().join(name), bytes).unwrap();
    let limit = 2 * 1024 * 1024;
    write("empty", b"");
    write("blank", b" \n\t\n");
    write("binary", b"lichen \xff");
    write("long", &vec![b'x'; limit + 1]);
    for flag in ["--prompt-file", "--response-file"] {
        for (file, why) in [
            ("empty", "is blank"),
            ("blank", "is blank"),
            ("binary", "not valid UTF-8"),
            ("long", "2 MiB"),
            ("lichen-missing", "cannot be read"),
        ] {
            let args = ["--profile", "strict", flag, file];
            let stderr = failure(&hosts.run(hosts.scan(&args)), 1);
            assert!(stderr.contains(why), "{stderr}");
            assert!(stderr.contains(&format!("`{flag}`")), "{stderr}");
        }
        // One that is missing fails also if the other is fine.
        let args = ["--profile", "strict", flag, "-"];
        assert!(failure(&hosts.run(hosts.scan(&args)), 1).contains("is blank"));
    }
    write("long", &vec![b'x'; limit]);
    let longest = String::from_utf8(vec![b'x'; limit]).unwrap();
    hosts.scanner.expect(
        asked(json!({"prompt": longest})),
        Reply::json(200, allowed()),
    );
    let args = [
        "--profile",
        "strict",
        "--prompt-file",
        "long",
        "--output",
        "json",
    ];
    data(&hosts.run(hosts.scan(&args)));
    hosts.done();
}

/// In JSON, a control character takes six bytes. The answer may repeat both texts.
#[test]
fn the_longest_texts_can_be_scanned_whatever_is_in_them() {
    let hosts = Hosts::new(BOTH).unwrap();
    let longest = "\u{1}".repeat(2 * 1024 * 1024);
    fs::write(hosts.sandbox.home().join("long"), &longest).unwrap();
    let mut answer = with(
        "allow",
        json!({"prompt_masked_data": {"data": longest}, "response_masked_data": {"data": longest}}),
    );
    hosts.scanner.expect(
        asked(json!({"prompt": longest, "response": longest})),
        Reply::json(200, answer.clone()),
    );
    let scan = hosts.scan(&["--profile", "strict", "--output", "json"]);
    let run = hosts.run(scan.args(["--prompt-file", "long", "--response-file", "long"]));
    answer["prompt_masked_data"]["data"] = "[hidden]".into();
    answer["response_masked_data"]["data"] = "[hidden]".into();
    assert_eq!(data(&run), answer);
    hosts.done();
}

#[test]
fn a_command_that_was_typed_wrongly_repeats_nothing() {
    let hosts = Hosts::new(BOTH).unwrap();
    let profile = ["--profile", "strict"];
    for (args, why) in [
        (&[PROMPT][..], "`--profile <PROFILE>` is required"),
        (&["--profile", " ", PROMPT], "`--profile`"),
        (
            &["--session-id", "", "--profile", "strict", PROMPT],
            "`--session-id`",
        ),
        (&profile, "`--prompt-file`"),
        (&["--profile", "strict", ""], "the prompt is blank"),
        (&["--profile", "strict", " \n"], "the prompt is blank"),
        // It could be meant as standard input, or as a prompt.
        (&["--profile", "strict", "-"], "`--prompt-file -`"),
        (
            &["--profile", "strict", PROMPT, "orange"],
            "unexpected argument",
        ),
        (&["--profile", "strict", "--lichen"], "unexpected argument"),
        (
            &["--profile", "strict", "--prompt-file", "p", PROMPT],
            "cannot be used",
        ),
        (
            &[
                "--profile",
                "strict",
                "--prompt-file",
                "-",
                "--response-file",
                "-",
            ],
            "standard input",
        ),
    ] {
        // What is piped in is not scanned unless a flag says so.
        let stderr = failure(&hosts.run(hosts.scan(args).stdin(PROMPT)), 2);
        assert!(stderr.contains(why), "{args:?}: {stderr}");
    }
    hosts.done();
}

#[test]
fn help_says_what_a_script_has_to_know() {
    let hosts = Hosts::new(BOTH).unwrap();
    let help = done(hosts.scan(&["--help"]).run());
    let help = help
        .stdout_text()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for part in [
        "other users of this machine",
        "`--prompt-file -`",
        "exit code is 0",
        "standard output is empty",
        "not repeat",
    ] {
        assert!(help.contains(part), "{part}: {help}");
    }
    hosts.done();
}
