//! Commands that a message shows for a user to type.

use crate::redact;

/// The text as one word of a shell. A secret in it is hidden first, because the quotes change how it looks.
pub(crate) fn quoted(text: &str) -> String {
    let text = redact::text(text);
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:@%,".contains(c);
    if !text.is_empty() && text.chars().all(is_plain) {
        return text;
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A flag with its value, which can begin with a dash.
pub(crate) fn flag(name: &str, value: &str) -> String {
    let between = if value.starts_with('-') { '=' } else { ' ' };
    format!("{name}{between}{}", quoted(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_reads_one_word() {
        for (text, word) in [
            ("a-b.c:1@d", "a-b.c:1@d"),
            ("", "''"),
            ("a b", "'a b'"),
            ("it's $HOME", r"'it'\''s $HOME'"),
        ] {
            assert_eq!(quoted(text), word);
        }
        assert_eq!(flag("--role", "x y"), "--role 'x y'");
        assert_eq!(flag("--role", "-x"), "--role=-x");
    }

    #[test]
    fn a_secret_with_an_apostrophe_is_hidden() {
        redact::learn("shell'secret-7").unwrap();
        assert_eq!(quoted("for shell'secret-7"), "'for [redacted]'");
        assert_eq!(flag("--role", "shell'secret-7"), "--role '[redacted]'");
    }
}
