//! Where the items of a resource have a secret.

use serde_json::Value;

use super::describe::WhenUnchanged;
use super::item;
use super::run::has_mask;

/// Whether the value under this name in this object is no secret. The object need not have it.
pub(super) type IsPublic = fn(&Value, &str) -> bool;

/// A secret that a description names, or a place that can have one.
#[derive(Clone, Copy)]
pub(super) struct Rule<'a> {
    /// It may have `*` in it.
    pub(super) pointer: &'a str,
    pub(super) when_unchanged: WhenUnchanged,
    is_public: Option<IsPublic>,
}

impl<'a> Rule<'a> {
    pub(super) fn always(pointer: &'a str, when_unchanged: WhenUnchanged) -> Self {
        Self {
            pointer,
            when_unchanged,
            is_public: None,
        }
    }

    pub(super) fn unless(self, is_public: IsPublic) -> Self {
        Self {
            is_public: Some(is_public),
            ..self
        }
    }

    /// The same rule for one of the places that it is for.
    pub(super) fn at<'b>(&self, pointer: &'b str) -> Rule<'b> {
        Rule {
            pointer,
            when_unchanged: self.when_unchanged,
            is_public: self.is_public,
        }
    }

    /// The pointer of each secret in `item`. A text with a mask in it stands for a secret, whatever is
    /// beside it.
    pub(super) fn find(&self, item: &Value) -> Vec<String> {
        let mut found = item::find(item, self.pointer);
        found.retain(|pointer| {
            let (holder, key) = pointer.rsplit_once('/').unwrap_or_default();
            let text = item.pointer(pointer).and_then(Value::as_str);
            let holder = item.pointer(holder).unwrap_or(&Value::Null);
            text.is_some_and(shows_mask) || !self.is_public_in(holder, &item::unescape(key))
        });
        found
    }

    /// Whether `holder` says that what it has under `key`, or what is missing there, is no secret.
    pub(super) fn is_public_in(&self, holder: &Value, key: &str) -> bool {
        self.is_public
            .is_some_and(|is_public| is_public(holder, key))
    }

    /// Whether the names of the secrets come from the service or the user, such as those of headers.
    pub(super) fn has_free_names(&self) -> bool {
        self.pointer.ends_with("/*") || self.pointer.ends_with("/**")
    }
}

/// Like [`has_mask`] for a text that need not be a secret: a `*` alone is an ordinary one.
pub(super) fn shows_mask(text: &str) -> bool {
    has_mask(text) && text.chars().count() > 2
}
