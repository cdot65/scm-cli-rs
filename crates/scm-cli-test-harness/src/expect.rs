//! What a test expects to be asked, and what it answers.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use url::form_urlencoded;

use crate::http::{Request, Response};
use crate::redact::escape_pointer;

type Pairs = Vec<(String, String)>;
type Check = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// A request the test expects.
///
/// Anything the expectation leaves out must not be there: a query parameter, a body or an
/// `authorization` header that it does not name is a difference. Other headers are not compared
/// unless they are named.
#[derive(Clone)]
#[must_use = "pass this to `Fixture::expect`"]
pub struct Expect {
    pub(crate) method: String,
    pub(crate) path: String,
    query: Pairs,
    query_checks: Vec<(String, Check)>,
    headers: Pairs,
    body: Body,
    pub(crate) times: usize,
    pub(crate) is_optional: bool,
    pub(crate) secrets: Vec<String>,
}

#[derive(Clone)]
enum Body {
    None,
    Any,
    Json(Value),
    Form(Pairs),
    Bytes(Vec<u8>),
}

impl Expect {
    /// `path` is compared as sent, so percent-encode what the client encodes.
    pub fn new(method: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            path: path.into(),
            query: Vec::new(),
            query_checks: Vec::new(),
            headers: Vec::new(),
            body: Body::None,
            times: 1,
            is_optional: false,
            secrets: Vec::new(),
        }
    }

    pub fn get(path: impl Into<String>) -> Self {
        Self::new("GET", path)
    }

    pub fn post(path: impl Into<String>) -> Self {
        Self::new("POST", path)
    }

    pub fn put(path: impl Into<String>) -> Self {
        Self::new("PUT", path)
    }

    pub fn patch(path: impl Into<String>) -> Self {
        Self::new("PATCH", path)
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self::new("DELETE", path)
    }

    /// Adds a query parameter, before encoding. Their order does not matter.
    pub fn query(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((name.into(), value.into()));
        self
    }

    /// Expects a query parameter once, with a value that `is_expected` accepts, for a value that the
    /// test cannot know, such as the present time. Do not also give its name to
    /// [`query`](Self::query).
    pub fn query_where(
        mut self,
        name: impl Into<String>,
        is_expected: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.query_checks.push((name.into(), Arc::new(is_expected)));
        self
    }

    pub fn header(mut self, name: impl AsRef<str>, value: impl Into<String>) -> Self {
        self.headers
            .push((name.as_ref().to_ascii_lowercase(), value.into()));
        self
    }

    /// Expects this bearer token, and keeps it out of everything the fixture shows.
    pub fn bearer(mut self, token: &str) -> Self {
        self.secrets.push(token.to_owned());
        self.header("authorization", format!("Bearer {token}"))
    }

    /// Expects basic authentication with an OAuth client's credentials, encoded as OAuth asks for,
    /// and keeps the secret out of everything the fixture shows.
    pub fn oauth_client(mut self, id: &str, secret: &str) -> Self {
        self.secrets.push(secret.to_owned());
        let encode = |text: &str| form_urlencoded::byte_serialize(text.as_bytes()).collect();
        let (id, secret): (String, String) = (encode(id), encode(secret));
        let credentials = STANDARD.encode(format!("{id}:{secret}"));
        self.header("authorization", format!("Basic {credentials}"))
    }

    /// Expects a JSON body with this value, however it is laid out.
    pub fn json(mut self, value: Value) -> Self {
        self.body = Body::Json(value);
        self
    }

    /// Expects a form with these fields, in any order, and the content type of a form.
    pub fn form<N: Into<String>, V: Into<String>>(
        mut self,
        fields: impl IntoIterator<Item = (N, V)>,
    ) -> Self {
        self.body = Body::Form(
            fields
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        );
        self
    }

    pub fn bytes(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.body = Body::Bytes(bytes.into());
        self
    }

    /// Accepts any body, or none.
    pub fn any_body(mut self) -> Self {
        self.body = Body::Any;
        self
    }

    /// How many such requests are expected, 1 unless changed.
    pub fn times(mut self, times: usize) -> Self {
        self.times = times;
        self
    }

    /// The request need not come. It is for a wrong one that the real service answers as if it were right: the test
    /// then sees what the program makes of that answer.
    pub fn optional(mut self) -> Self {
        self.is_optional = true;
        self
    }

    pub(crate) fn is_for(&self, request: &Request) -> bool {
        self.method == request.method && self.path == split(&request.target).0
    }

    /// Names what differs in a request for the same method and path, without showing any value.
    /// Query parameters and form fields that the test did not declare are only counted: any text can
    /// be read as a name, so a "name" may be a misplaced secret.
    pub(crate) fn differences(&self, request: &Request) -> Vec<String> {
        let mut found = Vec::new();
        let mut query: Pairs = form_urlencoded::parse(split(&request.target).1.as_bytes())
            .into_owned()
            .collect();
        for (name, is_expected) in &self.query_checks {
            let values: Vec<String> = query
                .extract_if(.., |(sent, _)| sent == name)
                .map(|(_, value)| value)
                .collect();
            if !matches!(&values[..], [value] if is_expected(value)) {
                found.push(format!("query parameter {name}"));
            }
        }
        compare_pairs(&self.query, &query, "query parameter", &mut found);

        let mut names: BTreeSet<&str> = self.headers.iter().map(|(name, _)| &**name).collect();
        names.insert("authorization");
        for name in names {
            let expected: Vec<&[u8]> = self
                .headers
                .iter()
                .filter(|(expected, _)| expected == name)
                .map(|(_, value)| value.as_bytes())
                .collect();
            if request.header(name) != expected {
                found.push(format!("header {name}"));
            }
        }

        match &self.body {
            Body::Any => {}
            Body::None if request.body.is_empty() => {}
            Body::None => found.push("a body where none is expected".to_owned()),
            Body::Bytes(expected) => {
                if *expected != request.body {
                    found.push("the body".to_owned());
                }
            }
            Body::Form(_) if !is_form(request) => {
                found.push("the body, which is not a form".to_owned());
            }
            Body::Form(expected) => {
                let sent = form_urlencoded::parse(&request.body).into_owned().collect();
                compare_pairs(expected, &sent, "body field", &mut found);
            }
            Body::Json(expected) => match serde_json::from_slice(&request.body) {
                Ok(sent) => {
                    let mut pointers = Vec::new();
                    compare(expected, &sent, String::new(), &mut pointers);
                    if !pointers.is_empty() {
                        found.push(format!("the JSON body at {}", pointers.join(", ")));
                    }
                }
                Err(_) => found.push("the body, which is not JSON".to_owned()),
            },
        }
        found
    }
}

/// Splits a request target into its path and its query.
pub(crate) fn split(target: &str) -> (&str, &str) {
    target.split_once('?').unwrap_or((target, ""))
}

fn is_form(request: &Request) -> bool {
    let kinds = request.header("content-type");
    let [kind] = kinds.as_slice() else {
        return false;
    };
    let kind = kind.split(|byte| *byte == b';').next().unwrap_or_default();
    kind.trim_ascii()
        .eq_ignore_ascii_case(b"application/x-www-form-urlencoded")
}

/// Names each expected pair whose values are not the same, in the same order, and counts the pairs
/// that are not expected.
fn compare_pairs(expected: &Pairs, sent: &Pairs, what: &str, found: &mut Vec<String>) {
    let names: BTreeSet<&String> = expected.iter().map(|(name, _)| name).collect();
    for name in &names {
        let values = |pairs: &Pairs| -> Vec<String> {
            pairs
                .iter()
                .filter(|(sent, _)| sent == *name)
                .map(|(_, value)| value.clone())
                .collect()
        };
        if values(expected) != values(sent) {
            found.push(format!("{what} {name}"));
        }
    }
    match sent
        .iter()
        .filter(|(name, _)| !names.contains(name))
        .count()
    {
        0 => {}
        1 => found.push(format!("1 undeclared {what}")),
        count => found.push(format!("{count} undeclared {what}s")),
    }
}

/// Collects a JSON pointer to each place where the two values differ.
fn compare(expected: &Value, sent: &Value, at: String, found: &mut Vec<String>) {
    match (expected, sent) {
        (Value::Object(expected), Value::Object(sent)) => {
            let keys: BTreeSet<&String> = expected.keys().chain(sent.keys()).collect();
            for key in keys {
                let at = format!("{at}/{}", escape_pointer(key));
                match (expected.get(key), sent.get(key)) {
                    (Some(expected), Some(sent)) => compare(expected, sent, at, found),
                    _ => found.push(at),
                }
            }
        }
        (Value::Array(expected), Value::Array(sent)) if expected.len() == sent.len() => {
            for (index, (expected, sent)) in expected.iter().zip(sent).enumerate() {
                compare(expected, sent, format!("{at}/{index}"), found);
            }
        }
        _ if expected == sent => {}
        _ if at.is_empty() => found.push("its top level".to_owned()),
        _ => found.push(at),
    }
}

/// What the fixture answers.
#[derive(Clone)]
#[must_use = "pass this to `Fixture::expect`"]
pub struct Reply {
    status: u16,
    headers: Pairs,
    body: Vec<u8>,
    pub(crate) wait: Wait,
}

#[derive(Clone, Copy)]
pub(crate) enum Wait {
    No,
    For(Duration),
    Forever,
}

impl Reply {
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            wait: Wait::No,
        }
    }

    pub fn json(status: u16, value: Value) -> Self {
        Self::empty(status)
            .header("content-type", "application/json")
            .body(value.to_string())
    }

    /// Never answers. The connection stays open until the client or the fixture ends, which leaves
    /// a client waiting for as long as a signal test needs.
    pub fn stall() -> Self {
        Self {
            wait: Wait::Forever,
            ..Self::empty(503)
        }
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// Answers only after `delay`.
    pub fn after(mut self, delay: Duration) -> Self {
        self.wait = Wait::For(delay);
        self
    }

    pub(crate) fn into_response(self) -> Response {
        Response {
            status: self.status,
            headers: self.headers,
            body: self.body,
        }
    }
}
