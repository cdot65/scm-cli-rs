//! `--stream`: the text of an answer as it arrives.
//!
//! The events are put together to the answer that the service sends without `--stream`, and [`answer`] judges that one
//! as it judges any other. So the end is the same, and only the text is there earlier.

use std::io;
use std::time::Duration;

use scm_sdk::airs::gateway::RuntimeClient;
use scm_sdk::airs::gateway::models::{
    GatewayChatCompletionChunk, GatewayInferenceResponseStreamEvent,
};
use scm_sdk::streaming::ContractStream;
use scm_sdk::{Error as SdkError, ErrorKind, RequestOptions, Session};
use serde_json::{Value, json};

use super::answer::{self, is_empty, list, text};
use super::{Call, MORE_TIME, typed};
use crate::error::explain;
use crate::output::{Output, cannot_write, write_part};
use crate::redact::Parts;
use crate::terminal;

/// How long a write may go on after a signal. Nobody may be reading, and then it never ends.
const GRACE: Duration = Duration::from_millis(500);

const DIFFERENT: &str =
    "what arrived is not the text of the whole answer, which the service sent at the end";

/// Stands before the text of the whole answer, if something else has arrived before it.
const WHOLE: &str = "The whole answer:";

const NOT_SHOWN: &str =
    "; tool calls or other choices had arrived too, at least in part, and are not shown";

/// Why there is no whole answer.
pub(super) enum Failure {
    /// Nothing of it has arrived.
    Refused(SdkError),
    /// What has arrived is shown.
    BrokeOff(String),
}

/// Sends the request once and shows the text while it arrives. Returns what is wrong with the answer, which is then
/// shown as far as it goes. Returning early closes the connection, which stops the request.
pub(super) async fn show(
    call: Call,
    client: &RuntimeClient,
    body: &Value,
    options: &RequestOptions,
    session: &Session,
    output: &Output,
) -> Result<Vec<String>, Failure> {
    let events = Events::open(call, client, body.clone(), options).await;
    let mut events = events.map_err(Failure::Refused)?;
    let mut answer = Arriving::new(call);
    let mut screen = Screen::new(session);
    loop {
        let text = match events.next().await {
            Ok(None) => break,
            Ok(Some(event)) => answer.take_in(event),
            Err(error) => Err(broke_off(&error)),
        };
        match text {
            Ok(text) => screen.show(&text).await.map_err(stopped)?,
            Err(problem) => {
                // The problem is worth more than an error of this write.
                let _ = screen.break_off("").await;
                let more = if answer.has_more() { NOT_SHOWN } else { "" };
                return Err(Failure::BrokeOff(problem + more));
            }
        }
    }

    let shown = answer::read(call, body, &answer.whole);
    let rest = answer.rest(shown.first_text());
    let is_different = rest.is_none() && answer.has_whole();
    let written = match rest {
        Some(rest) => screen.finish(rest, &shown.after_first_text()).await,
        None if shown.first_text().is_empty() => screen.break_off(&shown.after_first_text()).await,
        None => {
            let whole = format!("\n{WHOLE}\n{}", shown.to_text());
            screen.break_off(&whole).await
        }
    };
    if shown.has_more() {
        output.status(
            "the answer has more than its text and tool calls; only `--output json` without `--stream` shows such \
             parts, and that is a new request",
        );
    }
    if let Some(kind) = &answer.unknown {
        let named = if kind.is_empty() {
            String::new()
        } else {
            format!(" (`{kind}`)")
        };
        output.status(&format!(
            "the service also sent something that scm does not know{named}, so the answer may have more than what is \
             shown"
        ));
    }
    let mut problems = shown.problems;
    if is_different {
        problems.insert(0, DIFFERENT.into());
    }
    match written {
        // The reader has all it wants.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
        Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(stopped(error)),
        Err(error) => problems.insert(0, cannot_write(&error)),
        Ok(()) => {}
    }
    Ok(problems)
}

/// A part could not be written.
fn stopped(error: io::Error) -> Failure {
    Failure::BrokeOff(match error.kind() {
        io::ErrorKind::Interrupted => explain(&SdkError::new(ErrorKind::Cancelled)),
        io::ErrorKind::BrokenPipe => {
            "standard output was closed, so scm stopped the request before the answer was whole"
                .into()
        }
        _ => format!("{}; scm stopped the request", cannot_write(&error)),
    })
}

fn broke_off(error: &SdkError) -> String {
    match error.kind() {
        // Of all of these, the SDK says what is wrong only for an event without a type.
        ErrorKind::Protocol if error.diagnostic().is_some() => {
            "the service sent an event without a type in the middle of the answer".into()
        }
        // The SDK does not tell these apart.
        ErrorKind::Protocol => {
            "the answer broke off: it has no end, or the service sent an error in the middle of it"
                .into()
        }
        ErrorKind::Transport => "the connection was lost before the answer was whole".into(),
        ErrorKind::Deadline => format!("{}{MORE_TIME}", explain(error)),
        _ => explain(error),
    }
}

/// A part of an answer.
enum Event {
    Known(Value),
    /// One of a type that the SDK does not know, which is all that is kept of it: the rest may be private. The type
    /// is empty if it is no plain word.
    Unknown(String),
}

/// Whether nobody could take the type of an event for a secret or for something else that is private, as in
/// `response.output_text.delta`.
fn is_plain_type(kind: &str) -> bool {
    let fits = |byte: u8| byte.is_ascii_lowercase() || matches!(byte, b'.' | b'_');
    kind.len() <= 64 && kind.bytes().all(fits)
}

/// The two APIs that can send an answer in parts.
enum Events {
    Chat(ContractStream<GatewayChatCompletionChunk>),
    Responses(ContractStream<GatewayInferenceResponseStreamEvent>),
}

impl Events {
    async fn open(
        call: Call,
        client: &RuntimeClient,
        body: Value,
        options: &RequestOptions,
    ) -> scm_sdk::Result<Self> {
        let options = Some(options);
        Ok(if call == Call::Chat {
            let body = typed(body)?;
            Self::Chat(client.create_chat_completion_stream(&body, options).await?)
        } else {
            let body = typed(body)?;
            Self::Responses(client.create_response_stream(&body, options).await?)
        })
    }

    /// None after the event or the mark that ends an answer. An answer that ends without it is an error.
    async fn next(&mut self) -> scm_sdk::Result<Option<Event>> {
        let known = match self {
            Self::Chat(events) => events.next().await?.map(super::json),
            Self::Responses(events) => match events.next().await? {
                Some(GatewayInferenceResponseStreamEvent::Unknown(event)) => {
                    let event = super::json(event)?;
                    let kind = Some(text(&event, "type")).filter(|kind| is_plain_type(kind));
                    return Ok(Some(Event::Unknown(kind.unwrap_or_default().into())));
                }
                event => event.map(super::json),
            },
        };
        Ok(known.transpose()?.map(Event::Known))
    }
}

/// An answer that is not whole yet.
struct Arriving {
    call: Call,
    /// As the service sends it without `--stream`.
    whole: Value,
    /// The text so far: of the first choice, or of all messages.
    text: String,
    /// The message to which the last part belongs.
    message: Value,
    /// A tool call has begun in an answer that has all of it only at its end.
    has_call: bool,
    /// There was an event that the SDK does not know: the first of their types that is a plain word, or else nothing.
    unknown: Option<String>,
}

impl Arriving {
    fn new(call: Call) -> Self {
        Self {
            call,
            whole: json!({ "choices": [] }),
            text: String::new(),
            message: Value::Null,
            has_call: false,
            unknown: None,
        }
    }

    /// What `whole`, the text of the whole answer, has after the text so far. None if it is another text.
    fn rest<'a>(&self, whole: &'a str) -> Option<&'a str> {
        // The parts are all that there is of a chat.
        if self.call == Call::Chat {
            return Some("");
        }
        whole.strip_prefix(&*self.text)
    }

    /// Whether the last event of `responses` has an answer. If the model failed or was cut, it can be missing.
    fn has_whole(&self) -> bool {
        !list(&self.whole, "output").is_empty() || self.whole["status"] == "completed"
    }

    /// Whether something has arrived beside the text so far that would be shown at the end.
    fn has_more(&self) -> bool {
        let choices = list(&self.whole, "choices");
        let has_call = |choice: &Value| {
            let message = &choice["message"];
            !is_empty(&message["tool_calls"]) || !is_empty(&message["function_call"])
        };
        self.has_call || choices.len() > 1 || choices.iter().any(has_call)
    }

    /// Returns the new text in `event`, or a problem after which there is nothing more.
    fn take_in(&mut self, event: Event) -> Result<String, String> {
        let event = match event {
            Event::Known(event) => event,
            Event::Unknown(kind) => {
                let named = self.unknown.get_or_insert_default();
                if named.is_empty() {
                    *named = kind;
                }
                return Ok(String::new());
            }
        };
        let text = if self.call == Call::Chat {
            self.take_in_chunk(&event)
        } else {
            self.take_in_event(event)?
        };
        self.text.push_str(&text);
        Ok(text)
    }

    /// Each has a part of each choice. Nobody asks for several, but a service may send them all the same: the others
    /// are shown at the end.
    fn take_in_chunk(&mut self, chunk: &Value) -> String {
        let mut shown = String::new();
        for part in list(chunk, "choices") {
            let Some(choices) = self.whole["choices"].as_array_mut() else {
                break;
            };
            let place = place_of(choices, &part["index"]);
            let text = add_delta(&mut choices[place]["message"], &part["delta"]);
            if place == 0 {
                shown.push_str(&text);
            }
            if !part["finish_reason"].is_null() {
                choices[place]["finish_reason"] = part["finish_reason"].clone();
            }
        }
        shown
    }

    /// The last event has the whole answer, so of the others only the text matters.
    fn take_in_event(&mut self, mut event: Value) -> Result<String, String> {
        match text(&event, "type") {
            "response.output_text.delta" | "response.refusal.delta" => {
                let mut shown = String::from(text(&event, "delta"));
                let is_new = self.message != event["output_index"];
                // As between the messages of a whole answer.
                if is_new && !self.text.is_empty() && !self.text.ends_with('\n') {
                    shown.insert(0, '\n');
                }
                self.message = event["output_index"].take();
                Ok(shown)
            }
            "response.completed" | "response.failed" | "response.incomplete" => {
                self.whole = event["response"].take();
                Ok(String::new())
            }
            "response.output_item.added" => {
                let kind = text(&event["item"], "type");
                self.has_call |= matches!(kind, "function_call" | "custom_tool_call");
                Ok(String::new())
            }
            "error" => Err("the service sent an error in the middle of the answer".into()),
            _ => Ok(String::new()),
        }
    }
}

/// Where the entry with this `index` is in `entries`, which gets a new one for it if there is none.
fn place_of(entries: &mut Vec<Value>, index: &Value) -> usize {
    let place = entries.iter().position(|entry| entry["index"] == *index);
    place.unwrap_or_else(|| {
        entries.push(json!({ "index": index, "message": {} }));
        entries.len() - 1
    })
}

/// Where the tool call is in `calls` that `part` belongs to: the newest with its `index`. Some services give several
/// calls the same one, so a name with another `id` starts a new call. An `id` alone does not, because a service may
/// make up a new one for each part.
fn place_of_call(calls: &mut Vec<Value>, part: &Value) -> usize {
    let id = text(part, "id");
    let mut kinds = ["function", "custom"].iter();
    let has_name = kinds.any(|kind| !text(&part[kind], "name").is_empty());
    let newest = calls
        .iter()
        .rposition(|call| call["index"] == part["index"]);
    match newest {
        Some(place) if !has_name || id.is_empty() || calls[place]["id"] == id => place,
        _ => {
            calls.push(json!({ "index": part["index"], "id": part["id"] }));
            calls.len() - 1
        }
    }
}

/// Adds a part to the message of a choice, and returns the new text.
fn add_delta(message: &mut Value, delta: &Value) -> String {
    let mut shown = String::new();
    for (name, value) in delta.as_object().into_iter().flatten() {
        match (name.as_str(), value) {
            ("content" | "refusal", Value::String(text)) => {
                append(&mut message[name], text);
                shown.push_str(text);
            }
            ("tool_calls", Value::Array(parts)) => {
                if !message[name].is_array() {
                    message[name] = json!([]);
                }
                for part in parts {
                    if let Some(calls) = message[name].as_array_mut() {
                        let place = place_of_call(calls, part);
                        for kind in ["function", "custom"] {
                            add_to_call(&mut calls[place], kind, &part[kind]);
                        }
                    }
                }
            }
            ("function_call", _) => add_to_call(message, name, value),
            // Only whether there is something matters.
            _ if !is_empty(value) => message[name] = value.clone(),
            _ => {}
        }
    }
    shown
}

/// Adds a part of the tool call at `kind`, whose input comes in parts and whose name does not.
fn add_to_call(whole: &mut Value, kind: &str, part: &Value) {
    for (name, value) in part.as_object().into_iter().flatten() {
        match (name.as_str(), value) {
            ("arguments" | "input", Value::String(text)) => append(&mut whole[kind][name], text),
            _ if !is_empty(value) => whole[kind][name] = value.clone(),
            _ => {}
        }
    }
}

fn append(whole: &mut Value, part: &str) {
    match whole {
        Value::String(text) => text.push_str(part),
        other => *other = part.into(),
    }
}

/// Standard output while the text arrives. Each part is written at once.
struct Screen<'a> {
    session: &'a Session,
    hidden: Parts,
    /// The last character was `\r`, which may be the first half of a line ending.
    has_return: bool,
    is_in_line: bool,
}

impl<'a> Screen<'a> {
    fn new(session: &'a Session) -> Self {
        Self {
            session,
            hidden: Parts::default(),
            has_return: false,
            is_in_line: false,
        }
    }

    async fn show(&mut self, part: &str) -> io::Result<()> {
        let shown = self.hidden.push(part);
        let shown = self.escape(shown, false);
        self.write(shown).await
    }

    /// Shows the end of the text, and `after` on the next line.
    async fn finish(mut self, rest: &str, after: &str) -> io::Result<()> {
        let mut hidden = std::mem::take(&mut self.hidden);
        let shown = hidden.push(rest) + &hidden.finish();
        self.end(shown, after).await
    }

    /// Shows what has arrived of a text whose end is missing, and `after` on the next line.
    async fn break_off(mut self, after: &str) -> io::Result<()> {
        let shown = std::mem::take(&mut self.hidden).break_off();
        self.end(shown, after).await
    }

    async fn end(&mut self, shown: String, after: &str) -> io::Result<()> {
        let mut shown = self.escape(shown, true);
        let is_in_line = match shown.chars().last() {
            Some(last) => last != '\n',
            None => self.is_in_line,
        };
        if is_in_line {
            shown.push('\n');
        }
        self.write(shown + after).await
    }

    /// As [`terminal::escape_lines`], also for a line ending that is divided.
    fn escape(&mut self, mut text: String, is_end: bool) -> String {
        if std::mem::take(&mut self.has_return) {
            text.insert(0, '\r');
        }
        if !is_end && text.ends_with('\r') {
            text.pop();
            self.has_return = true;
        }
        terminal::escape_lines(&text)
    }

    /// Writes in another thread, so that a signal works while nobody reads.
    async fn write(&mut self, text: String) -> io::Result<()> {
        let Some(last) = text.chars().last() else {
            return Ok(());
        };
        self.is_in_line = last != '\n';
        let signal = async {
            self.session.cancelled().await;
            tokio::time::sleep(GRACE).await;
        };
        tokio::select! {
            written = tokio::task::spawn_blocking(move || write_part(&text)) => {
                written.unwrap_or_else(|_| Err(io::ErrorKind::Other.into()))
            }
            () = signal => Err(io::ErrorKind::Interrupted.into()),
        }
    }
}
