//! What people see of an answer, and whether it is whole. HTTP 200 does not say that.
//!
//! A problem has only words of `scm` and those that the vendor's documents list, because an answer is private.

use serde_json::{Map, Value, json};

use super::{Call, texts};
use crate::error::Error;
use crate::output::{Column, Format, Output, write_data};
use crate::{redact, terminal};

/// What an answer has for people, and why it is not whole.
#[derive(Default)]
pub(super) struct Shown {
    parts: Vec<Part>,
    /// For an answer that is no text.
    rows: Option<(Vec<Column>, Vec<Value>)>,
    pub(super) problems: Vec<String>,
}

/// The text of one choice of the model.
#[derive(Default)]
struct Part {
    heading: Option<String>,
    text: String,
    calls: Vec<String>,
    /// There is something else, such as the reasoning, which only JSON shows.
    has_more: bool,
    problem: Option<&'static str>,
}

const CUT: &str = "the answer was cut at the maximum number of tokens";
const FILTERED: &str = "a content filter stopped the answer";
const REFUSED: &str = "the model refused to answer";
const UNFINISHED: &str = "the answer is not finished";
const UNKNOWN: &str = "the answer ended for a reason that scm does not know";
const SILENT: &str = "the answer does not say whether it is finished";
const EMPTY: &str = "the answer has no text and calls no tool";

pub(super) fn read(call: Call, asked: &Value, answer: &Value) -> Shown {
    match call {
        Call::Chat => {
            let choices = chat(answer);
            let (there, wanted) = (choices.len() as u64, asked["n"].as_u64().unwrap_or(1));
            let mut shown = Shown::of_parts(choices);
            if (1..wanted).contains(&there) {
                let problem = format!("the answer has only {there} of {wanted} choices");
                shown.problems.push(problem);
            }
            shown
        }
        Call::Responses => {
            let (part, failure) = response(answer);
            let mut shown = Shown::of_parts(vec![part]);
            if let Some(failure) = failure {
                shown.problems = vec![failure];
            }
            shown
        }
        Call::Messages => Shown::of_parts(vec![message(answer)]),
        Call::CountTokens => {
            let is_there = answer.get("input_tokens").is_some_and(Value::is_number);
            Shown::of_rows(
                vec![Column::new("Input tokens", "/input_tokens")],
                vec![answer.clone()],
                (!is_there).then(|| "the answer has no number of tokens".into()),
            )
        }
        Call::Embeddings => embeddings(asked, answer),
        Call::Decisions => decisions(asked, answer),
    }
}

impl Shown {
    fn of_parts(parts: Vec<Part>) -> Self {
        let mut problems: Vec<String> = Vec::new();
        for problem in parts.iter().filter_map(|part| part.problem) {
            if !problems.iter().any(|known| known == problem) {
                problems.push(problem.into());
            }
        }
        if parts.is_empty() {
            problems.push(EMPTY.into());
        }
        Self {
            parts,
            rows: None,
            problems,
        }
    }

    fn of_rows(columns: Vec<Column>, rows: Vec<Value>, problem: Option<String>) -> Self {
        Self {
            parts: Vec::new(),
            rows: Some((columns, rows)),
            problems: problem.into_iter().collect(),
        }
    }

    /// Shows the text itself, or the rows. As JSON it is the whole `answer`, in which nothing is hidden for its
    /// name alone, because `token` is a word of the model there.
    pub(super) fn show(
        &self,
        output: &Output,
        format: Format,
        answer: &Value,
    ) -> Result<(), Error> {
        if format == Format::Json {
            return output.item(&[], answer);
        }
        if let Some((columns, rows)) = &self.rows {
            return output.list(columns, rows);
        }
        write_data(&self.to_text())?;
        if self.has_more() {
            output.status(
                "the answer has more than its text and tool calls; `--output json` shows all of it",
            );
        }
        Ok(())
    }

    /// The text and the tool calls of every choice.
    pub(super) fn to_text(&self) -> String {
        let parts: Vec<String> = self.parts.iter().map(Part::to_text).collect();
        parts.join("\n")
    }

    /// Whether there is something that is not shown as text.
    pub(super) fn has_more(&self) -> bool {
        self.parts.iter().any(|part| part.has_more)
    }

    /// The text of the first choice, as the model wrote it.
    pub(super) fn first_text(&self) -> &str {
        self.parts.first().map_or("", |part| &part.text)
    }

    /// What [`show`](Self::show) has after that text and its line ending.
    pub(super) fn after_first_text(&self) -> String {
        let mut parts = self.parts.iter();
        let mut shown = parts.next().map(Part::calls_as_text).unwrap_or_default();
        for part in parts {
            shown.push_str(&format!("\n{}", part.to_text()));
        }
        shown
    }
}

impl Part {
    /// Safe on a terminal, and with the lines of the text.
    fn to_text(&self) -> String {
        let mut shown = String::new();
        if let Some(heading) = &self.heading {
            shown.push_str(&format!("{heading}\n"));
        }
        // Secrets first, because escaping changes how they look.
        shown.push_str(&terminal::escape_lines(&redact::text(&self.text)));
        if !shown.is_empty() && !shown.ends_with('\n') {
            shown.push('\n');
        }
        shown + &self.calls_as_text()
    }

    fn calls_as_text(&self) -> String {
        let calls = self.calls.iter();
        let calls = calls.map(|call| terminal::escape(&redact::text(call)));
        calls.map(|call| format!("Tool call: {call}\n")).collect()
    }

    fn refused(&mut self, why: &str) {
        self.text.push_str(why);
        self.problem = Some(REFUSED);
    }

    /// A tool that the model wants to call. The input is a text with JSON, or a value.
    fn call(&mut self, tool: &Value, input: &str) {
        let input = match &tool[input] {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        self.calls.push(format!("{} {input}", text(tool, "name")));
    }

    fn end(mut self, problem: Option<&'static str>) -> Self {
        self.problem = self.problem.or(problem);
        if self.problem.is_none() && self.text.is_empty() && self.calls.is_empty() {
            self.problem = Some(EMPTY);
        }
        self
    }
}

pub(super) fn text<'a>(of: &'a Value, field: &str) -> &'a str {
    of[field].as_str().unwrap_or_default()
}

pub(super) fn list<'a>(of: &'a Value, field: &str) -> &'a [Value] {
    of[field].as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => text.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

/// Whether `of` has anything in a field that is not `known`, also one that `scm` has never heard of.
fn has_other(of: &Value, known: &[&str]) -> bool {
    let mut fields = of.as_object().into_iter().flatten();
    fields.any(|(name, value)| !known.contains(&name.as_str()) && !is_empty(value))
}

fn chat(answer: &Value) -> Vec<Part> {
    let choices = list(answer, "choices");
    let parts = choices.iter().map(|choice| {
        let message = &choice["message"];
        let mut part = Part {
            heading: (choices.len() > 1).then(|| format!("Choice {}:", choice["index"])),
            text: text(message, "content").into(),
            has_more: has_other(
                message,
                &["role", "content", "refusal", "tool_calls", "function_call"],
            ),
            ..Part::default()
        };
        if !text(message, "refusal").is_empty() {
            part.refused(text(message, "refusal"));
        }
        for call in list(message, "tool_calls") {
            match (&call["function"], &call["custom"]) {
                (function @ Value::Object(_), _) => part.call(function, "arguments"),
                (_, custom @ Value::Object(_)) => part.call(custom, "input"),
                _ => part.has_more = true,
            }
        }
        if message["function_call"].is_object() {
            part.call(&message["function_call"], "arguments");
        }
        part.end(match choice["finish_reason"].as_str() {
            Some("stop" | "tool_calls" | "function_call") => None,
            Some("length") => Some(CUT),
            Some("content_filter") => Some(FILTERED),
            Some(_) => Some(UNKNOWN),
            None => Some(SILENT),
        })
    });
    parts.collect()
}

/// The text of all messages, and the error of the service if it gave up.
fn response(answer: &Value) -> (Part, Option<String>) {
    let mut part = Part::default();
    let mut is_cut = false;
    for item in list(answer, "output") {
        match text(item, "type") {
            "message" => {
                if !part.text.is_empty() && !part.text.ends_with('\n') {
                    part.text.push('\n');
                }
                for content in list(item, "content") {
                    match text(content, "type") {
                        "output_text" => {
                            part.text.push_str(text(content, "text"));
                            part.has_more |= has_other(content, &["type", "text"]);
                        }
                        "refusal" => part.refused(text(content, "refusal")),
                        _ => part.has_more = true,
                    }
                }
            }
            "function_call" => part.call(item, "arguments"),
            "custom_tool_call" => part.call(item, "input"),
            _ => {
                part.has_more = true;
                continue;
            }
        }
        is_cut |= item["status"]
            .as_str()
            .is_some_and(|status| status != "completed");
    }
    let problem = match answer["status"].as_str() {
        Some("completed") => is_cut.then_some(UNFINISHED),
        Some("incomplete") => match answer["incomplete_details"]["reason"].as_str() {
            Some("max_output_tokens") => Some(CUT),
            Some("content_filter") => Some(FILTERED),
            _ => Some(UNFINISHED),
        },
        Some("in_progress" | "queued" | "cancelled") => Some(UNFINISHED),
        Some("failed") => {
            // Only a code that the vendor lists, because any other text may be private.
            let code = answer["error"]["code"]
                .as_str()
                .filter(|code| CODES.contains(code));
            let code = code.map(|code| format!(" (`{code}`)")).unwrap_or_default();
            return (part, Some(format!("the model failed{code}")));
        }
        Some(_) => Some(UNKNOWN),
        None => Some(SILENT),
    };
    (part.end(problem), None)
}

/// Why a response can fail.
const CODES: [&str; 18] = [
    "server_error",
    "rate_limit_exceeded",
    "invalid_prompt",
    "vector_store_timeout",
    "invalid_image",
    "invalid_image_format",
    "invalid_base64_image",
    "invalid_image_url",
    "image_too_large",
    "image_too_small",
    "image_parse_error",
    "image_content_policy_violation",
    "invalid_image_mode",
    "image_file_too_large",
    "unsupported_image_media_type",
    "empty_image_file",
    "failed_to_download_image",
    "image_file_not_found",
];

fn message(answer: &Value) -> Part {
    let mut part = Part::default();
    for block in list(answer, "content") {
        match text(block, "type") {
            "text" => {
                part.text.push_str(text(block, "text"));
                part.has_more |= has_other(block, &["type", "text"]);
            }
            "tool_use" => part.call(block, "input"),
            _ => part.has_more = true,
        }
    }
    part.end(match answer["stop_reason"].as_str() {
        Some("end_turn" | "stop_sequence" | "tool_use") => None,
        Some("max_tokens") => Some(CUT),
        Some("pause_turn") => Some(UNFINISHED),
        Some("refusal") => Some(REFUSED),
        Some(_) => Some(UNKNOWN),
        None => Some(SILENT),
    })
}

/// How many numbers each embedding has, and not the numbers.
fn embeddings(asked: &Value, answer: &Value) -> Shown {
    let texts = texts(asked);
    let rows: Vec<Value> = list(answer, "data")
        .iter()
        .map(|entry| json!({ "index": entry["index"], "numbers": numbers(&entry["embedding"]) }))
        .collect();
    let problem = if rows.len() != texts {
        Some(format!(
            "the number of embeddings is wrong: {} for {texts} texts",
            rows.len()
        ))
    } else if rows
        .iter()
        .any(|row| row["numbers"].as_u64().unwrap_or(0) == 0)
    {
        Some("there is an embedding without numbers".into())
    } else {
        None
    };
    let columns = vec![
        Column::new("Index", "/index"),
        Column::new("Numbers", "/numbers"),
    ];
    Shown::of_rows(columns, rows, problem)
}

/// As text, each number is four bytes in Base64.
fn numbers(embedding: &Value) -> Option<usize> {
    match embedding {
        Value::Array(list) => Some(list.len()),
        Value::String(text) => {
            let data = text.trim_end_matches('=');
            let is_base64 = |byte: u8| byte.is_ascii_alphanumeric() || b"+/".contains(&byte);
            let bytes = data.len() * 3 / 4;
            (data.bytes().all(is_base64) && data.len() % 4 != 1 && bytes % 4 == 0)
                .then_some(bytes / 4)
        }
        _ => None,
    }
}

fn decisions(asked: &Value, answer: &Value) -> Shown {
    let none = Map::new();
    let answers = answer["answers"].as_object().unwrap_or(&none);
    let value = |decision: &Value| {
        ["noul", "choice", "score"].into_iter().find_map(|field| {
            decision
                .get(field)
                .filter(|value| !value.is_null())
                .cloned()
        })
    };
    let rows = answers.iter().map(|(name, decision)| {
        json!({
            "question": name,
            "type": decision["type"],
            "answer": value(decision),
            "confidence": decision["confidence"],
        })
    });
    let rows = rows.collect();
    let questions = asked["questions"].as_object().unwrap_or(&none);
    let open = questions
        .keys()
        .filter(|name| answers.get(*name).and_then(value).is_none())
        .count();
    let problem =
        (open > 0).then(|| format!("no answer to {open} of {} questions", questions.len()));
    let columns = vec![
        Column::new("Question", "/question"),
        Column::new("Type", "/type"),
        Column::new("Answer", "/answer"),
        Column::new("Confidence", "/confidence"),
    ];
    Shown::of_rows(columns, rows, problem)
}
