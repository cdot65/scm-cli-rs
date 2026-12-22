//! The child process for the tests of the SDK client. It reads a path from the API with the real
//! client, as `scm` will: credentials on standard input, data on standard output, and exit code 130
//! or 143 when interrupted.
//!
//! It is not part of the test harness, because `scm` is tested with the harness: the SDK features
//! turned on here would reach the `scm` under test, but not a release.
#![forbid(unsafe_code)]

use std::error::Error;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;

use scm_sdk::auth::AuthContext;
use scm_sdk::{Client, Endpoint, OriginPolicy, RawRequest, Secret};
use tokio::signal::unix::{SignalKind, signal};

/// The policy admits only the API's own origin.
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [api, token_url, path] = args.as_slice() else {
        return Err("usage: sdk-probe <api> <token-url> <path>".into());
    };
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;

    let credentials: serde_json::Value = serde_json::from_reader(io::stdin())?;
    let field = |name: &str| credentials[name].as_str().unwrap_or_default().to_owned();
    let api = Endpoint::loopback(api)?;
    let context = AuthContext::new(
        Endpoint::loopback(token_url)?,
        field("client_id"),
        1,
        field("tsg_id"),
    )?;
    let client = Client::builder(api.clone())
        .oauth_credentials(context, Secret::new(field("client_secret"))?, false)
        .destination_policy(Arc::new(OriginPolicy::new([api])))
        .build()?;

    tokio::select! {
        answer = client.send_json::<serde_json::Value>(RawRequest::read(path), None) => {
            println!("{}", answer?);
            Ok(ExitCode::SUCCESS)
        }
        _ = interrupt.recv() => Ok(ExitCode::from(130)),
        _ = terminate.recv() => Ok(ExitCode::from(143)),
    }
}
