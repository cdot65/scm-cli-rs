//! The one way to build an SDK client for a registered tenant (DESIGN section 6).
//!
//! A command that calls an API makes a [`Connection`] inside [`crate::runtime::block_on`] and takes a
//! client from it for each host. The clients share one access token. The runtime scanner and AI Gateway
//! inference take credentials of their own, so [`scanner`] and [`inference`] make a client without a sign-in.

use std::sync::Arc;
use std::sync::atomic::AtomicU16;
use std::time::Duration;

use hyper_util::client::proxy::matcher::Matcher;
use scm_sdk::airs::gateway::RuntimeClient;
use scm_sdk::airs::scan::Scanner;
use scm_sdk::auth::{Authentication, OAuthProvider};
use scm_sdk::transport::{ReqwestTransport, Transport};
use scm_sdk::{Client, Endpoint, ErrorKind, Limits, OriginPolicy, RequestOptions, Session};

use crate::error::Error;
use crate::secret::Secret;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant, parse_endpoint};
use crate::transport::{InWorkspace, guarded, noting_status};

/// How long one operation may take, with the sign-in and any retries. The SDK also gives up after 10
/// seconds without a connection, and after 30 without an access token.
pub(crate) const OPERATION_TIME: Duration = Duration::from_secs(60);

/// The most bytes in the request of a scan and in its answer, which may repeat the texts. JSON can need six
/// bytes for one, so this has room for a prompt and a response of 2 MiB each, and 2 MiB for the rest.
pub(crate) const SCAN_BYTES: usize = (2 * 2 * 6 + 2) * 1024 * 1024;

/// The most bytes in a request for inference and in its answer. A request may have pictures in it, and an answer
/// thousands of numbers for each of many texts in Base64. As JSON numbers, those reach [`INFERENCE_VALUES`] first.
pub(crate) const INFERENCE_BYTES: usize = 64 * 1024 * 1024;

/// The most JSON values that the SDK takes in an answer of up to [`INFERENCE_BYTES`].
pub(crate) const INFERENCE_VALUES: u64 = 800_000;

/// The most bytes in one event of an answer in parts, which the SDK allows. The last event of the responses API has the
/// whole answer in it.
const INFERENCE_EVENT_BYTES: usize = 16 * 1024 * 1024;

/// How to reach one tenant. Nothing is sent before the first request.
pub struct Connection {
    tenant: Tenant,
    session: Session,
    transport: Arc<dyn Transport>,
    sign_in: Arc<OAuthProvider>,
}

impl Connection {
    /// `session` is the one that [`crate::runtime::block_on`] gives, so that a signal stops every
    /// request.
    pub fn new(tenant: &Tenant, session: Session) -> Result<Self, Error> {
        refuse_proxy(&tenant.endpoint(Service::Token)?)?;
        let transport = transport()?;
        let context = tenant.auth_context()?;
        let issuer = OriginPolicy::new([context.issuer().clone()]);
        let sign_in = OAuthProvider::new(
            context,
            tenant.client_secret().to_sdk(),
            Arc::clone(&transport),
            Arc::new(issuer),
            session.clone(),
        )?;
        Ok(Self {
            tenant: tenant.clone(),
            session,
            transport,
            sign_in: Arc::new(sign_in),
        })
    }

    /// Gets the access token now. Otherwise the first request does.
    pub(crate) async fn sign_in(&self, options: &RequestOptions) -> scm_sdk::Result<()> {
        self.sign_in.get_token(Some(options)).await.map(drop)
    }

    /// A client for the services on one host. It sends the access token to that host only.
    pub fn client(&self, service: Service) -> Result<Client, Error> {
        self.client_with(service, Limits::default())
    }

    /// The same for a call whose answer can have up to `bytes`, which is more than other answers may.
    pub(crate) fn client_for_answers_of(
        &self,
        service: Service,
        bytes: usize,
    ) -> Result<Client, Error> {
        let mut limits = Limits::default();
        limits.max_response_bytes = bytes;
        self.client_with(service, limits)
    }

    /// A client that says with each request in which workspace it acts, by the name of its scope. The sign-in does
    /// not say it, and no other client does. With an empty `scope` it is as [`client`](Self::client).
    pub(crate) fn client_in_workspace(
        &self,
        service: Service,
        scope: &str,
    ) -> Result<Client, Error> {
        if scope.is_empty() {
            return self.client(service);
        }
        let transport = guarded(Arc::new(InWorkspace::new(scope)?));
        self.client_through(transport, service, Limits::default())
    }

    fn client_with(&self, service: Service, limits: Limits) -> Result<Client, Error> {
        self.client_through(Arc::clone(&self.transport), service, limits)
    }

    fn client_through(
        &self,
        transport: Arc<dyn Transport>,
        service: Service,
        limits: Limits,
    ) -> Result<Client, Error> {
        build(
            self.tenant.endpoint(service)?,
            // The SDK's client of a product adds the tenant's ID as a header if the product needs it.
            Authentication::oauth(self.sign_in.clone(), false),
            transport,
            self.session.clone(),
            limits,
        )
    }
}

/// The client of the runtime scanner. It has only the scanner's own credentials, and nothing in it can sign in,
/// so it works while the token endpoint does not.
pub(crate) fn scanner(
    program: Program,
    tenant: &Tenant,
    session: Session,
) -> Result<Scanner, Error> {
    let credentials = tenant.scanner_credentials();
    if credentials.iter().all(Option::is_none) {
        return Err(Error::Operational(format!(
            "the registered tenant has no API key or token for the scanner; set one with `{} {}` and \
             `--scanner-api-key-prompt` or `--scanner-api-token-prompt`, or with `-file` or `-stdin` in the \
             place of `-prompt`",
            program.spell("tenant update"),
            tenant.name()
        )));
    }
    let [key, token] = credentials.map(|secret| secret.map(Secret::to_sdk));
    let mut limits = Limits::default();
    limits.max_request_bytes = SCAN_BYTES;
    limits.max_response_bytes = SCAN_BYTES;
    let client = build(
        tenant.scanner_endpoint()?,
        Authentication::scan(key, token)?,
        transport()?,
        session,
        limits,
    )?;
    Ok(Scanner::new(client)?)
}

/// The client for AI Gateway inference, and the HTTP status of its last answer.
pub(crate) struct Inference {
    pub(crate) client: RuntimeClient,
    pub(crate) status: Arc<AtomicU16>,
}

/// As [`scanner`], with the inference key alone. A request needs its own time limit, which goes with its options.
pub(crate) fn inference(
    program: Program,
    tenant: &Tenant,
    session: Session,
) -> Result<Inference, Error> {
    let (key, endpoint) = (tenant.inference_key(), tenant.inference_endpoint()?);
    let (Some(key), Some(endpoint)) = (key, endpoint.clone()) else {
        let mut missing = Vec::new();
        if key.is_none() {
            missing.push(
                "`--inference-api-key-prompt` (or `-file` or `-stdin` in the place of `-prompt`)",
            );
        }
        if endpoint.is_none() {
            missing.push("`--inference-endpoint <URL>`, which usually ends in `/v1`");
        }
        return Err(Error::Operational(format!(
            "the registered tenant lacks settings for inference; set them with `{} {}` and {}",
            program.spell("tenant update"),
            tenant.name(),
            missing.join(", and ")
        )));
    };
    let (transport, status) = noting_status(transport()?);
    let authentication = Authentication::runtime_key(key.to_sdk())?;
    let limits = inference_limits();
    let client = build(endpoint, authentication, transport, session, limits)?;
    Ok(Inference {
        client: RuntimeClient::new(client)?,
        status,
    })
}

fn inference_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_request_bytes = INFERENCE_BYTES;
    limits.max_response_bytes = INFERENCE_BYTES;
    limits.max_event_bytes = INFERENCE_EVENT_BYTES;
    // A model can think for minutes between two parts. Only the time limit of the request counts, and this is the
    // longest that the SDK takes.
    limits.stream_idle_timeout = Duration::from_secs(24 * 60 * 60);
    limits
}

pub(crate) fn no_https() -> Error {
    Error::Operational(
        "HTTPS cannot be set up; check that this machine has root certificates, and SSL_CERT_FILE and SSL_CERT_DIR \
         if they are set"
            .into(),
    )
}

fn transport() -> Result<Arc<dyn Transport>, Error> {
    // It takes no settings from us, so only what it reads from the system can be wrong.
    let https = ReqwestTransport::new().map_err(|_| no_https())?;
    Ok(guarded(Arc::new(https)))
}

/// A client that sends its credentials to `endpoint` only.
fn build(
    endpoint: Endpoint,
    authentication: Authentication,
    transport: Arc<dyn Transport>,
    session: Session,
    mut limits: Limits,
) -> Result<Client, Error> {
    refuse_proxy(&endpoint)?;
    limits.operation_timeout = OPERATION_TIME;
    let client = Client::builder(endpoint)
        .authentication(authentication)
        .transport(transport)
        .session(session)
        .limits(limits)
        .build()?;
    Ok(client)
}

/// The same client for a service whose SDK client takes the host with a path, such as `/iam/v1`.
pub fn under(client: &Client, path: &str) -> scm_sdk::Result<Client> {
    let host = client.endpoint().url().as_str().trim_end_matches('/');
    client.with_endpoint(parse_endpoint(&format!("{host}{path}"))?)
}

/// For a call whose answer shows a missing list as an empty one, because the SDK puts in what is not there. With
/// these options it leaves the field out.
pub(crate) fn without_response_defaults() -> scm_sdk::Result<RequestOptions> {
    Ok(RequestOptions::with_timeout(OPERATION_TIME)?.without_response_defaults())
}

/// Fails if a proxy would carry requests to an `http` endpoint. Those are always on this machine, and
/// nothing encrypts them, so the proxy could read the credentials. The SDK's transport has no way to
/// go around a proxy.
fn refuse_proxy(endpoint: &Endpoint) -> Result<(), Error> {
    let url = endpoint.url();
    if url.scheme() != "http" {
        return Ok(());
    }
    let origin = endpoint.origin().parse();
    let origin = origin.map_err(|_| scm_sdk::Error::new(ErrorKind::Configuration))?;
    if Matcher::from_system().intercept(&origin).is_none() {
        return Ok(());
    }
    // NO_PROXY takes an IPv6 address without its brackets.
    let host = url.host_str().unwrap_or_default();
    let host = host.trim_matches(['[', ']']);
    Err(Error::Operational(format!(
        "a proxy would receive the credentials for {} unencrypted; add {host} to NO_PROXY",
        endpoint.origin()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No test waits for longer than the 30 seconds that the SDK has for this.
    #[test]
    fn a_pause_in_an_answer_may_be_as_long_as_the_time_limit() {
        let limits = inference_limits();
        assert!(limits.validate().is_ok());
        assert!(limits.stream_idle_timeout >= Duration::from_secs(3600));
    }
}
