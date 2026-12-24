//! `--stream`: the text as it arrives, which ends as the same command without it does.

use std::fs::File;
use std::os::fd::OwnedFd;
use std::sync::mpsc::{self, Receiver, Sender};

use scm_cli_test_harness::{Running, close_reader};

use super::*;

/// The events of one answer, as they are sent.
fn events(events: &[Value]) -> String {
    let events = events.iter().map(|event| format!("data: {event}\n\n"));
    events.collect()
}

fn chunk(choices: Value) -> Value {
    json!({
        "id": "c-9", "object": "chat.completion.chunk", "created": 1_900_000_000, "model": "alpine-1",
        "choices": choices,
    })
}

/// A part of the first choice.
fn delta(delta: Value, end: Value) -> Value {
    chunk(json!([{"index": 0, "delta": delta, "finish_reason": end, "logprobs": null}]))
}

fn says(text: &str) -> Value {
    delta(json!({ "content": text }), Value::Null)
}

const DONE: &str = "data: [DONE]\n\n";

/// A chat with these parts, which is whole.
fn chat_of(parts: &[&str]) -> String {
    let parts: Vec<Value> = parts.iter().map(|part| says(part)).collect();
    events(&parts) + &events(&[delta(json!({}), "stop".into())]) + DONE
}

fn part_of_response(kind: &str, item: usize, text: &str) -> Value {
    json!({
        "type": format!("response.{kind}.delta"), "item_id": format!("m-{item}"), "output_index": item,
        "content_index": 0, "delta": text,
    })
}

fn pieces(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    letters
        .chunks(3)
        .map(|piece| piece.iter().collect())
        .collect()
}

/// How a service sends `answer`, which it would send at once without `--stream`.
fn divided(command: &str, answer: &Value) -> String {
    if command == "chat" {
        return divided_chat(answer);
    }
    let mut sent =
        vec![json!({"type": "response.created", "response": response("in_progress", json!([]))})];
    for (index, item) in answer["output"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        sent.push(
            json!({"type": "response.output_item.added", "output_index": index, "item": item}),
        );
        for content in item["content"].as_array().into_iter().flatten() {
            for (kind, field) in [("output_text", "text"), ("refusal", "refusal")] {
                for piece in pieces(content[field].as_str().unwrap_or_default()) {
                    sent.push(part_of_response(kind, index, &piece));
                }
            }
        }
        for piece in pieces(item["arguments"].as_str().unwrap_or_default()) {
            let mut part = part_of_response("function_call_arguments", index, &piece);
            part.as_object_mut()
                .and_then(|part| part.remove("content_index"));
            sent.push(part);
        }
    }
    let end = answer["status"].as_str();
    let end = end.filter(|end| ["failed", "incomplete"].contains(end));
    let end = end.unwrap_or("completed");
    sent.push(json!({"type": format!("response.{end}"), "response": answer}));
    events(&sent)
}

fn divided_chat(answer: &Value) -> String {
    let mut sent = Vec::new();
    for choice in answer["choices"].as_array().into_iter().flatten() {
        let mut add = |delta: Value, end: &Value| {
            sent.push(chunk(
                json!([{"index": choice["index"], "delta": delta, "finish_reason": end}]),
            ));
        };
        add(json!({"role": "assistant", "content": ""}), &Value::Null);
        for (name, value) in choice["message"].as_object().into_iter().flatten() {
            match (name.as_str(), value) {
                ("role", _) => {}
                ("content" | "refusal", Value::String(text)) => {
                    for piece in pieces(text) {
                        add(json!({ name: piece }), &Value::Null);
                    }
                }
                ("tool_calls", Value::Array(calls)) => {
                    for (index, call) in calls.iter().enumerate() {
                        let mut first = call.clone();
                        first["index"] = index.into();
                        first["function"]["arguments"] = "".into();
                        add(json!({"tool_calls": [first]}), &Value::Null);
                        for piece in
                            pieces(call["function"]["arguments"].as_str().unwrap_or_default())
                        {
                            let piece = json!({"index": index, "function": {"arguments": piece}});
                            add(json!({"tool_calls": [piece]}), &Value::Null);
                        }
                    }
                }
                _ => add(json!({ name: value }), &Value::Null),
            }
        }
        add(json!({}), &choice["finish_reason"]);
    }
    let mut usage = chunk(json!([]));
    usage["usage"] = answer["usage"].clone();
    sent.push(usage);
    events(&sent) + DONE
}

fn reply(status: u16, events: impl Into<Vec<u8>>) -> Reply {
    let reply = Reply::empty(status).header("content-type", "text/event-stream");
    reply.body(events)
}

fn asked_in_parts(command: &str) -> Expect {
    let mut body = body(command);
    body["stream"] = true.into();
    request(command).json(body)
}

/// A gateway that sends each part when the test says so.
struct Slow {
    hosts: Hosts,
    /// Without a part, the connection ends.
    parts: Sender<Option<Vec<u8>>>,
    /// Gets a message when the other side ends the connection first.
    hung_up: Receiver<()>,
}

impl Slow {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("{error}"));
        let (parts, to_send) = mpsc::channel::<Option<Vec<u8>>>();
        let (hangs_up, hung_up) = mpsc::channel();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept()?;
            let (mut received, mut buffer) = (Vec::new(), [0; 4096]);
            // The last field of the body.
            while !String::from_utf8_lossy(&received).contains("\"stream\":true}") {
                match stream.read(&mut buffer)? {
                    0 => return Ok(()),
                    length => received.extend_from_slice(&buffer[..length]),
                }
            }
            let head =
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
            stream.write_all(head.as_bytes())?;
            let mut other = stream.try_clone()?;
            thread::spawn(move || {
                let _ = other.read(&mut [0]);
                hangs_up.send(())
            });
            for part in to_send.into_iter().map_while(|part| part) {
                stream.write_all(&part)?;
            }
            stream.shutdown(std::net::Shutdown::Both)
        });
        let hosts = Hosts::new();
        let key = format!("inference.api_key = \"{KEY}\"\n");
        done(hosts.register(&key, Some(&format!("http://{address}/v1"))));
        Self {
            hosts,
            parts,
            hung_up,
        }
    }

    fn send(&self, part: impl Into<Vec<u8>>) {
        self.parts
            .send(Some(part.into()))
            .unwrap_or_else(|error| panic!("{error}"));
    }

    fn start(&self, command: &str, more: &[&str]) -> Running<'_> {
        done(self.hosts.ask(command, &["--stream"]).args(more).start())
    }

    #[track_caller]
    fn finish(&self, running: Running<'_>) -> Run {
        let run = done(running.finish());
        self.hosts.keeps_private(&run);
        run
    }

    #[track_caller]
    fn is_hung_up(&self) {
        let limit = Duration::from_secs(30);
        self.hung_up
            .recv_timeout(limit)
            .unwrap_or_else(|error| panic!("{error}"));
    }
}

#[test]
fn a_part_is_shown_before_the_next_one_is_sent() {
    for command in ["chat", "responses"] {
        let slow = Slow::new();
        let mut running = slow.start(command, &[]);
        let send = |text: &str| {
            slow.send(events(&[match command {
                "chat" => says(text),
                _ => part_of_response("output_text", 0, text),
            }]));
        };
        send("The marmot, ");
        done(running.wait_for_stdout("The marmot, "));
        send("whistles.\nOften");
        done(running.wait_for_stdout("The marmot, whistles.\n"));
        send(", too");
        slow.send(match command {
            "chat" => events(&[delta(json!({}), "stop".into())]) + DONE,
            _ => {
                let whole = response("completed", output("The marmot, whistles.\nOften, too"));
                events(&[json!({"type": "response.completed", "response": whole})])
            }
        });
        let run = slow.finish(running);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert_eq!(run.stdout_text(), "The marmot, whistles.\nOften, too\n");
        assert_eq!(
            run.stderr_text().lines().count(),
            1,
            "{}",
            run.stderr_text()
        );
    }
}

/// Whatever the service answers: the same text, the same words and the same exit code.
#[test]
fn the_end_is_the_same_as_without_stream() {
    let mut failed = response("failed", json!([]));
    failed["error"] = json!({"code": "server_error", "message": "The marmot left"});
    let incomplete = |reason: &str| {
        let mut answer = response("incomplete", output("Quite"));
        answer["incomplete_details"] = json!({ "reason": reason });
        answer
    };
    let mut half = response("completed", output("Quite"));
    half["output"][0]["status"] = "incomplete".into();
    let refusal = json!([{
        "id": "m-1", "type": "message", "role": "assistant", "status": "completed",
        "content": [{"type": "refusal", "refusal": "Quite"}],
    }]);
    let with = |field: &str, value: Value| {
        let mut answer = chat("Quite".into(), "stop");
        answer["choices"][0]["message"][field] = value;
        answer
    };
    let mut declined = with("refusal", "Not now".into());
    declined["choices"][0]["message"]["content"] = Value::Null;
    let call = |name: &str| {
        json!({"id": "t-1", "type": "function", "function": {
            "name": name, "arguments": "{\"to\":\"ridge\u{1b}\"}",
        }})
    };
    let mut calls = with("tool_calls", json!([call("climb"), call("rest")]));
    calls["choices"][0]["finish_reason"] = "tool_calls".into();
    let mut only_calls = calls.clone();
    only_calls["choices"][0]["message"]["content"] = Value::Null;
    let mut none = chat("".into(), "stop");
    none["choices"] = json!([]);
    let mut items = output("One");
    items.as_array_mut().unwrap().extend([
        json!({"type": "function_call", "call_id": "t-1", "name": "climb", "arguments": "{}"}),
        output("Two\n")[0].clone(),
        output("Three")[0].clone(),
    ]);
    let secret = format!("Psst: {KEY}, {KEY}{KEY} and\r\n\tan \u{1b}[2J\rend\u{202e} é 東京 {KEY}");
    for (command, answer, status) in [
        ("chat", chat("Quite high".into(), "stop"), 200),
        ("chat", chat("Quite high\n".into(), "stop"), 200),
        ("chat", chat(secret.as_str().into(), "stop"), 200),
        ("chat", chat("Quite".into(), "stop"), 246),
        ("chat", chat("Quite".into(), "length"), 200),
        ("chat", chat("Quite".into(), "length"), 246),
        ("chat", chat("made-up-gate".into(), "length"), 200),
        ("chat", chat("Quite".into(), "content_filter"), 200),
        ("chat", chat("Quite".into(), "marmot"), 200),
        ("chat", chat("".into(), "stop"), 200),
        ("chat", none, 200),
        ("chat", declined, 200),
        ("chat", with("refusal", " no".into()), 200),
        ("chat", calls, 200),
        ("chat", only_calls, 200),
        ("responses", response("completed", output(&secret)), 200),
        ("responses", response("completed", items), 200),
        ("responses", response("completed", output("Quite")), 246),
        ("responses", failed, 200),
        ("responses", incomplete("max_output_tokens"), 200),
        ("responses", incomplete("content_filter"), 200),
        ("responses", incomplete("whistle"), 200),
        ("responses", response("whistle", output("Quite")), 200),
        ("responses", half, 200),
        ("responses", response("completed", refusal), 200),
        ("responses", response("completed", json!([])), 200),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked(command), Reply::json(status, answer.clone()));
        let whole = hosts.run(hosts.ask(command, &[]));
        let sent = divided(command, &answer);
        hosts
            .gateway
            .expect(asked_in_parts(command), reply(status, sent));
        let run = hosts.run(hosts.ask(command, &["--stream"]));
        let told = |run: &Run| {
            // The other line names the trace.
            let stderr = run.stderr_text();
            let errors = stderr.lines().filter(|line| line.starts_with("error: "));
            errors.map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(told(&run), told(&whole), "{answer}");
        assert_eq!(run.stdout_text(), whole.stdout_text(), "{answer}");
        assert_eq!(run.code(), whole.code(), "{answer}");
        assert_eq!(
            run.stderr_text().lines().count(),
            whole.stderr_text().lines().count()
        );
        hosts.done();
    }
}

#[test]
fn a_message_says_that_there_is_more_than_the_text() {
    let mut cited = output("Quite");
    cited[0]["content"][0]["annotations"] = json!([{
        "type": "url_citation", "start_index": 0, "end_index": 2, "title": "t", "url": "https://ridge.example",
    }]);
    let mut thought = output("Quite");
    let reasoning = json!({"type": "reasoning", "id": "g-1", "summary": []});
    thought.as_array_mut().unwrap().insert(0, reasoning);
    let of_chat = |field: &str, value: Value| {
        let mut answer = chat("Quite".into(), "stop");
        answer["choices"][0]["message"][field] = value;
        ("chat", answer)
    };
    let hosts = Hosts::new();
    for ((command, answer), has_more) in [
        (of_chat("reasoning_content", "because".into()), true),
        (
            of_chat("audio", json!({"id": "s-1", "transcript": "Quite"})),
            true,
        ),
        (of_chat("audio", Value::Null), false),
        (("responses", response("completed", cited)), true),
        (("responses", response("completed", thought)), true),
        (("responses", response("completed", output("Quite"))), false),
    ] {
        let sent = divided(command, &answer);
        hosts
            .gateway
            .expect(asked_in_parts(command), reply(200, sent));
        let run = hosts.run(hosts.ask(command, &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{stderr}");
        assert_eq!(run.stdout_text(), "Quite\n");
        assert_eq!(
            stderr.contains("only `--output json`"),
            has_more,
            "{stderr}"
        );
        assert_eq!(stderr.contains("without `--stream`"), has_more, "{stderr}");
    }
    hosts.done();
}

/// Also if the network divides a character of several bytes, and a service divides a line ending.
#[test]
fn a_secret_and_a_character_can_be_divided_anywhere() {
    let hosts = Hosts::new();
    for at in [1, 4, 8, KEY.len() - 1] {
        let (first, second) = KEY.split_at(at);
        let (second, third) = second.split_at(second.len() / 2);
        let sent = chat_of(&["A\r", "\nkey: ", first, second, third, ", and\r", "more"]);
        hosts
            .gateway
            .expect(asked_in_parts("chat"), reply(200, sent));
        let run = hosts.run(hosts.ask("chat", &["--stream"]));
        assert_eq!(run.stdout_text(), "A\nkey: [redacted], and\\rmore\n");
    }
    hosts.done();

    let slow = Slow::new();
    let mut running = slow.start("chat", &[]);
    slow.send(events(&[says("One ")]));
    done(running.wait_for_stdout("One "));
    let sent = chat_of(&["東京 é"]);
    let inside = sent.find('東').unwrap() + 1;
    let (first, second) = sent.as_bytes().split_at(inside);
    slow.send(first);
    slow.send(second);
    let run = slow.finish(running);
    assert_eq!(run.stdout_text(), "One 東京 é\n", "{}", run.stderr_text());
}

/// What has arrived stays there, on a line of its own, and nobody takes it for the whole.
#[test]
fn a_stream_that_breaks_off_is_an_error() {
    let start = events(&[says("The marmot is")]);
    let ending = events(&[delta(json!({}), "stop".into())]);
    let error = json!({"error": {"message": "The marmot left", "code": "AB03"}});
    let mut wrong = says(" gone");
    wrong["choices"] = "marmot".into();
    for (sent, shown) in [
        (start.clone(), "The marmot is\n"),
        // The end of the text is there, but not that of the answer.
        (format!("{start}{ending}"), "The marmot is\n"),
        (format!("{start}data: {error}\n\n{DONE}"), "The marmot is\n"),
        (
            format!("{start}event: error\ndata: {{}}\n\n"),
            "The marmot is\n",
        ),
        (format!("{start}data: marmot\n\n{DONE}"), "The marmot is\n"),
        (format!("{start}data: {wrong}\n\n{DONE}"), "The marmot is\n"),
        // The mark is there, but no reason for the end.
        (format!("{start}{DONE}"), "The marmot is\n"),
        (format!("data: {error}\n\n"), ""),
        (String::new(), ""),
        // A part of a secret is hidden, because nobody knows how it would have gone on.
        (events(&[says("Psst: made-up-gate")]), "Psst: [redacted]\n"),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts("chat"), reply(200, sent.clone()));
        let run = hosts.run(hosts.ask("chat", &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{sent}: {stderr}");
        assert_eq!(run.stdout_text(), shown, "{sent}");
        assert!(
            stderr.contains(BILLED) && !stderr.contains("AB03"),
            "{sent}: {stderr}"
        );
        hosts.done();
    }

    let start = events(&[part_of_response("output_text", 0, "The marmot is")]);
    let error = json!({"type": "error", "code": "server_error", "message": "The marmot left", "param": null});
    let new = json!({"type": "response.marmot", "delta": "whistle"});
    // It may be the end of a newer API, but nobody knows.
    let new_end = json!({"type": "response.done", "response": response("completed", output("The marmot is"))});
    let mut wrong = part_of_response("output_text", 0, "whistle");
    wrong["delta"] = 7.into();
    let item = json!({"type": "marmot_call", "id": "w-1", "status": "completed"});
    let new_item = json!({"type": "response.output_item.added", "output_index": 1, "item": item});
    let untyped = json!({"delta": "whistle"});
    let end = json!({"type": "response.completed", "response": response("completed", output("The marmot is"))});
    let misfit = "a response scm does not understand";
    for (more, why) in [
        (String::new(), "broke off"),
        (events(&[error]), "sent an error"),
        (events(&[new, new_end]), "broke off"),
        (events(&[wrong, end.clone()]), misfit),
        (events(&[new_item, end.clone()]), misfit),
        (events(&[untyped, end]), "an event without a type"),
    ] {
        let hosts = Hosts::new();
        let sent = format!("{start}{more}");
        hosts
            .gateway
            .expect(asked_in_parts("responses"), reply(200, sent));
        let run = hosts.run(hosts.ask("responses", &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{stderr}");
        assert_eq!(run.stdout_text(), "The marmot is\n");
        assert!(stderr.contains(why) && stderr.contains(BILLED), "{stderr}");
        // That would be billed again, and may not work either.
        assert!(!stderr.contains("without `--stream`"), "{stderr}");
        hosts.done();
    }

    // The connection breaks inside an event.
    let slow = Slow::new();
    let mut running = slow.start("chat", &[]);
    slow.send(events(&[says("The marmot, ")]));
    done(running.wait_for_stdout("The marmot, "));
    slow.send("data: {\"id\"");
    slow.parts.send(None).unwrap();
    let run = slow.finish(running);
    let stderr = run.stderr_text();
    assert_eq!(
        (run.code(), &*run.stdout_text()),
        (Some(1), "The marmot, \n"),
        "{stderr}"
    );
    assert!(stderr.contains(BILLED), "{stderr}");
}

/// The answer goes on, and a message says that there was something else. Nobody knows what is in such an event, so no
/// output has it, and a secret around it stays hidden.
#[test]
fn an_unknown_event_does_not_break_off_the_answer() {
    let (first, second) = KEY.split_at(9);
    let text = format!("Low {KEY} tide");
    let named = |kind: &str| format!("scm does not know (`{kind}`)");
    let unnamed = "scm does not know, so";
    let long = "tide.".repeat(20);
    for (kinds, said) in [
        (
            &["response.tide_table.delta"][..],
            &*named("response.tide_table.delta"),
        ),
        // It is not the end.
        (&["response.done"], &named("response.done")),
        (&["Whistle of a marmot", "ebb", "flow"], &named("ebb")),
        (&["marmot\u{1b}[2J"], unnamed),
        (&["marmot-1f9a"], unnamed),
        (&[KEY], unnamed),
        (&[&long], unnamed),
    ] {
        let mut sent = vec![part_of_response("output_text", 0, &format!("Low {first}"))];
        sent.extend(kinds.iter().map(|kind| {
            json!({
                "type": kind, "output_index": 7, "delta": format!("whistle {second}"), "password": "marmot",
                "response": response("completed", output("marmot")),
            })
        }));
        sent.push(part_of_response(
            "output_text",
            0,
            &format!("{second} tide"),
        ));
        let end = response("completed", output(&text));
        sent.push(json!({"type": "response.completed", "response": end}));
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts("responses"), reply(200, events(&sent)));
        let run = hosts.run(hosts.ask("responses", &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(0), "{stderr}");
        assert_eq!(run.stdout_text(), "Low [redacted] tide\n");
        // The other line names the trace.
        assert_eq!(stderr.lines().count(), 2, "{stderr}");
        assert!(stderr.contains(said), "{said}: {stderr}");
        hosts.done();
    }
}

/// Then something is missing from what was shown, and the whole answer has it.
#[test]
fn a_text_in_an_unknown_event_is_noticed_at_the_end() {
    let sent = events(&[
        part_of_response("output_text", 0, "One "),
        json!({"type": "response.tide", "delta": "two "}),
        part_of_response("output_text", 0, "three"),
        json!({"type": "response.completed", "response": response("completed", output("One two three"))}),
    ]);
    let hosts = Hosts::new();
    hosts
        .gateway
        .expect(asked_in_parts("responses"), reply(200, sent));
    let run = hosts.run(hosts.ask("responses", &["--stream"]));
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert_eq!(
        run.stdout_text(),
        "One three\n\nThe whole answer:\nOne two three\n"
    );
    for part in [
        "not the text of the whole answer",
        "`response.tide`",
        BILLED,
    ] {
        assert!(stderr.contains(part), "{part}: {stderr}");
    }
    hosts.done();
}

/// The end of the whole answer has all of its text, so a part that was lost is noticed.
#[test]
fn what_was_shown_is_compared_with_the_whole_answer() {
    let part = |text: &str| part_of_response("output_text", 0, text);
    let end = |text: &str| json!({"type": "response.completed", "response": response("completed", output(text))});
    for (sent, shown, code) in [
        (vec![part("One "), end("One two")], "One two\n", 0),
        (vec![end("One two")], "One two\n", 0),
        (
            vec![part("One "), part("three"), end("One two three")],
            "One three\n\nThe whole answer:\nOne two three\n",
            1,
        ),
        // The whole answer has the secret, and what arrived broke off in it.
        (
            vec![part("Psst: made-up-gate"), end(&format!("So: {KEY}"))],
            "Psst: [redacted]\n\nThe whole answer:\nSo: [redacted]\n",
            1,
        ),
        (vec![part("One"), end("")], "One\n", 1),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts("responses"), reply(200, events(&sent)));
        let run = hosts.run(hosts.ask("responses", &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(
            (run.code(), &*run.stdout_text()),
            (Some(code), shown),
            "{stderr}"
        );
        assert_eq!(
            stderr.contains("not the text of the whole answer"),
            code == 1,
            "{stderr}"
        );
        assert_eq!(stderr.contains(BILLED), code == 1, "{stderr}");
        hosts.done();
    }
}

/// Only an answer that is there can be another one.
#[test]
fn an_answer_that_was_not_sent_again_is_not_compared() {
    let mut failed = response("failed", json!([]));
    failed["error"] = json!({"code": "server_error", "message": "The marmot left"});
    let failed = events(&[
        part_of_response("output_text", 0, "Partial text"),
        json!({"type": "response.failed", "response": failed}),
    ]);
    let refused = events(&[
        delta(json!({"refusal": "No. "}), Value::Null),
        delta(json!({"content": "Sorry"}), "stop".into()),
    ]) + DONE;
    for (command, sent, shown, why) in [
        (
            "responses",
            failed,
            "Partial text\n",
            "error: the model failed (`server_error`);",
        ),
        (
            "chat",
            refused,
            "No. Sorry\n",
            "error: the model refused to answer;",
        ),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts(command), reply(200, sent));
        let run = hosts.run(hosts.ask(command, &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{stderr}");
        assert_eq!(run.stdout_text(), shown);
        assert!(stderr.contains(why), "{stderr}");
        hosts.done();
    }
}

/// Some services give each call the same `index`, and some make up a new `id` for each part of one call.
#[test]
fn tool_calls_are_told_apart() {
    let part = |id: Value, function: Value| {
        let call = json!({"index": 0, "id": id, "type": "function", "function": function});
        delta(json!({"tool_calls": [call]}), Value::Null)
    };
    let more = |input: &str| {
        let call = json!({"index": 0, "function": {"arguments": input}});
        delta(json!({"tool_calls": [call]}), Value::Null)
    };
    let old = |call: Value| delta(json!({"function_call": call}), Value::Null);
    for (sent, shown) in [
        (
            vec![
                part("a".into(), json!({"name": "climb", "arguments": "{\"a\""})),
                more(":1}"),
                part("b".into(), json!({"name": "rest", "arguments": "{\"b\""})),
                more(":2}"),
            ],
            "Tool call: climb {\"a\":1}\nTool call: rest {\"b\":2}\n",
        ),
        (
            vec![
                part("a".into(), json!({"name": "climb", "arguments": "{\"a\""})),
                part("b".into(), json!({"arguments": ":1}"})),
                part("a".into(), json!({"name": "climb", "arguments": " "})),
            ],
            "Tool call: climb {\"a\":1} \n",
        ),
        (
            vec![
                old(json!({"name": "climb", "arguments": ""})),
                old(json!({"arguments": "{\"a\""})),
                old(json!({"arguments": ":1}"})),
            ],
            "Tool call: climb {\"a\":1}\n",
        ),
    ] {
        let hosts = Hosts::new();
        let sent = events(&sent) + &events(&[delta(json!({}), "tool_calls".into())]) + DONE;
        hosts
            .gateway
            .expect(asked_in_parts("chat"), reply(200, sent));
        let run = hosts.run(hosts.ask("chat", &["--stream"]));
        assert_eq!(run.stdout_text(), shown, "{}", run.stderr_text());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        hosts.done();
    }
}

/// Only the text is shown then, so the error says what else was there.
#[test]
fn a_stream_that_breaks_off_says_that_more_had_arrived() {
    let call = json!({"name": "climb", "arguments": "{}"});
    let tool = json!({"index": 0, "id": "a", "type": "function", "function": call});
    let second = json!([{"index": 1, "delta": {"content": "Two"}, "finish_reason": null}]);
    let item = json!({"type": "function_call", "call_id": "a", "name": "climb", "arguments": ""});
    let item = json!({"type": "response.output_item.added", "output_index": 1, "item": item});
    let message =
        json!({"type": "response.output_item.added", "output_index": 0, "item": output("")[0]});
    let one = part_of_response("output_text", 0, "One ");
    for (command, sent, has_more) in [
        ("chat", vec![says("One ")], false),
        (
            "chat",
            vec![
                says("One "),
                delta(json!({"tool_calls": [tool]}), "tool_calls".into()),
            ],
            true,
        ),
        (
            "chat",
            vec![
                says("One "),
                delta(json!({"function_call": call}), Value::Null),
            ],
            true,
        ),
        ("chat", vec![says("One "), chunk(second)], true),
        ("responses", vec![message, one.clone()], false),
        ("responses", vec![one, item], true),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts(command), reply(200, events(&sent)));
        let run = hosts.run(hosts.ask(command, &["--stream"]));
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(1), "{stderr}");
        assert_eq!(run.stdout_text(), "One \n", "{stderr}");
        assert!(
            stderr.contains("broke off") && stderr.contains(BILLED),
            "{stderr}"
        );
        assert_eq!(stderr.contains("are not shown"), has_more, "{stderr}");
        assert!(!stderr.contains("climb"), "{stderr}");
        hosts.done();
    }
}

/// The last event of `responses` has the whole answer again, which can be long.
#[test]
fn an_event_can_be_larger_than_a_mebibyte() {
    let text = "la ".repeat(500_000);
    let whole = response("completed", output(&text));
    let sent = events(&[json!({"type": "response.completed", "response": whole})]);
    let hosts = Hosts::new();
    hosts
        .gateway
        .expect(asked_in_parts("responses"), reply(200, sent));
    let run = hosts.run(hosts.ask("responses", &["--stream"]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text() == text + "\n");
    hosts.done();
}

#[test]
fn events_that_say_nothing_change_nothing() {
    let whole = response("completed", output("One two"));
    let created =
        json!({"type": "response.created", "response": response("in_progress", json!([]))});
    for (command, sent) in [
        (
            "chat",
            format!(
                ": a comment\n\ndata:\n\n{}{}{}{}{DONE}{}",
                events(&[
                    delta(json!({"role": "assistant"}), Value::Null),
                    says(""),
                    says("One ")
                ]),
                events(&[says("two")]),
                events(&[delta(json!({}), "stop".into())]),
                events(&[chunk(json!([]))]),
                // After the end.
                events(&[says("three")]),
            ),
        ),
        (
            "responses",
            format!(
                ": a comment\n\n{}",
                events(&[
                    created,
                    part_of_response("output_text", 0, "One "),
                    part_of_response("output_text", 0, "two"),
                    json!({"type": "response.completed", "response": whole}),
                    part_of_response("output_text", 0, "three"),
                ])
            ),
        ),
    ] {
        let hosts = Hosts::new();
        hosts
            .gateway
            .expect(asked_in_parts(command), reply(200, sent));
        let run = hosts.run(hosts.ask(command, &["--stream"]));
        assert_eq!(run.stdout_text(), "One two\n", "{}", run.stderr_text());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        hosts.done();
    }
}

/// Nobody asked for the second one, which arrives mixed with the first.
#[test]
fn a_second_choice_is_shown_at_the_end() {
    let part = |index: u32, text: &str, end: Value| {
        chunk(json!([{"index": index, "delta": {"content": text}, "finish_reason": end}]))
    };
    let sent = events(&[
        part(0, "One ", Value::Null),
        part(1, "Three ", Value::Null),
        part(0, "two", "stop".into()),
        part(1, "four", "length".into()),
    ]);
    let hosts = Hosts::new();
    hosts
        .gateway
        .expect(asked_in_parts("chat"), reply(200, sent + DONE));
    let run = hosts.run(hosts.ask("chat", &["--stream"]));
    let stderr = run.stderr_text();
    assert_eq!(run.stdout_text(), "One two\n\nChoice 1:\nThree four\n");
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert!(stderr.contains("maximum number of tokens"), "{stderr}");
    hosts.done();
}

/// An error before the first part has the words that it has without `--stream`.
#[test]
fn a_request_that_is_refused_shows_nothing() {
    let hosts = Hosts::new();
    for (answer, why) in [
        (Reply::json(401, json!({})), "`scm tenant update lab`"),
        (Reply::json(404, json!({})), "the model"),
        (Reply::json(446, json!({})), "HTTP 446"),
        (Reply::json(500, json!({})), "HTTP 500"),
        // It does not know streams.
        (Reply::json(200, answer("chat", "Quite high")), "HTTP 200"),
    ] {
        hosts.gateway.expect(asked_in_parts("chat"), answer);
        let stderr = failure(&hosts.run(hosts.ask("chat", &["--stream"])), 1);
        assert!(stderr.contains(why) && stderr.contains(BILLED), "{stderr}");
    }
    hosts.done();
}

#[test]
fn a_signal_stops_a_stream_at_once() {
    for (signal, code) in [(Signal::Interrupt, 130), (Signal::Terminate, 143)] {
        let slow = Slow::new();
        let mut running = slow.start("chat", &[]);
        slow.send(events(&[says("The marmot, ")]));
        done(running.wait_for_stdout("The marmot, "));
        done(running.signal(signal));
        let run = slow.finish(running);
        let stderr = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{stderr}");
        // The next prompt of the shell starts on a line of its own.
        assert_eq!(run.stdout_text(), "The marmot, \n");
        assert!(
            stderr.contains("interrupted") && stderr.contains(BILLED),
            "{stderr}"
        );
        slow.is_hung_up();
    }
}

/// Nobody reads what is written, as when a terminal is stopped with Ctrl-S.
#[test]
fn a_signal_stops_a_stream_that_cannot_be_written() {
    let slow = Slow::new();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let runner = slow.hosts.ask("chat", &["--stream"]);
    let running = done(runner.stdout_to(File::from(OwnedFd::from(writer))).start());
    slow.send(events(&[says(&"la ".repeat(200_000))]));
    reader.read_exact(&mut [0]).unwrap();
    done(running.signal(Signal::Interrupt));
    let run = slow.finish(running);
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(130), "{stderr}");
    assert!(stderr.contains(BILLED), "{stderr}");
}

#[test]
fn the_time_limit_is_for_the_whole_stream() {
    let slow = Slow::new();
    let running = slow.start("chat", &["--timeout", "5"]);
    slow.send(events(&[says("The marmot, ")]));
    let run = slow.finish(running);
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert_eq!(run.stdout_text(), "The marmot, \n");
    assert!(
        stderr.contains("`--timeout`") && stderr.contains(BILLED),
        "{stderr}"
    );
    slow.is_hung_up();
}

/// Nobody is there for the rest, so it is not asked for. Whether the answer was whole is not known then.
#[test]
fn a_reader_that_goes_away_stops_the_request() {
    let slow = Slow::new();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let closing = writer.try_clone().unwrap();
    let runner = slow.hosts.ask("chat", &["--stream"]);
    let running = done(runner.stdout_to(File::from(OwnedFd::from(writer))).start());
    slow.send(events(&[says("The marmot, ")]));
    let mut first = [0; 12];
    reader.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"The marmot, ");
    close_reader(reader, &closing).unwrap();
    slow.send(events(&[says("whistles, ")]));
    slow.is_hung_up();
    let run = slow.finish(running);
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("stopped the request") && stderr.contains(BILLED),
        "{stderr}"
    );
}

/// Only its last line ending cannot be written then, which is no problem without `--stream` either.
#[test]
fn a_reader_that_goes_away_after_the_whole_answer_is_no_error() {
    let slow = Slow::new();
    let (mut reader, writer) = std::io::pipe().unwrap();
    let closing = writer.try_clone().unwrap();
    let runner = slow.hosts.ask("chat", &["--stream"]);
    let running = done(runner.stdout_to(File::from(OwnedFd::from(writer))).start());
    slow.send(events(&[says("The marmot. ")]));
    reader.read_exact(&mut [0; 12]).unwrap();
    close_reader(reader, &closing).unwrap();
    slow.send(events(&[delta(json!({}), "stop".into())]) + DONE);
    let run = slow.finish(running);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
}

/// macOS has no such file.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_stops_the_request() {
    let slow = Slow::new();
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let runner = slow.hosts.ask("chat", &["--stream"]);
    let running = done(runner.stdout_to(full).start());
    slow.send(events(&[says("The marmot, ")]));
    slow.is_hung_up();
    let run = slow.finish(running);
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    for part in [
        "cannot write to standard output",
        "stopped the request",
        BILLED,
    ] {
        assert!(stderr.contains(part), "{part}: {stderr}");
    }
}

/// One word waits until the end, so nothing is written before it.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_at_the_end_is_an_error() {
    let hosts = Hosts::new();
    hosts
        .gateway
        .expect(asked_in_parts("chat"), reply(200, chat_of(&["Quite"])));
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let runner = hosts.ask("chat", &["--stream"]).stdout_to(full);
    let run = done(done(runner.start()).finish());
    hosts.keeps_private(&run);
    let stderr = run.stderr_text();
    assert_eq!(run.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("cannot write to standard output") && stderr.contains(BILLED),
        "{stderr}"
    );
    assert!(!stderr.contains("stopped the request"), "{stderr}");
    hosts.done();
}

#[test]
fn a_file_can_ask_for_a_stream_only_together_with_the_flag() {
    let hosts = Hosts::new();
    for (command, field, value) in [
        ("chat", "stream", json!(null)),
        ("chat", "stream", json!(true)),
        ("chat", "stream_options", json!({"include_usage": true})),
        ("chat", "n", json!(1)),
        ("responses", "stream", json!(true)),
    ] {
        let mut file = body(command);
        file[field] = value;
        let mut sent = file.clone();
        sent["stream"] = true.into();
        hosts.file("r.json", file.to_string());
        let answer = divided(command, &answer(command, "Quite high"));
        hosts
            .gateway
            .expect(request(command).json(sent), reply(200, answer));
        let run = hosts.run(hosts.infer(&[command, "--stream", "--file", "r.json"]));
        assert_eq!(run.stdout_text(), "Quite high\n", "{}", run.stderr_text());
    }
    for (command, field, value, flags, why) in [
        ("chat", "stream", json!(true), &[][..], "add `--stream`"),
        ("responses", "stream", json!(true), &[], "add `--stream`"),
        ("messages", "stream", json!(true), &[], "remove it"),
        ("chat", "stream_options", json!({}), &[], "`stream_options`"),
        (
            "chat",
            "stream",
            json!(false),
            &["--stream"],
            "`stream` is false",
        ),
        (
            "responses",
            "stream",
            json!(false),
            &["--stream"],
            "`stream` is false",
        ),
        // They would arrive mixed.
        ("chat", "n", json!(2), &["--stream"], "`n`"),
    ] {
        let mut file = body(command);
        file[field] = value;
        hosts.file("r.json", file.to_string());
        for dry in [&[][..], &["--dry-run"]] {
            let runner = hosts.infer(&[command, "--file", "r.json"]);
            let stderr = failure(&hosts.run(runner.args(flags).args(dry)), 1);
            assert!(
                stderr.contains(why) && !stderr.contains("billed"),
                "{stderr}"
            );
        }
    }
    hosts.done();
}

#[test]
fn only_pretty_can_show_a_stream() {
    let hosts = Hosts::new();
    for command in ["chat", "responses"] {
        for format in ["json", "table"] {
            for more in [&["--stream"][..], &["--stream", "--dry-run"]] {
                let runner = hosts.ask(command, more).args(["--output", format]);
                let stderr = failure(&hosts.run(runner), 2);
                assert!(
                    stderr.contains("`--stream`") && stderr.contains("`--output pretty`"),
                    "{stderr}"
                );
            }
        }
        let run = hosts.run(hosts.ask(command, &["--stream", "--dry-run"]));
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        assert!(
            run.stdout_text().contains("\"stream\":true"),
            "{}",
            run.stdout_text()
        );
        let help = done(hosts.infer(&[command, "--help"]).run());
        let help = help.stdout_text();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for part in ["as it arrives", "`--timeout` is for the whole answer"] {
            assert!(help.contains(part), "{part}: {help}");
        }
    }
    for command in ["messages", "count-tokens", "embeddings", "decisions"] {
        let stderr = failure(&hosts.run(hosts.infer(&[command, "--stream"])), 2);
        assert!(stderr.contains("unexpected argument"), "{stderr}");
    }
    hosts.done();
}
