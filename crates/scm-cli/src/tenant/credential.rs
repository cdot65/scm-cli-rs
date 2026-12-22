//! The optional credentials of a registered tenant (ADR 0007). No access token is made from them:
//! each is for one service, which takes nothing else.

use scm_sdk::constants::{MAX_API_KEY_LENGTH, MAX_TOKEN_LENGTH};

use super::{EndpointKey, Invalid, PLACEHOLDER};
use crate::redact;
use crate::secret::Secret;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Credential {
    ScannerApiKey,
    ScannerApiToken,
    InferenceApiKey,
}

impl Credential {
    pub(super) const ALL: [Self; 3] = [
        Self::ScannerApiKey,
        Self::ScannerApiToken,
        Self::InferenceApiKey,
    ];

    /// The table that it is in, in a tenant file.
    pub(super) fn table(self) -> &'static str {
        match self {
            Self::ScannerApiKey | Self::ScannerApiToken => "scanner",
            Self::InferenceApiKey => "inference",
        }
    }

    /// The endpoint of the one service that takes it.
    pub(super) fn endpoint(self) -> EndpointKey {
        match self {
            Self::ScannerApiKey | Self::ScannerApiToken => EndpointKey::Scanner,
            Self::InferenceApiKey => EndpointKey::Inference,
        }
    }

    /// Its name in that table.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::ScannerApiKey | Self::InferenceApiKey => "api_key",
            Self::ScannerApiToken => "api_token",
        }
    }

    /// The whole name of the setting, such as `scanner.api_key`.
    pub(super) fn setting(self) -> String {
        format!("{}.{}", self.table(), self.key())
    }

    /// What it is, for a person.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::ScannerApiKey => "scanner API key",
            Self::ScannerApiToken => "scanner API token",
            Self::InferenceApiKey => "inference API key",
        }
    }

    /// Refuses what the SDK would refuse at the first request, and a placeholder.
    pub(super) fn check(self, secret: Secret) -> Result<Secret, Invalid> {
        let text = secret.expose();
        if text.starts_with('<') || text.ends_with('>') {
            // The real value may be between the brackets. A part of a setting's name is no secret,
            // and hiding it would hide the name in the error.
            let inner = text.trim_matches(['<', '>']);
            if !is_part_of_a_name(inner) {
                let _ = redact::learn(inner);
            }
            return Err(PLACEHOLDER);
        }
        let is_visible = text.bytes().all(|byte| byte.is_ascii_graphic());
        let (fits, rule) = match self {
            Self::ScannerApiKey => (text.len() <= MAX_API_KEY_LENGTH, SCANNER_RULE),
            Self::ScannerApiToken => (text.len() <= MAX_TOKEN_LENGTH, SCANNER_RULE),
            // It has the limit of every secret.
            Self::InferenceApiKey => (true, "must be visible ASCII characters without white space"),
        };
        if is_visible && fits {
            Ok(secret)
        } else {
            Err(Invalid(rule))
        }
    }
}

/// Whether `text` is in the name of a setting, its label or its flag. They have the same words.
fn is_part_of_a_name(text: &str) -> bool {
    let words = |text: &str| text.replace(['.', '_', '-'], " ").to_ascii_lowercase();
    let text = words(text);
    Credential::ALL
        .iter()
        .any(|which| words(which.label()).contains(&text))
}

const SCANNER_RULE: &str = "must be at most 2048 visible ASCII characters without white space";
