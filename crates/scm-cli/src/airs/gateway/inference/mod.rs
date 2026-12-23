//! `scm airs gateway inference`: one request to a model through the AI Gateway.
//!
//! It goes to a gateway of the customer with a key of its own, and never with the login. It is billed, so it is sent
//! once, and an error says so from the moment when it may have been sent. What is asked and answered is private: it
//! is only on standard output, and no message may have it.

mod answer;
mod credentials;
mod stream;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::airs::gateway::RuntimeClient;
use scm_sdk::validation::{Mode, ValidationLimits, parse_with_limits};
use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome, RequestOptions, Session};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::super::refused;
use super::super::runtime::read_text;
use crate::cli::Globals;
use crate::connection::{self, INFERENCE_BYTES, INFERENCE_VALUES, Inference};
use crate::error::{Error, explain};
use crate::output::{Column, Format, Output};
use crate::resource::{Area, read_definition};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

/// The end of every error once the request may have been sent.
const BILLED: &str = "; the request may have been billed, and scm does not send it again";

const MORE_TIME: &str = "; `--timeout` gives it more time";

const NOTE: &str = "Each run is one request, which the provider of the model can bill. `scm` does not send it again: if \
                    the answer is lost, the error says that it may have been billed. `--timeout` is 600 seconds \
                    unless given, which is longer than for other commands, because a request that is given up may \
                    be billed too. `--dry-run` shows the request and its address, and sends nothing.\n\n\
                    The request goes to the inference endpoint of the tenant with its inference API key, and never \
                    with the login. `tenant update` saves both. The endpoint usually ends in `/v1`.\n\n\
                    If the answer is not whole, for example because it was cut at the maximum number of tokens, it \
                    is shown and the exit code is 1. The same holds if a guardrail of the gateway failed.";

/// What to do about an answer with too many numbers.
const SMALLER: &str =
    "with `encoding_format: base64` or fewer texts in the file, the answer is smaller";

/// The API that a command calls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Call {
    Chat,
    Responses,
    Messages,
    CountTokens,
    Embeddings,
    Decisions,
}

pub(super) fn area() -> Area {
    use Call::{Chat, CountTokens, Decisions, Embeddings, Messages, Responses};
    let area = Area::new("inference", "Requests to a model through the AI Gateway");
    [
        Chat,
        Responses,
        Messages,
        CountTokens,
        Embeddings,
        Decisions,
    ]
    .into_iter()
    .fold(area, |area, call| {
        area.hand_written(call.command(), move |program, matches| {
            run(call, program, matches)
        })
    })
}

impl Call {
    /// What is added to the endpoint, as the SDK does it.
    fn path(self) -> &'static str {
        match self {
            Self::Chat => "/chat/completions",
            Self::Responses => "/responses",
            Self::Messages => "/messages",
            Self::CountTokens => "/messages/count_tokens",
            Self::Embeddings => "/embeddings",
            Self::Decisions => "/decisions",
        }
    }

    /// The SDK checks a request with this before it sends it.
    fn schema(self) -> &'static str {
        match self {
            Self::Chat => "GatewayInferenceInputCreateChatCompletionRequestSchema",
            Self::Responses => "GatewayInferenceInputCreateResponseSchema",
            Self::Messages => "vendor:ai-gateway:22c32c3:createMessage:body",
            Self::CountTokens => "vendor:ai-gateway:22c32c3:countMessageTokens:body",
            Self::Embeddings => "GatewayInferenceInputCreateEmbeddingRequestSchema",
            Self::Decisions => "vendor:ai-gateway:22c32c3:createDecisions:body",
        }
    }

    /// Whether the API can send its answer in parts. The SDK refuses that for `messages`.
    fn can_stream(self) -> bool {
        matches!(self, Self::Chat | Self::Responses)
    }

    /// The argument with the text, and the flag for a file with it.
    fn text(self) -> (&'static str, &'static str) {
        match self {
            Self::Embeddings => ("text", "text-file"),
            _ => ("prompt", "prompt-file"),
        }
    }

    fn command(self) -> Command {
        let (name, about) = match self {
            Self::Chat => ("chat", "Send a prompt to the chat completions API"),
            Self::Responses => ("responses", "Send a prompt to the responses API"),
            Self::Messages => ("messages", "Send a prompt to the messages API"),
            Self::CountTokens => (
                "count-tokens",
                "Count the input tokens of a prompt for the messages API",
            ),
            Self::Embeddings => ("embeddings", "Turn a text into an embedding"),
            Self::Decisions => ("decisions", "Ask a model typed questions about a state"),
        };
        let common = [flags::timeout(), flags::dry_run()];
        if self == Self::Decisions {
            return Command::new(name)
                .about(about)
                .arg(flags::file().required(true))
                .args(common)
                .after_help(format!(
                    "The file is the whole request in YAML or JSON: `model`, `state` with the text to decide about, \
                     and `questions` with a name for each question. A question has a `type` (`noul`, `choice` or \
                     `score`), `instructions` and, if needed, `criteria`.\n\n{NOTE}"
                ));
        }
        let own = self.own_args();
        let ids: Vec<String> = own.iter().map(|arg| arg.get_id().to_string()).collect();
        let mut help = String::from(
            "`--file` has the whole request of the API in YAML or JSON, with the model, and takes the place of \
             the text and of every flag for it. ",
        );
        if self == Self::Responses {
            help.push_str(
                "`scm` sends `store: false`, so that the service does not keep the answer, unless the file has \
                 another value. ",
            );
        }
        if self.can_stream() {
            help.push_str(
                "With `--stream`, the text is shown while the model writes it, and the end is the same as \
                 without it. If the answer breaks off, the text that has arrived stays, and the exit code is 1. ",
            );
        }
        if self == Self::Embeddings {
            help.push_str(&format!(
                "`scm` can read an answer with at most {INFERENCE_VALUES} numbers. It refuses a file whose texts \
                 could have more, unless it has `encoding_format: base64`. "
            ));
        }
        Command::new(name)
            .about(about)
            .args(own)
            .arg(flags::file().conflicts_with_all(ids))
            .args(self.can_stream().then(stream_flag))
            .args(common)
            .after_help(format!(
                "{help}A text from a file or standard input is sent as it is, with its last line ending.\n\n{NOTE}"
            ))
    }

    /// The text and the flags that become fields of the request.
    fn own_args(self) -> Vec<Arg> {
        let value =
            |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
        let number = |name| value(name, "N").value_parser(value_parser!(u32).range(1..));
        let (text, text_file) = self.text();
        let mut args = vec![
            Arg::new(text)
                .value_name(if self == Self::Embeddings { "TEXT" } else { "PROMPT" })
                .help(format!(
                    "Text to send. Arguments are visible to other users of this machine: `--{text_file}` keeps it \
                     private"
                )),
            value(text_file, "PATH")
                .value_parser(value_parser!(PathBuf))
                .conflicts_with(text)
                .help("Read the text from this file, or from standard input with `-`"),
            value("model", "MODEL")
                .value_parser(NonEmptyStringValueParser::new())
                .required_unless_present("file")
                .help("Model to ask, as the gateway names it"),
        ];
        match self {
            Self::Chat | Self::Responses => {
                args.push(number("max-tokens").help("Most tokens that the model may write"));
            }
            Self::Messages => args.push(
                number("max-tokens")
                    .required_unless_present("file")
                    .help("Most tokens that the model may write; this API needs it"),
            ),
            Self::Embeddings => args.extend([
                number("dimensions").help("How many numbers the embedding should have"),
                value("encoding", "ENCODING")
                    .value_parser(["float", "base64"])
                    .help("How the service writes the numbers in JSON"),
            ]),
            Self::CountTokens | Self::Decisions => {}
        }
        if matches!(self, Self::Messages | Self::CountTokens) {
            args.push(value("system", "TEXT").help(
                "System prompt. Other users of this machine can see it too: a request with `--file` keeps it \
                 private",
            ));
        }
        args
    }

    /// The whole request, which has been checked.
    fn request(self, matches: &ArgMatches) -> Result<Value, Error> {
        let mut body = match matches.get_one::<PathBuf>("file") {
            Some(file) => read_definition(file)?,
            None => self.request_of_flags(matches)?,
        };
        credentials::hide(&body);
        if self == Self::Responses && body.get("store").is_none_or(Value::is_null) {
            body["store"] = false.into();
        }
        self.settle_stream(&mut body, self.streams(matches))?;
        let limits = ValidationLimits::for_bytes(INFERENCE_BYTES)?;
        parse_with_limits(self.schema(), body.clone(), Mode::Request, &limits)
            .map_err(|error| {
                // The SDK does not name a field that it does not know.
                let names_one = error
                    .diagnostic()
                    .is_some_and(|found| !found.path().is_empty());
                if names_one {
                    return refused("request", &error);
                }
                Error::Operational(
                    "the request has a field that scm does not know, or is not one that the API takes".into(),
                )
            })?;
        let is_blank = |field: &Value| match field {
            Value::String(text) => text.trim().is_empty(),
            Value::Object(fields) => fields.is_empty(),
            _ => false,
        };
        for name in ["model", "questions"] {
            if body.get(name).is_some_and(is_blank) {
                return Err(Error::Operational(format!(
                    "`{name}` is empty in the request"
                )));
            }
        }
        if self == Self::Embeddings {
            refuse_too_many_numbers(&body)?;
        }
        Ok(body)
    }

    fn streams(self, matches: &ArgMatches) -> bool {
        self.can_stream() && matches.get_flag("stream")
    }

    /// Only the flag asks for an answer in parts. A file that says something else is refused, because one of the two
    /// is a mistake.
    fn settle_stream(self, body: &mut Value, streams: bool) -> Result<(), Error> {
        let refuse = |why: &str| Err(Error::Operational(why.into()));
        if streams {
            if body["stream"] == false {
                return refuse("`stream` is false in the file; remove it, or leave out `--stream`");
            }
            if body["n"].as_u64().is_some_and(|choices| choices > 1) {
                return refuse(
                    "`n` is more than 1 in the file, and the parts of several choices arrive mixed; leave out \
                     `--stream`, or remove `n`",
                );
            }
            if body["stream"].is_null() {
                body["stream"] = true.into();
            }
            return Ok(());
        }
        let is_true = body["stream"] == true;
        for (is_there, what) in [
            (is_true, "`stream` is true"),
            (!body["stream_options"].is_null(), "`stream_options` is"),
        ] {
            if is_there && self.can_stream() {
                return refuse(&format!("{what} in the file; add `--stream`, or remove it"));
            }
            if is_there {
                return refuse(&format!(
                    "{what} in the file, and this command cannot show an answer in parts; remove it"
                ));
            }
        }
        Ok(())
    }

    fn request_of_flags(self, matches: &ArgMatches) -> Result<Value, Error> {
        let model = matches.get_one::<String>("model");
        // Clap requires it.
        let model = model.map(String::as_str).unwrap_or_default();
        if model.trim().is_empty() {
            return Err(Error::Usage("`--model` needs a value".into()));
        }
        let text = self.typed_or_read(matches)?;
        let messages = |text: String| json!([{ "role": "user", "content": text }]);
        let mut body = match self {
            Self::Responses | Self::Embeddings => json!({ "input": text }),
            _ => json!({ "messages": messages(text) }),
        };
        body["model"] = model.into();
        let most = match self {
            // The API has given up `max_tokens` for this one.
            Self::Chat => "max_completion_tokens",
            Self::Responses => "max_output_tokens",
            _ => "max_tokens",
        };
        for (flag, field) in [("max-tokens", most), ("dimensions", "dimensions")] {
            if let Ok(Some(number)) = matches.try_get_one::<u32>(flag) {
                body[field] = (*number).into();
            }
        }
        for (flag, field) in [("system", "system"), ("encoding", "encoding_format")] {
            if let Ok(Some(text)) = matches.try_get_one::<String>(flag) {
                body[field] = text.as_str().into();
            }
        }
        Ok(body)
    }

    /// What was typed is never repeated.
    fn typed_or_read(self, matches: &ArgMatches) -> Result<String, Error> {
        let (text, file) = self.text();
        if let Some(path) = matches.get_one::<PathBuf>(file) {
            return read_text(&format!("--{file}"), path);
        }
        let usage = |message: String| Err(Error::Usage(message));
        match matches.get_one::<String>(text) {
            None => usage(format!(
                "there is nothing to send; give a {text}, `--{file}` or `--file`, with `-` as the path for \
                 standard input"
            )),
            Some(typed) if typed == "-" => usage(format!(
                "`-` is no {text}; `--{file} -` reads it from standard input"
            )),
            Some(typed) if typed.trim().is_empty() => usage(format!("the {text} is blank")),
            Some(typed) => Ok(typed.clone()),
        }
    }

    /// Sends it once: the SDK does not try such a request again.
    async fn send(
        self,
        client: &RuntimeClient,
        body: Value,
        options: &RequestOptions,
    ) -> scm_sdk::Result<Value> {
        let options = Some(options);
        match self {
            Self::Chat => json(
                client
                    .create_chat_completion(&typed(body)?, options)
                    .await?,
            ),
            Self::Responses => json(client.create_response(&typed(body)?, options).await?),
            Self::Messages => json(client.create_message(&typed(body)?, options).await?),
            Self::CountTokens => json(client.count_message_tokens(&typed(body)?, options).await?),
            Self::Embeddings => json(client.create_embedding(&typed(body)?, options).await?),
            Self::Decisions => json(client.create_decisions(&typed(body)?, options).await?),
        }
    }
}

fn stream_flag() -> Arg {
    Arg::new("stream")
        .long("stream")
        .action(ArgAction::SetTrue)
        .help("Show the text as it arrives, only with `--output pretty`; `--timeout` is for the whole answer")
}

/// How many texts get an embedding.
fn texts(body: &Value) -> usize {
    match &body["input"] {
        // A list of numbers is one text, as tokens.
        Value::Array(list) if !list.iter().all(Value::is_number) => list.len(),
        _ => 1,
    }
}

fn is_base64(body: &Value) -> bool {
    body["encoding_format"] == "base64"
}

/// The answer would be billed and then lost.
fn refuse_too_many_numbers(body: &Value) -> Result<(), Error> {
    // Hardly any model makes more than this many numbers.
    let numbers = body["dimensions"].as_u64().unwrap_or(4096);
    let texts = texts(body);
    // Each embedding also has a few fields.
    let values = numbers.saturating_add(8).saturating_mul(texts as u64);
    if is_base64(body) || texts == 1 || values <= INFERENCE_VALUES {
        return Ok(());
    }
    let unknown = if body["dimensions"].is_u64() {
        ""
    } else {
        ", or `dimensions` says that they have fewer numbers"
    };
    Err(Error::Operational(format!(
        "the embeddings of {texts} texts can have more numbers than the {INFERENCE_VALUES} that scm can read; \
         {SMALLER}{unknown}"
    )))
}

fn typed<T: DeserializeOwned>(body: Value) -> scm_sdk::Result<T> {
    serde_json::from_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))
}

fn json(answer: impl Serialize) -> scm_sdk::Result<Value> {
    serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode))
}

fn run(call: Call, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let streams = call.streams(matches);
    if streams && globals.format != Format::Pretty {
        return Err(Error::Usage(
            "`--stream` shows a text while it arrives, which only `--output pretty` can; leave out one of the two"
                .into(),
        ));
    }
    let body = call.request(matches)?;
    // The flag has a default.
    let seconds = matches.get_one::<u32>("timeout").copied().unwrap_or(600);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    if matches.get_flag("dry-run") {
        let inference = connection::inference(program, &tenant, Session::new())?;
        return show_request(call, &inference, &body, seconds, &output);
    }
    let mut answer = None;
    let (to_show, body, tenant, output) = (&mut answer, &body, &tenant, &output);
    runtime::block_on(|session| async move {
        let inference = connection::inference(program, tenant, session.clone())?;
        let options = RequestOptions::with_timeout(Duration::from_secs(seconds.into()))?
            .without_response_defaults();
        let failed = |error| failed(call, program, tenant, &inference, body, &error);
        let status = || inference.status.load(Ordering::Relaxed);
        if streams {
            let client = &inference.client;
            let shown = stream::show(call, client, body, &options, &session, output).await;
            let problems = match shown {
                Ok(problems) => problems,
                Err(stream::Failure::BrokeOff(problem)) => vec![problem],
                Err(stream::Failure::Refused(error)) => return Err(failed(error)),
            };
            return judge(problems, status());
        }
        let result = call.send(&inference.client, body.clone(), &options).await;
        *to_show = Some((result.map_err(failed)?, status()));
        Ok(())
    })?;
    if streams {
        return Ok(());
    }
    let (answer, status) =
        answer.ok_or_else(|| Error::Operational(format!("the request did not finish{BILLED}")))?;

    let shown = answer::read(call, body, &answer);
    let written = shown.show(output, globals.format, &answer);
    let mut problems = shown.problems;
    match written {
        Err(Error::Operational(problem)) => problems.insert(0, problem),
        other => other?,
    }
    judge(problems, status)
}

/// The end of a command that has shown an answer with these problems.
fn judge(mut problems: Vec<String>, status: u16) -> Result<(), Error> {
    if status == 246 {
        problems.push(
            "a guardrail of the gateway failed for it, and it was let through (HTTP 246)".into(),
        );
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "{}{BILLED}",
        problems.join("; ")
    )))
}

/// The key is only named, as the credential of the tenant that it is. Other credentials are hidden.
fn show_request(
    call: Call,
    inference: &Inference,
    body: &Value,
    seconds: u32,
    output: &Output,
) -> Result<(), Error> {
    let endpoint = inference.client.client().endpoint().url().as_str();
    let request = json!({
        "method": "POST",
        "url": format!("{}{}", endpoint.trim_end_matches('/'), call.path()),
        "timeout_seconds": seconds,
        "body": credentials::hide(body),
    });
    let columns = [
        Column::new("URL", "/url"),
        Column::new("Timeout (s)", "/timeout_seconds"),
        Column::new("Request", "/body"),
    ];
    output.item(&columns, &request)?;
    output.status("dry run: this request would go out with the inference API key of the tenant; nothing was sent");
    Ok(())
}

/// Any error after the request says that it may have been billed, a refusal too: a guardrail can refuse what the
/// model has answered already, and nobody says when the gateway bills.
fn failed(
    call: Call,
    program: Program,
    tenant: &Tenant,
    inference: &Inference,
    body: &Value,
    error: &SdkError,
) -> Error {
    let update = format!("`{} {}`", program.spell("tenant update"), tenant.name());
    let mut message = match (error.kind(), error.status()) {
        (ErrorKind::Http, Some(status @ (401 | 403))) => format!(
            "the gateway did not accept the inference API key of the tenant, or does not let it do this (HTTP \
             {status}); {update} changes the key"
        ),
        (ErrorKind::Http, Some(404 | 405)) => {
            let mut message = explain(error);
            if has_one_version(inference) {
                message.push_str("; the gateway may not know the model or this API");
            } else {
                message.push_str(&format!(
                    "; an inference endpoint usually has one `/v1` at its end and nothing after it, and that of \
                     the tenant does not; {update} changes it"
                ));
            }
            message
        }
        (ErrorKind::Http, Some(446)) => {
            "a guardrail of the gateway refused the request or its answer (HTTP 446)".into()
        }
        (ErrorKind::Deadline, _) => {
            format!("{}{MORE_TIME}", explain(error))
        }
        // The SDK reports too many values in either way.
        (ErrorKind::Limit | ErrorKind::Decode, Some(200))
            if call == Call::Embeddings && texts(body) > 1 && !is_base64(body) =>
        {
            format!(
                "{}; it may have more than the {INFERENCE_VALUES} numbers that scm can read: {SMALLER}",
                explain(error)
            )
        }
        _ => explain(error),
    };
    if error.remote_outcome() != RemoteOutcome::NotSent {
        message.push_str(BILLED);
    }
    Error::Operational(message)
}

/// Whether the endpoint ends in `/v1` and has no second one.
fn has_one_version(inference: &Inference) -> bool {
    let path = inference.client.client().endpoint().url().path();
    let mut parts = path.trim_end_matches('/').rsplit('/');
    parts.next() == Some("v1") && parts.all(|part| part != "v1")
}
