//! How a command takes in and holds a secret.
//!
//! Every secret a command touches is a [`Secret`], whether the user gave it or it came from a file
//! of ours. From the moment one is made, its value is hidden in all output, errors and debug traces.
//! A secret inside something larger, such as a key inside a JSON document, needs a [`Secret`] of
//! its own.

use std::fmt;
use std::fs::File;
use std::io::{self, IsTerminal, Read};
use std::path::Path;

use crate::error::Error;
use crate::prompt;
use crate::redact::{self, TooShort};

/// The longest secret the SDK accepts, in bytes.
const LONGEST: usize = 16 * 1024;

/// A secret value that no output of the program will show.
///
/// It has no `Display`, so it cannot end up in a message by accident.
#[derive(Clone)]
pub struct Secret(scm_sdk::Secret);

impl Secret {
    /// Takes a value the program already holds, such as a setting read from a tenant file. A secret
    /// from the user comes from [`from_stdin`](Self::from_stdin), [`from_file`](Self::from_file) or
    /// [`from_prompt`](Self::from_prompt).
    pub fn new(value: impl Into<String>) -> Result<Self, Error> {
        let value = value.into();
        if value.is_empty() {
            return Err(refuse("is empty"));
        }
        if value.len() > LONGEST {
            return Err(refuse("is longer than 16 KiB"));
        }
        let secret = scm_sdk::Secret::new(value)?;
        redact::learn(secret.expose()).map_err(|TooShort| {
            refuse("has fewer than 4 characters, which is too short to keep out of output")
        })?;
        Ok(Self(secret))
    }

    /// Reads a secret for a `*-stdin` flag: all of standard input, without one line ending at the
    /// end. Refuses a terminal, which would show the secret while it is typed.
    pub fn from_stdin() -> Result<Self, Error> {
        let stdin = io::stdin();
        if stdin.is_terminal() {
            return Err(Error::Operational(
                "standard input is a terminal, which would show the secret; send it through a pipe"
                    .into(),
            ));
        }
        Self::read(stdin.lock())
    }

    /// Reads a secret for a `*-file` flag: the whole file, without one line ending at the end.
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        // The path is not named: it may be the secret itself, given to the wrong flag.
        File::open(path).map_err(unreadable).and_then(Self::read)
    }

    /// Asks for a secret on the terminal without showing what is typed. `label` says what for, such
    /// as `Client secret`. Fails when standard input is not a terminal.
    pub fn from_prompt(label: &str) -> Result<Self, Error> {
        Self::new(prompt::hidden(label)?)
    }

    fn read(source: impl Read) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        // Enough to see that a secret is too long, even with a line ending.
        let limit = LONGEST as u64 + 3;
        source
            .take(limit)
            .read_to_end(&mut bytes)
            .map_err(unreadable)?;
        let mut value = String::from_utf8(bytes).map_err(|_| refuse("is not valid UTF-8"))?;
        if value.ends_with('\n') {
            value.pop();
            if value.ends_with('\r') {
                value.pop();
            }
        }
        Self::new(value)
    }

    /// The value itself, for a request or a tenant file. Never put it in a message.
    #[must_use]
    pub fn expose(&self) -> &str {
        self.0.expose()
    }

    /// The same secret for an SDK client.
    #[must_use]
    pub fn to_sdk(&self) -> scm_sdk::Secret {
        self.0.clone()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

fn refuse(why: &str) -> Error {
    Error::Operational(format!("the secret {why}"))
}

fn unreadable(error: io::Error) -> Error {
    Error::Operational(format!("cannot read the secret: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_ending_is_removed_and_nothing_else() {
        for (input, value) in [
            ("unit-secret-1", "unit-secret-1"),
            ("unit-secret-1\n", "unit-secret-1"),
            ("unit-secret-1\r\n", "unit-secret-1"),
            ("unit-secret-1\n\n", "unit-secret-1\n"),
            (" unit-secret-1 \n", " unit-secret-1 "),
        ] {
            assert_eq!(Secret::read(input.as_bytes()).unwrap().expose(), value);
        }
    }

    #[test]
    fn what_cannot_be_a_secret_is_refused_without_repeating_it() {
        let long = "x".repeat(LONGEST + 1);
        for (input, why) in [
            (&b""[..], "is empty"),
            (b"\n", "is empty"),
            (b"q7z\n", "fewer than 4"),
            (b"q7zq7z\xff", "not valid UTF-8"),
            (long.as_bytes(), "longer than 16 KiB"),
        ] {
            let error = Secret::read(input).unwrap_err().to_string();
            assert!(error.contains(why), "{error}");
            assert!(!error.contains("q7z"), "{error}");
        }
        let longest = "x".repeat(LONGEST) + "\r\n";
        assert!(Secret::read(longest.as_bytes()).is_ok());
    }

    #[test]
    fn a_secret_has_no_visible_form() {
        let secret = Secret::new("unit-secret-2").unwrap();
        assert_eq!(format!("{secret:?}"), "Secret([redacted])");
        let error = Error::Operational("it was unit-secret-2".into());
        assert_eq!(error.to_string(), "it was [redacted]");
        assert_eq!(format!("{error:?}"), "it was [redacted]");
    }
}
