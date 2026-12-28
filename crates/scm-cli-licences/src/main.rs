//! Development tool, never shipped: writes `THIRD-PARTY-LICENSES.txt`, the licence texts of what a release of `scm`
//! has in it.
//!
//! `cargo run --package scm-cli-licences` writes the file. With `--check` it changes nothing, and fails if the file is
//! out of date. Both fail if a linked crate has no licence text, or if `NOTICE` lacks the notice of one.
//!
//! Cargo says what is linked, and downloads the sources of what is missing. So this is a command and no test: a test
//! never contacts another host.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const TEXTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/texts");
const OUTPUT: &str = "THIRD-PARTY-LICENSES.txt";

/// What a release is built for (docs/RELEASING.md).
const TARGETS: [&str; 3] = [
    "aarch64-apple-darwin",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-linux-musl",
];

/// The parts of a release that are not in `Cargo.lock`: folder in `texts`, name, version and licence. The README there
/// names the sources.
const KEPT: [(&str, &str, &str, &str); 17] = [
    ("musl-1.2.5", "musl (only for Linux)", "1.2.5", "MIT"),
    (
        "rust-1.99.0/rust",
        "Rust standard library",
        "1.99.0",
        "(MIT OR Apache-2.0) AND Unicode-3.0",
    ),
    (
        "rust-1.99.0/backtrace",
        "Rust standard library: backtrace",
        "1.99.0",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/compiler-builtins",
        "Rust standard library: compiler-builtins",
        "1.99.0",
        "MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)",
    ),
    (
        "rust-1.99.0/libunwind",
        "Rust standard library: LLVM libunwind (only for Linux)",
        "1.99.0",
        "Apache-2.0 WITH LLVM-exception",
    ),
    (
        "rust-1.99.0/portable-simd",
        "Rust standard library: portable-simd",
        "1.99.0",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/stdarch",
        "Rust standard library: stdarch",
        "1.99.0",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/addr2line-0.27.1",
        "Rust standard library: addr2line",
        "0.27.1",
        "Apache-2.0 OR MIT",
    ),
    (
        "rust-1.99.0/adler2-2.0.1",
        "Rust standard library: adler2",
        "2.0.1",
        "0BSD OR MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/cfg-if-1.0.4",
        "Rust standard library: cfg-if",
        "1.0.4",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/gimli-0.34.0",
        "Rust standard library: gimli",
        "0.34.0",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/hashbrown-0.17.1",
        "Rust standard library: hashbrown",
        "0.17.1",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/libc-0.2.189",
        "Rust standard library: libc",
        "0.2.189",
        "MIT OR Apache-2.0",
    ),
    (
        "rust-1.99.0/memchr-2.8.3",
        "Rust standard library: memchr",
        "2.8.3",
        "Unlicense OR MIT",
    ),
    (
        "rust-1.99.0/miniz_oxide-0.9.1",
        "Rust standard library: miniz_oxide",
        "0.9.1",
        "MIT OR Zlib OR Apache-2.0",
    ),
    (
        "rust-1.99.0/object-0.39.1",
        "Rust standard library: object",
        "0.39.1",
        "Apache-2.0 OR MIT",
    ),
    (
        "rust-1.99.0/rustc-demangle-0.1.28",
        "Rust standard library: rustc-demangle",
        "0.1.28",
        "MIT/Apache-2.0",
    ),
];

/// Something that is linked into `scm`.
#[derive(Clone, Default)]
struct Part {
    name: String,
    version: String,
    licence: String,
    /// The path in its package to the text.
    files: BTreeMap<String, String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut check = false;
    for argument in std::env::args_os().skip(1) {
        if argument != "--check" {
            return Err("the only argument is --check".into());
        }
        check = true;
    }
    let mut parts = linked_crates()?;
    let notice = fs::read_to_string(Path::new(ROOT).join("NOTICE"))?;
    check_notices(&parts, &notice)?;
    parts.extend(kept_parts()?);
    let wanted = document(&parts)?;
    let path = Path::new(ROOT).join(OUTPUT);
    if !check {
        fs::write(path, wanted)?;
        eprintln!("wrote {OUTPUT} for {} parts", parts.len());
    } else if fs::read_to_string(path).ok().as_ref() == Some(&wanted) {
        eprintln!("{OUTPUT} is up to date, with {} parts", parts.len());
    } else {
        return Err(format!(
            "{OUTPUT} is out of date; run `cargo run --package scm-cli-licences` and commit it"
        )
        .into());
    }
    Ok(())
}

/// Every crate of another source that Cargo links into `scm` for one of the targets. Procedural macros and what they
/// use run only in the compiler.
fn linked_crates() -> Result<Vec<Part>, Box<dyn Error>> {
    let mut linked = BTreeSet::new();
    for target in TARGETS {
        let tree = cargo(&[
            "tree",
            "--locked",
            "--package",
            "scm-cli",
            "--edges",
            "normal,no-proc-macro",
            "--target",
            target,
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])?;
        linked.extend(names_in_tree(&tree)?);
    }
    let metadata: Value =
        serde_json::from_str(&cargo(&["metadata", "--locked", "--format-version", "1"])?)?;
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata names no packages")?;
    let mut parts = Vec::new();
    for package in packages {
        let text = |field: &str| package[field].as_str().unwrap_or_default().to_owned();
        if !linked.remove(&(text("name"), text("version"))) || package["source"].is_null() {
            continue;
        }
        let manifest = text("manifest_path");
        let folder = Path::new(&manifest)
            .parent()
            .ok_or("a package has no folder")?;
        parts.push(Part {
            name: text("name"),
            version: text("version"),
            licence: text("license"),
            files: licence_files(folder)?,
        });
    }
    if let Some((name, version)) = linked.first() {
        return Err(format!("cargo metadata does not have {name} {version}").into());
    }
    Ok(parts)
}

fn kept_parts() -> Result<Vec<Part>, Box<dyn Error>> {
    let mut parts = Vec::new();
    for (folder, name, version, licence) in KEPT {
        parts.push(Part {
            name: name.to_owned(),
            version: version.to_owned(),
            licence: licence.to_owned(),
            files: licence_files(&Path::new(TEXTS).join(folder))?,
        });
    }
    Ok(parts)
}

fn cargo(arguments: &[&str]) -> Result<String, Box<dyn Error>> {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let output = Command::new(program)
        .args(arguments)
        .current_dir(ROOT)
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(format!("cargo {} failed", arguments.join(" ")).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// Name and version from the lines of `cargo tree`, such as `h2 v0.4.21 (*)`.
fn names_in_tree(tree: &str) -> Result<BTreeSet<(String, String)>, String> {
    let mut names = BTreeSet::new();
    for line in tree.lines() {
        let mut words = line.split_whitespace();
        let name = words.next();
        let version = words.next().and_then(|word| word.strip_prefix('v'));
        let (Some(name), Some(version)) = (name, version) else {
            return Err(format!("cargo tree has a line without a version: {line}"));
        };
        names.insert((name.to_owned(), version.to_owned()));
    }
    if names.is_empty() {
        return Err("cargo tree is empty".to_owned());
    }
    Ok(names)
}

/// The licence texts in a package, also those of a part of it, by their path with `/`.
fn licence_files(package: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![(package.to_owned(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| format!("a name in {} is not UTF-8", folder.display()))?;
            let path = format!("{prefix}{name}");
            if entry.file_type()?.is_dir() {
                folders.push((entry.path(), format!("{path}/")));
            } else if is_licence(&path) {
                let text = fs::read_to_string(entry.path())
                    .map_err(|error| format!("{}: {error}", entry.path().display()))?;
                files.insert(path, text);
            }
        }
    }
    Ok(files)
}

/// Whether the name of a file, or that of its folder, says that it has a licence, a copyright or a notice.
fn is_licence(path: &str) -> bool {
    let path = path.to_lowercase();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let folder = folder.rsplit('/').next().unwrap_or_default();
    let code = [".rs", ".json", ".toml", ".py", ".sh", ".c", ".h", ".html"];
    if code.iter().any(|ending| name.ends_with(ending)) {
        return false;
    }
    has_terms(name)
        || name.starts_with("copyright")
        || name.starts_with("notice")
        || matches!(
            folder.trim_start_matches('.'),
            "license" | "licenses" | "licence" | "licences"
        )
}

/// Whether a file with this name has the terms themselves, and not only who made something.
fn has_terms(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("license") || name.contains("licence") || name.starts_with("copying")
}

fn is_notice(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.to_lowercase().starts_with("notice"))
}

/// Without the line ends of Windows, spaces at the end of a line, and empty lines around the text.
fn tidy(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// The words alone: many texts differ only in where their lines end.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fails unless `NOTICE` has the notice of each part, line by line.
fn check_notices(parts: &[Part], notice: &str) -> Result<(), String> {
    let notice = tidy(notice);
    for part in parts {
        for (path, text) in &part.files {
            if is_notice(path) && !notice.contains(&tidy(text)) {
                return Err(format!(
                    "NOTICE does not have the text of {path} of {} {}; copy it there",
                    part.name, part.version
                ));
            }
        }
    }
    Ok(())
}

/// The whole file: what is in a release, and then each text once.
fn document(parts: &[Part]) -> Result<String, String> {
    let mut parts = parts.to_vec();
    parts.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));

    let mut numbers = BTreeMap::new();
    // Each text with the parts that have it.
    let mut texts: Vec<(String, Vec<String>)> = Vec::new();
    let mut list = String::new();
    let mut bare = Vec::new();
    for part in &parts {
        let label = format!("{} {}", part.name, part.version);
        let mut own = BTreeSet::new();
        let mut has_licence = false;
        for (path, text) in &part.files {
            let words = words(text);
            if words.is_empty() || is_notice(path) {
                continue;
            }
            // A licence deeper in the package can be that of one part of it.
            has_licence |= !path.contains('/') && has_terms(path);
            let number = *numbers.entry(words).or_insert_with(|| {
                texts.push((tidy(text), Vec::new()));
                texts.len()
            });
            if own.insert(number) {
                texts[number - 1].1.push(label.clone());
            }
        }
        if !has_licence || part.licence.is_empty() {
            bare.push(label);
            continue;
        }
        let own: Vec<_> = own.iter().map(usize::to_string).collect();
        list.push_str(&format!(
            "{label}\n    {}\n    Texts: {}\n",
            part.licence,
            own.join(", ")
        ));
    }
    if !bare.is_empty() {
        return Err(format!(
            "no licence, or no file with its text, in: {}",
            bare.join(", ")
        ));
    }

    let line = "=".repeat(80);
    let mut document = format!(
        "Licences of the software of others in scm\n\n\
         Written by `cargo run --package scm-cli-licences`. Do not edit.\n\n\
         This is what is linked into scm for at least one of\n{}.\n\
         Each entry has the licence that its package names, and the numbers of the texts\n\
         below that its package has. Texts with the same words are there once.\n\
         The file NOTICE has the notices that go with them.\n\n{line}\n\n{list}",
        TARGETS.join(",\n")
    );
    for (index, (text, users)) in texts.iter().enumerate() {
        document.push_str(&format!(
            "\n{line}\nText {}\nof {}\n{line}\n\n{text}\n",
            index + 1,
            users.join(", ")
        ));
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, files: &[(&str, &str)]) -> Part {
        Part {
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            licence: "MIT".to_owned(),
            files: files
                .iter()
                .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn equal_texts_are_there_once_and_name_each_part() {
        let text = document(&[
            part("one", &[("LICENSE", "Do what\nyou like.\n")]),
            part(
                "two",
                &[("LICENSE-MIT", "\r\n  Do what you\r\n  like.  \r\n")],
            ),
            part("three", &[("LICENSE", "Do nothing.")]),
        ])
        .unwrap();
        assert_eq!(text.matches("Do what").count(), 1, "{text}");
        assert!(
            text.contains("one 1.0.0\n    MIT\n    Texts: 1\n"),
            "{text}"
        );
        assert!(
            text.contains("three 1.0.0\n    MIT\n    Texts: 2\n"),
            "{text}"
        );
        assert!(
            text.contains("two 1.0.0\n    MIT\n    Texts: 1\n"),
            "{text}"
        );
        assert!(text.contains("Text 1\nof one 1.0.0, two 1.0.0\n"), "{text}");
    }

    #[test]
    fn texts_with_another_copyright_line_both_stay() {
        let text = document(&[
            part("one", &[("LICENSE", "Copyright A\nTerms.")]),
            part("two", &[("LICENSE", "Copyright B\nTerms.")]),
        ])
        .unwrap();
        assert!(text.contains("Copyright A") && text.contains("Copyright B"));
    }

    #[test]
    fn the_order_of_the_parts_does_not_matter() {
        // The two texts of `same` differ only in their layout, so one of them has to win every time.
        let mut parts = vec![
            part("b", &[("LICENSE", "same  text"), ("COPYING", "other")]),
            part("a", &[("LICENSE", "same\ntext")]),
            part("c", &[("LICENSE", "third")]),
        ];
        let first = document(&parts).unwrap();
        parts.reverse();
        assert_eq!(document(&parts).unwrap(), first);
        parts.swap(0, 1);
        assert_eq!(document(&parts).unwrap(), first);
    }

    #[test]
    fn a_part_without_a_licence_text_is_an_error() {
        for files in [
            &[][..],
            &[("LICENSE", " \n")],
            &[("NOTICE", "Made by us.")],
            &[("COPYRIGHT", "Copyright A")],
            // A part of the crate has a licence, and the crate has none.
            &[("src/tables/LICENSE", "Terms.")],
        ] {
            let error =
                document(&[part("good", &[("LICENSE", "x")]), part("bare", files)]).unwrap_err();
            assert!(error.contains("bare 1.0.0"), "{error}");
            assert!(!error.contains("good"), "{error}");
        }
        let mut unnamed = part("bare", &[("LICENSE", "Terms.")]);
        unnamed.licence.clear();
        assert!(document(&[unnamed]).is_err());
    }

    #[test]
    fn a_notice_that_is_not_passed_on_is_an_error() {
        let parts = [
            part(
                "one",
                &[("LICENSE", "x"), ("NOTICE", "Made by us.\nThanks.\n")],
            ),
            part("two", &[("LICENSE", "x")]),
        ];
        check_notices(&parts, "Ours.\n\nMade by us.\nThanks.\n\nMore.\n").unwrap();
        let error = check_notices(&parts, "Ours.\n\nMade by us.\n").unwrap_err();
        assert!(error.contains("one 1.0.0"), "{error}");
        // The file with the licence texts says where the notice is.
        assert!(!document(&parts).unwrap().contains("Made by us."));
    }

    #[test]
    fn files_with_licence_texts_are_found_by_their_names() {
        for path in [
            "LICENSE",
            "LICENSE-Apache-2.0_WITH_LLVM-exception",
            "LICENCE.md",
            "license.txt",
            "COPYING",
            "UNLICENSE",
            "COPYRIGHT",
            "NOTICE",
            "src/spin/LICENSE",
            ".licenses/Ethiraric-MIT",
            "MIT-LICENSE",
        ] {
            assert!(is_licence(path), "{path}");
        }
        for path in [
            "README.md",
            "src/license.rs",
            "src/licenses/mod.rs",
            "src/notices.json",
        ] {
            assert!(!is_licence(path), "{path}");
        }
    }

    #[test]
    fn the_output_of_cargo_tree_is_read() {
        let tree =
            "scm-cli v0.1.0 (/a/b)\nh2 v0.4.21\ntoml v1.2.3+spec-1.1.0 (*)\nh2 v0.4.21 (*)\n";
        let names: Vec<_> = names_in_tree(tree).unwrap().into_iter().collect();
        let expected = [
            ("h2", "0.4.21"),
            ("scm-cli", "0.1.0"),
            ("toml", "1.2.3+spec-1.1.0"),
        ]
        .map(|(name, version)| (name.to_owned(), version.to_owned()));
        assert_eq!(names, expected);
        assert!(names_in_tree("h2\n").is_err());
        assert!(names_in_tree("").is_err());
    }

    #[test]
    fn the_kept_texts_are_complete_and_all_used() {
        document(&kept_parts().unwrap()).unwrap();
        let mut folders = BTreeSet::new();
        for entry in fs::read_dir(TEXTS).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            if name.starts_with("rust-") {
                for inner in fs::read_dir(entry.path()).unwrap() {
                    let inner = inner.unwrap().file_name().into_string().unwrap();
                    folders.insert(format!("{name}/{inner}"));
                }
            } else if name != "README.md" {
                folders.insert(name);
            }
        }
        let used: BTreeSet<_> = KEPT.iter().map(|kept| kept.0.to_owned()).collect();
        assert_eq!(folders, used);
    }

    #[test]
    fn the_kept_texts_are_of_the_rust_that_builds_a_release() {
        let workflow = fs::read_to_string(format!("{ROOT}/.forgejo/workflows/ci.yml")).unwrap();
        let version = workflow
            .lines()
            .find_map(|line| line.trim().strip_prefix("RUST_VERSION: "))
            .unwrap()
            .trim_matches('"');
        for (folder, name, _, _) in KEPT {
            assert!(
                name.starts_with("musl") || folder.starts_with(&format!("rust-{version}/")),
                "{folder} is not of Rust {version}; crates/scm-cli-licences/texts/README.md says what to do"
            );
        }
    }
}
