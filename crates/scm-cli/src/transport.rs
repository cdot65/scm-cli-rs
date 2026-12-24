//! What every SDK client sends its requests through.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::redirect::Policy;
use scm_sdk::ErrorKind;
use scm_sdk::transport::{Transport, TransportRequest, TransportResponse};
use serde_json::json;

use crate::connection::no_https;
use crate::error::Error;
use crate::{redact, trace};

/// The headers in which the SDK sends credentials.
const CREDENTIALS: [&str; 3] = ["authorization", "x-pan-token", "x-portkey-api-key"];

/// Wraps the transport of an SDK client. Every client a command builds needs this.
///
/// It hides the credentials that a request carries from all later output. That covers the access
/// tokens the SDK fetches itself, which no command sees. With `--debug` it also adds each request to
/// the trace: never a query string, a header or a body.
#[must_use]
pub fn guarded(inner: Arc<dyn Transport>) -> Arc<dyn Transport> {
    Arc::new(Guarded(inner))
}

/// Wraps a transport and keeps the HTTP status of the last answer, which the SDK does not tell for a success.
pub(crate) fn noting_status(inner: Arc<dyn Transport>) -> (Arc<dyn Transport>, Arc<AtomicU16>) {
    let status = Arc::new(AtomicU16::new(0));
    (Arc::new(Noting(inner, Arc::clone(&status))), status)
}

struct Noting(Arc<dyn Transport>, Arc<AtomicU16>);

impl Transport for Noting {
    fn send<'a>(
        &'a self,
        request: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async move {
            let response = self.0.send(request).await?;
            self.1.store(response.status().as_u16(), Ordering::Relaxed);
            Ok(response)
        })
    }
}

/// The header in which an API takes the workspace.
const WORKSPACE: &str = "x-workspace-id";

/// Says with every request in which workspace it acts, by the name of its scope. The SDK has no way to do that for AI
/// Model Security, and no way to change a request, so this sends them itself.
pub(crate) struct InWorkspace(reqwest::Client);

impl InWorkspace {
    pub(crate) fn new(scope: &str) -> Result<Self, Error> {
        let scope = HeaderValue::from_str(scope).map_err(|_| {
            Error::Operational(
                "the scope of the workspace has a name that no header can have".into(),
            )
        })?;
        let https = https().default_headers(HeaderMap::from_iter([(
            reqwest::header::HeaderName::from_static(WORKSPACE),
            scope,
        )]));
        Ok(Self(https.build().map_err(|_| no_https())?))
    }
}

impl Transport for InWorkspace {
    fn send<'a>(
        &'a self,
        request: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async move {
            // An error of this kind has no text from outside.
            let failed = |_| scm_sdk::Error::new(ErrorKind::Transport);
            let sent = self
                .0
                .request(request.method().clone(), request.url().clone());
            let sent = sent.headers(request.headers().clone());
            let answer = sent.body(request.body().clone()).send().await;
            let answer = answer.map_err(failed)?;
            let (status, headers) = (answer.status(), answer.headers().clone());
            let body = answer.bytes_stream().map(move |part| part.map_err(failed));
            Ok(TransportResponse::new(status, headers, Box::pin(body)))
        })
    }
}

/// HTTPS with the bounds that the SDK's own transport has: no redirect, nothing sent twice, the proxies and the root
/// certificates of the system.
pub(crate) fn https() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(10))
        .http1_max_headers(128)
        .http2_max_header_list_size(16 * 1024)
        .referer(false)
        .user_agent(concat!("scm-cli/", env!("CARGO_PKG_VERSION")))
}

struct Guarded(Arc<dyn Transport>);

impl Transport for Guarded {
    fn send<'a>(
        &'a self,
        request: TransportRequest,
    ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
        Box::pin(async move {
            // Before anything else, because the answer may repeat them.
            learn_credentials(&request)?;
            let exchange = Exchange::start(&request);
            let result = self.0.send(request).await;
            exchange.finish(&result);
            result
        })
    }
}

/// A credential that cannot be hidden is not sent.
fn learn_credentials(request: &TransportRequest) -> scm_sdk::Result<()> {
    for name in CREDENTIALS {
        for value in request.headers().get_all(name) {
            let refused = || scm_sdk::Error::new(ErrorKind::Authentication);
            let value = std::str::from_utf8(value.as_bytes()).map_err(|_| refused())?;
            // `Bearer` and `Basic` are not part of the secret.
            let secret = value.split_once(' ').map_or(value, |(_, secret)| secret);
            redact::learn(secret).map_err(|_| refused())?;
        }
    }
    Ok(())
}

/// One request in the trace. Dropping it unfinished records that the request was given up.
struct Exchange {
    /// None once finished, or when there is no trace.
    id: Option<u64>,
    started: Instant,
}

impl Exchange {
    fn start(request: &TransportRequest) -> Self {
        let id = trace::next_request();
        if let Some(id) = id {
            let url = request.url();
            trace::event(
                "request",
                json!({
                    "request": id,
                    "operation": request.operation(),
                    "method": request.method().as_str(),
                    "host": url.host_str(),
                    "port": url.port_or_known_default(),
                    "path": url.path(),
                    "body_bytes": request.body().len(),
                }),
            );
        }
        Self {
            id,
            started: Instant::now(),
        }
    }

    fn finish(mut self, result: &scm_sdk::Result<TransportResponse>) {
        match result {
            Ok(response) => self.end("response", json!({ "status": response.status().as_u16() })),
            // The SDK's own text for an error names its kind and nothing from outside.
            Err(error) => self.end("failure", json!({ "error": error.to_string() })),
        }
    }

    fn end(&mut self, name: &str, mut fields: serde_json::Value) {
        if let Some(id) = self.id.take() {
            fields["request"] = id.into();
            fields["milliseconds"] = json!(self.started.elapsed().as_millis() as u64);
            trace::event(name, fields);
        }
    }
}

impl Drop for Exchange {
    fn drop(&mut self) {
        self.end("cancelled", json!({}));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use scm_sdk::auth::Authentication;
    use scm_sdk::{Client, Endpoint, RawRequest, Secret};

    use super::*;

    /// Not [`CREDENTIALS`], so that a mistake there is found.
    const HEADERS: [&str; 3] = ["authorization", "x-pan-token", "x-portkey-api-key"];

    /// Remembers the names of the credential headers it is given, and answers nothing.
    #[derive(Default)]
    struct Stub(Mutex<Vec<&'static str>>);

    impl Transport for Stub {
        fn send<'a>(
            &'a self,
            request: TransportRequest,
        ) -> Pin<Box<dyn Future<Output = scm_sdk::Result<TransportResponse>> + Send + 'a>> {
            let sent = HEADERS
                .into_iter()
                .filter(|name| request.headers().contains_key(*name));
            self.0.lock().unwrap().extend(sent);
            // The SDK does not try again after this kind of error.
            Box::pin(async { Err(scm_sdk::Error::new(ErrorKind::Decode)) })
        }
    }

    /// The credential headers that reach the inner transport, and the kind of error.
    fn send(authentication: Authentication) -> (Vec<&'static str>, ErrorKind) {
        let stub = Arc::new(Stub::default());
        let client = Client::builder(Endpoint::loopback("http://127.0.0.1:9").unwrap())
            .authentication(authentication)
            .transport(guarded(stub.clone()))
            .build()
            .unwrap();
        let error = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(client.send_bytes(RawRequest::read("things"), None))
            .err()
            .unwrap();
        (stub.0.lock().unwrap().clone(), error.kind())
    }

    fn with(header: &str, credential: &str) -> Authentication {
        let secret = Secret::new(credential).unwrap();
        match header {
            "authorization" => Authentication::bearer(secret).unwrap(),
            "x-pan-token" => Authentication::Scan {
                api_key: Some(secret),
                api_token: None,
            },
            _ => Authentication::RuntimeKey { api_key: secret },
        }
    }

    #[test]
    fn each_credential_is_hidden_once_it_is_sent() {
        for header in HEADERS {
            let credential = format!("unit-credential-in-{header}");
            let (sent, kind) = send(with(header, &credential));
            assert_eq!((sent, kind), (vec![header], ErrorKind::Decode));
            assert_eq!(redact::text(&format!("<{credential}>")), "<[redacted]>");
        }
    }

    #[test]
    fn a_credential_that_cannot_be_hidden_is_not_sent() {
        for header in HEADERS {
            let (sent, kind) = send(with(header, "q7z"));
            assert_eq!((sent, kind), (vec![], ErrorKind::Authentication));
        }
    }
}
