//! Keeps data from controlling the terminal it is shown on.

/// Makes control characters visible, such as `\n` or `\u{1b}`, so text from an API can neither send
/// terminal escape sequences nor break out of its line. Characters that reorder or hide the text
/// around them are treated the same way.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || changes_layout(c) {
            safe.extend(c.escape_default());
        } else {
            safe.push(c);
        }
    }
    safe
}

/// As [`escape`] for a text that people read as it is, such as the answer of a model: its lines stay lines, and a
/// tab stays a tab. A line ending of two characters becomes one.
#[must_use]
pub(crate) fn escape_lines(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let parts = text.split_inclusive(['\n', '\t']).map(|part| {
        let end = part.len() - usize::from(part.ends_with(['\n', '\t']));
        escape(&part[..end]) + &part[end..]
    });
    parts.collect()
}

/// How many characters of one text a terminal gets.
const MOST: usize = 2_000;

/// The start of a very long text, which would push everything else off the screen, and how much is left
/// out. Hide secrets first, because a part of one is not found.
#[must_use]
pub(crate) fn cut(text: String) -> String {
    let Some((end, _)) = text.char_indices().nth(MOST) else {
        return text;
    };
    let more = text[end..].chars().count();
    format!("{}… [{more} more characters]", &text[..end])
}

/// Whether [`cut`] shortens the text.
pub(crate) fn is_too_long(text: &str) -> bool {
    text.chars().nth(MOST).is_some()
}

/// Makes the same characters as [`escape`] visible in JSON that is written out, and the JSON still means
/// the same. Its own layout has only spaces and line endings.
pub(crate) fn escape_json(json: &str) -> String {
    let mut safe = String::with_capacity(json.len());
    for c in json.chars() {
        if c != '\n' && (c.is_control() || changes_layout(c)) {
            for unit in c.encode_utf16(&mut [0; 2]) {
                safe.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            safe.push(c);
        }
    }
    safe
}

/// Bidirectional controls, line and paragraph separators, and characters that show nothing.
///
/// The tag characters (U+E0000 to U+E007F) can spell a whole hidden message, so they are included
/// although the flags of England, Scotland and Wales are written with them. Joiners and variation
/// selectors are left alone, because ordinary text in many scripts needs them.
fn changes_layout(c: char) -> bool {
    matches!(
        c,
        '\u{61c}'
            | '\u{ad}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_become_visible() {
        assert_eq!(escape("a\u{1b}[31mb"), r"a\u{1b}[31mb");
        assert_eq!(escape("a\r\n\tb\u{7}\u{7f}"), r"a\r\n\tb\u{7}\u{7f}");
        // The one-character form of `ESC [`.
        assert_eq!(escape("\u{9b}2J"), r"\u{9b}2J");
        assert_eq!(escape("a\u{202e}b\u{2066}c"), r"a\u{202e}b\u{2066}c");
    }

    #[test]
    fn a_text_keeps_its_lines_and_tabs() {
        assert_eq!(
            escape_lines("a\r\n\n\tb\rc\u{1b}[2J\u{85}\u{2028}\n"),
            "a\n\n\tb\\rc\\u{1b}[2J\\u{85}\\u{2028}\n"
        );
        assert_eq!(escape_lines(""), "");
    }

    #[test]
    fn invisible_characters_become_visible() {
        assert_eq!(
            escape("a\u{200b}b\u{ad}c\u{180e}"),
            r"a\u{200b}b\u{ad}c\u{180e}"
        );
        // Tag characters can spell a whole hidden message.
        assert_eq!(escape("a\u{e0041}\u{e007f}"), r"a\u{e0041}\u{e007f}");
    }

    #[test]
    fn json_keeps_its_meaning_without_the_characters() {
        let text = "a\u{1b}\u{9b}2J\u{7f}\u{202e}\u{e0041}é\n";
        let value = serde_json::json!({ "text": text });
        let shown = escape_json(&format!("{value:#}"));
        assert_eq!(
            shown,
            "{\n  \"text\": \"a\\u001b\\u009b2J\\u007f\\u202e\\udb40\\udc41é\\n\"\n}"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&shown).unwrap(),
            value
        );
    }

    #[test]
    fn only_a_very_long_text_is_cut() {
        let whole = "é".repeat(MOST);
        assert_eq!(cut(whole.clone()), whole);
        let longer = format!("{whole}abc");
        assert!(is_too_long(&longer) && !is_too_long(&whole));
        assert_eq!(cut(longer), format!("{whole}… [3 more characters]"));
    }

    #[test]
    fn ordinary_text_is_unchanged() {
        for text in ["", "web-01 'x' \"y\" \\n", "Zürich 東京 🔥"] {
            assert_eq!(escape(text), text);
        }
    }
}
