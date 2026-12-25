//! A text that arrives in parts, such as the answer of a model while it is written.
//!
//! All of it together is what [`super::text`] makes of the whole text, but it is shown as early as possible. Only two
//! things wait: an end that a known secret starts with, in any of its forms, and the last word. Base64 is one word
//! and is hidden as a whole, so before its end nobody can tell whether a word has a secret in it. It may be wrapped,
//! and a line without the one before cannot be decoded, so the long words before the last one wait too.
//!
//! The one difference is base64 that is wrapped into very short lines, which look like ordinary words, because the
//! lines before are gone already: a character beside the secret may stay, and a secret that was encoded in another
//! way too may not be found.

use std::ops::Range;
use std::sync::PoisonError;

use super::{
    Escape, HIDDEN, KNOWN, LAYERS, Redactor, SHORTEST, View, backslash_escape, base64_digit,
    form_escape, merged, percent_escape, replace, whole_base64,
};

/// Hides the known secrets in a text that arrives in parts.
#[derive(Default)]
pub(crate) struct Parts {
    /// What is not shown yet.
    waiting: String,
    /// Where the words in it start that may be one base64 text, and where the last of them starts. What is before
    /// them waits for another reason.
    words: Range<usize>,
    /// A secret was the last that was shown, so one that touches it needs no mark of its own.
    is_after_secret: bool,
}

/// The end of a text that may be the start of a secret.
struct Start {
    at: usize,
    /// How many bytes of the secret are there.
    length: usize,
}

impl Parts {
    /// What can be shown now that `part` is there.
    pub(crate) fn push(&mut self, part: &str) -> String {
        self.add(&KNOWN.read().unwrap_or_else(PoisonError::into_inner), part)
    }

    /// What is left at the end of the text.
    pub(crate) fn finish(self) -> String {
        self.end(&KNOWN.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// What is left if the text broke off. If that may be a part of a secret, it is hidden.
    pub(crate) fn break_off(self) -> String {
        self.cut_off(&KNOWN.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn add(&mut self, known: &Redactor, part: &str) -> String {
        // Without this, a very long word is looked through again with each part of it.
        let is_same_word = self.waiting.ends_with(is_in_word) && part.chars().all(is_in_word);
        self.waiting.push_str(part);
        if is_same_word {
            return String::new();
        }
        // Nor are the lines before the last one looked through again.
        let from = self.words.end;
        let words = last_words(&self.waiting[from..], known.base64_word);
        self.words.end = from + words.end;
        if words.start == 0 {
            return String::new();
        }
        self.words.start = from + words.start;
        let starts = known.starts(&self.waiting[..self.words.start]).into_iter();
        let end = starts.map(|start| start.at).min();
        self.show(known, end.unwrap_or(self.words.start))
    }

    fn end(mut self, known: &Redactor) -> String {
        self.show(known, self.waiting.len())
    }

    fn cut_off(mut self, known: &Redactor) -> String {
        let starts = known.starts(&self.waiting).into_iter();
        // Fewer characters are at the end of ordinary text too.
        let start = starts
            .filter(|start| start.length >= SHORTEST)
            .map(|start| start.at)
            .min();
        let mut shown = self.show(known, start.unwrap_or(self.waiting.len()));
        if !self.waiting.is_empty() && !self.is_after_secret {
            shown.push_str(HIDDEN);
        }
        shown
    }

    /// Takes away what waits up to `end`, or up to the secret that goes on there.
    fn show(&mut self, known: &Redactor, mut end: usize) -> String {
        if end == 0 {
            return String::new();
        }
        let mut found = merged(known.places(&self.waiting).unwrap_or_default());
        while !self.waiting.is_char_boundary(end) {
            end -= 1;
        }
        if let Some(place) = found
            .iter()
            .find(|place| place.start < end && end < place.end)
        {
            end = place.start;
        }
        if end == 0 {
            return String::new();
        }
        found.retain(|place| place.end <= end);
        let touches = self.is_after_secret && found.first().is_some_and(|place| place.start == 0);
        self.is_after_secret = found.last().is_some_and(|place| place.end == end);
        let shown = replace(&self.waiting[..end], found);
        self.waiting.drain(..end);
        self.words = self.words.start.saturating_sub(end)..self.words.end.saturating_sub(end);
        match shown.strip_prefix(HIDDEN) {
            Some(rest) if touches => rest.into(),
            _ => shown,
        }
    }
}

fn is_in_word(c: char) -> bool {
    u8::try_from(c).is_ok_and(|byte| base64_digit(byte).is_some())
}

/// Where the last word of `text` starts, with the padding of base64 if it is there, and before it where the first
/// one starts of those that may be earlier lines of it, which have at least `long` characters. Both are the end of
/// `text` if there is none.
fn last_words(text: &str, long: usize) -> Range<usize> {
    let start_of_word = |text: &str| text.trim_end_matches(is_in_word).len();
    let word = text.trim_end_matches('=');
    let mut start = start_of_word(word);
    if start == word.len() {
        start = text.len();
    }
    let mut last = start;
    loop {
        let before = text[..start].trim_ascii_end();
        let line = start_of_word(before);
        if before.len() == start || before.len() - line < long {
            return start..last;
        }
        // White space comes after the last word.
        if last == text.len() {
            last = line;
        }
        start = line;
    }
}

impl Redactor {
    /// Everything at the end of `text` that a known secret starts with, in the forms that [`Redactor::places`] finds.
    fn starts(&self, text: &str) -> Vec<Start> {
        let mut found = Vec::new();
        if let Some(view) = View::of(text) {
            let longest = [self.exact.longest(), self.loose.longest()];
            self.find_starts(&view, longest, LAYERS, text, &mut found);
        }
        found
    }

    fn find_starts(
        &self,
        view: &View,
        longest: [usize; 2],
        layers: usize,
        text: &str,
        found: &mut Vec<Start>,
    ) {
        let without_white_space = view.without_white_space();
        let ways = [(&self.exact, view), (&self.loose, &*without_white_space)];
        for ((patterns, view), longest) in ways.into_iter().zip(longest) {
            let length = view.bytes.len();
            for at in length.saturating_sub(longest)..length {
                let Some(base64) = patterns.go_on(&view.bytes[at..]) else {
                    continue;
                };
                let mut start = view.places[at].start as usize;
                if base64 || view.base64 {
                    start = whole_base64(text.as_bytes(), start..start).start;
                }
                found.push(Start {
                    at: start,
                    length: length - at,
                });
            }
        }
        if layers == 0 {
            return;
        }
        for escape in [backslash_escape, percent_escape, form_escape] {
            let end = view.unfinished_escape(escape);
            let decoded = match end {
                None => view.decode(escape),
                Some(end) => {
                    found.push(Start {
                        at: view.places[end].start as usize,
                        length: 0,
                    });
                    let whole = view.up_to(end);
                    Some(whole.decode(escape).unwrap_or(whole))
                }
            };
            if let Some(decoded) = decoded {
                self.find_starts(&decoded, longest, layers - 1, text, found);
            }
        }
        for start in 0..4 {
            if let Some(decoded) = view.decode_base64(start, self.base64_word) {
                self.find_starts(&decoded, longest, layers - 1, text, found);
            }
        }
    }
}

impl View {
    fn up_to(&self, end: usize) -> Self {
        Self {
            bytes: self.bytes[..end].to_vec(),
            places: self.places[..end].to_vec(),
            base64: self.base64,
        }
    }

    /// Where an escape starts that is not complete at the end.
    fn unfinished_escape(&self, escape: fn(&[u8]) -> Escape) -> Option<usize> {
        let mut at = 0;
        while at < self.bytes.len() {
            let rest = &self.bytes[at..];
            match escape(rest) {
                Some((_, length)) => at += length,
                None if is_start_of_escape(rest, escape) => return Some(at),
                None => at += 1,
            }
        }
        None
    }
}

/// Whether `text` is an escape as soon as one of these comes after it.
fn is_start_of_escape(text: &[u8], escape: fn(&[u8]) -> Escape) -> bool {
    const ENDS: [&str; 14] = [
        "n",
        "}",
        "0}",
        "0",
        "00",
        "000",
        "0000",
        "c00",
        "dc00",
        "udc00",
        "\\udc00",
        "0\\udc00",
        "00\\udc00",
        "000\\udc00",
    ];
    // No escape is longer than two halves of a character.
    let may_be = text.len() < 12 && matches!(text.first(), Some(b'\\' | b'%'));
    may_be
        && ENDS.iter().any(|end| {
            let whole = [text, end.as_bytes()].concat();
            escape(&whole).is_some_and(|(_, length)| length == whole.len())
        })
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
    use serde_json::json;

    use super::super::tests::cpu_time;
    use super::super::*;
    use super::Parts;

    const SECRET: &str = "unit-halyard-5150";

    fn knowing(secrets: &[&str]) -> Redactor {
        let mut redactor = Redactor::new();
        for secret in secrets {
            redactor.learn(secret).unwrap();
        }
        redactor
    }

    fn shown<'a>(known: &Redactor, parts: impl IntoIterator<Item = &'a str>) -> String {
        let mut text = Parts::default();
        let mut shown = String::new();
        for part in parts {
            shown.push_str(&text.add(known, part));
        }
        shown + &text.end(known)
    }

    /// Divides `text` in every way into two and into three parts, and into its characters.
    #[track_caller]
    fn check(secrets: &[&str], text: &str) {
        let known = knowing(secrets);
        let whole = known.text(text).into_owned();
        assert!(whole.contains(HIDDEN), "nothing is hidden in {text}");
        let mut places: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        places.push(text.len());
        for first in &places {
            for second in places.iter().filter(|second| *second >= first) {
                let parts = [&text[..*first], &text[*first..*second], &text[*second..]];
                assert_eq!(shown(&known, parts), whole, "{parts:?}");
            }
        }
        let letters = text.split_inclusive(|_| true);
        assert_eq!(shown(&known, letters), whole, "{text} by letters");
    }

    #[test]
    fn a_secret_is_hidden_however_it_is_divided() {
        check(&[SECRET], "a unit-halyard-5150, and unit-hal or 5150.");
        check(&[SECRET], "unit-halyard-5150unit-halyard-5150");
        // Wrapped over lines.
        check(&[SECRET], "a unit-\nhalyard\r\n -5150 b");
        check(&["pässwörd🔥"], "é pässwörd🔥 pässwörd é");
        // Too short for white space to be ignored in it.
        check(&["q7z!"], "q7 z! q7z! q7z q7z!!");
        check(&["a key of words"], "a key of a key of  words, a key");
        check(
            &["-----BEGIN-----\nMIIabcd123\n-----END-----"],
            "x MIIabcd123 -----",
        );
    }

    #[test]
    fn secrets_that_overlap_leave_nothing_behind() {
        check(&["abcdefgh", "abcdefghijkl"], "abcdefghij abcdefghijklm");
        check(
            &["harbour-light", "light-vessel"],
            "a harbour-light-vessel b light-",
        );
        check(&["harbour-light", "light-vessel"], "a harbour-light-ves");
        // The end of it is the start of it.
        check(&["tik-tok-tik-tok-tik"], "tik-tok-tik-tok-tik-tok-tik.");
    }

    #[test]
    fn an_encoded_secret_is_hidden_however_it_is_divided() {
        let secret = "hun\"ter2\\a/b\nc\u{1b}é🔥";
        let once = json!({ "k": secret }).to_string();
        check(&[secret], &once);
        check(&[secret], &json!({ "k": once }).to_string());
        check(
            &[secret],
            r"a hun\u0022ter2\\a\/b\u000Ac\u001b\u00e9\ud83d\udd25 b",
        );
        check(&[secret], &terminal::escape(secret));
        check(
            &["p&ss w+rd/é%41"],
            "/x?k=p%26ss%20w%2Brd%2F%C3%A9%2541&b=1 100%",
        );
        check(
            &["p&ss w+rd/é%41"],
            "p%2526ss%2520w%252Brd%252F%25C3%25A9%252541",
        );
        // Only looks like one.
        check(
            &[SECRET, "\"quoted\""],
            r#"\u00 \ % %2 \"quote \"quoted\" \"#,
        );
    }

    /// All of it goes, not only what stands for the secret.
    #[test]
    fn a_secret_in_base64_is_hidden_however_it_is_divided() {
        for id in ["", "a", "ab", "abc", "client@123.iam"] {
            let text = format!("{id}:{SECRET}:and more");
            check(&[SECRET], &format!("Basic {}, x", STANDARD.encode(&text)));
            check(&[SECRET], &format!("k={}", URL_SAFE_NO_PAD.encode(&text)));
        }
        // Found by decoding it.
        let quoted = json!({ "id": "x", "k": "hun\"ter2-and-more" }).to_string();
        check(
            &["hun\"ter2-and-more"],
            &format!("({})", STANDARD.encode(quoted)),
        );
        let wrapped = STANDARD.encode(format!("{{\"a\":\"{SECRET}\"}}"));
        let (first, second) = wrapped.split_at(14);
        check(&[SECRET], &format!("{first}\n{second}\nand"));
    }

    /// A line can end inside a byte of the secret or inside an escape in it, and without the line before, the next
    /// one cannot be decoded.
    #[test]
    fn a_secret_in_wrapped_base64_is_hidden_wherever_a_line_ends() {
        let secret = "hun\"ter2-and-more-of-it";
        let known = knowing(&[secret]);
        for width in [12, 20, 57, 58, 59, 60, 64, 70, 74, 76] {
            for length in 0..width {
                let text = json!({ "id": "x".repeat(length), "k": secret }).to_string();
                let encoded = STANDARD.encode(text);
                let lines: Vec<&str> = encoded
                    .as_bytes()
                    .chunks(width)
                    .map(|line| std::str::from_utf8(line).unwrap())
                    .collect();
                let text = format!("see {} \nend.", lines.join("\n"));
                let whole = known.text(&text);
                assert!(whole.contains(HIDDEN), "{text}");
                let by_letter = shown(&known, text.split_inclusive(|_| true));
                assert_eq!(by_letter, whole, "{text} by letters");
                let by_line = shown(&known, text.split_inclusive('\n'));
                assert_eq!(by_line, whole, "{text} by lines");
            }
        }
    }

    /// What can no longer become a secret is shown at once, but a word that may go on is not, because base64 is
    /// one word.
    #[test]
    fn only_what_may_become_a_secret_waits() {
        let known = knowing(&[SECRET]);
        let mut text = Parts::default();
        for (part, shown) in [
            ("", ""),
            ("One two ", "One two "),
            ("th", ""),
            ("ree, ", "three, "),
            ("東", "東"),
            ("京.", "京."),
            (" unit ", " "),
            ("tests ", "unit tests "),
            ("a unit-halyard", "a "),
            ("-5150", ""),
            // The next line may follow a long word.
            (" ", ""),
            ("b ", "[redacted] b "),
            ("100%", "100"),
            (" \\", "% "),
            ("n ", "\\n "),
            ("end", ""),
        ] {
            assert_eq!(text.add(&known, part), shown, "{part}");
        }
        assert_eq!(text.end(&known), "end");
    }

    /// Nobody knows how it would have gone on.
    #[test]
    fn a_secret_that_is_cut_off_is_hidden() {
        let known = knowing(&[SECRET, "hun\"ter2-and-more"]);
        for (text, shown) in [
            ("a unit-halya", "a [redacted]"),
            ("a unit-halyard-5150", "a [redacted]"),
            ("a hun\\\"te", "a [redacted]"),
            ("a hun\\", "a hun\\"),
            // Inside an escape, also in base64.
            ("a hun\\\"ter2\\", "a [redacted]"),
            ("a {\"k\":\"hun\\u0022t\\u00", "a {\"k\":\"[redacted]"),
            ("a eyJrIjoiaHVuXCJ0ZXIyXHUw", "a [redacted]"),
            ("a uni", "a uni"),
            ("a halyard", "a halyard"),
            ("a b ", "a b "),
            ("", ""),
        ] {
            let mut parts = Parts::default();
            let start = parts.add(&known, text);
            assert_eq!(start + &parts.cut_off(&known), shown, "{text}");
        }
    }

    #[test]
    fn a_long_text_in_small_parts_is_handled_in_time() {
        let known = knowing(&[SECRET, "hun\"ter2"]);
        let started = cpu_time();
        for text in [
            "un or some words ".repeat(5_000),
            "abcd".repeat(100_000),
            format!("{}\n", "abcd".repeat(19)).repeat(5_000),
        ] {
            let mut parts = Vec::new();
            let mut rest = text.as_str();
            while !rest.is_empty() {
                let (part, next) = rest.split_at(rest.len().min(4));
                parts.push(part);
                rest = next;
            }
            assert!(shown(&known, parts) == text);
        }
        let taken = cpu_time() - started;
        assert!(taken.as_secs() < 20, "{taken:?}");
    }
}
