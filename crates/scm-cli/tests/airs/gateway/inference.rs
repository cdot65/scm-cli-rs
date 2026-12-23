//! `scm airs gateway inference`: one request to a model through the AI Gateway. It goes to a host of the customer
//! with a key of its own, and is billed. Every run here has a debug trace, which must not have what was asked or
//! answered.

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

mod stream;

const KEY: &str = "made-up-gateway-key";
const SCAN_KEY: &str = "made-up-other-key";
const PROMPT: &str = "How high does the marmot whistle?";
const BILLED: &str = "may have been billed";

/// Each command that takes a text, with what it needs beside it, its path and an answer that is whole.
const TEXT_COMMANDS: [&str; 5] = [
    "chat",
    "responses",
    "messages",
    "count-tokens",
    "embeddings",
];

/// Two servers: the gateway, and one that stands for every other host of the tenant.
struct Hosts {
    sandbox: Sandbox,
    gateway: Fixture,
    others: Fixture,
    tenant: TestTenant,
}

impl Hosts {
    fn new() -> Self {
        done(Self::start())
    }

    fn start() -> Result<Self, HarnessError> {
        let (gateway, others) = (Fixture::start()?, Fixture::start()?);
        let tenant = others.tenant();
        let hosts = Self {
            sandbox: Sandbox::new()?,
            gateway,
            others,
            tenant,
        };
        for fixture in [&hosts.gateway, &hosts.others] {
            for secret in [KEY, SCAN_KEY, &hosts.tenant.client_secret] {
                fixture.secret(secret);
            }
        }
        hosts.register(
            &format!("inference.api_key = \"{KEY}\"\n"),
            Some(&format!("{}/v1", hosts.gateway.url())),
        )?;
        Ok(hosts)
    }

    fn register(&self, key: &str, endpoint: Option<&str>) -> Result<(), HarnessError> {
        let (tenant, others) = (&self.tenant, self.others.url());
        let endpoint = endpoint.map(|url| format!("inference = \"{url}\"\n"));
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             scanner.api_key = \"{SCAN_KEY}\"\n{key}[endpoints]\ntoken = \"{}\"\napps = \"{others}\"\n\
             sase = \"{others}\"\nstrata = \"{others}\"\ndlp = \"{others}\"\nscanner = \"{others}\"\n{}",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            self.others.token_url(),
            endpoint.unwrap_or_default(),
        );
        self.sandbox.write_config("tenants/lab.toml", file)?;
        self.sandbox.write_config("selected-tenant", "lab\n")?;
        Ok(())
    }

    fn infer(&self, args: &[&str]) -> Runner<'_> {
        Runner::new(&self.sandbox, SCM)
            .args(["airs", "gateway", "inference", "--debug"])
            .args(args)
    }

    /// A command with a prompt and all that it needs.
    fn ask(&self, command: &str, more: &[&str]) -> Runner<'_> {
        let mut args = vec![command, "--model", "burrow/alpine-1"];
        if command == "messages" {
            args.extend(["--max-tokens", "40"]);
        }
        args.extend(more);
        args.push(PROMPT);
        self.infer(&args)
    }

    /// Runs it, and looks for credentials everywhere, and for private words where only a data stream may have them.
    #[track_caller]
    fn run(&self, runner: Runner<'_>) -> Run {
        let run = done(runner.run());
        self.keeps_private(&run);
        run
    }

    #[track_caller]
    fn keeps_private(&self, run: &Run) {
        let mut hidden = vec![run.stderr_text().into_owned()];
        let traces = self.sandbox.home().join(".local/state/scm-cli/traces");
        for trace in fs::read_dir(traces).into_iter().flatten().flatten() {
            hidden.push(fs::read_to_string(trace.path()).unwrap_or_else(|error| panic!("{error}")));
        }
        for text in &hidden {
            for private in ["marmot", "whistle", "burrow"] {
                assert!(!text.contains(private), "{text}");
            }
        }
        hidden.push(run.stdout_text().into_owned());
        for secret in [KEY, SCAN_KEY, &self.tenant.client_secret] {
            for text in &hidden {
                assert!(!text.contains(secret), "{text}");
            }
        }
    }

    fn file(&self, name: &str, text: impl AsRef<[u8]>) {
        fs::write(self.sandbox.home().join(name), text).unwrap_or_else(|error| panic!("{error}"));
    }

    /// Ends the test: each server got what was expected and nothing else.
    #[track_caller]
    fn done(self) {
        done(self.gateway.verify());
        done(self.others.verify());
    }
}

fn path(command: &str) -> &'static str {
    match command {
        "chat" => "/v1/chat/completions",
        "responses" => "/v1/responses",
        "messages" => "/v1/messages",
        "count-tokens" => "/v1/messages/count_tokens",
        "embeddings" => "/v1/embeddings",
        _ => "/v1/decisions",
    }
}

/// What is sent for [`Hosts::ask`].
fn body(command: &str) -> Value {
    let messages = json!([{"role": "user", "content": PROMPT}]);
    let mut body = match command {
        "chat" | "count-tokens" => json!({"messages": messages}),
        "messages" => json!({"messages": messages, "max_tokens": 40}),
        "responses" => json!({"input": PROMPT, "store": false}),
        _ => json!({"input": PROMPT}),
    };
    body["model"] = "burrow/alpine-1".into();
    body
}

fn request(command: &str) -> Expect {
    Expect::post(path(command)).header("x-portkey-api-key", KEY)
}

fn asked(command: &str) -> Expect {
    request(command).json(body(command))
}

fn chat(text: Value, end: &str) -> Value {
    json!({
        "id": "c-9", "object": "chat.completion", "created": 1_900_000_000, "model": "alpine-1",
        "choices": [{
            "index": 0, "finish_reason": end, "logprobs": null,
            "message": {"role": "assistant", "content": text},
        }],
        "usage": {"prompt_tokens": 8, "completion_tokens": 5, "total_tokens": 13}, "tide": "low",
    })
}

fn response(status: &str, output: Value) -> Value {
    json!({
        "id": "r-9", "object": "response", "status": status, "created_at": 1_900_000_000, "model": "alpine-1",
        "error": null, "incomplete_details": null, "instructions": null, "metadata": null, "output": output,
        "parallel_tool_calls": true, "temperature": null, "top_p": null, "tool_choice": "auto", "tools": [],
    })
}

fn output(text: &str) -> Value {
    json!([{
        "id": "m-1", "type": "message", "role": "assistant", "status": "completed",
        "content": [{"type": "output_text", "text": text, "annotations": []}],
    }])
}

fn message(content: Value, end: &str) -> Value {
    json!({
        "id": "a-9", "type": "message", "role": "assistant", "model": "alpine-1", "content": content,
        "stop_reason": end, "stop_sequence": null, "usage": {"input_tokens": 8, "output_tokens": 5},
    })
}

fn text_block(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

/// A whole answer with this text, if the command has any.
fn answer(command: &str, text: &str) -> Value {
    match command {
        "chat" => chat(text.into(), "stop"),
        "responses" => response("completed", output(text)),
        "messages" => message(json!([text_block(text)]), "end_turn"),
        "count-tokens" => json!({"input_tokens": 11}),
        "embeddings" => json!({
            "object": "list", "model": "alpine-1", "usage": {"prompt_tokens": 8, "total_tokens": 8},
            "data": [{"object": "embedding", "index": 0, "embedding": [0.25, -0.5, 1.75]}],
        }),
        _ => json!({
            "model": "alpine-1", "provider": "burrow", "usage": {"input_tokens": 9, "output_tokens": 2},
            "answers": {
                "is_calm": {"type": "noul", "noul": 0.875},
                "season": {
                    "type": "choice", "choice": "summer", "confidence": 0.75,
                    "probabilities": {"summer": 0.75, "winter": 0.25},
                },
                "snow": {"type": "score", "score": 3, "confidence": 0.5, "probabilities": {"3": 0.5, "4": 0.5}},
            },
        }),
    }
}

fn questions() -> Value {
    json!({
        "model": "burrow/alpine-1", "state": "The marmot sleeps",
        "questions": {
            "is_calm": {"type": "noul", "instructions": "Is it calm?"},
            "season": {"type": "choice", "instructions": "Which season?", "criteria": ["summer", "winter"]},
            "snow": {"type": "score", "instructions": "How much snow?"},
        },
    })
}

/// The exact body, the key and no other credential. The other host is not even asked for a token.
#[test]
fn each_command_sends_one_request_with_the_key_alone() {
    let hosts = Hosts::new();
    hosts.file("q.json", questions().to_string());
    for command in TEXT_COMMANDS.into_iter().chain(["decisions"]) {
        let whole = answer(command, "Quite high");
        let expect = if command == "decisions" {
            request(command).json(questions())
        } else {
            asked(command)
        };
        hosts
            .gateway
            .expect(expect, Reply::json(200, whole.clone()));
        let runner = if command == "decisions" {
            hosts.infer(&[command, "--file", "q.json"])
        } else {
            hosts.ask(command, &[])
        };
        let run = hosts.run(runner.args(["--output", "json"]));
        assert_eq!(data(&run), whole, "{command}");
    }
    for request in hosts.gateway.requests() {
        let mut names = request.header_names().to_vec();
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
        assert_eq!(names, ["x-portkey-api-key"]);
    }
    hosts.done();
}

#[test]
fn no_other_host_gets_the_key() {
    let hosts = Hosts::new();
    hosts.others.expect_token(&hosts.tenant);
    hosts.others.expect(
        Expect::get("/tenancy/v1/tenant_service_groups").bearer(&hosts.tenant.access_token),
        Reply::json(200, json!({"items": []})),
    );
    let run = hosts.run(Runner::new(&hosts.sandbox, SCM).args(["doctor", "--debug"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    for request in hosts.others.requests() {
        assert!(
            !request
                .header_names()
                .contains(&"x-portkey-api-key".to_owned())
        );
    }
    for status in [301, 302, 303, 307, 308] {
        let there = format!("{}/v1/chat/completions", hosts.others.url());
        hosts.gateway.expect(
            asked("chat"),
            Reply::empty(status).header("location", there),
        );
        let stderr = failure(&hosts.run(hosts.ask("chat", &[])), 1);
        assert!(
            stderr.contains("redirect") && stderr.contains(BILLED),
            "{stderr}"
        );
    }
    hosts.done();
}

/// Lines stay lines, and nothing else can reach the terminal. JSON has the text as it came.
#[test]
fn the_text_is_shown_as_it_is_without_control_characters() {
    let text = "First line\r\n\tsecond \u{1b}[2J\u{9b}31m\rover\u{202e}\u{7}\n\nlast é 東京";
    let shown = "First line\n\tsecond \\u{1b}[2J\\u{9b}31m\\rover\\u{202e}\\u{7}\n\nlast é 東京\n";
    let hosts = Hosts::new();
    for command in ["chat", "responses", "messages"] {
        let whole = answer(command, text);
        for format in ["pretty", "table", "json"] {
            hosts
                .gateway
                .expect(asked(command), Reply::json(200, whole.clone()));
            let run = hosts.run(hosts.ask(command, &["--output", format]));
            if format == "json" {
                assert_eq!(data(&run), whole);
            } else {
                assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
                assert_eq!(run.stdout_text(), shown, "{command}");
            }
        }
    }
    // A line ending at the end is not doubled, and a long text is not cut.
    let long = format!("{}\n", "la ".repeat(5_000));
    hosts
        .gateway
        .expect(asked("chat"), Reply::json(200, answer("chat", &long)));
    assert_eq!(
        hosts.run(hosts.ask("chat", &[])).stdout_text(),
        long.as_str()
    );
    hosts.done();
}

/// The answer may repeat a secret of the tenant. But `token` is a word of the model here, and no secret.
#[test]
fn a_known_secret_is_hidden_and_a_token_is_not() {
    let hosts = Hosts::new();
    let text = format!("Psst: {KEY} and {}", hosts.tenant.client_secret);
    let mut whole = chat(text.as_str().into(), "stop");
    whole["choices"][0]["logprobs"] = json!({"content": [{
        "token": "Psst", "logprob": -0.5, "bytes": null, "top_logprobs": [],
    }]});
    whole["choices"][0]["message"]["secret"] = "a riddle".into();
    for format in ["json", "pretty"] {
        hosts
            .gateway
            .expect(asked("chat"), Reply::json(200, whole.clone()));
        let run = hosts.run(hosts.ask("chat", &["--output", format]));
        if format == "json" {
            let mut expected = whole.clone();
            expected["choices"][0]["message"]["content"] = "Psst: [redacted] and [redacted]".into();
            assert_eq!(data(&run), expected);
        } else {
            assert_eq!(run.stdout_text(), "Psst: [redacted] and [redacted]\n");
        }
    }
    hosts.done();
}

/// HTTP 200 does not say that the answer is whole. What there is of it is shown, because it was billed.
#[test]
fn an_answer_that_is_not_whole_is_shown_and_exits_1() {
    let mut failed = response("failed", json!([]));
    failed["error"] = json!({"code": "server_error", "message": "The marmot left"});
    let mut cut = response("incomplete", output("Quite"));
    cut["incomplete_details"] = json!({"reason": "max_output_tokens"});
    let mut filtered = cut.clone();
    filtered["incomplete_details"] = json!({"reason": "content_filter"});
    let mut endless = message(json!([text_block("Quite")]), "end_turn");
    endless.as_object_mut().unwrap().remove("stop_reason");
    let mut half = response("completed", output("Quite"));
    half["output"][0]["status"] = "incomplete".into();
    let refusal = json!([{
        "id": "m-1", "type": "message", "role": "assistant", "status": "completed",
        "content": [{"type": "refusal", "refusal": "Quite"}],
    }]);
    let mut declined = chat(Value::Null, "stop");
    declined["choices"][0]["message"]["refusal"] = "Quite".into();
    let mut none = chat("".into(), "stop");
    none["choices"] = json!([]);
    for (command, answer, text, why) in [
        (
            "chat",
            chat("Quite".into(), "length"),
            "Quite\n",
            "maximum number of tokens",
        ),
        (
            "chat",
            chat("Quite".into(), "content_filter"),
            "Quite\n",
            "content filter",
        ),
        (
            "chat",
            chat("Quite".into(), "marmot"),
            "Quite\n",
            "does not know",
        ),
        ("chat", chat("".into(), "stop"), "", "has no text"),
        ("chat", chat(Value::Null, "stop"), "", "has no text"),
        ("chat", none, "", "has no text"),
        ("chat", declined, "Quite\n", "the model refused"),
        ("responses", failed, "", "failed (`server_error`)"),
        ("responses", cut, "Quite\n", "maximum number of tokens"),
        ("responses", filtered, "Quite\n", "content filter"),
        (
            "responses",
            response("in_progress", output("Quite")),
            "Quite\n",
            "not finished",
        ),
        (
            "responses",
            response("whistle", output("Quite")),
            "Quite\n",
            "does not know",
        ),
        ("responses", half, "Quite\n", "not finished"),
        (
            "responses",
            response("completed", refusal),
            "Quite\n",
            "the model refused",
        ),
        (
            "responses",
            response("completed", json!([])),
            "",
            "has no text",
        ),
        (
            "messages",
            message(json!([text_block("Quite")]), "max_tokens"),
            "Quite\n",
            "maximum number of tokens",
        ),
        (
            "messages",
            message(json!([text_block("Quite")]), "pause_turn"),
            "Quite\n",
            "not finished",
        ),
        (
            "messages",
            message(json!([text_block("Quite")]), "refusal"),
            "Quite\n",
            "the model refused",
        ),
        ("messages", endless, "Quite\n", "does not say"),
        (
            "messages",
            message(json!([]), "end_turn"),
            "",
            "has no text",
        ),
        ("messages", json!({}), "", "does not say"),
        ("count-tokens", json!({}), "Input tokens: -\n", "no number"),
    ] {
        let hosts = Hosts::new();
        for format in ["pretty", "json"] {
            hosts
                .gateway
                .expect(asked(command), Reply::json(200, answer.clone()));
            let run = hosts.run(hosts.ask(command, &["--output", format]));
            let stderr = run.stderr_text();
            assert_eq!(run.code(), Some(1), "{answer}: {stderr}");
            assert!(
                stderr.contains(why) && stderr.contains(BILLED),
                "{answer}: {stderr}"
            );
            if format == "json" {
                assert_eq!(
                    serde_json::from_slice::<Value>(run.stdout()).unwrap(),
                    answer
                );
            } else {
                assert_eq!(run.stdout_text(), text, "{answer}");
            }
        }
        hosts.done();
    }
}

#[test]
fn several_choices_and_tool_calls() {
    let call = json!({"id": "t-1", "type": "function", "function": {
        "name": "climb", "arguments": "{\"to\":\"ridge\u{1b}\"}",
    }});
    let mut several = chat("One\ntwo".into(), "stop");
    let mut second = several["choices"][0].clone();
    second["index"] = 1.into();
    second["finish_reason"] = "tool_calls".into();
    second["message"] = json!({"role": "assistant", "content": null, "tool_calls": [call]});
    several["choices"].as_array_mut().unwrap().push(second);
    let mut one_cut = several.clone();
    one_cut["choices"][0]["finish_reason"] = "length".into();
    let mut items = output("One");
    items.as_array_mut().unwrap().extend([
        json!({"type": "reasoning", "id": "g-1", "summary": []}),
        json!({"type": "function_call", "call_id": "t-1", "name": "climb", "arguments": "{}"}),
        output("Two")[0].clone(),
    ]);
    let blocks = json!([
        {"type": "thinking", "thinking": "a marmot", "signature": "x"},
        text_block("One "), text_block("two"),
        {"type": "tool_use", "id": "t-1", "name": "climb", "input": {"to": "ridge"}},
    ]);
    let hosts = Hosts::new();
    for (command, answer, text, code, other_parts) in [
        (
            "chat",
            several,
            "Choice 0:\nOne\ntwo\n\nChoice 1:\nTool call: climb {\"to\":\"ridge\\u{1b}\"}\n",
            0,
            false,
        ),
        (
            "chat",
            one_cut,
            "Choice 0:\nOne\ntwo\n\nChoice 1:\nTool call: climb {\"to\":\"ridge\\u{1b}\"}\n",
            1,
            false,
        ),
        (
            "responses",
            response("completed", items),
            "One\nTwo\nTool call: climb {}\n",
            0,
            true,
        ),
        (
            "messages",
            message(blocks, "tool_use"),
            "One two\nTool call: climb {\"to\":\"ridge\"}\n",
            0,
            true,
        ),
    ] {
        hosts
            .gateway
            .expect(asked(command), Reply::json(200, answer));
        let run = hosts.run(hosts.ask(command, &[]));
        assert_eq!(run.code(), Some(code), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), text);
        assert_eq!(
            run.stderr_text().contains("`--output json`"),
            other_parts,
            "{}",
            run.stderr_text()
        );
    }
    hosts.done();
}

/// The AI Gateway uses two statuses of its own. With 246 it lets through what a guardrail found, with 446 it
/// refuses.
#[test]
fn a_guardrail_that_failed_is_never_a_success() {
    let hosts = Hosts::new();
    let mut found = answer("chat", "Quite high");
    found["hook_results"] = json!({"after_request_hooks": [{"verdict": false, "id": "marmot"}]});
    hosts
        .gateway
        .expect(asked("chat"), Reply::json(246, found.clone()));
    let run = hosts.run(hosts.ask("chat", &["--output", "json"]));
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("guardrail") && stderr.contains("HTTP 246") && stderr.contains(BILLED),
        "{stderr}"
    );
    assert_eq!(
        serde_json::from_slice::<Value>(run.stdout()).unwrap(),
        found
    );

    hosts.gateway.expect(asked("chat"), Reply::json(446, found));
    let stderr = failure(&hosts.run(hosts.ask("chat", &[])), 1);
    assert!(
        stderr.contains("guardrail") && stderr.contains("HTTP 446") && stderr.contains(BILLED),
        "{stderr}"
    );
    hosts.done();
}

/// The gateway gets one request, whatever it answers, and no error repeats its text.
#[test]
fn a_refused_request_is_not_repeated() {
    for command in TEXT_COMMANDS {
        let hosts = Hosts::new();
        for (status, why) in [
            (400, "returned an error (HTTP 400)"),
            (401, "`scm tenant update lab`"),
            (403, "`scm tenant update lab`"),
            (429, "returned an error (HTTP 429)"),
            (500, "returned an error (HTTP 500)"),
            (503, "returned an error (HTTP 503)"),
        ] {
            let refused = json!({"error": {"message": PROMPT, "code": "AB03"}});
            hosts.gateway.expect(
                asked(command),
                Reply::json(status, refused).header("retry-after", "0"),
            );
            let stderr = failure(&hosts.run(hosts.ask(command, &[])), 1);
            assert!(stderr.contains(why), "{stderr}");
            assert!(stderr.contains(BILLED), "{stderr}");
            assert!(!stderr.contains("service account"), "{stderr}");
        }
        for unreadable in [
            Reply::empty(200).body("Quite high"),
            Reply::json(200, json!(["marmot"])),
        ] {
            hosts.gateway.expect(asked(command), unreadable);
            let stderr = failure(&hosts.run(hosts.ask(command, &[])), 1);
            assert!(stderr.contains(BILLED), "{stderr}");
        }
        hosts.done();
    }
}

/// The connection ends without an answer, or in the middle of one that starts well.
#[test]
fn a_lost_answer_says_that_it_may_have_been_billed() {
    let whole = answer("chat", "Quite high").to_string();
    let cut = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{whole}",
        whole.len() + 1
    );
    for answer in [String::new(), cut] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut chunk = [0; 4096];
            while !String::from_utf8_lossy(&received).contains("marmot") {
                let length = stream.read(&mut chunk).unwrap();
                assert_ne!(length, 0);
                received.extend_from_slice(&chunk[..length]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            listener
        });
        let hosts = Hosts::new();
        hosts
            .register(&format!("inference.api_key = \"{KEY}\"\n"), Some(&url))
            .unwrap();
        let stderr = failure(&hosts.run(hosts.ask("chat", &[])), 1);
        assert!(stderr.contains(BILLED), "{stderr}");
        // The program has ended, so whatever it sent is there.
        let listener = server.join().unwrap();
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err());
        hosts.done();
    }
}

#[test]
fn an_interrupted_request_says_that_it_may_have_been_billed() {
    let hosts = Hosts::new();
    hosts.gateway.expect(asked("chat"), Reply::stall());
    let running = hosts.ask("chat", &[]).start().unwrap();
    hosts
        .gateway
        .wait_for_requests(1, Duration::from_secs(30))
        .unwrap();
    running.signal(Signal::Interrupt).unwrap();
    let run = running.finish().unwrap();
    hosts.keeps_private(&run);
    let stderr = failure(&run, 130);
    assert!(stderr.contains(BILLED), "{stderr}");
    hosts.done();
}

#[test]
fn the_time_limit_is_in_seconds() {
    let hosts = Hosts::new();
    hosts.gateway.expect(asked("chat"), Reply::stall());
    let stderr = failure(&hosts.run(hosts.ask("chat", &["--timeout", "1"])), 1);
    assert!(
        stderr.contains("`--timeout`") && stderr.contains(BILLED),
        "{stderr}"
    );
    // The last one would be a minute in milliseconds.
    for wrong in ["0", "-1", "1.5", "60000"] {
        let timeout = format!("--timeout={wrong}");
        let stderr = failure(&hosts.run(hosts.ask("chat", &[&timeout])), 2);
        assert!(stderr.contains("whole numbers from 1 to 3600"), "{stderr}");
    }
    hosts.done();
}

#[test]
fn an_endpoint_that_does_not_know_the_path() {
    for (path, hint) in [
        ("", "one `/v1` at its end"),
        ("/v1/v1", "one `/v1` at its end"),
        ("/v1/chat/completions", "one `/v1` at its end"),
        ("/v1", "the model"),
    ] {
        for status in [404, 405] {
            let hosts = Hosts::new();
            hosts
                .register(
                    &format!("inference.api_key = \"{KEY}\"\n"),
                    Some(&format!("{}{path}", hosts.gateway.url())),
                )
                .unwrap();
            hosts.gateway.expect(
                Expect::post(format!("{path}/chat/completions"))
                    .header("x-portkey-api-key", KEY)
                    .any_body(),
                Reply::json(status, json!({})),
            );
            let stderr = failure(&hosts.run(hosts.ask("chat", &[])), 1);
            assert!(stderr.contains(hint), "{path}: {stderr}");
            hosts.done();
        }
    }
    // One slash at the end changes nothing, and a gateway can have a path of its own.
    for (path, there) in [("/v1/", "/v1"), ("/ridge/v1", "/ridge/v1"), ("", "")] {
        let hosts = Hosts::new();
        hosts
            .register(
                &format!("inference.api_key = \"{KEY}\"\n"),
                Some(&format!("{}{path}", hosts.gateway.url())),
            )
            .unwrap();
        hosts.gateway.expect(
            Expect::post(format!("{there}/chat/completions"))
                .header("x-portkey-api-key", KEY)
                .json(body("chat")),
            Reply::json(200, answer("chat", "Quite high")),
        );
        let run = hosts.run(hosts.ask("chat", &[]));
        assert_eq!(run.stdout_text(), "Quite high\n", "{}", run.stderr_text());
        hosts.done();
    }
}

#[test]
fn a_tenant_that_cannot_be_used_is_an_error_before_any_request() {
    let key = format!("inference.api_key = \"{KEY}\"\n");
    for (key, endpoint, parts) in [
        (
            "",
            Some("https://infer.example/v1"),
            &["`scm tenant update lab`", "`--inference-api-key-prompt`"][..],
        ),
        (
            &key,
            None,
            &["`scm tenant update lab`", "`--inference-endpoint", "/v1"],
        ),
        (
            "",
            None,
            &["`--inference-api-key-prompt`", "`--inference-endpoint"],
        ),
        (
            "inference.api_key = \"<inference API key>\"\n",
            Some("https://infer.example/v1"),
            &["`inference.api_key`"],
        ),
        (
            &key,
            Some("<inference endpoint>"),
            &["`endpoints.inference`"],
        ),
        (
            &key,
            Some("http://infer.example/v1"),
            &["`endpoints.inference`"],
        ),
        (
            &key,
            Some("https://ann@infer.example/v1"),
            &["`endpoints.inference`"],
        ),
        (
            &key,
            Some("https://infer.example/v1?a=b"),
            &["`endpoints.inference`"],
        ),
        (&key, Some("http://127.0.0.2:9/v1"), &["NO_PROXY"]),
    ] {
        let hosts = Hosts::new();
        hosts.register(key, endpoint).unwrap();
        for dry in [&[][..], &["--dry-run"]] {
            let stderr = failure(&hosts.run(hosts.ask("chat", dry)), 1);
            for part in parts {
                assert!(stderr.contains(part), "{part}: {stderr}");
            }
            assert!(!stderr.contains("billed"), "{stderr}");
        }
        hosts.done();
    }
}

#[test]
fn a_text_comes_from_a_file_or_standard_input_as_it_is() {
    let text = format!("{PROMPT}\r\nAnd \"why\"?\n");
    for command in TEXT_COMMANDS {
        let flag = if command == "embeddings" {
            "--text-file"
        } else {
            "--prompt-file"
        };
        let hosts = Hosts::new();
        hosts.file("p", &text);
        for (from, stdin) in [("p", ""), ("-", &*text)] {
            let mut sent = body(command);
            for place in ["/messages/0/content", "/input"] {
                if let Some(place) = sent.pointer_mut(place) {
                    *place = text.as_str().into();
                }
            }
            hosts.gateway.expect(
                request(command).json(sent),
                Reply::json(200, answer(command, "Quite high")),
            );
            let mut args = vec![command, "--model", "burrow/alpine-1", flag, from];
            if command == "messages" {
                args.extend(["--max-tokens", "40"]);
            }
            let run = hosts.run(hosts.infer(&args).stdin(stdin));
            assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        }
        hosts.file("blank", " \n");
        hosts.file("binary", b"marmot \xff");
        for (file, why) in [
            ("blank", "is blank"),
            ("binary", "UTF-8"),
            ("marmot", "cannot be read"),
        ] {
            let mut args = vec![command, "--model", "m", flag, file];
            if command == "messages" {
                args.extend(["--max-tokens", "40"]);
            }
            let stderr = failure(&hosts.run(hosts.infer(&args)), 1);
            assert!(
                stderr.contains(why) && !stderr.contains("billed"),
                "{stderr}"
            );
        }
        hosts.done();
    }
}

#[test]
fn flags_become_fields_of_the_request() {
    let hosts = Hosts::new();
    for (command, args, fields) in [
        (
            "chat",
            &["--max-tokens", "7"][..],
            json!({"max_completion_tokens": 7}),
        ),
        (
            "responses",
            &["--max-tokens", "7"],
            json!({"max_output_tokens": 7}),
        ),
        (
            "messages",
            &["--system", "Be brief"],
            json!({"system": "Be brief"}),
        ),
        (
            "count-tokens",
            &["--system", "Be brief"],
            json!({"system": "Be brief"}),
        ),
        (
            "embeddings",
            &["--dimensions", "3", "--encoding", "base64"],
            json!({"dimensions": 3, "encoding_format": "base64"}),
        ),
    ] {
        let mut sent = body(command);
        for (name, value) in fields.as_object().unwrap() {
            sent[name] = value.clone();
        }
        hosts.gateway.expect(
            request(command).json(sent),
            Reply::json(200, answer(command, "Quite high")),
        );
        let run = hosts.run(hosts.ask(command, args));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    hosts.done();
}

/// A file is sent as it is. Only `responses` gets a field that is not in it, so that the service stores nothing.
#[test]
fn a_file_is_the_whole_request() {
    let hosts = Hosts::new();
    let chat_request = json!({
        "model": "burrow/alpine-1", "n": 1, "temperature": 0.5, "seed": 9_007_199_254_740_993_i64, "user": "u-1",
        "messages": [
            {"role": "system", "content": "Be brief"},
            {"role": "user", "content": [{"type": "text", "text": PROMPT}]},
        ],
        "tools": [{"type": "function", "function": {"name": "climb", "parameters": {"type": "object"}}}],
    });
    let mut stateless = body("responses");
    let mut stored = stateless.clone();
    stored["store"] = true.into();
    let mut undecided = stateless.clone();
    undecided["store"] = Value::Null;
    let complete = stateless.clone();
    stateless.as_object_mut().unwrap().remove("store");
    for (command, file, sent) in [
        ("chat", chat_request.clone(), chat_request),
        ("responses", stateless, complete.clone()),
        ("responses", undecided, complete),
        ("responses", stored.clone(), stored),
        ("messages", body("messages"), body("messages")),
        ("count-tokens", body("count-tokens"), body("count-tokens")),
        ("embeddings", body("embeddings"), body("embeddings")),
    ] {
        for from in ["r.json", "-"] {
            hosts.file("r.json", file.to_string());
            hosts.gateway.expect(
                request(command).json(sent.clone()),
                Reply::json(200, answer(command, "Quite high")),
            );
            let runner = hosts.infer(&[command, "--file", from]);
            let run = hosts.run(runner.stdin(if from == "-" {
                file.to_string()
            } else {
                String::new()
            }));
            assert_eq!(run.code(), Some(0), "{command}: {}", run.stderr_text());
        }
    }
    hosts.done();
}

#[test]
fn a_file_that_is_no_request_is_refused_before_any_request() {
    let hosts = Hosts::new();
    let without = |command: &str, field: &str| {
        let mut body = body(command);
        body.as_object_mut().unwrap().remove(field);
        body
    };
    let with = |command: &str, field: &str, value: Value| {
        let mut body = body(command);
        body[field] = value;
        body
    };
    for (command, file, why) in [
        ("chat", without("chat", "model"), "`model`"),
        ("chat", without("chat", "messages"), "`messages`"),
        ("chat", with("chat", "model", " ".into()), "`model`"),
        (
            "chat",
            with("chat", "marmot", 1.into()),
            "field that scm does not know",
        ),
        ("chat", with("chat", "stream", true.into()), "`stream`"),
        ("responses", without("responses", "input"), "`input`"),
        (
            "responses",
            with("responses", "stream", true.into()),
            "`stream`",
        ),
        (
            "messages",
            without("messages", "max_tokens"),
            "`max_tokens`",
        ),
        (
            "messages",
            with("messages", "stream", true.into()),
            "`stream`",
        ),
        (
            "count-tokens",
            without("count-tokens", "messages"),
            "`messages`",
        ),
        ("embeddings", without("embeddings", "input"), "`input`"),
        (
            "decisions",
            json!({"model": "m", "state": "s"}),
            "`questions`",
        ),
        (
            "decisions",
            json!({"model": "m", "state": "s", "questions": {}}),
            "`questions`",
        ),
        ("chat", json!([1]), "exactly one item"),
    ] {
        hosts.file("r.json", file.to_string());
        for dry in [&[][..], &["--dry-run"]] {
            let runner = hosts.infer(&[command, "--file", "r.json"]).args(dry);
            let stderr = failure(&hosts.run(runner), 1);
            assert!(stderr.contains(why), "{file}: {stderr}");
            assert!(!stderr.contains("billed"), "{stderr}");
        }
    }
    hosts.done();
}

#[test]
fn a_command_that_was_typed_wrongly_repeats_nothing() {
    let hosts = Hosts::new();
    hosts.file("r.json", body("chat").to_string());
    for (args, why) in [
        (&["chat", PROMPT][..], "`--model <MODEL>` is required"),
        (&["chat", "--model", "", PROMPT], "`--model"),
        (&["chat", "--model", " ", PROMPT], "`--model`"),
        (&["chat", "--model", "m"], "`--prompt-file`"),
        (&["embeddings", "--model", "m"], "`--text-file`"),
        (&["chat", "--model", "m", " \n"], "blank"),
        (&["chat", "--model", "m", "-"], "`--prompt-file -`"),
        (
            &["chat", "--model", "m", "--prompt-file", "r.json", PROMPT],
            "cannot be used",
        ),
        (&["chat", "--file", "r.json", PROMPT], "cannot be used"),
        (
            &["chat", "--file", "r.json", "--model", "m"],
            "cannot be used",
        ),
        (
            &["chat", "--file", "r.json", "--max-tokens", "7"],
            "cannot be used",
        ),
        (
            &["chat", "--file", "r.json", "--prompt-file", "r.json"],
            "cannot be used",
        ),
        (
            &["messages", "--file", "r.json", "--system", "s"],
            "cannot be used",
        ),
        (
            &["embeddings", "--file", "r.json", "--dimensions", "3"],
            "cannot be used",
        ),
        (
            &["messages", "--model", "m", PROMPT],
            "`--max-tokens <N>` is required",
        ),
        (
            &["chat", "--model", "m", "--max-tokens", "0", PROMPT],
            "`--max-tokens <N>`",
        ),
        (
            &["embeddings", "--model", "m", "--encoding", "marmot", PROMPT],
            "float, base64",
        ),
        (&["decisions"], "`--file <PATH>` is required"),
        (&["chat", "--model", "m", "--marmot"], "unexpected argument"),
    ] {
        // What is piped in is not sent unless a flag says so.
        let stderr = failure(&hosts.run(hosts.infer(args).stdin(PROMPT)), 2);
        assert!(stderr.contains(why), "{args:?}: {stderr}");
    }
    hosts.done();
}

/// Shows the request and where it would go, and sends nothing.
#[test]
fn a_dry_run_shows_the_request_without_the_key() {
    let hosts = Hosts::new();
    for command in TEXT_COMMANDS {
        let args = ["--dry-run", "--timeout", "90", "--output", "json"];
        let run = hosts.run(hosts.ask(command, &args));
        assert_eq!(
            data(&run),
            json!({
                "method": "POST", "url": format!("{}{}", hosts.gateway.url(), path(command)),
                "timeout_seconds": 90, "body": body(command),
            })
        );
        assert!(run.stderr_text().contains("nothing was sent"));
    }
    let run = hosts.run(hosts.ask("chat", &["--dry-run"]));
    assert!(run.stdout_text().contains(PROMPT), "{}", run.stdout_text());
    hosts.done();
}

#[test]
fn embeddings_are_a_length_and_not_all_their_numbers() {
    let numbers = json!([0.25, -0.5, 1.75]);
    // Two numbers of four bytes.
    let encoded = json!("AACAPgAAAL8=");
    let entry = |index: u32, embedding: &Value| json!({"object": "embedding", "index": index, "embedding": embedding});
    for (input, entries, shown, problem) in [
        (
            json!(["marmot", "ridge"]),
            json!([entry(0, &numbers), entry(1, &encoded)]),
            "Index  Numbers\n0      3\n1      2\n",
            None,
        ),
        (
            json!(["marmot", "ridge"]),
            json!([entry(0, &numbers)]),
            "Index  Numbers\n0      3\n",
            Some("1 for 2 texts"),
        ),
        (
            json!([5, 6, 7]),
            json!([entry(0, &numbers)]),
            "Index  Numbers\n0      3\n",
            None,
        ),
        (
            json!("marmot"),
            json!([entry(0, &json!([]))]),
            "Index  Numbers\n0      0\n",
            Some("without numbers"),
        ),
        (
            json!("marmot"),
            json!([entry(0, &json!("!"))]),
            "Index  Numbers\n0      -\n",
            Some("without numbers"),
        ),
    ] {
        let hosts = Hosts::new();
        let sent = json!({"model": "m", "input": input});
        hosts.file("r.json", sent.to_string());
        let mut answer = answer("embeddings", "");
        answer["data"] = entries;
        hosts
            .gateway
            .expect(request("embeddings").json(sent), Reply::json(200, answer));
        let args = ["embeddings", "--file", "r.json", "--output", "table"];
        let run = hosts.run(hosts.infer(&args));
        assert_eq!(run.stdout_text(), shown);
        assert_eq!(
            run.code(),
            Some(i32::from(problem.is_some())),
            "{}",
            run.stderr_text()
        );
        assert!(
            run.stderr_text().contains(problem.unwrap_or_default()),
            "{}",
            run.stderr_text()
        );
        hosts.done();
    }
}

#[test]
fn decisions_have_a_row_for_each_question() {
    let hosts = Hosts::new();
    hosts.file("q.json", questions().to_string());
    let expect = || request("decisions").json(questions());
    let args = ["decisions", "--file", "q.json", "--output", "table"];
    hosts
        .gateway
        .expect(expect(), Reply::json(200, answer("decisions", "")));
    let run = hosts.run(hosts.infer(&args));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert_eq!(
        run.stdout_text(),
        "Question  Type    Answer  Confidence\n\
         is_calm   noul    0.875   -\n\
         season    choice  summer  0.75\n\
         snow      score   3       0.5\n"
    );

    let mut partial = answer("decisions", "");
    partial["answers"].as_object_mut().unwrap().remove("snow");
    hosts.gateway.expect(expect(), Reply::json(200, partial));
    let run = hosts.run(hosts.infer(&args));
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert!(run.stdout_text().contains("summer"));
    assert!(
        stderr.contains("1 of 3 questions") && stderr.contains(BILLED),
        "{stderr}"
    );
    hosts.done();
}

#[test]
fn help_says_what_has_to_be_known_first() {
    let hosts = Hosts::new();
    for command in TEXT_COMMANDS.into_iter().chain(["decisions"]) {
        let help = done(hosts.infer(&[command, "--help"]).run());
        let help = help.stdout_text();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for part in ["billed", "does not send it again", "600", "`/v1`"] {
            assert!(help.contains(part), "{command}: {part}: {help}");
        }
        if command != "decisions" {
            assert!(help.contains("other users of this machine"), "{help}");
        }
        assert_eq!(help.contains("`store: false`"), command == "responses");
    }
    hosts.done();
}

/// The numbers of an answer in JSON count against a limit of the SDK. An answer over it is lost, but billed.
#[test]
fn embeddings_with_too_many_numbers_are_refused_before_they_are_billed() {
    let hosts = Hosts::new();
    let file = |texts: usize, more: Value| {
        let mut sent = json!({"model": "m", "input": vec!["marmot"; texts]});
        for (name, value) in more.as_object().unwrap() {
            sent[name] = value.clone();
        }
        hosts.file("r.json", sent.to_string());
        sent
    };
    let args = ["embeddings", "--file", "r.json"];
    for (texts, more) in [
        (300, json!({"dimensions": 3072})),
        (
            2048,
            json!({"dimensions": 1536, "encoding_format": "float"}),
        ),
        // Nobody knows how many numbers each will have.
        (300, json!({})),
    ] {
        file(texts, more);
        for dry in [&[][..], &["--dry-run"]] {
            let stderr = failure(&hosts.run(hosts.infer(&args).args(dry)), 1);
            for part in ["`encoding_format: base64`", "fewer texts"] {
                assert!(stderr.contains(part), "{stderr}");
            }
            assert!(!stderr.contains("billed"), "{stderr}");
        }
    }
    hosts.done();
}

#[test]
fn a_large_answer_is_shown_whole_up_to_the_limit() {
    let hosts = Hosts::new();
    let args = ["embeddings", "--file", "r.json", "--output", "json"];
    // So many numbers take a build for tests many seconds, and far more on a busy machine.
    let infer = || hosts.infer(&args).timeout(Duration::from_secs(180));
    let encoded = "A".repeat(3072 * 4 / 3 * 4);
    // The first is just below the limit. As text there is room for far more.
    for (texts, more, embedding) in [
        (
            256,
            json!({"dimensions": 3116}),
            Value::from(vec![0.25; 3116]),
        ),
        (
            300,
            json!({"dimensions": 3072, "encoding_format": "base64"}),
            encoded.as_str().into(),
        ),
    ] {
        let mut sent = json!({"model": "m", "input": vec!["marmot"; texts]});
        for (name, value) in more.as_object().unwrap() {
            sent[name] = value.clone();
        }
        hosts.file("r.json", sent.to_string());
        let entry =
            |index: usize| json!({"object": "embedding", "index": index, "embedding": embedding});
        let mut whole = answer("embeddings", "");
        whole["data"] = (0..texts).map(entry).collect();
        hosts.gateway.expect(
            request("embeddings").json(sent),
            Reply::json(200, whole.clone()),
        );
        let run = hosts.run(infer());
        assert!(data(&run) == whole, "{texts} texts came out changed");
    }

    // A service can send more than it was asked for.
    let sent = json!({"model": "m", "input": ["marmot", "ridge"], "dimensions": 2});
    hosts.file("r.json", sent.to_string());
    for numbers in [450_000, 600_000] {
        let mut answer = answer("embeddings", "");
        let embedding = vec![0; numbers];
        answer["data"] = (0..2)
            .map(|index| json!({"object": "embedding", "index": index, "embedding": embedding}))
            .collect();
        hosts.gateway.expect(
            request("embeddings").json(sent.clone()),
            Reply::json(200, answer),
        );
        let stderr = failure(&hosts.run(infer()), 1);
        for part in ["HTTP 200", "`encoding_format: base64`", BILLED] {
            assert!(stderr.contains(part), "{stderr}");
        }
    }
    hosts.done();
}

/// Numbers with 17 digits, as 32-bit values have in JSON.
#[test]
fn numbers_keep_every_digit() {
    let hosts = Hosts::new();
    let numbers = [
        "0.025054456666111946",
        "-0.013925116509199142",
        "0.009283562190830708",
    ];
    let mut sent = body("chat");
    sent["temperature"] = 0.025054456666111946.into();
    let file = sent.to_string();
    assert!(file.contains(numbers[0]));
    hosts.file("r.json", file);
    hosts.gateway.expect(
        request("chat").json(sent),
        Reply::json(200, answer("chat", "Quite high")),
    );
    let args = ["chat", "--file", "r.json"];
    let run = hosts.run(hosts.infer(&args));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    let run = hosts.run(hosts.infer(&args).args(["--dry-run"]));
    assert!(run.stdout_text().contains(numbers[0]));

    let whole = answer("embeddings", "").to_string();
    let whole = whole.replace("0.25,-0.5,1.75", &numbers.join(","));
    hosts.gateway.expect(
        asked("embeddings"),
        Reply::empty(200)
            .header("content-type", "application/json")
            .body(whole),
    );
    let run = hosts.run(hosts.ask("embeddings", &["--output", "json"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    for number in numbers {
        assert!(run.stdout_text().contains(number), "{}", run.stdout_text());
    }
    hosts.done();
}

#[test]
fn fewer_choices_than_asked_for_are_not_the_whole_answer() {
    let hosts = Hosts::new();
    for (choices, code) in [(1, 1), (2, 0)] {
        let mut sent = body("chat");
        sent["n"] = 2.into();
        hosts.file("r.json", sent.to_string());
        let mut answer = answer("chat", "Quite high");
        let choice = answer["choices"][0].clone();
        answer["choices"] = vec![choice; choices].into();
        hosts
            .gateway
            .expect(request("chat").json(sent), Reply::json(200, answer));
        let run = hosts.run(hosts.infer(&["chat", "--file", "r.json"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{stderr}");
        assert!(run.stdout_text().contains("Quite high\n"));
        assert_eq!(
            stderr.contains("only 1 of 2 choices") && stderr.contains(BILLED),
            code == 1,
            "{stderr}"
        );
    }
    hosts.done();
}

/// The answer is lost then, but it was billed. macOS has no such file.
#[cfg(target_os = "linux")]
#[test]
fn an_answer_that_cannot_be_written_was_billed_all_the_same() {
    let hosts = Hosts::new();
    for format in ["pretty", "json"] {
        hosts.gateway.expect(
            asked("chat"),
            Reply::json(246, chat("Quite".into(), "length")),
        );
        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let run = hosts.run(hosts.ask("chat", &["--output", format]).stdout_to(full));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{stderr}");
        for part in [
            "cannot write to standard output",
            "maximum number of tokens",
            "HTTP 246",
            BILLED,
        ] {
            assert!(stderr.contains(part), "{part}: {stderr}");
        }
    }
    hosts.done();
}

#[test]
fn a_message_says_that_an_answer_has_more_than_its_text() {
    let hosts = Hosts::new();
    let of_chat = |field: &str, value: Value| {
        let mut answer = chat("Quite".into(), "stop");
        answer["choices"][0]["message"][field] = value;
        ("chat", answer)
    };
    let mut cited = output("Quite");
    cited[0]["content"][0]["annotations"] = json!([{
        "type": "url_citation", "start_index": 0, "end_index": 2, "title": "t", "url": "https://ridge.example",
    }]);
    let mut cited_block = text_block("Quite");
    cited_block["citations"] = json!([{"type": "char_location", "cited_text": "Quite"}]);
    let mut spoken = of_chat("audio", json!({"id": "s-1", "transcript": "Quite"}));
    spoken.1["choices"][0]["message"]["content"] = Value::Null;
    for ((command, answer), has_more, code) in [
        (of_chat("reasoning_content", "because".into()), true, 0),
        (
            of_chat("annotations", cited[0]["content"][0]["annotations"].clone()),
            true,
            0,
        ),
        (of_chat("tide", json!({"is": "low"})), true, 0),
        (spoken, true, 1),
        (of_chat("annotations", json!([])), false, 0),
        (of_chat("audio", Value::Null), false, 0),
        (of_chat("refusal", Value::Null), false, 0),
        (("responses", response("completed", cited)), true, 0),
        (
            ("messages", message(json!([cited_block]), "end_turn")),
            true,
            0,
        ),
    ] {
        hosts
            .gateway
            .expect(asked(command), Reply::json(200, answer.clone()));
        let run = hosts.run(hosts.ask(command, &[]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{answer}: {stderr}");
        assert_eq!(
            stderr.contains("`--output json` shows all of it"),
            has_more,
            "{answer}: {stderr}"
        );
    }
    hosts.done();
}

/// A request can have credentials for others in it, such as those of an MCP server. The gateway gets them, and
/// nothing shows them. A field of a tool that is only called `token` is none.
#[test]
fn a_credential_in_a_file_is_hidden() {
    const TOKEN: &str = "made-up-mcp-token-99";
    const OTHER: &str = "made-up-other-word";
    const SIGNATURE: &str = "madeupsig0123456789";
    let hosts = Hosts::new();
    let mut sent = body("messages");
    sent["api_key"] = format!("Bearer {OTHER}").into();
    sent["session_token"] = "q7z".into();
    sent["mcp_servers"] = json!([{
        "type": "url", "name": "x", "url": "https://mcp.example/sse", "authorization_token": TOKEN,
    }]);
    sent["tools"] = json!([{"name": "climb", "input_schema": {
        "type": "object", "properties": {"token": {"type": "string"}}, "token": "ridge",
    }}]);
    let address = format!("https://ann:made-up-pass@files.example/a.png?X-Sig={SIGNATURE}");
    sent["messages"] = json!([
        {"role": "user", "content": [
            {"type": "text", "text": PROMPT},
            {"type": "image", "source": {"type": "url", "url": address}},
        ]},
        {"role": "assistant", "content": [
            {"type": "tool_use", "id": "t-1", "name": "climb", "input": {"token": "ridge"}},
        ]},
        {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t-1", "content": "ok"}]},
    ]);
    hosts.file("r.json", sent.to_string());
    let secrets = [TOKEN, OTHER, "q7z", "made-up-pass", SIGNATURE];
    for format in ["pretty", "json"] {
        let args = ["messages", "--file", "r.json", "--output", format];
        let run = hosts.run(hosts.infer(&args).args(["--dry-run"]));
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        for secret in secrets {
            assert!(!shown.contains(secret), "{secret}: {shown}");
        }
        for part in [
            "https://mcp.example/sse",
            "https://[redacted]@files.example/a.png?X-Sig=[redacted]",
            PROMPT,
            "ridge",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }

        let text = format!("No: {TOKEN}, {OTHER}, made-up-pass, {SIGNATURE}. A token on the ridge");
        hosts.gateway.expect(
            request("messages").json(sent.clone()),
            Reply::json(200, answer("messages", &text)),
        );
        let run = hosts.run(hosts.infer(&args));
        let shown = run.stdout_text();
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(
            shown.contains(
                "No: [redacted], [redacted], [redacted], [redacted]. A token on the ridge"
            ),
            "{shown}"
        );
    }

    let mut picture = body("chat");
    picture["messages"][0]["content"] =
        json!([{"type": "image_url", "image_url": {"url": address}}]);
    hosts.file("r.json", picture.to_string());
    let run = hosts.run(hosts.infer(&["chat", "--file", "r.json", "--dry-run"]));
    let shown = run.stdout_text();
    assert!(shown.contains("files.example/a.png"), "{shown}");
    assert!(
        !shown.contains("made-up-pass") && !shown.contains(SIGNATURE),
        "{shown}"
    );
    hosts.done();
}
