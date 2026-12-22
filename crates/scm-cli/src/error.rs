//! Failures, their exit codes and how they are shown.

use std::fmt;
use std::io::{self, Write};

use scm_sdk::{ErrorKind, RemoteOutcome};

use crate::{redact, terminal};

/// Why a command failed. Messages never contain an argument the user typed. A known secret in one is
/// hidden whenever the error is shown, with `{:?}` too, as a failed test does.
pub enum Error {
    /// The command was typed wrongly. Exit 2. The message is our own text and may have several lines.
    Usage(String),
    /// The command was understood but could not be carried out. Exit 1. The message may quote API
    /// data, so it is shown on one line with control characters escaped.
    Operational(String),
    /// A signal stopped the command, and what the command itself reported, if anything.
    Interrupted(Signal, Option<Box<Error>>),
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

impl Error {
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Operational(_) => 1,
            Self::Usage(_) => 2,
            Self::Interrupted(signal, _) => signal.exit_code(),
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

/// Keeps only what is safe to show: the kind of failure and the HTTP status.
impl From<scm_sdk::Error> for Error {
    fn from(error: scm_sdk::Error) -> Self {
        let mut message = String::from(match error.kind() {
            ErrorKind::Configuration => "the connection settings are not valid",
            ErrorKind::Validation => "the request is not valid",
            ErrorKind::Destination => "the request was refused because of where it would go",
            ErrorKind::Authentication => "authentication failed",
            ErrorKind::Io => "a file could not be read or written",
            ErrorKind::Transport => "the service could not be reached",
            ErrorKind::Http => "the service returned an error",
            ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Pagination => {
                "the service sent a response scm does not understand"
            }
            ErrorKind::Limit => "a size limit was exceeded",
            ErrorKind::Deadline => "the request took too long",
            ErrorKind::Cancelled => "the request was cancelled",
            _ => "the request failed",
        });
        if let Some(status) = error.status() {
            message.push_str(&format!(" (HTTP {status})"));
        }
        if error.remote_outcome() == RemoteOutcome::Unknown {
            message.push_str("; the service may already have acted on it");
        }
        Self::Operational(message)
    }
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
}
