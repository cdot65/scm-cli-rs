//! Takes known secrets out of everything the program writes (DESIGN section 7).
//!
//! The set of known secrets belongs to the whole program, so no output path can be missed by not
//! being given it. [`crate::secret::Secret`] is the way in: making one adds it here.
//!
//! All secrets are looked for in the original text before anything is replaced, and matches that
//! overlap or touch become one marker. So a secret that contains or overlaps another one leaves no
//! remainder.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::{LazyLock, PoisonError, RwLock};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use memchr::memmem::Finder;
use serde_json::{Map, Number, Value};

use crate::terminal;

mod parts;

pub(crate) use parts::Parts;

pub(crate) const HIDDEN: &str = "[redacted]";

/// What is shown in place of something private that is no secret, such as a prompt.
pub(crate) const PRIVATE: &str = "[hidden]";

/// Fewer characters than this, not counting spaces, cannot be hidden: they turn up by chance all
/// over ordinary output, and the gaps would show what they are.
const SHORTEST: usize = 4;

/// From this many characters on, white space inside a secret or its copy is ignored, so a secret
/// that was wrapped over several lines is still found. In a shorter one that would hit too much.
const LONG: usize = 8;

/// A value with this many characters is hardly an ordinary word, also without a digit.
const LONG_WORD: usize = 20;

/// How many encodings may lie on top of each other, such as JSON inside a JSON string.
const LAYERS: usize = 2;

/// How many times an address may be percent-encoded. One that is encoded more often is hidden as a whole.
const ADDRESS_LAYERS: usize = 4;

/// How many characters of base64 stand for `bytes` bytes.
const fn base64_length(bytes: usize) -> usize {
    (bytes * 8).div_ceil(6)
}

static KNOWN: LazyLock<RwLock<Redactor>> = LazyLock::new(|| RwLock::new(Redactor::new()));

/// The secret has too few characters to be kept out of output.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TooShort;

/// Hides `secret` in everything written from now on.
pub(crate) fn learn(secret: &str) -> Result<(), TooShort> {
    KNOWN
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .learn(secret)
}

/// Hides `secret`, which is an address or a part of one, as it is and decoded as often as it was encoded. One that
/// was encoded too often is hidden only as it is.
pub(crate) fn learn_encoded(secret: &str) {
    let _ = learn(secret);
    for view in address_views(secret).iter().flatten() {
        let _ = learn(&String::from_utf8_lossy(&view.bytes));
    }
}

/// Hides what may be a secret in an address: the user name and the password, and each value in the query and the
/// fragment.
///
/// A value in the query can also be an ordinary word, number or date, and would then be hidden all over the
/// output. So it is hidden by itself only if `is_secret_name` says so of its name, which can be empty, or if
/// it looks random. The words in it are hidden only for its name. If any part is not hidden by itself, the
/// address as a whole is hidden too.
pub(crate) fn learn_address(address: &str, is_secret_name: impl Fn(&str) -> bool) {
    let mut is_every_part_hidden = true;
    for AddressSecret { text, name } in secrets_of_address(address) {
        let is_secret = name.is_none_or(|name| is_secret_name(&name));
        let is_hidden = (is_secret || looks_random(&text)) && learn(&text).is_ok();
        is_every_part_hidden &= is_hidden;
        if is_secret {
            learn_words(&text);
        }
    }
    if !is_every_part_hidden {
        learn_encoded(address);
    }
}

/// Whether `text` is unlikely to be a word, a number or a time.
pub(crate) fn looks_random(text: &str) -> bool {
    let has_digit = text.bytes().any(|byte| byte.is_ascii_digit());
    let has_other = text.chars().any(|c| !"0123456789-:.+TZ ".contains(c));
    let length = visible(text);
    has_other && (length >= LONG && has_digit || length >= LONG_WORD)
}

/// Whether a part of `text` looks like a key: 16 or more letters, digits, `-` and `_` in a row, with a letter and a
/// digit among them. This is for what people write themselves, such as a list of words or an expression, where
/// [`looks_random`] would take ordinary parts for a key.
pub(crate) fn has_key(text: &str) -> bool {
    words_in(text).any(|word| {
        word.len() >= 16
            && word.bytes().any(|byte| byte.is_ascii_digit())
            && word.bytes().any(|byte| byte.is_ascii_alphabetic())
    })
}

/// `text` with a mark in the place of each part that [looks like a key](has_key). For what somebody else wrote, such
/// as the texts of an MCP server.
pub(crate) fn without_keys(text: &str) -> String {
    let mut left = String::new();
    let mut rest = text;
    for word in words_in(text).filter(|word| has_key(word)) {
        if let Some((before, after)) = rest.split_once(word) {
            left.push_str(before);
            left.push_str(HIDDEN);
            rest = after;
        }
    }
    left + rest
}

/// Whether the path of `address` can have a key in it, as that of a webhook often has.
pub(crate) fn has_key_in_path(address: &str) -> bool {
    keys_in_path(address).next().is_some()
}

/// Each part of the path of `address` that can be a key.
pub(crate) fn keys_in_path(address: &str) -> impl Iterator<Item = &str> {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let address = &address[..end];
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let path = rest.split_once('/').map_or("", |(_, path)| path);
    words_in(path).filter(|word| looks_random(word))
}

/// The parts of `text` that a key could be: ASCII letters, digits, `-` and `_` in a row.
fn words_in(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || "-_".contains(c)))
}

/// `address` with a mark in the place of everything that may be a secret in it. Unlike [`text`], this also
/// hides what is too short to be hidden everywhere.
pub(crate) fn address(address: &str) -> String {
    let Some(views) = address_views(address) else {
        return HIDDEN.into();
    };
    let mut found = Vec::new();
    for view in &views {
        for AddressPart { place: part, .. } in secret_parts(&view.bytes) {
            if let (Some(first), Some(last)) =
                (view.places.get(part.start), view.places.get(part.end - 1))
            {
                found.push(first.start as usize..last.end as usize);
            }
        }
    }
    replace(address, found)
}

/// Whether `text`, which is an address or a name, is a name. One such as `cutter@2` has a revision and no user
/// name in it. It is no name if it has a `//`, a `?` or a `#`, a `:` before the last `@`, or a host and a path
/// after it. Encoding does not hide them.
pub(crate) fn is_name(text: &str) -> bool {
    let is_name = |view: &View| {
        let text = String::from_utf8_lossy(&view.bytes);
        let has_colon_or_host = text.rsplit_once('@').is_some_and(|(before, after)| {
            let host = after.split_once('/').map(|(host, _)| host);
            before.contains(':') || host.is_some_and(|host| host.contains('.'))
        });
        !text.contains("//") && !text.contains(['?', '#']) && !has_colon_or_host
    };
    address_views(text).is_some_and(|views| views.iter().all(is_name))
}

/// Whether `address` has the mark that [`address`] leaves, or `is_mask` says that a part that may be a secret
/// is one of a service. Encoding does not hide either.
pub(crate) fn is_hidden_address(address: &str, is_mask: impl Fn(&str) -> bool) -> bool {
    let views = address_views(address).unwrap_or_default();
    let has_mark = |view: &View| Finder::new(HIDDEN).find(&view.bytes).is_some();
    views.iter().any(has_mark) || {
        let secrets = secrets_of_address(address);
        secrets.iter().any(|secret| is_mask(&secret.text))
    }
}

/// Hides every word of `text` with [`LONG`] or more characters, for a text that may have a secret
/// somewhere in it, such as a header line. Shorter words are mostly ordinary ones.
pub(crate) fn learn_words(text: &str) {
    for word in long_words(text) {
        let _ = learn(word);
    }
}

/// Hides the user name with the password, and the password alone, if `header` is the value of a header for basic
/// authentication. The other side decodes them, and can repeat them like that.
pub(crate) fn learn_basic(header: &str) {
    let Some((scheme, encoded)) = header.trim().split_once(char::is_whitespace) else {
        return;
    };
    if !scheme.eq_ignore_ascii_case("basic") {
        return;
    }
    let encoded = encoded.trim().trim_end_matches('=');
    let decoded = [&STANDARD_NO_PAD, &URL_SAFE_NO_PAD]
        .into_iter()
        .find_map(|alphabet| alphabet.decode(encoded).ok());
    let Some(pair) = decoded.and_then(|bytes| String::from_utf8(bytes).ok()) else {
        return;
    };
    learn_encoded(&pair);
    if let Some((_, password)) = pair.split_once(':') {
        // OAuth encodes it as a form field first.
        learn_encoded(password);
    }
}

pub(crate) fn long_words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| c.is_whitespace() || ":=;,&?#@\"'".contains(c));
    words.filter(|word| visible(word) >= LONG)
}

/// A message with every address in it as [`address`] shows it. What that hides is hidden everywhere, as with
/// [`learn_address`].
pub(crate) fn addresses_in(message: &str, is_secret_name: impl Fn(&str) -> bool) -> String {
    each_address(message, |text| learn_address(text, &is_secret_name))
}

/// The same, but what is hidden there is not hidden anywhere else. For what a stranger wrote, who could otherwise
/// choose what the rest of the output does not show.
pub(crate) fn addresses_in_place(message: &str) -> String {
    each_address(message, |_| ())
}

/// Nobody knows where in a word an address starts and ends, so this rather hides too much.
fn each_address(message: &str, learn: impl Fn(&str)) -> String {
    let words = message.split_inclusive(char::is_whitespace);
    let words = words.map(|word| {
        let text = word.trim_end();
        // In JSON, a `/` can be escaped.
        if !text.contains("://") && !text.contains(r":\/\/") {
            return Cow::Borrowed(word);
        }
        learn(text);
        Cow::Owned(address(text) + &word[text.len()..])
    });
    words.collect()
}

/// `text` without any known secret. Do this before [`terminal::escape`].
pub(crate) fn text(text: &str) -> String {
    let known = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    known.text(text).into_owned()
}

/// `value` without any known secret in its strings, numbers and keys. It is still the same JSON
/// structure, which replacing in the written text could break.
pub(crate) fn value(value: &Value) -> Value {
    let known = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    known.value(value)
}

/// The end of a text that may be the start of a secret, which goes on in what comes next.
pub(crate) struct Unfinished {
    /// Where it starts.
    pub(crate) start: usize,
    /// It has so few characters that ordinary text ends like this too.
    pub(crate) is_short: bool,
}

/// The longest end of `text` that a known secret with [`LONG`] or more characters starts with. White space does
/// not count, as in [`text`]. For a text that comes in parts: one that ends like this cannot be shown yet.
pub(crate) fn unfinished(text: &str) -> Option<Unfinished> {
    KNOWN
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .unfinished(text)
}

struct Redactor {
    known: BTreeSet<String>,
    /// Searched for as they are.
    exact: Patterns,
    /// Written without white space, and searched for in text without white space.
    loose: Patterns,
    /// Base64 that is decoded has a word of at least this many characters, as the shortest secret
    /// makes, or [`LONG`] bytes. The rest may be wrapped over lines. Shorter words are mostly
    /// ordinary ones.
    base64_word: usize,
}

/// What to search for, by its first bytes. So a search takes hardly longer with thousands of them: a list can
/// have an address with a signed query in each item.
///
/// The value says whether a match is a piece of a longer base64 text, which is hidden as a whole.
struct Patterns(HashMap<[u8; SHORTEST], BTreeMap<Vec<u8>, bool>>);

impl Patterns {
    /// Every pattern that is at the start of `text`.
    fn at<'a>(&'a self, text: &'a [u8]) -> impl Iterator<Item = (&'a [u8], bool)> {
        let group = text.first_chunk().and_then(|start| self.0.get(start));
        let group = group.into_iter().flatten();
        let group = group.map(|(pattern, base64)| (pattern.as_slice(), *base64));
        group.filter(|(pattern, _)| text.starts_with(pattern))
    }

    /// Whether a pattern starts with `text` and is longer, and then whether one of these is base64.
    fn go_on(&self, text: &[u8]) -> Option<bool> {
        let groups = match text.first_chunk() {
            Some(start) => vec![self.0.get(start)?],
            None => {
                let groups = self.0.iter();
                let groups = groups.filter(|(start, _)| start.starts_with(text));
                groups.map(|(_, group)| group).collect()
            }
        };
        let longer = groups.into_iter().flatten().filter(|(pattern, _)| {
            // Those of one group may differ after their first bytes.
            pattern.len() > text.len() && pattern.starts_with(text)
        });
        longer
            .map(|(_, base64)| *base64)
            .reduce(|one, other| one || other)
    }

    /// The length of the longest pattern.
    fn longest(&self) -> usize {
        let patterns = self.0.values().flat_map(BTreeMap::keys);
        patterns.map(Vec::len).max().unwrap_or(0)
    }

    /// Every form of a secret that can be hidden has at least [`SHORTEST`] bytes.
    fn add(&mut self, pattern: Vec<u8>, base64: bool) {
        debug_assert!(pattern.len() >= SHORTEST);
        if let Some(start) = pattern.first_chunk() {
            let group = self.0.entry(*start).or_default();
            group.entry(pattern).or_insert(base64);
        }
    }
}

impl Redactor {
    fn new() -> Self {
        Self {
            known: BTreeSet::new(),
            exact: Patterns(HashMap::new()),
            loose: Patterns(HashMap::new()),
            base64_word: base64_length(LONG),
        }
    }

    fn learn(&mut self, secret: &str) -> Result<(), TooShort> {
        if self.known.contains(secret) {
            return Ok(());
        }
        if visible(secret) < SHORTEST {
            return Err(TooShort);
        }
        // The other side may leave out white space around the secret.
        let trimmed = Some(secret.trim()).filter(|trimmed| *trimmed != secret);
        let texts = std::iter::once(secret).chain(trimmed);
        for (form, base64) in texts.flat_map(forms) {
            let stripped = without_white_space(&form);
            // One secret has several equal forms, and two secrets may share one.
            if stripped.len() < LONG {
                self.exact.add(form, base64);
            } else {
                self.loose.add(stripped, base64);
            }
        }
        self.base64_word = self.base64_word.min(base64_length(secret.trim().len()));
        self.known.insert(secret.to_owned());
        Ok(())
    }

    fn unfinished(&self, text: &str) -> Option<Unfinished> {
        let longest = self.loose.longest();
        let view = View::of(text)?;
        let view = view.without_white_space();
        let length = view.bytes.len();
        let mut starts = length.saturating_sub(longest)..length;
        let start = starts.find(|start| self.loose.go_on(&view.bytes[*start..]).is_some())?;
        Some(Unfinished {
            start: view.places[start].start as usize,
            is_short: length - start < SHORTEST,
        })
    }

    fn text<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.known.is_empty() {
            return Cow::Borrowed(text);
        }
        // Nothing that long can be looked through.
        let Some(found) = self.places(text) else {
            return Cow::Borrowed(HIDDEN);
        };
        if found.is_empty() {
            return Cow::Borrowed(text);
        }
        Cow::Owned(replace(text, found))
    }

    /// Where `text` has a known secret. None if it is too long.
    fn places(&self, text: &str) -> Option<Vec<Range<usize>>> {
        let mut found = Vec::new();
        self.search(&View::of(text)?, LAYERS, text, &mut found);
        Some(found)
    }

    /// Looks through `view` and what it looks like with up to `layers` more encodings undone. Only
    /// one view of each layer exists at a time, because each is several times as large as the text.
    fn search(&self, view: &View, layers: usize, text: &str, found: &mut Vec<Range<usize>>) {
        find(&self.exact, view, text, found);
        find(&self.loose, &view.without_white_space(), text, found);
        if layers > 0 {
            for decoded in view.decoded(self.base64_word) {
                self.search(&decoded, layers - 1, text, found);
            }
        }
    }

    fn value(&self, value: &Value) -> Value {
        match value {
            Value::Null | Value::Bool(_) => value.clone(),
            Value::Number(number) => match self.text(&number.to_string()) {
                Cow::Borrowed(_) => value.clone(),
                Cow::Owned(_) => HIDDEN.into(),
            },
            Value::String(text) => self.text(text).into(),
            Value::Array(items) => items.iter().map(|item| self.value(item)).collect(),
            Value::Object(fields) => {
                let mut shown = Map::new();
                // The last number given to each hidden key.
                let mut counts = HashMap::new();
                for (key, value) in fields {
                    let hidden = self.text(key);
                    let mut key = hidden.to_string();
                    // Two keys that differ only in a secret must not become one.
                    while shown.contains_key(&key) {
                        let count = counts.entry(hidden.to_string()).or_insert(1);
                        *count += 1;
                        key = format!("{hidden} {count}");
                    }
                    shown.insert(key, self.value(value));
                }
                shown.into()
            }
        }
    }
}

/// A text in an address that may be a secret.
struct AddressSecret {
    text: String,
    /// The name of the value in the query, or empty without one. None for a user name or a password.
    name: Option<String>,
}

/// Every text in `address` that may be a secret, as it is and decoded.
fn secrets_of_address(address: &str) -> Vec<AddressSecret> {
    let mut found: Vec<AddressSecret> = Vec::new();
    let mut add = |bytes: &[u8], name: Option<&[u8]>| {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let name = name.map(|name| String::from_utf8_lossy(name).into_owned());
        // A whole part may have a separator that was encoded.
        let decoded = address_views(&text).into_iter().flatten().skip(1);
        let decoded = decoded.map(|view| String::from_utf8_lossy(&view.bytes).into_owned());
        for text in std::iter::once(text.clone()).chain(decoded) {
            let is_known = |known: &AddressSecret| known.text == text && known.name == name;
            if !text.is_empty() && !found.iter().any(is_known) {
                let name = name.clone();
                found.push(AddressSecret { text, name });
            }
        }
    };
    let views = address_views(address);
    if views.is_none() {
        add(address.as_bytes(), None);
    }
    for view in views.iter().flatten() {
        let bytes = &view.bytes;
        for part in secret_parts(bytes) {
            let Some(name) = part.name else {
                add_user_info(&bytes[part.place], &mut add);
                continue;
            };
            add(&bytes[part.place], Some(&bytes[name]));
        }
        // The last `@` may be one in the query, or that of an address inside this one.
        for at in (0..bytes.len()).filter(|at| bytes[*at] == b'@') {
            let slashes = bytes[..at].windows(2).rposition(|pair| pair == b"//");
            let start = slashes.map_or(0, |slashes| slashes + 2);
            add_user_info(&bytes[start..at], &mut add);
        }
    }
    found
}

/// Adds `user_info`, and the user name and the password in it.
fn add_user_info(user_info: &[u8], add: &mut impl FnMut(&[u8], Option<&[u8]>)) {
    add(user_info, None);
    let colon = user_info.iter().position(|byte| *byte == b':');
    // Before `://` is a scheme, which would be hidden in every other address.
    if let Some(colon) = colon.filter(|colon| !user_info[*colon..].starts_with(b"://")) {
        add(&user_info[..colon], None);
        add(&user_info[colon + 1..], None);
    }
}

/// `address` as it is, and decoded as often as it was encoded. None if that is too often.
fn address_views(address: &str) -> Option<Vec<View>> {
    let mut views = vec![View::of(address)?];
    while let Some(next) = views.last()?.decode(percent_escape) {
        if views.len() > ADDRESS_LAYERS {
            return None;
        }
        views.push(next);
    }
    Some(views)
}

/// Where in an address a secret may be.
struct AddressPart {
    place: Range<usize>,
    /// As in [`AddressSecret`].
    name: Option<Range<usize>>,
}

/// Where `address` may have a secret: everything before the last `@`, without the scheme, and each value after
/// a `?` or `#`, or after a `&` that follows one of them.
///
/// The address may be one that no parser takes, such as one with a `/` in its password. So this rather finds
/// too much. A secret in the path or in the name of a value is not found, because nothing tells it from others.
fn secret_parts(address: &[u8]) -> Vec<AddressPart> {
    let is_scheme = |text: &[u8]| {
        text.first().is_some_and(u8::is_ascii_alphabetic)
            && text
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(byte))
    };
    let scheme = Finder::new("://").find(address);
    let start = scheme.filter(|end| is_scheme(&address[..*end]));
    let start = start.map_or(0, |end| end + 3);
    let user_info = address[start..].iter().rposition(|byte| *byte == b'@');
    let user_info = user_info.map(|length| AddressPart {
        place: start..start + length,
        name: None,
    });
    let mut found: Vec<AddressPart> = user_info.into_iter().collect();

    let separators = (start..address.len()).filter(|at| b"?#&".contains(&address[*at]));
    // A path can have a `&`.
    let separators = separators.skip_while(|at| address[*at] == b'&');
    let separators: Vec<usize> = separators.collect();
    for (index, separator) in separators.iter().enumerate() {
        let from = separator + 1;
        let end = separators.get(index + 1).copied().unwrap_or(address.len());
        let name = address[from..end].iter().position(|byte| *byte == b'=');
        // Without a value, a `=` at the end may be the padding of a key in base64.
        let name = name.filter(|name| address[from + name..end].iter().any(|byte| *byte != b'='));
        found.push(AddressPart {
            place: name.map_or(from, |name| from + name + 1)..end,
            name: Some(from..from + name.unwrap_or(0)),
        });
    }
    found.retain(|part| !part.place.is_empty());
    found
}

/// Adds the place in `text` of every match, overlapping ones included, unless a place before it
/// covers it.
fn find(patterns: &Patterns, view: &View, text: &str, found: &mut Vec<Range<usize>>) {
    if patterns.0.is_empty() {
        return;
    }
    let covers = |known: &Option<Range<usize>>, place: &Range<usize>| {
        let known = known.as_ref();
        known.is_some_and(|known| known.start <= place.start && place.end <= known.end)
    };
    let mut last = None;
    // Without this, a long base64 text that repeats a secret is measured once for each match.
    let mut last_base64 = None;
    for at in 0..view.bytes.len() {
        for (pattern, base64) in patterns.at(&view.bytes[at..]) {
            let places = &view.places[at..at + pattern.len()];
            let (Some(first), Some(end)) = (places.first(), places.last()) else {
                continue;
            };
            // Runs over the end of a piece of base64.
            if places.iter().any(Range::is_empty) {
                continue;
            }
            let place = first.start as usize..end.end as usize;
            let is_base64 = base64 || view.base64;
            if covers(&last_base64, &place) || (!is_base64 && covers(&last, &place)) {
                continue;
            }
            let place = if is_base64 {
                let whole = whole_base64(text.as_bytes(), place);
                last_base64 = Some(whole.clone());
                whole
            } else {
                last = Some(place.clone());
                place
            };
            found.push(place);
        }
    }
}

/// The forms to search for, and whether each is base64. Escapes in JSON and URLs are not among them,
/// because a [`View`] undoes those, whichever characters the writer chose to escape. A view undoes
/// base64 too, but these forms need none of the [`LAYERS`].
fn forms(secret: &str) -> Vec<(Vec<u8>, bool)> {
    let plain = |text: &str| (text.as_bytes().to_vec(), false);
    let mut forms = vec![plain(secret), plain(&terminal::escape(secret))];
    // One line of a key is as secret as all of it. The first and last line of a PEM file are not.
    forms.extend(
        secret
            .lines()
            .filter(|line| visible(line) >= LONG && !line.trim_start().starts_with("-----"))
            .map(plain),
    );
    // Reading JSON rounds a number with a fraction or more than 64 bits, and most digits stay. The
    // last one can be off by one, depending on how the number was written.
    if let Ok(number) = serde_json::from_str::<Value>(secret)
        && let Some(number) = number.as_f64()
    {
        forms.extend(
            [number.next_down(), number, number.next_up()]
                .into_iter()
                .filter_map(Number::from_f64)
                .map(|number| number.to_string())
                .filter(|form| form.len() >= SHORTEST)
                .map(|form| plain(&form)),
        );
    }
    // OAuth encodes a client's secret as a form field before it is put in basic authentication.
    for text in [secret.as_bytes(), form_encoded(secret).as_bytes()] {
        for offset in 0..3 {
            forms.extend(base64_inside(text, offset).map(|form| (form, true)));
        }
    }
    forms
}

/// How `text` looks in the standard and in the URL-safe base64 of something longer that has it
/// `offset` bytes after a multiple of three. Characters that also depend on its neighbours are left
/// out.
fn base64_inside(text: &[u8], offset: usize) -> [Vec<u8>; 2] {
    let mut padded = vec![0; offset];
    padded.extend_from_slice(text);
    // Each character stands for six bits.
    let start = (offset * 8).div_ceil(6);
    let end = padded.len() * 8 / 6;
    [&STANDARD_NO_PAD, &URL_SAFE_NO_PAD].map(|alphabet| {
        let encoded = alphabet.encode(&padded).into_bytes();
        encoded.get(start..end).unwrap_or_default().to_vec()
    })
}

fn form_encoded(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte.into());
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn visible(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

fn without_white_space(bytes: &[u8]) -> Vec<u8> {
    let kept = bytes.iter().filter(|byte| !byte.is_ascii_whitespace());
    kept.copied().collect()
}

/// Extends `place` over the characters of base64 around it, and the padding at the end.
fn whole_base64(text: &[u8], place: Range<usize>) -> Range<usize> {
    let other = |byte: &u8| base64_digit(*byte).is_none();
    let start = text[..place.start].iter().rposition(other);
    let after = &text[place.end..];
    let digits = after.iter().position(other).unwrap_or(after.len());
    let padding = after[digits..].iter().take_while(|byte| **byte == b'=');
    start.map_or(0, |at| at + 1)..place.end + digits + padding.count()
}

fn replace(text: &str, found: Vec<Range<usize>>) -> String {
    let bytes = text.as_bytes();
    let mut shown = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for place in merged(found) {
        shown.extend_from_slice(&bytes[from..place.start]);
        shown.extend_from_slice(HIDDEN.as_bytes());
        from = place.end;
    }
    shown.extend_from_slice(&bytes[from..]);
    String::from_utf8_lossy(&shown).into_owned()
}

/// The same places in their order, with one for all that overlap or touch.
fn merged(mut found: Vec<Range<usize>>) -> Vec<Range<usize>> {
    found.sort_by_key(|place| place.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for place in found {
        match merged.last_mut() {
            Some(last) if place.start <= last.end => last.end = last.end.max(place.end),
            _ => merged.push(place),
        }
    }
    merged
}

/// Where in the original text a byte came from. Not `usize`, because there is one for each byte.
type Place = Range<u32>;

/// A text with one or more encodings undone, and where in the original each byte came from.
#[derive(Clone)]
struct View {
    bytes: Vec<u8>,
    places: Vec<Place>,
    /// The bytes come from base64, which is hidden as a whole.
    base64: bool,
}

impl View {
    /// None if the text is too long for a [`Place`].
    fn of(text: &str) -> Option<Self> {
        let length = u32::try_from(text.len()).ok()?;
        Some(Self {
            bytes: text.as_bytes().to_vec(),
            places: (0..length).map(|at| at..at + 1).collect(),
            base64: false,
        })
    }

    /// An empty one with room for everything that can be decoded from this one.
    fn next(&self, base64: bool) -> Self {
        Self {
            bytes: Vec::with_capacity(self.bytes.len()),
            places: Vec::with_capacity(self.bytes.len()),
            base64,
        }
    }

    fn push(&mut self, byte: u8, place: Place) {
        self.bytes.push(byte);
        self.places.push(place);
    }

    fn without_white_space(&self) -> Cow<'_, Self> {
        if !self.bytes.iter().any(u8::is_ascii_whitespace) {
            return Cow::Borrowed(self);
        }
        let mut view = self.next(self.base64);
        for (byte, place) in self.bytes.iter().zip(&self.places) {
            if !byte.is_ascii_whitespace() {
                view.push(*byte, place.clone());
            }
        }
        Cow::Owned(view)
    }

    /// One view for each encoding that this one may still be in, made when it is asked for.
    ///
    /// Text in front of base64 may look like a part of it, such as the end of a path. So base64 is
    /// decoded four times, from each of the first four characters of every piece.
    fn decoded(&self, base64_word: usize) -> impl Iterator<Item = Self> {
        let escapes = [backslash_escape, percent_escape, form_escape].into_iter();
        escapes
            .filter_map(|escape| self.decode(escape))
            .chain((0..4).filter_map(move |start| self.decode_base64(start, base64_word)))
    }

    /// Undoes every escape that `escape` finds. None if there is none.
    fn decode(&self, escape: fn(&[u8]) -> Escape) -> Option<Self> {
        if !(0..self.bytes.len()).any(|at| escape(&self.bytes[at..]).is_some()) {
            return None;
        }
        let mut view = self.next(self.base64);
        let mut at = 0;
        while let (Some(byte), Some(place)) = (self.bytes.get(at), self.places.get(at)) {
            match escape(&self.bytes[at..]) {
                Some((decoded, length)) => {
                    let end = self.places.get(at + length - 1).unwrap_or(place).end;
                    for byte in decoded {
                        view.push(byte, place.start..end);
                    }
                    at += length;
                }
                None => {
                    view.push(*byte, place.clone());
                    at += 1;
                }
            }
        }
        Some(view)
    }

    /// Decodes everything that looks like base64 in either alphabet, without the first `start`
    /// characters of each piece, and leaves out the rest. None if nothing does. Only what has a word
    /// of `base64_word` characters does.
    fn decode_base64(&self, start: usize, base64_word: usize) -> Option<Self> {
        let mut view = self.next(true);
        let mut at = 0;
        while at < self.bytes.len() {
            let piece = at;
            let mut word = 0;
            while let Some(byte) = self.bytes.get(at) {
                if base64_digit(*byte).is_some() {
                    word += 1;
                } else if byte.is_ascii_whitespace() && word >= base64_word {
                    // The text may be wrapped here. Its last line may be short.
                } else {
                    break;
                }
                at += 1;
            }
            if word >= base64_word {
                let digits = self.bytes[piece..at]
                    .iter()
                    .zip(&self.places[piece..at])
                    .filter_map(|(byte, place)| Some((base64_digit(*byte)?, place)));
                let mut before = None;
                for ((low, last), shift) in digits.skip(start).zip([0, 2, 4, 6].into_iter().cycle())
                {
                    // The first character of each four completes no byte.
                    if shift > 0
                        && let Some((high, first)) = before
                    {
                        let first: &Place = first;
                        let byte = (high << shift) | (low >> (6 - shift));
                        view.push(byte, first.start..last.end);
                    }
                    before = Some((low, last));
                }
                // An empty place, because no secret goes on from one piece to the next. The last one may go on.
                if at < self.bytes.len() {
                    view.push(0, 0..0);
                }
            }
            at += 1;
        }
        (!view.bytes.is_empty()).then_some(view)
    }
}

/// The six bits that a character of base64 stands for, in the standard or the URL-safe alphabet.
fn base64_digit(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// The bytes that an escape at the start of a text stands for, and the length of the escape.
type Escape = Option<(Vec<u8>, usize)>;

/// The escape of a JSON string, or of [`terminal::escape`].
fn backslash_escape(text: &[u8]) -> Escape {
    let [b'\\', kind, rest @ ..] = text else {
        return None;
    };
    let byte = match kind {
        b'"' | b'\\' | b'/' | b'\'' => *kind,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'b' => 8,
        b'f' => 12,
        b'u' => {
            let (c, length) = unicode_escape(rest)?;
            return Some((c.to_string().into_bytes(), length + 2));
        }
        _ => return None,
    };
    Some((vec![byte], 2))
}

/// The character after `\u`, and how much of `text` it takes: `{1b}`, `001b` or, for a character
/// that JSON writes as two halves, `d83d\udd25`.
fn unicode_escape(text: &[u8]) -> Option<(char, usize)> {
    if let [b'{', rest @ ..] = text {
        let length = rest.iter().take(7).position(|byte| *byte == b'}')?;
        return Some((char::from_u32(hex(&rest[..length])?)?, length + 2));
    }
    let first = hex(text.get(..4)?)?;
    if let Some(c) = char::from_u32(first) {
        return Some((c, 4));
    }
    let second = hex(text.get(4..)?.strip_prefix(b"\\u")?.get(..4)?)?;
    if !(0xd800..0xdc00).contains(&first) || !(0xdc00..0xe000).contains(&second) {
        return None;
    }
    let c = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
    Some((char::from_u32(c)?, 10))
}

fn percent_escape(text: &[u8]) -> Escape {
    let digits = text.strip_prefix(b"%")?.get(..2)?;
    Some((vec![u8::try_from(hex(digits)?).ok()?], 3))
}

/// As [`percent_escape`], in a form or a query, where `+` is a space.
fn form_escape(text: &[u8]) -> Escape {
    match text.first() {
        Some(b'+') => Some((vec![b' '], 1)),
        _ => percent_escape(text),
    }
}

fn hex(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn knowing(secrets: &[&str]) -> Redactor {
        let mut redactor = Redactor::new();
        for secret in secrets {
            redactor.learn(secret).unwrap();
        }
        redactor
    }

    #[track_caller]
    fn check(secret: &str, text: &str, shown: &str) {
        assert_eq!(knowing(&[secret]).text(text), shown, "in {text}");
    }

    #[test]
    fn a_secret_is_hidden_wherever_it_stands() {
        check("s3cret-value", "s3cret-value", "[redacted]");
        check(
            "s3cret-value",
            "key=s3cret-value; again s3cret-valuex",
            "key=[redacted]; again [redacted]x",
        );
        check("s3cret-value", "S3cret-value", "S3cret-value");
        check("pässwörd🔥", "é pässwörd🔥 é", "é [redacted] é");
        assert_eq!(Redactor::new().text("anything"), "anything");
    }

    #[test]
    fn a_secret_is_hidden_in_json() {
        let secret = "hun\"ter2\\a/b\nc\u{1b}é🔥";
        let once = json!({ "k": secret }).to_string();
        check(secret, &once, r#"{"k":"[redacted]"}"#);
        // JSON inside a JSON string.
        let twice = json!({ "k": once }).to_string();
        check(secret, &twice, r#"{"k":"{\"k\":\"[redacted]\"}"}"#);
        // Every character may be escaped, not only those that must be.
        check(
            secret,
            r#""hun\u0022ter2\\a\/b\u000Ac\u001b\u00e9\ud83d\udd25""#,
            r#""[redacted]""#,
        );
    }

    #[test]
    fn a_secret_is_hidden_after_escaping_for_the_terminal() {
        for secret in ["pass\u{1b}word\u{202e}", "pass\\n\u{1b}word"] {
            check(
                secret,
                &format!("a {} b", terminal::escape(secret)),
                "a [redacted] b",
            );
        }
    }

    #[test]
    fn a_secret_is_hidden_in_a_url() {
        let secret = "p&ss w+rd/é%41";
        for text in [
            "p%26ss%20w%2Brd%2F%C3%A9%2541",
            "p%26ss+w%2brd/%c3%a9%2541",
            // Encoded twice.
            "p%2526ss%2520w%252Brd%252F%25C3%25A9%252541",
        ] {
            check(secret, &format!("/x?k={text}&b=1"), "/x?k=[redacted]&b=1");
        }
    }

    #[test]
    fn a_secret_is_hidden_in_base64_at_any_offset() {
        let secret = "s3cret/va+lue?>";
        for id in ["", "a", "ab", "abc", "client@123.iam"] {
            for secret_in in [secret.to_owned(), form_encoded(secret)] {
                let credentials = format!("{id}:{secret_in}");
                for encoded in [
                    base64::engine::general_purpose::STANDARD.encode(&credentials),
                    URL_SAFE_NO_PAD.encode(&credentials),
                ] {
                    // The whole of it goes, not only the characters that stand for the secret.
                    check(
                        secret,
                        &format!("Authorization: Basic {encoded}, x"),
                        "Authorization: Basic [redacted], x",
                    );
                }
            }
        }
    }

    #[test]
    fn the_name_in_front_of_base64_stays() {
        for (text, shown) in [
            (
                "client_id=web&client_secret=aW52ZW50ZWQtc2VjcmV0LTE=&x=1",
                "client_id=web&client_secret=[redacted]&x=1",
            ),
            // Found by decoding it.
            ("k=eyJrIjoiaW52ZW50ZWQtc2VjcmV0LTEifQ==", "k=[redacted]"),
            ("aW52ZW50ZWQtc2VjcmV0LTE==rest", "[redacted]rest"),
        ] {
            check("invented-secret-1", text, shown);
        }
    }

    #[test]
    fn a_secret_in_a_document_in_base64_is_hidden() {
        let key = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBg\nkqhkiG9w0BAQEF\nAB==\n-----END PRIVATE KEY-----\n";
        for (secret, document) in [
            (key, json!({ "private_key": key }).to_string()),
            (key, key.replace('\n', "\r\n")),
            (key, "kqhkiG9w0BAQEF".into()),
            (
                "inv\"ented/secret\\1",
                json!({"k": "inv\"ented/secret\\1"}).to_string(),
            ),
            ("a\"b\\c", json!({"k": "a\"b\\c"}).to_string()),
            (
                "invented-secret-1",
                STANDARD_NO_PAD.encode("id:invented-secret-1"),
            ),
        ] {
            for encoded in [
                base64::engine::general_purpose::STANDARD.encode(&document),
                URL_SAFE_NO_PAD.encode(&document),
            ] {
                check(secret, &encoded, "[redacted]");
                check(
                    secret,
                    &json!({"a": 1, "k": encoded}).to_string(),
                    r#"{"a":1,"k":"[redacted]"}"#,
                );
                // What is in front may move the boundaries of the groups.
                for before in ["x", "xy", "xyz"] {
                    check(secret, &format!("<{before}/{encoded}>"), "<[redacted]>");
                }
            }
        }
    }

    #[test]
    fn a_short_secret_is_hidden_under_two_encodings() {
        for (secret, text) in [
            // Escaped in JSON, in a URL, and in base64, and then in base64.
            ("ab\"cd", "YWJcImNk"),
            ("ZZ8<", "Wlo4JTNj"),
            ("<c\\c", "WXp4alhHTQ=="),
        ] {
            check(secret, text, "[redacted]");
            // The words in front may look like base64 too.
            let text = format!("wrong secret {text}, x");
            let shown = knowing(&[secret, "longer-secret"]).text(&text).into_owned();
            assert_eq!(shown, "wrong secret [redacted], x");
        }
    }

    #[test]
    fn a_document_in_base64_that_was_wrapped_is_hidden() {
        let line = "0123456789abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let key = format!("{line}\n{}\n", line.to_lowercase());
        let encoded = STANDARD_NO_PAD.encode(json!({ "k": key }).to_string());
        let lines: Vec<_> = encoded.as_bytes().chunks(76).collect();
        let wrapped = String::from_utf8(lines.join(&b"\n"[..])).unwrap();
        check(&key, &format!("a: {wrapped}, b"), "a: [redacted], b");
    }

    #[test]
    fn a_secret_with_a_zero_byte_is_no_problem_in_base64() {
        // This reads `UUUUUUUUU` from each of its characters, but nowhere with a zero byte.
        check("UUUU\0UUUU", "VVVVVVVVVVVV", "VVVVVVVVVVVV");
        check(
            "abcd\0efgh",
            &STANDARD_NO_PAD.encode("abcd\0efgh"),
            "[redacted]",
        );
    }

    #[test]
    fn ordinary_words_and_other_base64_are_left_alone() {
        for text in [
            "authentication/configuration unauthenticated",
            "eyJrIjoiYW5vdGhlciB2YWx1ZSJ9",
        ] {
            check("s3cret-value", text, text);
        }
    }

    #[test]
    fn white_space_around_a_secret_may_be_missing() {
        for secret in ["hunter2 ", " hunter2", "hunter2\n", "\t hunter2 \r\n"] {
            check(secret, "bad password=hunter2!", "bad password=[redacted]!");
            let basic = STANDARD_NO_PAD.encode("id:hunter2");
            check(secret, &format!("Basic {basic}, x"), "Basic [redacted], x");
        }
        check(" abcd ", "xabcdx", "x[redacted]x");
    }

    #[test]
    fn a_secret_that_was_wrapped_is_hidden() {
        check(
            "0123456789abcdef",
            "a 01234567\n89abcdef b",
            "a [redacted] b",
        );
        check(
            "0123456789abcdef",
            r"a 01234567\r\n  89abcdef b",
            "a [redacted] b",
        );
        check(
            "correct horse battery",
            "correct\nhorse battery",
            "[redacted]",
        );
    }

    #[test]
    fn each_line_of_a_secret_is_a_secret() {
        let key = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBg\nkqhkiG9w0BAQEF\nAB==\n-----END PRIVATE KEY-----";
        check(key, key, "[redacted]");
        check(key, &key.replace('\n', "\r\n"), "[redacted]");
        check(key, "bad line kqhkiG9w0BAQEF", "bad line [redacted]");
        check(
            key,
            "expected -----BEGIN PRIVATE KEY-----",
            "expected -----BEGIN PRIVATE KEY-----",
        );
    }

    #[test]
    fn overlapping_secrets_leave_nothing_behind() {
        for order in [["abcdef-x", "def-xyz1"], ["def-xyz1", "abcdef-x"]] {
            assert_eq!(knowing(&order).text("<abcdef-xyz1>"), "<[redacted]>");
        }
        // One inside the other, in either order.
        for order in [["token", "token-long"], ["token-long", "token"]] {
            assert_eq!(
                knowing(&order).text("token-long token"),
                "[redacted] [redacted]"
            );
        }
        // A secret that overlaps itself.
        check("abab", "xabababx", "x[redacted]x");
    }

    #[test]
    fn a_very_short_secret_is_refused_and_a_short_one_is_hidden_everywhere() {
        for secret in ["", "a", "abc", " a b c ", "éàü"] {
            assert_eq!(Redactor::new().learn(secret), Err(TooShort));
        }
        check("abcd", "abcd xabcdx", "[redacted] x[redacted]x");
        // White space counts in a short secret, or ordinary words would be hit.
        check("them", "the man", "the man");
    }

    #[test]
    fn json_values_keep_their_structure() {
        let redactor = knowing(&["12345678", "a\",\"b", "s3cret"]);
        assert_eq!(
            redactor.value(&json!({
                "number": 12345678,
                "longer": 9123456789_u64,
                "other": 1234,
                "list": ["a", "b", "x a\",\"b", null, true],
                "key s3cret": {"s3cret": 1},
            })),
            json!({
                "number": "[redacted]",
                "longer": "[redacted]",
                "other": 1234,
                "list": ["a", "b", "x [redacted]", null, true],
                "key [redacted]": {"[redacted]": 1},
            })
        );
    }

    #[test]
    fn a_number_that_json_rounds_is_hidden() {
        for (secret, number) in [
            ("12345678901234567890123", "12345678901234567890123"),
            ("18446744073709551616", "18446744073709551616"),
            ("-12345678901234567890123", "-12345678901234567890123"),
            ("1234567890123456789", "1234567890123456789.0"),
            ("1234567890123456789", "1.234567890123456789e18"),
            ("12345678.90", "12345678.90"),
        ] {
            let answer: Value = serde_json::from_str(number).unwrap();
            let shown = knowing(&[secret]).value(&answer);
            assert_eq!(shown, json!("[redacted]"), "{secret} in {number}");
        }
        // serde_json may be off by the last digit.
        for step in 0..1000_u64 {
            let secret = (1_234_567_890_123_456_789 + step * 7_654_321_987_654_321).to_string();
            let answer: Value = serde_json::from_str(&format!("{secret}.0")).unwrap();
            let shown = knowing(&[&secret]).value(&answer);
            assert_eq!(shown, json!("[redacted]"), "{secret}");
        }
    }

    #[test]
    fn a_number_that_becomes_very_short_is_not_looked_for() {
        assert_eq!(
            knowing(&["0.00"]).value(&json!([0.0, 10.0])),
            json!([0.0, 10.0])
        );
    }

    /// What this thread has used of a processor. A clock on the wall also counts the time in which other programs had
    /// it, so on a busy machine a limit fails for code that is fast enough.
    pub(super) fn cpu_time() -> std::time::Duration {
        let used = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
        used.try_into().unwrap()
    }

    /// Each took many seconds when the time grew with the square of the size.
    #[test]
    fn an_answer_that_repeats_a_secret_is_handled_in_time() {
        let redactor = knowing(&["s3cret-value"]);
        let start = cpu_time();

        let encoded = STANDARD_NO_PAD.encode("s3cret-value".repeat(60_000));
        assert_eq!(redactor.text(&encoded), "[redacted]");
        let keys: Map<_, _> = (0..20_000)
            .map(|index| {
                let key = STANDARD_NO_PAD.encode(format!("{index}:s3cret-value"));
                (key, index.into())
            })
            .collect();
        let shown = redactor.value(&keys.into());
        assert_eq!(shown.as_object().unwrap().len(), 20_000);
        assert!(shown["[redacted] 20000"].is_number());

        let taken = cpu_time() - start;
        assert!(taken.as_secs() < 10, "{taken:?}");
    }

    /// As a long list of addresses has, each with a signed query of its own.
    #[test]
    fn many_secrets_are_looked_for_in_time() {
        let start = cpu_time();
        let secret = |index: u64| {
            let mixed = (index + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            format!("{mixed:016x}{:016x}", mixed.rotate_left(23))
        };
        let mut redactor = Redactor::new();
        for index in 0..8_000 {
            redactor.learn(&secret(index)).unwrap();
        }
        let texts: Value = (0..8_000)
            .map(|index| format!("signed with {}", secret(index)))
            .collect();
        let shown = redactor.value(&texts);
        let hidden = shown.as_array().unwrap().iter();
        assert_eq!(
            hidden
                .filter(|text| *text == "signed with [redacted]")
                .count(),
            8_000
        );

        let taken = cpu_time() - start;
        assert!(taken.as_secs() < 10, "{taken:?}");
    }

    /// No form of a secret is too short to be looked for.
    #[test]
    fn the_shortest_secrets_have_forms_that_are_long_enough() {
        for secret in ["abcd", "1.25", " a b c d ", "\u{e9}abc", "%%%%", "12e9"] {
            for (form, _) in forms(secret).into_iter().chain(forms(secret.trim())) {
                assert!(form.len() >= SHORTEST, "{secret}");
            }
        }
    }

    /// Whole base64 is hidden, also if a part of it is a secret by itself.
    #[test]
    fn a_secret_that_looks_like_base64_does_not_keep_the_rest_of_it() {
        let encoded = STANDARD_NO_PAD.encode("ann:first-secret!");
        let piece = &encoded[4..16];
        assert_eq!(knowing(&["first-secret", piece]).text(&encoded), HIDDEN);
        assert_eq!(knowing(&[piece, "first-secret"]).text(&encoded), HIDDEN);
    }

    /// The most memory that `view` and the views made from it take at one time.
    fn memory(view: &View, layers: usize) -> usize {
        let own = view.bytes.capacity() + view.places.capacity() * size_of::<Place>();
        let largest = (layers > 0)
            .then(|| {
                view.decoded(base64_length(LONG))
                    .map(|view| memory(&view, layers - 1))
                    .max()
            })
            .flatten();
        own + largest.unwrap_or(0)
    }

    #[test]
    fn a_large_text_takes_a_bounded_amount_of_memory() {
        let mut seed = 1_u32;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed.to_be_bytes()[0]
        })
        .take(150_000)
        .collect();
        let once = STANDARD_NO_PAD.encode(&noise);
        for text in [
            STANDARD_NO_PAD.encode(&once),
            r#"\"key\": \"%41\" "#.repeat(10_000),
            once,
        ] {
            assert!(memory(&View::of(&text).unwrap(), LAYERS) <= 30 * text.len());
            assert_eq!(knowing(&["s3cret-value"]).text(&text), text);
        }
    }

    #[test]
    fn the_secrets_of_an_address_are_found_and_its_host_and_path_are_not() {
        for (address, secrets) in [
            ("https://mcp.example:8080/path", &[][..]),
            ("mcp.example", &[]),
            ("", &[]),
            ("https://user@a.example", &["user"]),
            (
                "https://user:pass@a.example/b",
                &["user:pass", "user", "pass"],
            ),
            ("user:pass@a.example", &["user:pass", "user", "pass"]),
            (
                "https://u:a/b?c@d@a.example",
                &[
                    "u:a/b?c@d",
                    "u",
                    "a/b?c@d",
                    "c@d@a.example",
                    "u:a/b?c",
                    "a/b?c",
                ],
            ),
            ("https://%61b@a.example", &["%61b", "ab"]),
            ("s3://pier/r&d/a", &[]),
            // The scheme is no user name.
            (" https://u:p@a.example", &[" https://u:p", "u:p", "u", "p"]),
            ("https://a.example/b?c=d&e#f=g=", &["d", "e", "g="]),
            ("https://a.example?c=d%2Be", &["d%2Be", "d+e"]),
            // A key in base64 without a name.
            ("https://a.example?a2V5=", &["a2V5="]),
            // This `://` ends no scheme.
            (
                "u:pass@a.example?b=c://d",
                &["u:pass", "u", "pass", "c://d"],
            ),
            // As it is, and with its parts found after decoding.
            (
                "https://a.example?b=c%26d%3De",
                &["c%26d%3De", "c&d=e", "c", "e"],
            ),
            (
                "https%3A%2F%2Fu%3Apass%40a.example",
                &["u:pass", "u", "pass"],
            ),
        ] {
            let found = secrets_of_address(address);
            let mut found: Vec<&str> = found.iter().map(|secret| secret.text.as_str()).collect();
            found.dedup();
            assert_eq!(found, secrets, "{address}");
        }
    }

    #[test]
    fn an_address_keeps_what_is_no_secret() {
        for (address, shown) in [
            ("s3://pier/7/hull.onnx", "s3://pier/7/hull.onnx"),
            ("s3://pier/r&d=7/hull.onnx", "s3://pier/r&d=7/hull.onnx"),
            (
                "https://a.example:8080/b%20c",
                "https://a.example:8080/b%20c",
            ),
            ("", ""),
            ("https://u:p@a.example/b", "https://[redacted]@a.example/b"),
            ("https://@a.example/b", "https://@a.example/b"),
            (
                "https://a.example/b?sig=x&until=5#y",
                "https://a.example/b?sig=[redacted]&until=[redacted]#[redacted]",
            ),
            (
                "https://a.example/b?x&y=&a2V5=",
                "https://a.example/b?[redacted]&[redacted]&[redacted]",
            ),
            (
                "https%3A%2F%2Fu%3Ap%40a.example%2Fb%3Fsig%3Dx",
                "https%3A%2F%2F[redacted]%40a.example%2Fb%3Fsig%3D[redacted]",
            ),
            // Hidden again, it stays the same.
            (
                "https://[redacted]@a.example/b?sig=[redacted]",
                "https://[redacted]@a.example/b?sig=[redacted]",
            ),
        ] {
            assert_eq!(super::address(address), shown, "{address}");
        }
    }

    #[test]
    fn a_key_is_found_in_a_text_and_in_the_path_of_an_address() {
        for text in ["internal-codename-2026", "^(albatross-harbour-1|x)$"] {
            assert!(has_key(text), "{text}");
        }
        for text in [
            "albatrossalbatrossalbatross",
            "1234567890123456789",
            "^[A-Z]{2}-[0-9]{4,12}$",
        ] {
            assert!(!has_key(text), "{text}");
        }
        for path in ["services/AbCdEfGhIjKlMnOpQrSt", "a1b2c3d4e5f6#x"] {
            let address = format!("https://hooks.example/{path}");
            assert!(has_key_in_path(&address), "{address}");
        }
        for address in [
            "https://hooks-2026.example",
            "https://hooks.example/v2/check?sig=a1b2c3d4e5f6",
        ] {
            assert!(!has_key_in_path(address), "{address}");
        }
    }

    #[test]
    fn a_key_in_a_text_is_marked_and_the_rest_stays() {
        let text = "Send tide8key9for0boats, or tide8key9for0boats again (see chapter-2).";
        let left = "Send [redacted], or [redacted] again (see chapter-2).";
        assert_eq!(without_keys(text), left);
        assert_eq!(without_keys("tide8key9for0boats"), "[redacted]");
        assert_eq!(without_keys("no key in here"), "no key in here");
    }

    #[test]
    fn a_name_is_told_from_an_address() {
        for name in [
            "",
            "cutter",
            "cutter@2",
            "harbour/cutter@1.2",
            "harbour/cutter@refs/pr/7",
            "cutter:7b",
            "cutter 100%",
            "cutter%402",
        ] {
            assert!(is_name(name), "{name}");
        }
        for address in [
            "https://a.example/b",
            "https://u@a.example/b",
            "hf://harbour/cutter@main",
            "//u@a.example",
            "u:p@a.example",
            "u:p@a",
            "u@a.example/b",
            "u@a.example:8080/b",
            "a.example/b?sig=x",
            "b#x",
            "https%3A%2F%2Fu%40a.example",
            "u%253Ap%2540a",
            &escaped("u@a", ADDRESS_LAYERS + 1),
        ] {
            assert!(!is_name(address), "{address}");
        }
    }

    /// `text` with every byte that is not a letter or a digit as `%XX`, `times` times.
    fn escaped(text: &str, times: usize) -> String {
        (0..times).fold(text.to_owned(), |text, _| {
            text.bytes()
                .map(|byte| match byte {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(byte).to_string(),
                    _ => format!("%{byte:02x}"),
                })
                .collect()
        })
    }

    #[test]
    fn no_part_of_an_address_that_can_be_a_secret_is_shown() {
        // Each `Q` is a secret, also where it is the only character of it.
        for address in [
            "https://Q@a.example/b",
            "https://Q:Q@a.example/b",
            "https://:Q@a.example/b",
            "https://u:Q/Q?Q#Q@Q@a.example/b",
            "https://a.example/b?sig=Q&Q&e=Q=Q&Q=#Q",
            "https://a.example/b?u=https://Q:Q@c.example/?k=Q",
            "s3://Q:Q@pier/b?versionId=Q",
            "git+ssh://Q@a.example/b#Q",
            "x-7.y://Q:Q@a.example",
            "Q:Q@a.example:b/c",
            "//Q:Q@a.example/b",
            "https:/Q:Q@a.example/b",
            "https:Q:Q@a.example/b",
            "Q:Q@a.example/b?to=https://c.example",
            "[Q://Q@a.example",
        ] {
            for times in 0..=8 {
                for encoded in [
                    escaped(address, times),
                    // Only what separates the parts from each other.
                    address.replace('@', &escaped("@", times)),
                    address.replace('?', &escaped("?", times)),
                    address.replace(':', &escaped(":", times)),
                    address.replace('&', &escaped("&", times)),
                    address.replace('=', &escaped("=", times)),
                ] {
                    let shown = super::address(&encoded);
                    assert!(!shown.contains('Q'), "{encoded}: {shown}");
                    assert!(is_hidden_address(&shown, |_| false), "{encoded}: {shown}");
                }
            }
        }
    }

    #[test]
    fn a_mark_in_an_address_is_known_in_each_encoding() {
        let is_hidden = |address: &str| is_hidden_address(address, |part| part.contains("***"));
        for address in [
            "https://[redacted]@a.example",
            "https://ann:***@a.example",
            "https://a.example?sig=[redacted]",
            "https://%5Bredacted%5D@a.example",
            "https://a.example?sig=%5bredacted%5d",
            "https%3A%2F%2Fa.example%3Fsig%3D%255Bredacted%255D",
        ] {
            assert!(is_hidden(address), "{address}");
        }
        for address in ["https://ann:pw@a.example?sig=x", "s3://pier/***/a", ""] {
            assert!(!is_hidden(address), "{address}");
        }
    }

    #[test]
    fn keys_that_differ_only_in_a_secret_are_all_kept() {
        assert_eq!(
            knowing(&["first", "second"]).value(&json!({"first": 1, "second": 2})),
            json!({"[redacted]": 1, "[redacted] 2": 2})
        );
        // One that already has the number.
        assert_eq!(
            knowing(&["first", "second", "third"])
                .value(&json!({"[redacted] 2": 0, "first": 1, "second": 2, "third": 3})),
            json!({"[redacted] 2": 0, "[redacted]": 1, "[redacted] 3": 2, "[redacted] 4": 3})
        );
    }

    #[test]
    fn broken_escapes_are_left_alone() {
        for text in [
            r"\",
            r"\u",
            r"\u12",
            r"\u{",
            r"\u{}",
            r"\ud83d",
            r"\ud83d\u0041",
            "%",
            "%2",
            "%zz",
            "+",
        ] {
            check("s3cret", text, text);
            check(
                "s3cret",
                &format!("{text}s3cret"),
                &format!("{text}[redacted]"),
            );
        }
    }
}
