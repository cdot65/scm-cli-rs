//! Where the items of a resource have a secret.

use serde_json::Value;

use super::describe::WhenUnchanged;
use super::item;
use super::run::has_mask;

/// Whether the value under this name in this object is no secret. The object need not have it.
pub(super) type IsPublic = fn(&Value, &str) -> bool;

/// Whether a text is no secret: the entry of the outermost list that has it, or else the item, its place in the item
/// with a `*` for each position in a list, and the text.
pub(super) type IsPublicText = fn(&Value, &str, &str) -> bool;

/// A secret that a description names, or a place that can have one.
#[derive(Clone, Copy)]
pub(super) struct Rule<'a> {
    /// It may have `*` in it.
    pub(super) pointer: &'a str,
    pub(super) when_unchanged: WhenUnchanged,
    is_public: Option<IsPublic>,
    is_public_text: Option<IsPublicText>,
}

impl<'a> Rule<'a> {
    pub(super) fn always(pointer: &'a str, when_unchanged: WhenUnchanged) -> Self {
        Self {
            pointer,
            when_unchanged,
            is_public: None,
            is_public_text: None,
        }
    }

    pub(super) fn unless(self, is_public: IsPublic) -> Self {
        Self {
            is_public: Some(is_public),
            ..self
        }
    }

    pub(super) fn unless_text(self, is_public: IsPublicText) -> Self {
        Self {
            is_public_text: Some(is_public),
            ..self
        }
    }

    /// Whether what is there can be something else than a secret.
    pub(super) fn has_condition(&self) -> bool {
        self.is_public.is_some() || self.is_public_text.is_some()
    }

    /// Whether the user has to give such a secret again, unless the service shows what can go back.
    pub(super) fn must_be_told(&self) -> bool {
        self.when_unchanged == WhenUnchanged::Refuse || self.sends_back_encrypted()
    }

    pub(super) fn sends_back_encrypted(&self) -> bool {
        matches!(self.when_unchanged, WhenUnchanged::SendBackEncrypted(_))
    }

    /// Whether only the description can tell if a change loses such a secret.
    pub(super) fn leaves_losses_to_description(&self) -> bool {
        self.is_public_text.is_some()
    }

    /// The same rule for one of the places that it is for.
    pub(super) fn at<'b>(&self, pointer: &'b str) -> Rule<'b> {
        Rule {
            pointer,
            when_unchanged: self.when_unchanged,
            is_public: self.is_public,
            is_public_text: self.is_public_text,
        }
    }

    /// The pointer of each secret in `item`. A text with a mask in it stands for a secret, whatever is
    /// beside it.
    pub(super) fn find(&self, item: &Value) -> Vec<String> {
        let mut found = item::find(item, self.pointer);
        found.retain(|pointer| {
            let (holder, key) = pointer.rsplit_once('/').unwrap_or_default();
            let text = item.pointer(pointer).and_then(Value::as_str);
            if let (Some(is_public), Some(text)) = (self.is_public_text, text) {
                let place = item::pattern(item, pointer);
                return shows_mask(text) || !is_public(outer_entry(item, pointer), &place, text);
            }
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

/// The entry of the outermost list on the way to `pointer`, or `item` if there is none.
fn outer_entry<'a>(item: &'a Value, pointer: &str) -> &'a Value {
    let ends = pointer.match_indices('/').map(|(end, _)| end).skip(1);
    let mut place = item;
    for end in ends.chain([pointer.len()]) {
        let is_list = place.is_array();
        place = item.pointer(&pointer[..end]).unwrap_or(&Value::Null);
        if is_list {
            return place;
        }
    }
    item
}

/// Like [`has_mask`] for a text that need not be a secret: a `*` alone is an ordinary one.
pub(super) fn shows_mask(text: &str) -> bool {
    has_mask(text) && text.chars().count() > 2
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_text_can_be_public_by_its_place() {
        let rule = Rule::always("/checks/**", WhenUnchanged::SendBack).unless_text(
            |check, place, text| match place {
                "/checks/*/name" => !text.contains("sk-"),
                "/checks/*/words/*" => check["level"] == 3,
                _ => false,
            },
        );
        let item = json!({"checks": [
            {"name": "a", "headers": {"name": "b"}, "level": 3, "words": ["c"]}, {"name": "sk-1"},
            {"name": "x****", "words": ["d"]},
        ]});
        let found = [
            "/checks/0/headers/name",
            "/checks/1/name",
            "/checks/2/name",
            "/checks/2/words/0",
        ];
        assert_eq!(rule.find(&item), found);
    }
}
