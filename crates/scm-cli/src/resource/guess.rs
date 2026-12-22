//! Guesses from its name whether a field holds a secret, for what a description does not say.
//!
//! A description names the secrets of a resource, but a pointer in it can have a typo and a service
//! can add a field. So a text whose name looks like that of a secret is hidden too, unless
//! [`Resource::public_at`](super::Resource::public_at) says that it is none.

use serde_json::Value;

/// A name that ends in one of these is that of a secret, also in one word, as `clientsecret`.
const ENDINGS: &[&str] = &[
    "secret",
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "token",
    "credential",
    "keytab",
    "apikey",
    "privatekey",
    "secretkey",
    "sharedkey",
    "accesskey",
    "authkey",
];

/// The same, but only as a word of its own.
const WORDS: &[&str] = &["psk", "pwd", "jwt", "otp", "authorization"];

/// What makes a key a secret one. A `public_key`, `ssh_key` or `sort_key` is none.
const SECRET_KEYS: &[&str] = &[
    "access",
    "account",
    "api",
    "app",
    "auth",
    "authentication",
    "client",
    "decryption",
    "encryption",
    "hmac",
    "master",
    "preshared",
    "private",
    "secret",
    "session",
    "shared",
    "signing",
    "subscription",
];

/// These say in which form a secret is, not that it is something else, as in `password_hash`.
const FORMS: &[&str] = &[
    "base", // `base64`, without its digits
    "data",
    "encrypted",
    "hash",
    "hashed",
    "pem",
    "plain",
    "plaintext",
    "string",
    "text",
    "value",
];

/// A name that starts with one of these is a setting, as `save_password`.
const SETTINGS: &[&str] = &[
    "allow", "has", "is", "max", "min", "require", "save", "show",
];

/// These say nothing, so the field around them counts, as in `pre_shared_key.key`.
const EMPTY_NAMES: &[&str] = &["content", "data", "key", "text", "value", "values"];

/// The pointer of each text in `item` that looks like a secret.
pub(super) fn find(item: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(item, String::new(), &mut found);
    found
}

fn collect(value: &Value, pointer: String, found: &mut Vec<String>) {
    match value {
        Value::String(text) if !text.is_empty() && is_suspect(&pointer) => found.push(pointer),
        Value::Array(list) => {
            for (index, value) in list.iter().enumerate() {
                collect(value, format!("{pointer}/{index}"), found);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                let key = key.replace('~', "~0").replace('/', "~1");
                collect(value, format!("{pointer}/{key}"), found);
            }
        }
        _ => {}
    }
}

/// Whether a text at `pointer`, which may have `*` in it, looks like a secret.
pub(super) fn is_suspect(pointer: &str) -> bool {
    let says_nothing = |key: &str| {
        key == "*"
            || key.bytes().all(|byte| byte.is_ascii_digit())
            || EMPTY_NAMES.contains(&key.to_ascii_lowercase().as_str())
    };
    // The text before the first `/` is empty and says nothing either.
    let name = pointer.rsplit('/').find(|key| !says_nothing(key));
    name.is_some_and(is_secret_name)
}

/// Whether the value with this name in the query of an address looks like a secret.
pub(super) fn is_secret_in_query(name: &str) -> bool {
    // A field with such a name is often public, such as the signature of a threat. Here it signs the query.
    let words = words(name);
    let last = words.last().map(String::as_str);
    is_secret_name(name) || matches!(last, Some("sig" | "signature"))
}

fn is_secret_name(name: &str) -> bool {
    let words = words(name);
    let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
    if words.first().is_some_and(|word| SETTINGS.contains(word)) {
        return false;
    }
    while words.len() > 1 && words.last().is_some_and(|word| FORMS.contains(word)) {
        words.pop();
    }
    let Some(last) = words.pop() else {
        return false;
    };
    let one = last.strip_suffix('s').unwrap_or(last);
    ENDINGS.iter().any(|ending| one.ends_with(ending))
        || WORDS.contains(&last)
        || (one == "key" && words.last().is_some_and(|kind| SECRET_KEYS.contains(kind)))
}

/// The words of `api_key`, `api-key`, `apiKey` or `APIKey2`, in lower case and without digits.
fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let letters: Vec<char> = name.chars().collect();
    for (index, letter) in letters.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|index| letters.get(index));
        let after = letters.get(index + 1);
        let starts = letter.is_uppercase()
            && (before.is_some_and(|before| !before.is_uppercase())
                || after.is_some_and(|after| after.is_lowercase()));
        if starts || !letter.is_alphabetic() {
            words.push(String::new());
        }
        if letter.is_alphabetic()
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_names_of_secrets_are_recognised() {
        for name in [
            "secret",
            "client_secret",
            "clientSecret",
            "clientsecret",
            "secrets",
            "password",
            "uninstall_password",
            "password2",
            "password_hash",
            "passwd",
            "passphrase",
            "private-key-passphrase",
            "private_key",
            "privateKeyPem",
            "secret_base64",
            "api_key",
            "apiKey",
            "APIKey",
            "apikey",
            "X-Api-Key",
            "aws_secret_access_key",
            "pre_shared_key",
            "pre-shared-key",
            "preshared_key",
            "psk",
            "token",
            "scim_token",
            "accessToken",
            "secret_value",
            "encryption_key",
            "Authorization",
            "credentials",
        ] {
            assert!(is_suspect(&format!("/{name}")), "{name}");
        }
    }

    #[test]
    fn a_name_that_only_has_such_a_word_in_it_is_no_secret() {
        for name in [
            "token_url",
            "token_endpoint",
            "token_type",
            "token_ttl_unit",
            "secret_name",
            "secret_path",
            "secret_version",
            "secret_reference_id",
            "public_key",
            "ssh_key",
            "key",
            "key_id",
            "api_key_id",
            "api_key_name",
            "aws_access_key_id",
            "sort_key",
            "registry_key",
            "password_profile",
            "save_user_credentials",
            "credential_enforcement",
            "is_api_key",
            "has_token",
            "banned_keywords",
            "monkey",
            "tokenizer",
            "secretary",
            "authorization_url",
            "value",
            "",
            "2",
        ] {
            assert!(!is_suspect(&format!("/{name}")), "{name}");
        }
    }

    #[test]
    fn every_text_under_such_a_name_is_found() {
        let item = json!({
            "auth": {"pre_shared_key": {"key": "a", "id": "b"}},
            "tokens": ["a", "", 1],
            "headers": {"x/api-key": {"value": "a"}, "Accept": {"value": "b"}},
            "password": {"type": "b", "value": "a"},
            "credentials": {"user": "b", "password": "a"},
            "secret": null, "max_tokens": "b", "labels": [{"key": "b", "value": "b"}],
        });
        let mut found = find(&item);
        found.sort();
        assert_eq!(
            found,
            [
                "/auth/pre_shared_key/key",
                "/credentials/password",
                "/headers/x~1api-key/value",
                "/password/value",
                "/tokens/0",
            ]
        );
        assert!(
            found
                .iter()
                .all(|pointer| item.pointer(pointer) == Some(&"a".into()))
        );
        assert!(is_suspect("/headers/x~1api-key/value") && is_suspect("/tokens/*"));
    }
}
