use percent_encoding::percent_decode_str;

const HIDDEN: &str = "[redacted]";

/// Writes a name the way a JSON pointer does.
pub(crate) fn escape_pointer(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// Known secrets, taken out of every text the fixture shows.
#[derive(Default)]
pub(crate) struct Secrets(Vec<String>);

impl Secrets {
    /// Also learns how the secret looks inside a JSON string and inside a JSON pointer.
    pub(crate) fn add(&mut self, secret: &str) {
        self.add_exactly(secret);
        let json = serde_json::Value::from(secret).to_string();
        self.add_exactly(&json[1..json.len() - 1]);
        self.add_exactly(&escape_pointer(secret));
    }

    fn add_exactly(&mut self, secret: &str) {
        if !secret.is_empty() && !self.0.iter().any(|known| known == secret) {
            self.0.push(secret.to_owned());
            // Longest first, so a secret that contains another one is taken out whole.
            self.0.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        }
    }

    /// Clients differ in which characters they percent-encode, so a text that holds an encoded
    /// secret is shown decoded, without the secret.
    pub(crate) fn hide(&self, text: &str) -> String {
        let mut shown = self.replace(text);
        for spaces_as_plus in [false, true] {
            let encoded = if spaces_as_plus {
                shown.replace('+', " ")
            } else {
                shown.clone()
            };
            let decoded = percent_decode_str(&encoded).decode_utf8_lossy();
            if self.0.iter().any(|secret| decoded.contains(secret)) {
                shown = self.replace(&decoded);
            }
        }
        shown
    }

    fn replace(&self, text: &str) -> String {
        let mut shown = text.to_owned();
        for secret in &self.0 {
            shown = shown.replace(secret.as_str(), HIDDEN);
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names in a JSON body are shown in a JSON pointer, which has its own escapes.
    #[test]
    fn secrets_are_hidden_inside_json() {
        let mut secrets = Secrets::default();
        secrets.add("hun\"ter2\\a/b~c");
        for text in [r#"{"key":"hun\"ter2\\a/b~c"}"#, r#"/x/hun"ter2\a~1b~0c"#] {
            let shown = secrets.hide(text);
            assert!(shown.contains(HIDDEN) && !shown.contains("ter2"), "{shown}");
        }
    }

    #[test]
    fn secrets_are_hidden_however_they_are_encoded() {
        let mut secrets = Secrets::default();
        for secret in ["", "abc", "abcdef", "a b~*/c"] {
            secrets.add(secret);
        }
        for text in [
            "abc",
            "abcdef",
            "a b~*/c",
            "a%20b~%2A%2Fc",
            "a%20b%7e*%2fc",
            "a+b%7E*%2Fc",
        ] {
            assert_eq!(secrets.hide(&format!("/{text}/ab")), "/[redacted]/ab");
        }
        assert_eq!(secrets.hide("/a%2Fb+c"), "/a%2Fb+c");
        assert_eq!(
            secrets.hide("abc a%20b~*/c a+b~*/c"),
            "[redacted] [redacted] [redacted]"
        );
    }
}
