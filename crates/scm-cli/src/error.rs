//! Failures, their exit codes and how they are shown.

use std::fmt;
use std::io::{self, Write};

use scm_sdk::{ErrorKind, RemoteOutcome};

use crate::{redact, terminal};

/// The end of the message when nobody knows whether the service did what it was asked.
const MAY_HAVE_ACTED: &str = "; the service may already have acted on it";

/// Why a command failed. Messages never contain an argument the user typed. A known secret in one is
/// hidden whenever the error is shown, with `{:?}` too, as a failed test does.
#[derive(Clone)]
pub enum Error {
    /// The command was typed wrongly. Exit 2. The message is our own text and may have several lines.
    Usage(String),
    /// The command was understood but could not be carried out. Exit 1. The message may quote API
    /// data, so it is shown on one line with control characters escaped.
    Operational(String),
    /// A signal stopped the command, and what the command itself reported, if anything.
    Interrupted(Signal, Option<Box<Error>>),
}

/// Why a step of a longer task is not known to be done.
pub(crate) struct Undone {
    pub(crate) error: Error,
    /// Whether the service may have made the change, or surely has.
    pub(crate) may_have_acted: bool,
}

impl Undone {
    /// Nothing was sent, or the service refused it.
    pub(crate) fn surely(error: Error) -> Self {
        Self {
            error,
            may_have_acted: false,
        }
    }

    pub(crate) fn perhaps(error: Error) -> Self {
        Self {
            error,
            may_have_acted: true,
        }
    }
}

/// A signal that asks the program to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// SIGINT, usually Ctrl-C.
    Interrupt,
    /// SIGTERM.
    Terminate,
    /// SIGHUP, when the terminal is gone.
    Hangup,
    /// SIGQUIT, usually Ctrl-\.
    Quit,
}

impl Signal {
    /// 128 plus the signal's number, as shells report it.
    #[must_use]
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Interrupt => 130,
            Self::Terminate => 143,
            Self::Hangup => 129,
            Self::Quit => 131,
        }
    }
}

impl Signal {
    /// What a program that `scm` has started gets. SIGQUIT would make it leave its memory in a file, with the
    /// secrets that it was given, so it gets SIGTERM.
    pub(crate) fn to_pass_on(self) -> rustix::process::Signal {
        use rustix::process::Signal as Number;
        match self {
            Self::Interrupt => Number::INT,
            Self::Terminate | Self::Quit => Number::TERM,
            Self::Hangup => Number::HUP,
        }
    }
}

impl Error {
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Operational(_) => 1,
            Self::Usage(_) => 2,
            Self::Interrupted(signal, _) => signal.exit_code(),
        }
    }

    /// An error in the answer to a request that may have changed something.
    pub(crate) fn may_have_acted(problem: &str) -> Self {
        Self::Operational(format!("{problem}{MAY_HAVE_ACTED}"))
    }

    /// The same error for a request whose answer would have had a secret that is shown only once. `left` says
    /// what is there without it.
    pub(crate) fn with_lost_secret(self, left: Option<&str>) -> Self {
        match self {
            Self::Operational(message) if message.ends_with(MAY_HAVE_ACTED) => {
                let left = left.map(|left| format!(" and {left}"));
                Self::Operational(format!(
                    "{message}, and then the secret that it made is lost{}",
                    left.unwrap_or_default()
                ))
            }
            other => other,
        }
    }

    /// The same error with what to do if the service did act on the request.
    pub(crate) fn with_advice(self, advice: &str) -> Self {
        match self {
            Self::Operational(message) if message.ends_with(MAY_HAVE_ACTED) => {
                Self::Operational(format!("{message}; {advice}"))
            }
            other => other,
        }
    }

    /// The same error with the place, such as ` in the default workspace`, in which the service may have acted.
    pub(crate) fn in_place(self, place: &str) -> Self {
        match self {
            Self::Operational(message) => {
                let acted = format!("{MAY_HAVE_ACTED}{place}");
                Self::Operational(message.replacen(MAY_HAVE_ACTED, &acted, 1))
            }
            Self::Interrupted(signal, Some(cause)) => {
                Self::Interrupted(signal, Some(Box::new(cause.in_place(place))))
            }
            other => other,
        }
    }

    /// The same error for a request before the one that changes something. `nothing` says what was not done.
    pub(crate) fn before_the_change(self, nothing: &str) -> Self {
        match self {
            Self::Operational(message) => {
                Self::Operational(message.replacen(MAY_HAVE_ACTED, &format!("; {nothing}"), 1))
            }
            other => other,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Usage(message) => redact::text(message),
            // In this order, because escaping changes how a secret looks.
            Self::Operational(message) => terminal::escape(&redact::text(message)),
            Self::Interrupted(_, None) => "interrupted".into(),
            Self::Interrupted(_, Some(cause)) => format!("interrupted: {}", cause.message()),
        }
    }

    /// Writes the error to standard error, as text whatever `--output` says. A failed write is
    /// ignored, because there is nowhere left to report it; the exit code still tells the caller.
    pub(crate) fn report(&self) {
        let _ = writeln!(io::stderr(), "error: {}", self.message());
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl From<scm_sdk::Error> for Error {
    fn from(error: scm_sdk::Error) -> Self {
        let mut message = explain(&error);
        if error.remote_outcome() == RemoteOutcome::Unknown {
            message.push_str(MAY_HAVE_ACTED);
        }
        Self::Operational(message)
    }
}

impl Error {
    /// The error of a request to the AI Gateway that `scm` makes with the SDK's client alone, which does not say
    /// what it was for.
    pub(crate) fn of_gateway(error: scm_sdk::Error) -> Self {
        let is_untold = has_ungranted_code(&error) && !is_ungranted(&error);
        match Self::from(error) {
            Self::Operational(message) if is_untold => {
                Self::Operational(format!("{message}{UNGRANTED}"))
            }
            other => other,
        }
    }
}

/// The AI Gateway's code for a refusal with several causes, of which this is the most common one. An error
/// does not say on which plane it came, so this names the place for both.
const UNGRANTED: &str = "; its code AB03 can mean that the service account lacks a grant: on the workspace, for \
                         what belongs to one, or at the tenant's root, for what belongs to the whole tenant";

const UNUSABLE_HOST: &str = "; its code AB01 has three known causes: the host is not on the egress allowlist, which \
                             `egress-allowlist list` shows; no credential was given; or the host is unsafe \
                             or cannot be resolved";

/// Whether the AI Gateway gave that code for a new integration, with an AI provider or an MCP server. Its causes are
/// known for nothing else.
fn is_unusable_host(error: &scm_sdk::Error) -> bool {
    let creates = [
        "airs.gateway.integrations.create",
        "airs.gateway.mcp_integrations.create",
    ];
    error
        .operation()
        .is_some_and(|name| creates.contains(&name))
        && error.status() == Some(400)
        && error.service_code() == Some("AB01")
}

/// Whether the AI Gateway gave that code. In another service it could mean anything.
fn is_ungranted(error: &scm_sdk::Error) -> bool {
    let is_gateway = error
        .operation()
        .is_some_and(|name| name.starts_with("airs.gateway."));
    is_gateway && has_ungranted_code(error)
}

pub(crate) fn has_ungranted_code(error: &scm_sdk::Error) -> bool {
    error.status() == Some(403) && error.service_code() == Some("AB03")
}

/// What went wrong with a request. Keeps only what is safe to show: the kind of failure and the HTTP
/// status.
///
/// The SDK reports every refusal of a token endpoint as a failed authentication. Only some of them
/// are about the credentials.
pub(crate) fn explain(error: &scm_sdk::Error) -> String {
    let mut message = String::from(match (error.kind(), error.status()) {
        (ErrorKind::Authentication | ErrorKind::Destination, Some(300..=399)) => {
            "the service sent a redirect, which scm does not follow"
        }
        (ErrorKind::Authentication, Some(400 | 401)) => {
            "the service refused the client ID, the client secret or the TSG ID"
        }
        (ErrorKind::Authentication, Some(403)) => {
            "the service does not let this service account sign in to the tenant"
        }
        (ErrorKind::Http, Some(401)) => "the service did not accept the credentials",
        (ErrorKind::Http, Some(403)) => {
            "the service accepted the credentials, but they are not allowed to do this"
        }
        (ErrorKind::Http | ErrorKind::Authentication, Some(_)) => "the service returned an error",
        (ErrorKind::Authentication, None) => "authentication failed",
        (ErrorKind::Configuration, _) => "the connection settings are not valid",
        (ErrorKind::Validation, _) => "the request is not valid",
        (ErrorKind::Destination, _) => "the request was refused because of where it would go",
        (ErrorKind::Io, _) => "a file could not be read or written",
        (ErrorKind::Transport, _) => "the service could not be reached",
        (ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Pagination, _) => {
            "the service sent a response scm does not understand"
        }
        (ErrorKind::Limit, _) => "a size limit was exceeded",
        (ErrorKind::Deadline, _) => "the request took too long",
        (ErrorKind::Cancelled, _) => "the request was cancelled",
        _ => "the request failed",
    });
    if let Some(status) = error.status() {
        message.push_str(&format!(" (HTTP {status})"));
    }
    if is_ungranted(error) {
        message.push_str(UNGRANTED);
    }
    if is_unusable_host(error) {
        message.push_str(UNUSABLE_HOST);
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_follow_the_design() {
        let interrupted = |signal| Error::Interrupted(signal, None);
        assert_eq!(Error::Operational(String::new()).exit_code(), 1);
        assert_eq!(Error::Usage(String::new()).exit_code(), 2);
        assert_eq!(interrupted(Signal::Interrupt).exit_code(), 130);
        assert_eq!(interrupted(Signal::Terminate).exit_code(), 143);
        assert_eq!(interrupted(Signal::Hangup).exit_code(), 129);
        assert_eq!(interrupted(Signal::Quit).exit_code(), 131);
    }

    #[test]
    fn an_sdk_error_never_shows_its_free_text() {
        let error = scm_sdk::Error::custom("s3cret", None, Default::default()).unwrap();
        assert!(!Error::from(error).message().contains("s3cret"));
    }

    #[test]
    fn a_usage_error_shows_no_secret() {
        redact::learn("unit-secret-3").unwrap();
        let usage = || Error::Usage("not unit-secret-3".into());
        assert_eq!(usage().message(), "not [redacted]");
        let interrupted = Error::Interrupted(Signal::Interrupt, Some(Box::new(usage())));
        assert_eq!(interrupted.message(), "interrupted: not [redacted]");
    }

    #[test]
    fn an_interrupted_command_still_says_what_it_reported() {
        let cause = Error::from(scm_sdk::Error::new(ErrorKind::Cancelled));
        let error = Error::Interrupted(Signal::Interrupt, Some(Box::new(cause)));
        assert_eq!(error.message(), "interrupted: the request was cancelled");
    }

    #[test]
    fn only_an_error_after_which_something_may_have_changed_gets_the_place() {
        let lost = Error::may_have_acted("no answer").with_lost_secret(Some("a key is there"));
        let interrupted = Error::Interrupted(Signal::Interrupt, Some(Box::new(lost)));
        assert_eq!(
            interrupted.in_place(" in the shed").message(),
            "interrupted: no answer; the service may already have acted on it in the shed, and then the secret \
             that it made is lost and a key is there"
        );
        let refused = Error::Operational("no".into());
        assert_eq!(refused.in_place(" in the shed").message(), "no");
    }
}
