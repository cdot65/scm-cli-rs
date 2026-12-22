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
    fn invisible_characters_become_visible() {
        assert_eq!(
            escape("a\u{200b}b\u{ad}c\u{180e}"),
            r"a\u{200b}b\u{ad}c\u{180e}"
        );
        // Tag characters can spell a whole hidden message.
        assert_eq!(escape("a\u{e0041}\u{e007f}"), r"a\u{e0041}\u{e007f}");
    }

    #[test]
    fn ordinary_text_is_unchanged() {
        for text in ["", "web-01 'x' \"y\" \\n", "Zürich 東京 🔥"] {
            assert_eq!(escape(text), text);
        }
    }
}
