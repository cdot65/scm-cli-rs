use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use scm_sdk::Endpoint;
use serde_json::json;
use url::form_urlencoded;

use crate::HarnessError;
use crate::expect::{Expect, Reply, Wait, split};
use crate::http::{Request, Response, Server, Stop};
use crate::redact::Secrets;

const TOKEN_PATH: &str = "/oauth2/access_token";

/// An HTTP server on `127.0.0.1` that answers only what the test expects.
///
/// A request the test did not expect gets status 400, and [`verify`](Self::verify) fails. So does
/// an expected request that never came. A fixture that is dropped without `verify` verifies itself
/// and panics, or prints the failure if the test has already failed.
pub struct Fixture {
    server: Server,
    shared: Arc<Shared>,
    verified: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    arrived: Condvar,
}

#[derive(Default)]
struct State {
    expected: Vec<Expected>,
    requests: Vec<Recorded>,
    unexpected: Vec<String>,
    secrets: Secrets,
}

struct Expected {
    expect: Expect,
    reply: Reply,
    seen: usize,
}

/// A request the fixture received. It holds names but no values, because any value may be a secret:
/// to check a value, put it in the [`Expect`]. Known secrets are taken out of the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    method: String,
    path: String,
    query_names: Vec<String>,
    header_names: Vec<String>,
}

impl Recorded {
    pub fn method(&self) -> &str {
        &self.method
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// In the order they were sent. A parameter without a value is listed as `[no value]`, because
    /// its name may be a misplaced value.
    pub fn query_names(&self) -> &[String] {
        &self.query_names
    }

    /// In lower case, in the order they were sent.
    pub fn header_names(&self) -> &[String] {
        &self.header_names
    }
}

/// A made-up tenant for one fixture. No two have the same secrets.
#[derive(Clone)]
pub struct TestTenant {
    pub tsg_id: String,
    pub client_id: String,
    pub client_secret: String,
    /// The token that the fixture's token endpoint gives out for this tenant.
    pub access_token: String,
}

impl TestTenant {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            tsg_id: format!("{}", 1_000_000_000 + u64::from(number)),
            client_id: format!("test-client-{number}@example.invalid"),
            client_secret: format!("test-client-secret-{number}+/="),
            access_token: format!("test-access-token-{number}"),
        }
    }
}

impl fmt::Debug for TestTenant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestTenant")
            .field("tsg_id", &self.tsg_id)
            .finish_non_exhaustive()
    }
}

impl Fixture {
    pub fn start() -> Result<Self, HarnessError> {
        let shared = Arc::new(Shared::default());
        let server = Server::start(Arc::new({
            let shared = Arc::clone(&shared);
            move |request, stop| shared.answer(request, stop)
        }))?;
        Ok(Self {
            server,
            shared,
            verified: false,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.server.address()
    }

    /// The base URL of the API.
    pub fn url(&self) -> String {
        format!("http://{}", self.address())
    }

    /// The URL of the token endpoint. See [`expect_token`](Self::expect_token).
    pub fn token_url(&self) -> String {
        format!("{}{TOKEN_PATH}", self.url())
    }

    /// The base URL as an SDK endpoint, which refuses plain HTTP to anything but loopback.
    pub fn endpoint(&self) -> Result<Endpoint, HarnessError> {
        Endpoint::loopback(&self.url())
            .map_err(|_| HarnessError::Usage("the SDK refused the fixture's address"))
    }

    /// Expects a request and answers it with `reply`. When several expectations match, the first
    /// that is still open is used.
    pub fn expect(&self, expect: Expect, reply: Reply) {
        let mut state = self.shared.lock();
        for secret in &expect.secrets {
            state.secrets.add(secret);
        }
        state.expected.push(Expected {
            expect,
            reply,
            seen: 0,
        });
    }

    /// Makes up a tenant whose secrets the fixture keeps out of everything it shows.
    pub fn tenant(&self) -> TestTenant {
        let tenant = TestTenant::new();
        self.secret(&tenant.client_secret);
        self.secret(&tenant.access_token);
        tenant
    }

    /// Expects one OAuth token request with the tenant's credentials, and gives out its token.
    pub fn expect_token(&self, tenant: &TestTenant) {
        self.expect(
            Expect::post(TOKEN_PATH)
                .oauth_client(&tenant.client_id, &tenant.client_secret)
                .form([
                    ("grant_type", "client_credentials".to_owned()),
                    ("scope", format!("tsg_id:{}", tenant.tsg_id)),
                ]),
            Reply::json(
                200,
                json!({
                    "access_token": tenant.access_token,
                    "token_type": "Bearer",
                    "expires_in": 900,
                }),
            ),
        );
    }

    /// Keeps `secret` out of everything the fixture shows. It already knows the credentials in
    /// `authorization` headers, both expected and received.
    pub fn secret(&self, secret: &str) {
        self.shared.lock().secrets.add(secret);
    }

    /// The requests received so far, expected or not.
    pub fn requests(&self) -> Vec<Recorded> {
        let state = self.shared.lock();
        let hide = |text: &String| state.secrets.hide(text);
        // A secret may have become known only after the request was recorded.
        state
            .requests
            .iter()
            .map(|request| Recorded {
                method: hide(&request.method),
                path: hide(&request.path),
                query_names: request.query_names.iter().map(hide).collect(),
                header_names: request.header_names.iter().map(hide).collect(),
            })
            .collect()
    }

    /// Waits until at least `count` requests have been received.
    pub fn wait_for_requests(&self, count: usize, limit: Duration) -> Result<(), HarnessError> {
        let (state, _) = self
            .shared
            .arrived
            .wait_timeout_while(self.shared.lock(), limit, |state| {
                state.requests.len() < count
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.requests.len() < count {
            return Err(HarnessError::Timeout(limit));
        }
        Ok(())
    }

    /// Stops the fixture and checks that it received exactly the expected requests. Call it after
    /// the client has ended.
    pub fn verify(mut self) -> Result<(), HarnessError> {
        self.check()
    }

    fn check(&mut self) -> Result<(), HarnessError> {
        self.verified = true;
        self.server.finish();
        let state = self.shared.lock();
        let mut problems = state.unexpected.clone();
        for Expected { expect, seen, .. } in &state.expected {
            if *seen < expect.times && !expect.is_optional {
                problems.push(format!(
                    "expected but not received: {} {} ({seen} of {} came)",
                    expect.method, expect.path, expect.times
                ));
            }
        }
        if problems.is_empty() {
            return Ok(());
        }
        Err(HarnessError::Fixture(
            state.secrets.hide(&problems.join("\n")),
        ))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !self.verified
            && let Err(error) = self.check()
        {
            if std::thread::panicking() {
                // A second panic would end the whole test process.
                eprintln!("{error}");
            } else {
                panic!("{error}");
            }
        }
    }
}

/// Shows the address and counts only.
impl fmt::Debug for Fixture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fixture")
            .field("address", &self.address())
            .field("requests", &self.shared.lock().requests.len())
            .finish_non_exhaustive()
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, request: Result<Request, &'static str>, stop: &Stop) -> Option<Response> {
        let reply = {
            let mut state = self.lock();
            let reply = match request {
                Ok(request) => {
                    state.learn_secrets(&request);
                    state.requests.push(record(&request));
                    state.reply(&request)
                }
                Err(reason) => {
                    state.unexpected.push(format!("received {reason}"));
                    None
                }
            };
            self.arrived.notify_all();
            reply
        };
        let Some(reply) = reply else {
            return Some(
                Reply::json(400, json!({"error": "the test did not expect this"})).into_response(),
            );
        };
        let stopped = match reply.wait {
            Wait::No => false,
            Wait::For(delay) => stop.wait(Some(delay)),
            Wait::Forever => stop.wait(None),
        };
        (!stopped).then(|| reply.into_response())
    }
}

impl State {
    /// Finds the reply for a request, or notes why there is none.
    fn reply(&mut self, request: &Request) -> Option<Reply> {
        let mut reasons = Vec::new();
        for expected in &mut self.expected {
            if !expected.expect.is_for(request) {
                continue;
            }
            let differences = expected.expect.differences(request);
            if !differences.is_empty() {
                reasons.push(format!("different: {}", differences.join("; ")));
            } else if expected.seen < expected.expect.times {
                expected.seen += 1;
                return Some(expected.reply.clone());
            } else {
                reasons.push(format!("already received {} times", expected.seen));
            }
        }
        if reasons.is_empty() {
            reasons.push("nothing is expected for this method and path".to_owned());
        }
        self.unexpected.push(format!(
            "received but not expected: {} {} ({})",
            request.method,
            split(&request.target).0,
            reasons.join(" / ")
        ));
        None
    }

    fn learn_secrets(&mut self, request: &Request) {
        for value in request.header("authorization") {
            let value = String::from_utf8_lossy(value);
            let credentials = value.split_once(' ').map_or(&*value, |(_, rest)| rest);
            self.secrets.add(credentials);
            let decoded = STANDARD.decode(credentials).unwrap_or_default();
            if let Ok(decoded) = String::from_utf8(decoded)
                && let Some((_, secret)) = decoded.split_once(':')
            {
                self.secrets.add(secret);
                for (secret, _) in form_urlencoded::parse(secret.as_bytes()) {
                    self.secrets.add(&secret);
                }
            }
        }
    }
}

fn record(request: &Request) -> Recorded {
    let (path, query) = split(&request.target);
    Recorded {
        method: request.method.clone(),
        path: path.to_owned(),
        query_names: form_urlencoded::parse(query.as_bytes())
            .map(|(name, value)| {
                // What looks like a value may be only the padding of Base64.
                if value.trim_matches('=').is_empty() {
                    "[no value]".to_owned()
                } else {
                    name.into_owned()
                }
            })
            .collect(),
        header_names: request
            .headers
            .iter()
            .map(|(name, _)| name.clone())
            .collect(),
    }
}
