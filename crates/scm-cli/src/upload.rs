//! Uploads a file to an address that a service signed for it (DESIGN section 6).
//!
//! The address is of a storage, which need not be one of Palo Alto Networks, and whoever has it can upload. So this
//! is no request of an SDK client: it has no credentials and no workspace, only what the service said to send. It
//! goes to that address once, and nowhere else. The answer of the storage can repeat the address, so nobody sees
//! more of it than the HTTP status.

use std::net::IpAddr;
use std::time::Duration;

use reqwest::Url;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use scm_sdk::{Endpoint, Session};
use serde_json::{Map, Value, json};

use crate::connection::no_https;
use crate::error::Error;
use crate::transport::https;
use crate::{redact, trace};

/// How long an upload may take. It is enough for 100 MiB at 1 Mbit/s, and a signed address is good for as long.
pub(crate) const UPLOAD_TIME: Duration = Duration::from_secs(15 * 60);

/// Headers that no service has a reason to ask for: credentials, and what says where a request ends.
const REFUSED: [&str; 12] = [
    "authorization",
    "connection",
    "content-length",
    "cookie",
    "expect",
    "keep-alive",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// A signed address with the headers that belong to it.
pub(crate) struct Slot {
    url: Url,
    headers: HeaderMap,
    is_here: bool,
}

impl Slot {
    /// `asked` is where the address comes from. Only a tenant that is itself on this machine can name another
    /// address here. An error never quotes the address or a header.
    pub(crate) fn new(
        url: &str,
        headers: &Map<String, Value>,
        asked: &Endpoint,
    ) -> Result<Self, Error> {
        let refused = |what: &str| {
            Error::Operational(format!(
                "scm does not send the archive to the address that the service gave, because {what}"
            ))
        };
        if has_known_secret(url) {
            return Err(refused("it has a credential in it"));
        }
        let url = Url::parse(url).map_err(|_| refused("it is not a URL"))?;
        let is_here = is_loopback(&url) && asked.url().scheme() == "http";
        if !is_here && !is_public(&url) {
            return Err(refused("it is not an HTTPS address with a host name"));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(refused("it has a user name or a password in it"));
        }
        let mut sent = HeaderMap::new();
        for (name, value) in headers {
            let name = HeaderName::from_bytes(name.as_bytes());
            let value = value.as_str();
            let parsed = value.and_then(|value| HeaderValue::from_str(value).ok());
            let (Ok(name), Some(value), Some(mut parsed)) = (name, value, parsed) else {
                return Err(refused("one of its headers is not usable"));
            };
            if name == "host" {
                // The client writes it, from the address.
                if !is_host_of(value, &url) {
                    return Err(refused("its header `Host` names another one"));
                }
                continue;
            }
            if REFUSED.contains(&name.as_str()) || has_known_secret(value) {
                return Err(refused("one of its headers is not one to send there"));
            }
            parsed.set_sensitive(true);
            sent.insert(name, parsed);
        }
        Ok(Self {
            url,
            headers: sent,
            is_here,
        })
    }

    /// Sends the file with one request, which is never repeated.
    pub(crate) async fn put(
        self,
        file: Vec<u8>,
        limit: Duration,
        session: &Session,
    ) -> Result<(), Error> {
        let mut client = https();
        if self.is_here {
            // Nothing encrypts this one.
            client = client.no_proxy();
        }
        let client = client.build().map_err(|_| no_https())?;
        trace::event("upload", json!({ "body_bytes": file.len() }));
        let request = client.put(self.url).headers(self.headers).body(file);
        let sent = tokio::select! {
            biased;
            () = session.cancelled() => {
                trace::event("upload cancelled", json!({}));
                return Err(Error::Operational("the upload was stopped".into()));
            }
            sent = request.timeout(limit).send() => sent,
        };
        // The text of an error has the address in it.
        let status = sent.map_err(|error| {
            let why = if error.is_timeout() && !error.is_connect() {
                format!("it was not done after {} seconds", limit.as_secs())
            } else if error.is_connect() {
                "the storage cannot be reached".into()
            } else {
                "the connection to the storage broke".into()
            };
            trace::event("upload failure", json!({ "error": why }));
            Error::Operational(format!("the upload of the archive failed: {why}"))
        })?;
        let status = status.status();
        trace::event("uploaded", json!({ "status": status.as_u16() }));
        if status.is_success() {
            return Ok(());
        }
        Err(Error::Operational(format!(
            "the storage did not take the archive (HTTP {})",
            status.as_u16()
        )))
    }
}

/// Also if it is encoded as a part of an address is.
fn has_known_secret(text: &str) -> bool {
    let decoded = Url::parse(text).ok();
    let decoded = decoded.iter().flat_map(Url::query_pairs);
    redact::text(text) != text
        || decoded.into_iter().any(|(name, value)| {
            redact::text(&name) != name.as_ref() || redact::text(&value) != value.as_ref()
        })
}

fn is_loopback(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let host = host.trim_matches(['[', ']']).parse::<IpAddr>();
    url.scheme() == "http" && host.is_ok_and(|host| host.is_loopback())
}

/// Whether it can be a storage on the internet. The archive is not for a machine that the service names by its
/// number, or for this one.
fn is_public(url: &Url) -> bool {
    let host = url.domain().unwrap_or_default().trim_end_matches('.');
    url.scheme() == "https" && host.contains('.') && !host.ends_with(".localhost")
}

fn is_host_of(value: &str, url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or_default();
    value.eq_ignore_ascii_case(&format!("{host}:{port}"))
        || (url.port().is_none() && value.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    /// A storage that takes the connection and never answers.
    #[test]
    fn an_upload_ends_at_its_time_limit() {
        let storage = TcpListener::bind("127.0.0.1:0").unwrap();
        let here = format!("http://{}", storage.local_addr().unwrap());
        let url = format!("{here}/slipway?Seal=pitch");
        let slot = Slot::new(&url, &Map::new(), &Endpoint::loopback(&here).unwrap()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let limit = Duration::from_millis(200);
        let session = Session::new();
        let put = slot.put(vec![7; 10], limit, &session);
        let Err(Error::Operational(error)) = runtime.block_on(put) else {
            panic!("the upload did not fail");
        };
        assert!(error.contains("not done after"), "{error}");
        assert!(!error.contains("slipway"), "{error}");
    }

    #[test]
    fn only_a_tenant_on_this_machine_can_name_an_address_on_it() {
        let own = Endpoint::loopback("http://127.0.0.1:9").unwrap();
        let far = Endpoint::parse("https://api.example").unwrap();
        for (url, is_good) in [
            ("http://127.0.0.1:7/x", true),
            ("http://[::1]:7/x", true),
            ("https://locker.example/x", true),
            ("http://locker.example/x", false),
            ("https://127.0.0.1/x", false),
            ("https://locker/x", false),
            ("https://a.localhost/x", false),
        ] {
            let slot = |asked| Slot::new(url, &Map::new(), asked).is_ok();
            assert_eq!(slot(&own), is_good, "{url}");
            assert_eq!(slot(&far), is_good && url.starts_with("https"), "{url}");
        }
    }
}
