//! When two URLs of an application are the same. The service brings a new URL into a form of its own, by the rules that the
//! vendor documents at `UrlInput`. What is here is only for comparisons, and nothing sends it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::written::align_ids;
use crate::error::Error;

fn text(entry: &Value) -> Option<&str> {
    entry.as_str().or_else(|| entry["url"].as_str())
}

fn texts(item: &Value) -> BTreeSet<&str> {
    let list = item["urls"].as_array().into_iter().flatten();
    list.filter_map(text).collect()
}

/// Writes a URL that is there already as the service shows it, which is without its `strict_mode`.
pub(super) fn known_urls(before: &Value, after: &mut Value, is_custom: bool) {
    let known = texts(before);
    // Nothing for a form that several have: it does not say which one is meant.
    let mut saved: BTreeMap<String, Option<&str>> = BTreeMap::new();
    for url in known.iter().filter(|url| !(is_custom && has_no_path(url))) {
        let same = saved.entry(as_saved(url, is_custom));
        same.and_modify(|one| *one = None).or_insert(Some(url));
    }
    let urls = after.get_mut("urls").and_then(Value::as_array_mut);
    for entry in urls.into_iter().flatten() {
        let same = text(entry).and_then(|url| match known.get(url) {
            Some(same) => Some(*same),
            // The service does not change a strict one.
            None if entry["strict_mode"] == true => None,
            None => saved.get(&as_saved(url, is_custom)).copied().flatten(),
        });
        if let Some(same) = same {
            *entry = same.into();
        }
    }
}

/// Puts the URLs of `asked` into `now`, if nothing differs but the form of new ones. The service keeps what it had
/// `before` as it was.
pub(super) fn align_new(before: &Value, asked: &Value, now: &mut Value, is_custom: bool) {
    let (had, wanted, has) = (texts(before), texts(asked), texts(now));
    let forms = |urls: &BTreeSet<&str>| -> BTreeSet<String> {
        urls.iter().map(|url| roughly(url, is_custom)).collect()
    };
    let missing: BTreeSet<&str> = wanted.difference(&has).copied().collect();
    let other: BTreeSet<&str> = has.difference(&wanted).copied().collect();
    let is_same = missing.is_disjoint(&had)
        && other.is_disjoint(&had)
        && forms(&missing).is_subset(&forms(&has))
        && forms(&other).is_subset(&forms(&missing));
    if is_same && !missing.is_empty() {
        now["urls"] = asked["urls"].clone();
    } else {
        align_ids(asked, now, "urls");
    }
}

/// Fails if the service may save a URL to add as one to remove: the application could then lose both.
pub(super) fn refuse_same(add: &[Value], remove: &[Value], is_custom: bool) -> Result<(), Error> {
    let form = |entry: &Value| text(entry).map(|url| roughly(url, is_custom));
    let gone: BTreeSet<String> = remove.iter().filter_map(form).collect();
    let mut new = add.iter().filter(|entry| entry["strict_mode"] != true);
    if !new.any(|entry| form(entry).is_some_and(|form| gone.contains(&form))) {
        return Ok(());
    }
    Err(Error::Operational(
        "nothing was changed: one of the `urls` to add and one to remove can be the same to the service, which brings a \
         URL into a form of its own; write it as `get` shows it, or add the one first and remove the other afterwards"
            .into(),
    ))
}

/// The form in which the service saves a URL.
pub(super) fn as_saved(url: &str, is_custom: bool) -> String {
    let (scheme, host, path, fragment) = parts(url);
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = host.trim_end_matches(':').to_lowercase();
    let scheme = scheme.to_lowercase();
    let path = encoded_path(path);
    if is_custom {
        let scheme = if scheme.is_empty() { "*" } else { &scheme };
        // Of a longer host, such as `www.cargo.co.example`, nobody can tell whether this is the whole subdomain.
        let short = host.strip_prefix("www.");
        let short = short.filter(|rest| rest.split('.').count() == 2);
        let host = short.unwrap_or(&host);
        let path = if path.len() < 2 { "/*" } else { &path };
        let mark = if fragment.is_empty() { "" } else { "#" };
        return format!(
            "{scheme}://{host}{path}{mark}{}",
            encoded_fragment(fragment)
        );
    }
    let is_open = ["", "*"].contains(&&*scheme);
    let scheme = if is_open { "https" } else { &scheme };
    let path = if path.is_empty() { "/" } else { &path };
    format!("{scheme}://{host}{}*", path.trim_end_matches('*'))
}

/// The same without any `www.`, for where the service may have removed it.
fn roughly(url: &str, is_custom: bool) -> String {
    let saved = as_saved(url, is_custom);
    match saved.split_once("://www.") {
        Some((scheme, rest)) if is_custom && !scheme.contains('/') => format!("{scheme}://{rest}"),
        _ => saved,
    }
}

/// Only a strict URL is saved like this, and then it is not the same as one with `/*`.
fn has_no_path(url: &str) -> bool {
    parts(url).2.len() < 2
}

/// The scheme, the host, the path and the fragment.
fn parts(url: &str) -> (&str, &str, &str, &str) {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let rest = rest.split('?').next().unwrap_or_default();
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    (scheme, host, path, fragment)
}

fn encode(letter: char, to: &mut String) {
    for byte in letter.encode_utf8(&mut [0; 4]).bytes() {
        to.push_str(&format!("%{byte:02X}"));
    }
}

/// `*`, what is encoded already and a `\` that escapes a part of a pattern stay.
fn encoded_path(path: &str) -> String {
    let mut encoded = String::new();
    let mut letters = path.chars();
    while let Some(letter) = letters.next() {
        let rest = letters.as_str();
        let is_kept = match letter {
            '\\' => rest.starts_with(['+', '(', ')', ':', '{', '}', '*']),
            _ => letter.is_ascii_alphanumeric() || "/-._~!$&'()*+,;=:@%".contains(letter),
        };
        if !is_kept {
            encode(letter, &mut encoded);
            continue;
        }
        encoded.push(letter);
        if letter == '\\' {
            encoded.extend(letters.next());
        }
    }
    encoded
}

/// The service escapes what the browser would read as a part of a pattern, unless it is escaped already.
fn encoded_fragment(fragment: &str) -> String {
    const OF_PATTERNS: [char; 8] = ['?', '+', '(', ')', ':', '{', '}', '\\'];
    let mut encoded = String::new();
    let mut letters = fragment.chars();
    while let Some(letter) = letters.next() {
        let is_escaped = letter == '\\' && letters.as_str().starts_with(OF_PATTERNS);
        if is_escaped {
            encoded.push(letter);
            encoded.extend(letters.next());
        } else if OF_PATTERNS.contains(&letter) {
            encoded.extend(['\\', letter]);
        } else if letter.is_ascii_control() || !letter.is_ascii() || " \"<>`".contains(letter) {
            encode(letter, &mut encoded);
        } else {
            encoded.push(letter);
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_gets_the_form_that_the_vendor_documents() {
        for (url, saved) in [
            ("cargo.example", "*://cargo.example/*"),
            (" *://Cargo.Example/ ", "*://cargo.example/*"),
            ("www.cargo.example/*#", "*://cargo.example/*"),
            ("*://anna@cargo.example:/*?a=1", "*://cargo.example/*"),
            ("https://cargo.example/Dock", "https://cargo.example/Dock"),
            ("www.shop.cargo.example", "*://www.shop.cargo.example/*"),
            ("a.example/a b/é", "*://a.example/a%20b/%C3%A9"),
            (r"a.example/a%20b\c\+d*", r"*://a.example/a%20b%5Cc\+d*"),
            ("a.example/*#/page?x=1", r"*://a.example/*#/page\?x=1"),
            (r"a.example/*#/a b\?é|", r"*://a.example/*#/a%20b\?%C3%A9|"),
        ] {
            assert_eq!(as_saved(url, true), saved, "{url}");
            assert_eq!(as_saved(saved, true), saved);
        }
        for (url, saved) in [
            ("www.cargo.example", "https://www.cargo.example/*"),
            ("*://cargo.example/*#a", "https://cargo.example/*"),
            ("ws://cargo.example/a b", "ws://cargo.example/a%20b*"),
        ] {
            assert_eq!(as_saved(url, false), saved, "{url}");
            assert_eq!(as_saved(saved, false), saved);
        }
    }
}
