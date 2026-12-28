//! Requests that change something, for what acts on people and for the connections and plugins. The answer is read as it
//! comes, as in [`raw`](super::raw).

use scm_sdk::prisma_browser::PrismaBrowserClient;
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest};
use serde_json::Value;

use crate::error::Error;
use crate::sase::request;

/// Where a change goes: the method, the path, and what follows the path, each part as it is.
pub(super) type To<'a> = (&'a str, &'a str, &'a [&'a str]);

/// Sends one change, without a body if that is null. `known` has what an HTTP status means for this request, and
/// `look` says how to see what came of it if the answer is lost.
pub(super) async fn send(
    browser: &PrismaBrowserClient,
    (method, path, parts): To<'_>,
    body: &Value,
    known: &[(u16, &str)],
    look: &str,
) -> Result<Value, Error> {
    let mut sent = if body.is_null() {
        let method = method.parse();
        let method = method.map_err(|_| SdkError::new(ErrorKind::Configuration))?;
        RawRequest::new(method, path)
    } else {
        request(browser.client(), method, path, body)?
    };
    for part in parts {
        sent = sent.segment(part)?;
    }
    let answer = browser.client().send_json(sent, None).await;
    answer.map_err(|error: SdkError| {
        let mut known = known.iter();
        let meaning = known.find(|(status, _)| error.status() == Some(*status));
        match (Error::from(error), meaning) {
            (Error::Operational(why), Some((_, meaning))) => {
                Error::Operational(format!("{why}; {meaning}"))
            }
            (error, _) => error.with_advice(look),
        }
    })
}
