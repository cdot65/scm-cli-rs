//! Fails if shipped code uses debug formatting, which shows every field of an API model, secrets
//! included (DESIGN section 7).
//!
//! It reads the source as tokens, so comments do not count, and neither do layout and line breaks.
//! Any string literal with a placeholder such as `{:?}` is a finding, whichever macro it is for.
//! Items that only tests have are left out, if they are in the same file: the file of a
//! `#[cfg(test)] mod tests;` is checked like any other, so keep test modules inline.
//!
//! It knows no types and expands no macros. So it does not see a call such as `model.fmt(f)` where
//! `Debug` is imported, a format string put together by `concat!`, or a macro from another crate that
//! uses debug formatting itself. A review has to find those.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

/// The crates that are no part of a release. A new crate is checked unless it is added here.
const NOT_SHIPPED: [&str; 5] = [
    "scm-cli-licences",
    "scm-cli-probe",
    "scm-cli-reference",
    "scm-cli-sdk-tests",
    "scm-cli-test-harness",
];

/// What a hand-written `Debug` or `Display` calls to show its fields with their own `Debug`.
const BUILDERS: [&str; 5] = [
    "debug_struct",
    "debug_tuple",
    "debug_list",
    "debug_set",
    "debug_map",
];

/// The words that start an item, after its attributes and visibility. None can be the name of a field
/// or the start of a match arm.
const ITEMS: [&str; 12] = [
    "async", "const", "enum", "extern", "fn", "impl", "mod", "static", "struct", "trait", "type",
    "use",
];

const CRATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

#[test]
fn shipped_code_never_uses_debug_formatting() {
    let mut files = Vec::new();
    for entry in fs::read_dir(CRATES).unwrap() {
        let path = entry.unwrap().path();
        if !NOT_SHIPPED.iter().any(|name| path.ends_with(name)) {
            add_sources(&path.join("src"), &mut files).unwrap();
        }
    }
    assert!(
        files
            .iter()
            .any(|path| path.ends_with("scm-cli/src/lib.rs"))
    );

    let mut found = Vec::new();
    for path in files {
        let source = fs::read_to_string(&path).unwrap();
        for (line, what) in check(&source).unwrap() {
            found.push(format!("{}:{line}: {what}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "debug formatting can show a secret; write the fields that are safe instead:\n{}",
        found.join("\n")
    );
}

fn add_sources(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            add_sources(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// The line of each use of debug formatting, and what it is.
fn check(source: &str) -> Result<Vec<(usize, String)>, Box<dyn Error>> {
    let mut found = Vec::new();
    walk(source.parse()?, &mut found);
    Ok(found)
}

fn walk(tokens: TokenStream, found: &mut Vec<(usize, String)>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        let rest = &tokens[at + 1..];
        let line = token.span().start().line;
        at += 1;
        match token {
            TokenTree::Punct(hash) if hash.as_char() == '#' => {
                // `#[...]` or `#![...]`.
                let inner = usize::from(is_punct(rest.first(), '!'));
                if let Some(TokenTree::Group(attribute)) = rest.get(inner) {
                    let item = &rest[inner + 1..];
                    // On anything else, such as a field or a match arm, it is not clear where the
                    // test code ends.
                    if is_test_only(attribute) && is_item(item) {
                        at += inner + 1 + item_length(item);
                    } else if is_doc(attribute) {
                        at += inner + 1;
                    }
                }
            }
            TokenTree::Group(group) => walk(group.stream(), found),
            TokenTree::Literal(literal) => {
                if let Some(placeholder) = debug_placeholder(&literal.to_string()) {
                    found.push((line, placeholder));
                }
            }
            TokenTree::Ident(name) if name == "dbg" && is_punct(rest.first(), '!') => {
                found.push((line, "dbg!".into()));
            }
            TokenTree::Ident(name) if BUILDERS.iter().any(|builder| name == builder) => {
                found.push((line, name.to_string()));
            }
            // `Debug::fmt` or `<T as Debug>::fmt`, called or as a function to call.
            TokenTree::Ident(name) if name == "Debug" => {
                let path = &rest[usize::from(is_punct(rest.first(), '>'))..];
                if is_punct(path.first(), ':')
                    && matches!(path.get(2), Some(TokenTree::Ident(name)) if name == "fmt")
                {
                    found.push((line, "Debug::fmt".into()));
                }
            }
            _ => {}
        }
    }
}

fn is_punct(token: Option<&TokenTree>, c: char) -> bool {
    matches!(token, Some(TokenTree::Punct(punct)) if punct.as_char() == c)
}

/// `#[test]`, `#[cfg(test)]` or `#[cfg(all(test, ...))]`. Code under `cfg(any(test, ...))` may ship.
fn is_test_only(attribute: &Group) -> bool {
    let text: String = attribute.stream().to_string();
    let text = text.split_whitespace().collect::<String>();
    text == "test" || text == "cfg(test)" || text.starts_with("cfg(all(test,")
}

/// Whether an item follows, after more attributes and its visibility.
fn is_item(mut tokens: &[TokenTree]) -> bool {
    loop {
        tokens = match tokens {
            [TokenTree::Punct(hash), TokenTree::Group(_), rest @ ..] if hash.as_char() == '#' => {
                rest
            }
            [TokenTree::Ident(word), TokenTree::Group(_), rest @ ..] if word == "pub" => rest,
            [TokenTree::Ident(word), rest @ ..] if word == "pub" => rest,
            [TokenTree::Ident(word), ..] => return ITEMS.iter().any(|item| word == item),
            _ => return false,
        }
    }
}

fn is_doc(attribute: &Group) -> bool {
    matches!(attribute.stream().into_iter().next(), Some(TokenTree::Ident(name)) if name == "doc")
}

/// The number of tokens up to the end of an item: its body or its semicolon.
fn item_length(tokens: &[TokenTree]) -> usize {
    let end = tokens.iter().position(|token| match token {
        TokenTree::Group(group) => group.delimiter() == Delimiter::Brace,
        token => is_punct(Some(token), ';'),
    });
    end.map_or(tokens.len(), |end| end + 1)
}

/// The first placeholder in a format string that asks for debug formatting: `{:?}`, `{name:#?}`,
/// `{0:>8.3?}`, `{:x?}`. `{{` is a brace, not a placeholder, and neither is `{id?}`.
fn debug_placeholder(literal: &str) -> Option<String> {
    let mut rest = literal;
    while let Some(open) = rest.find('{') {
        let inside = &rest[open + 1..];
        if let Some(after) = inside.strip_prefix('{') {
            rest = after;
            continue;
        }
        let close = inside.find('}')?;
        if inside[..close].contains(':') && inside[..close].trim_end().ends_with('?') {
            return Some(format!("{{{}}}", &inside[..close]));
        }
        rest = &inside[close + 1..];
    }
    None
}

#[test]
fn violations_are_found() {
    for violation in [
        r#"println!("{:?}", model)"#,
        r#"format!("{:#?}", model)"#,
        r#"format!("{model:?}")"#,
        r#"format!("{model:#?}")"#,
        r#"format!("a {} {0:?}", model)"#,
        r#"write!(f, "{:>width$.3?}", model)"#,
        r#"format_args!("{:x?}{:02X?}", a, b)"#,
        r#"format!("{:? }", model)"#,
        r#"format!("{{{:?}}}", model)"#,
        r##"format!(r#""{model:?}""#)"##,
        "format!(\n    \"first line \\\n     {:?}\",\n    model,\n)",
        r#"macro_rules! show { ($m:expr) => { format!("{:?}", $m) } }"#,
        r#"#[error("bad: {0:?}")] struct E;"#,
        r#"panic!("{model:?}")"#,
        "dbg!(model)",
        "std::dbg ! (model)",
        "fmt::Debug::fmt(&model, f)",
        "items.iter().map(Debug::fmt)",
        "<Model as Debug>::fmt(&m, f)",
        "<Model as fmt::Debug>::fmt(&m, f)",
        r#"f.debug_struct("A").field("s", &self.secret).finish()"#,
        r#"f.debug_tuple("A").field(&self.0).finish()"#,
        "f.debug_list().entries(models).finish()",
        "f.debug_set().entries(models).finish()",
        "std::fmt::from_fn(|f| f.debug_map().entries(m).finish()).to_string()",
        // After test code, and next to it.
        r#"#[cfg(test)] mod tests { fn a() {} } fn b() { format!("{:?}", model); }"#,
        r#"#[cfg(test)] use a::b; fn b() { format!("{:?}", model); }"#,
        // Test code that is no item, with shipped code after it.
        r#"match x { #[cfg(test)] A => 1, B => show(format!("{:?}", model)), }"#,
        r#"Foo { #[cfg(test)] a: 1, b: format!("{:?}", m) }"#,
        r#"struct A { #[cfg(test)] pub a: u8, b: X<{ show!("{:?}") }> }"#,
        r#"#[cfg(any(test, unix))] fn b() { format!("{:?}", model); }"#,
        r#"#[cfg(not(test))] fn b() { format!("{:?}", model); }"#,
    ] {
        assert_eq!(check(violation).unwrap().len(), 1, "{violation}");
    }
    let found = check("fn a() {\n    x();\n    format!(\"{m:?}\");\n}").unwrap();
    assert_eq!(found, [(3, "{m:?}".to_owned())]);
}

#[test]
fn other_code_is_left_alone() {
    for source in [
        r#"format!("{} {name} {0:>8}?", a)"#,
        r#"format!("{{:?}}")"#,
        "// format!(\"{:?}\", model)\nfn a() {}",
        "/// Never `{:?}` or dbg!.\nfn a() {}",
        "//! Never `{:?}`.\n",
        "#[derive(Debug)] struct A;",
        "impl fmt::Debug for A { fn fmt(&self, f: &mut F) -> R { f.write_str(\"A\") } }",
        r#"#[cfg(test)] mod tests { fn a() { format!("{:?}", model); } }"#,
        r#"#[cfg(test)] #[allow(x)] fn a() { dbg!(model); }"#,
        r#"#[cfg(test)] pub(crate) fn a() { dbg!(model); }"#,
        r#"#[cfg(all(test, unix))] mod t { fn a() { format!("{:?}", m); } }"#,
        r#"#[test] fn a() { format!("{:?}", m); }"#,
        r#"get("/things/{id?}", "what {is it?}")"#,
        "fn a() -> Option<u8> { Some(b()?) }",
    ] {
        assert_eq!(check(source).unwrap(), [], "{source}");
    }
}
