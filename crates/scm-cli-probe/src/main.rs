//! Test-only program, never shipped: the real `scm` entry point plus a `probe` command that does the
//! work no shipped command does yet. The tests of this crate run it. It is a crate of its own so that
//! Cargo rebuilds it for those tests and never installs it with `scm`.
#![forbid(unsafe_code)]

mod secrets;

use std::future::{Future, pending};
use std::pin::Pin;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{ArgMatches, Command};
use scm_cli::output::{Column, Output};
use scm_cli::{Error, Globals, runtime, transport};
use scm_sdk::transport::{Transport, TransportRequest, TransportResponse};
use scm_sdk::{Client, Endpoint, ErrorKind, RawRequest, Session};

fn main() -> ExitCode {
    let probe = Command::new("probe").subcommand_required(true).subcommands(
        [
            "request", "again", "many", "blocked", "leftover", "unread", "fail", "data",
        ]
        .map(Command::new),
    );
    let probe = probe.subcommands(secrets::commands());
    scm_cli::run_with(
        scm_cli::command().subcommand(probe),
        std::env::args_os(),
        dispatch,
    )
}

fn dispatch(matches: &ArgMatches) -> Result<(), Error> {
    let Some((_, probe)) = matches.subcommand() else {
        return Err(Error::Usage("no command".into()));
    };
    let Some((mode, leaf)) = probe.subcommand() else {
        return Err(Error::Usage("no mode".into()));
    };
    let output = Output::new(&Globals::from_matches(leaf));
    match mode {
        "request" => runtime::block_on(request),
        // A command that carries on after its work was interrupted.
        "again" => runtime::block_on(request).or_else(|_| runtime::block_on(request)),
        // Requests that fail, which it does not mind.
        "many" => runtime::block_on(|session| async {
            let client = Client::builder(Endpoint::loopback("http://127.0.0.1:9")?)
                .transport(transport::guarded(Arc::new(Fails)))
                .session(session)
                .build()?;
            for _ in 0..20 {
                let _ = client.send_bytes(RawRequest::read("probe"), None).await;
            }
            Ok(())
        }),
        "blocked" => runtime::block_on(|_| async {
            eprintln!("busy");
            std::thread::sleep(Duration::from_secs(60));
            Ok(())
        }),
        "leftover" => runtime::block_on(|_| async {
            let (started, wait) = std::sync::mpsc::channel();
            tokio::task::spawn_blocking(move || {
                let _ = started.send(());
                std::thread::sleep(Duration::from_secs(60));
            });
            wait.recv()
                .map_err(|_| Error::Operational("the blocking call did not start".into()))
        }),
        // Asynchronous work is over and the program is stuck writing more than a pipe holds.
        "unread" => {
            runtime::block_on(|_| async { Ok(()) })?;
            eprintln!("busy");
            output.item(
                &[Column::new("Name", "/name")],
                &serde_json::json!({"name": "x".repeat(8 << 20)}),
            )
        }
        "fail" => runtime::block_on(|_| async {
            Err(Error::Operational("the probe failed\n\u{1b}[31m".into()))
        }),
        "echo" => secrets::echo(leaf, &output),
        "ask" => secrets::ask(leaf, &output),
        "panic" => secrets::panic(leaf),
        _ => {
            output.status("reading \u{1b}[2J");
            output.list(
                &[Column::new("Name", "/name"), Column::new("Size", "/size")],
                &[serde_json::json!({"name": "evil\u{1b}]0;title\u{7}", "size": 3})],
            )
        }
    }
}

/// Sends a request that is never answered. It opens no connection.
async fn request(session: Session) -> Result<(), Error> {
    let client = Client::builder(Endpoint::loopback("http://127.0.0.1:9")?)
        .transport(Arc::new(NeverAnswers))
        .session(session)
        .build()?;
    client.send_bytes(RawRequest::read("probe"), None).await?;
    Ok(())
}

struct NeverAnswers;

impl Transport for NeverAnswers {
    fn send<'a>(
        &'a self,
        _: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async {
            let _dropped = SaysWhenDropped;
            eprintln!("busy");
            pending().await
        })
    }
}

struct Fails;

impl Transport for Fails {
    fn send<'a>(
        &'a self,
        _: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async { Err(scm_sdk::Error::new(ErrorKind::Decode)) })
    }
}

struct SaysWhenDropped;

impl Drop for SaysWhenDropped {
    fn drop(&mut self) {
        eprintln!("request dropped");
    }
}
