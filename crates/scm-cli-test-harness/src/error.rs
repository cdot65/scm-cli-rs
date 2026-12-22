use std::fmt;
use std::io;
use std::time::Duration;

/// Why the harness failed the test.
///
/// Tests show it through `unwrap()`, so `Debug` prints the same text as `Display`. The text never
/// holds arguments, environment values, input or output, because any of them may be a secret.
pub enum HarnessError {
    /// The test asked for something the harness does not do.
    Usage(&'static str),
    /// Something the harness needed from the system failed.
    Io(&'static str, io::Error),
    /// The child could not be put under the network guard.
    Guard(String),
    /// The child tried to reach these destinations, none of them on loopback.
    Network(Vec<String>),
    /// Something did not happen in time.
    Timeout(Duration),
    /// The fixture and the test disagree about the requests.
    Fixture(String),
}

impl HarnessError {
    pub(crate) fn io(action: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |error| Self::Io(action, error)
    }
}

impl fmt::Display for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => f.write_str(message),
            Self::Io(action, error) => write!(f, "cannot {action}: {error}"),
            Self::Guard(message) => write!(f, "the network guard failed: {message}"),
            Self::Network(destinations) => write!(
                f,
                "the child tried to leave this machine: {}",
                destinations.join(", ")
            ),
            Self::Timeout(limit) => write!(f, "nothing happened within {limit:?}"),
            Self::Fixture(message) => f.write_str(message),
        }
    }
}

impl fmt::Debug for HarnessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for HarnessError {}
