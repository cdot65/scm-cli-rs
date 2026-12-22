//! The worst a command could do with a secret: write whatever the API repeats of it everywhere.

use std::future::Future;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use scm_cli::output::{Column, Output};
use scm_cli::secret::Secret;
use scm_cli::{Error, runtime, transport};
use scm_sdk::auth::AuthContext;
use scm_sdk::transport::{Transport, TransportRequest, TransportResponse};
use scm_sdk::{Client, Endpoint, ErrorKind, OriginPolicy, RawRequest, Session};
use serde_json::{Value, json};

pub fn commands() -> [Command; 3] {
    let secret = [
        Arg::new("secret-stdin")
            .long("secret-stdin")
            .action(ArgAction::SetTrue),
        Arg::new("secret-file")
            .long("secret-file")
            .value_parser(value_parser!(PathBuf)),
    ];
    let connection = ["api", "token-url", "client-id", "tsg-id"]
        .map(|name| Arg::new(name).long(name).required(true));
    [
        Command::new("echo")
            .args(&secret)
            .args(connection)
            .arg(Arg::new("wait").long("wait").action(ArgAction::SetTrue)),
        Command::new("ask").args(&secret),
        Command::new("panic").args(secret),
    ]
}

fn secret(matches: &ArgMatches) -> Result<Secret, Error> {
    match matches.get_one::<PathBuf>("secret-file") {
        Some(path) => Secret::from_file(path),
        None => Secret::from_stdin(),
    }
}

/// Signs in, sends a request with the client secret in its path and query, and writes the answer as
/// status, data and error. With `--wait`, a second request is in flight before the error.
pub fn echo(matches: &ArgMatches, output: &Output) -> Result<(), Error> {
    let secret = secret(matches)?;
    let text = |name: &str| {
        let value = matches.get_one::<String>(name);
        value.cloned().unwrap_or_default()
    };
    let api = Endpoint::loopback(&text("api"))?;
    let context = AuthContext::new(
        Endpoint::loopback(&text("token-url"))?,
        text("client-id"),
        1,
        text("tsg-id"),
    )?;
    let heard = Arc::new(Mutex::new(String::new()));
    let transport = transport::guarded(Arc::new(Plain {
        heard: Arc::clone(&heard),
    }));
    runtime::block_on(|session: Session| async move {
        let client = Client::builder(api.clone())
            .oauth_credentials(context, secret.to_sdk(), false)
            .destination_policy(Arc::new(OriginPolicy::new([api])))
            .transport(transport)
            .session(session)
            .build()?;
        let request = RawRequest::read("things")
            .segment(secret.expose())?
            .query([("key".into(), secret.expose().into())]);
        let failed = client.send_json::<Value>(request, None).await.err();
        let answer = heard.lock().unwrap_or_else(PoisonError::into_inner).clone();

        output.status(&format!("the API said {answer}"));
        output.item(
            &[Column::new("Text", "/text"), Column::new("Json", "/json")],
            &json!({
                "text": answer,
                "json": serde_json::from_str::<Value>(&answer).unwrap_or_default(),
            }),
        )?;
        if matches.get_flag("wait") {
            let _ = client
                .send_json::<Value>(RawRequest::read("wait"), None)
                .await;
        }
        let kind = failed.map_or_else(String::new, |error| error.to_string());
        Err(Error::Operational(format!("{kind}: {answer}")))
    })
}

/// Asks for a secret. The question quotes the secret in `--secret-file`, if there is one.
pub fn ask(matches: &ArgMatches, output: &Output) -> Result<(), Error> {
    let label = match matches.get_one::<PathBuf>("secret-file") {
        Some(path) => format!("Not {}", Secret::from_file(path)?.expose()),
        None => "Client secret".into(),
    };
    let secret = Secret::from_prompt(&label)?;
    output.item(
        &[
            Column::new("Secret", "/secret"),
            Column::new("Bytes", "/bytes"),
        ],
        &json!({"secret": secret.expose(), "bytes": secret.expose().len()}),
    )
}

/// As a slip in the code would, for example by cutting a text in the middle of a character.
pub fn panic(matches: &ArgMatches) -> Result<(), Error> {
    let secret = secret(matches)?;
    panic!("cannot use {}", secret.expose());
}

/// One plain HTTP/1.1 request on a connection of its own. The probe cannot use the SDK's transport,
/// because its feature would reach the library under test but not a release.
struct Plain {
    /// The body of the last answer.
    heard: Arc<Mutex<String>>,
}

impl Transport for Plain {
    fn send<'a>(
        &'a self,
        request: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async move {
            let failed = || scm_sdk::Error::new(ErrorKind::Transport);
            let answer = tokio::task::spawn_blocking(move || exchange(&request))
                .await
                .map_err(|_| failed())?
                .map_err(|_| failed())?;
            let (status, headers, body) = parse(&answer).ok_or_else(failed)?;
            *self.heard.lock().unwrap_or_else(PoisonError::into_inner) =
                String::from_utf8_lossy(body).into_owned();
            Ok(TransportResponse::from_bytes(
                status,
                headers,
                Bytes::copy_from_slice(body),
            ))
        })
    }
}

fn exchange(request: &TransportRequest) -> io::Result<Vec<u8>> {
    let url = request.url();
    let mut stream = TcpStream::connect(&*url.socket_addrs(|| None)?)?;
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let mut head = format!("{} {target} HTTP/1.1\r\n", request.method()).into_bytes();
    for (name, value) in request.headers() {
        head.extend_from_slice(name.as_str().as_bytes());
        head.extend_from_slice(b": ");
        head.extend_from_slice(value.as_bytes());
        head.extend_from_slice(b"\r\n");
    }
    let (host, length) = (url.authority(), request.body().len());
    head.extend_from_slice(
        format!("host: {host}\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n").as_bytes(),
    );
    stream.write_all(&head)?;
    stream.write_all(request.body())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    Ok(answer)
}

fn parse(answer: &[u8]) -> Option<(StatusCode, HeaderMap, &[u8])> {
    let end = answer.windows(4).position(|part| part == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&answer[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let mut headers = HeaderMap::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        headers.append(
            HeaderName::from_bytes(name.as_bytes()).ok()?,
            HeaderValue::from_str(value.trim()).ok()?,
        );
    }
    Some((status, headers, &answer[end + 4..]))
}
