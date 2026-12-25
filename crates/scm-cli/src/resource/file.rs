//! Definition files: YAML and JSON in, YAML or JSON out. Also the new file for a secret or for
//! private data.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use clap::ArgMatches;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use serde_saphyr::{budget, options};

use crate::error::Error;
use crate::output::{self, Format};
use crate::private::Folder;
use crate::prompt::confirm;

/// The largest file that `--file` can name, in bytes.
const LARGEST: u64 = 64 * 1024 * 1024;

/// How many values a definition file can have, with those that aliases repeat. More would take too
/// much memory.
const MOST_VALUES: usize = 5_000_000;

/// How much of a large file [`NewFile::write_unless`] writes at once, in bytes.
const PART: usize = 4 * 1024 * 1024;

const TO_FILE: &str = "--to-file";
const SECRET_OUTPUT: &str = "--secret-output";

/// Reads the one item that a `--file` flag names.
pub(crate) fn read_one(path: &Path) -> Result<Value, Error> {
    let mut documents = documents(&read(path)?)?;
    match (documents.pop(), documents.is_empty()) {
        (Some(item @ Value::Object(_)), true) => Ok(item),
        _ => Err(bad("needs exactly one item in it, with its fields")),
    }
}

/// Reads the items that a `--file` flag names: any number of documents, each an item or a list of
/// items.
pub(crate) fn read_all(path: &Path) -> Result<Vec<Value>, Error> {
    let documents = documents(&read(path)?)?;
    if documents.is_empty() {
        return Err(bad("is empty; a file without items has `[]` in it"));
    }
    let mut items = Vec::new();
    for document in documents {
        match document {
            Value::Array(list) => items.extend(list),
            item => items.push(item),
        }
    }
    for (index, item) in items.iter().enumerate() {
        if !item.is_object() {
            return Err(Error::Operational(format!(
                "item {} of the definition file is not an item with fields",
                index + 1
            )));
        }
    }
    Ok(items)
}

/// The text that a `--file` flag names. It need not be a definition, so an error does not call it one.
pub(crate) fn read(path: &Path) -> Result<String, Error> {
    String::from_utf8(read_bytes(path, LARGEST)?)
        .map_err(|_| Error::Operational("the file is not valid UTF-8".into()))
}

/// The same for a file that need not be text and has at most `largest` bytes, a whole number of MiB.
pub(crate) fn read_bytes(path: &Path, largest: u64) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    // The path is not named: it may be a secret, given to the wrong flag.
    let unreadable =
        |error: io::Error| Error::Operational(format!("cannot read the file: {error}"));
    if path == Path::new("-") {
        let stdin = io::stdin();
        if stdin.is_terminal() {
            return Err(Error::Operational(
                "standard input is a terminal; send the input through a pipe, or name a file"
                    .into(),
            ));
        }
        stdin.lock().take(largest + 1).read_to_end(&mut bytes)
    } else {
        File::open(path).and_then(|file| file.take(largest + 1).read_to_end(&mut bytes))
    }
    .map_err(unreadable)?;
    if bytes.len() as u64 > largest {
        return Err(Error::Operational(format!(
            "the file is larger than {} MiB",
            largest / 1024 / 1024
        )));
    }
    Ok(bytes)
}

fn bad(what: &str) -> Error {
    Error::Operational(format!("the definition file {what}"))
}

/// The documents in `text` that have something in them.
fn documents(text: &str) -> Result<Vec<Value>, Error> {
    // A byte order mark is no part of the text.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // JSON first, because YAML reads some JSON texts differently.
    if let Ok(Strict(value)) = serde_json::from_str(text) {
        return Ok(vec![value]);
    }
    let options = options! {
        // Never quote the file, which may have secrets in it.
        with_snippet: false,
        // Only `true` and `false`, as in YAML 1.2: `no` is also a country.
        strict_booleans: true,
        budget: budget! {
            max_events: MOST_VALUES,
            max_nodes: MOST_VALUES,
            max_documents: MOST_VALUES,
        },
    };
    let documents: Vec<Strict> =
        serde_saphyr::from_multiple_with_options(text, options).map_err(|error| {
            // Its own text may quote a value.
            let place = error.location().map_or_else(String::new, |place| {
                format!(" at line {}, column {}", place.line(), place.column())
            });
            let why = match error.original_error() {
                serde_saphyr::Error::DuplicateMappingKey { .. } => "has the same field twice",
                serde_saphyr::Error::Budget { .. }
                | serde_saphyr::Error::AliasReplayLimitExceeded { .. } => {
                    "has too many values, or aliases that repeat too much"
                }
                _ => "is not valid YAML or JSON",
            };
            bad(&format!("{why}{place}"))
        })?;
    Ok(documents
        .into_iter()
        .map(|Strict(value)| value)
        .filter(|value| !value.is_null())
        .collect())
}

/// The object in a text of JSON, or nothing if there is no such one, or if it has the same key twice. There is no
/// reason, because it could quote the text.
pub(crate) fn object_in(text: &str) -> Option<Value> {
    let Strict(value) = serde_json::from_str(text).ok()?;
    value.is_object().then_some(value)
}

/// A JSON value from a text in which no object has the same key twice. [`Value`] itself would keep
/// the last one without a word.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StrictVisitor).map(Self)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        let number = serde_json::Number::from_f64(value);
        number
            .map(Value::Number)
            .ok_or_else(|| E::custom("not a finite number"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(Strict(value)) = list.next_element()? {
            values.push(value);
        }
        Ok(values.into())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Value, A::Error> {
        let mut values = Map::new();
        while let Some((key, Strict(value))) = fields.next_entry::<String, _>()? {
            if values.insert(key, value).is_some() {
                return Err(de::Error::custom("the same field twice"));
            }
        }
        Ok(values.into())
    }
}

/// Where an export goes, or the text of a command that has `--to-file` and `--force` as `export` does.
pub(crate) enum Target {
    StandardOutput,
    New(PathBuf),
    /// The user agreed to lose this file.
    Existing(PathBuf),
}

impl Target {
    /// Asks before an existing file is replaced, unless `force`. This comes before the work, so that
    /// nobody waits for an export that cannot be written.
    pub(crate) fn new(path: Option<&Path>, force: bool) -> Result<Self, Error> {
        let Some(path) = path.filter(|path| *path != Path::new("-")) else {
            return Ok(Self::StandardOutput);
        };
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::New(path.into())),
            Err(error) => Err(unwritable(TO_FILE, error)),
            Ok(found) if !found.is_file() => Err(Error::Operational(
                "`--to-file` names something that is not an ordinary file".into(),
            )),
            Ok(_) => {
                confirm(&format!("Replace the file {}?", path.display()), force)?;
                Ok(Self::Existing(path.into()))
            }
        }
    }

    pub(crate) fn write(&self, data: &Value, format: Format) -> Result<(), Error> {
        let text = match format {
            Format::Json => output::json(data),
            Format::Pretty | Format::Table => yaml(&output::hidden(data))?,
        };
        self.write_text(&text)
    }

    /// Writes the text as it is. Hide what is secret in it first.
    pub(crate) fn write_text(&self, text: &str) -> Result<(), Error> {
        let (path, exists) = match self {
            Self::StandardOutput => return output::write_data(text),
            Self::New(path) => (path, false),
            Self::Existing(path) => (path, true),
        };
        place(path)
            .and_then(|(folder, name)| folder.write_new(name, text, exists))
            .map_err(|error| unwritable(TO_FILE, error))
    }
}

/// A new file for a secret that the service shows only once, or for private data. It is opened before the
/// request, so that a path that does not work costs nothing. Unless something is saved in it, it is removed
/// again, but never another file that has the name by then.
pub(crate) struct NewFile {
    /// The flag that names it.
    flag: &'static str,
    folder: Folder,
    path: PathBuf,
    file: File,
    is_saved: bool,
}

impl NewFile {
    /// For a secret. See [`SecretFile`].
    fn for_secret(path: &Path) -> Result<Self, Error> {
        let why = "a secret is never written to standard output";
        Self::create(SECRET_OUTPUT, path, why)
    }

    /// For the private data that `--to-file` asks for. `why` says why standard output will not do.
    pub(crate) fn for_data(path: &Path, why: &str) -> Result<Self, Error> {
        Self::create(TO_FILE, path, why)
    }

    fn create(flag: &'static str, path: &Path, why: &str) -> Result<Self, Error> {
        if path == Path::new("-") {
            return Err(Error::Usage(format!("`{flag}` needs a file; {why}")));
        }
        let create = || {
            let (folder, name) = place(path)?;
            let file = folder.new_file(name)?;
            Ok((folder, file))
        };
        let (folder, file) = create().map_err(|error| unwritable(flag, error))?;
        Ok(Self {
            flag,
            folder,
            path: path.to_owned(),
            file,
            is_saved: false,
        })
    }

    /// Writes the text or the bytes as they are, without a line ending, and returns where they are now.
    pub(crate) fn save(mut self, text: impl AsRef<[u8]>) -> Result<PathBuf, Error> {
        self.file
            .write_all(text.as_ref())
            .and_then(|()| self.file.sync_all())
            .map_err(|error| unwritable(self.flag, error))?;
        self.is_saved = true;
        Ok(self.path.clone())
    }

    /// Writes data that is so large that a signal can come in between, and stops once `is_stopped`. Call it inside
    /// [`block_on`](crate::runtime::block_on), where a signal does not end the program at once, and
    /// [`keep`](Self::keep) after that.
    pub(crate) fn write_unless(
        &mut self,
        bytes: &[u8],
        is_stopped: impl Fn() -> bool,
    ) -> Result<(), Error> {
        for part in bytes.chunks(PART) {
            if is_stopped() {
                return Err(Error::Operational(
                    "the file was not complete, so it is not kept".into(),
                ));
            }
            // Each part goes to the disk by itself: for the whole file, that could take longer than a signal waits.
            self.file
                .write_all(part)
                .and_then(|()| self.file.sync_all())
                .map_err(|error| unwritable(self.flag, error))?;
        }
        Ok(())
    }

    /// Leaves the file there with what was written.
    pub(crate) fn keep(mut self) {
        self.is_saved = true;
    }

    /// As [`save`](Self::save), but the name has either the whole text or nothing, also if the program is
    /// killed. For what took long to get. Fails if another file has the name now.
    pub(crate) fn save_whole(self, text: &str) -> Result<PathBuf, Error> {
        let name = name_of(&self.path);
        let save = || {
            if !self.folder.has(name, &self.file)? {
                return Err(io::Error::other("another file has taken its place"));
            }
            self.folder.write_new(name, text, true)?;
            self.folder.sync()
        };
        // Dropping it removes the empty file if that still has the name, and the whole text is another file.
        save().map_err(|error| unwritable(self.flag, error))?;
        Ok(self.path.clone())
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for NewFile {
    fn drop(&mut self) {
        let name = name_of(&self.path);
        if !self.is_saved && self.folder.has(name, &self.file).unwrap_or(false) {
            // Why there is nothing in it is the error to report.
            let _ = self.folder.remove(name);
        }
    }
}

/// The file that `--secret-output` names, for what a service shows only once (DESIGN section 3). Make it before
/// the request. The program has no other way to write such a secret.
pub(crate) struct SecretFile {
    file: NewFile,
    /// What is there without the secret, and what to do then. It ends each error about a lost one, after "and" or
    /// a semicolon, so it is a clause and not a command.
    left: Option<&'static str>,
}

impl SecretFile {
    /// `matches` are those of a command with [`flags::secret_output`](crate::flags::secret_output).
    pub(crate) fn new(matches: &ArgMatches, left: Option<&'static str>) -> Result<Self, Error> {
        // Clap requires the flag.
        let path = matches.get_one::<PathBuf>("secret-output");
        let file = NewFile::for_secret(path.map_or("-".as_ref(), PathBuf::as_path))?;
        Ok(Self { file, left })
    }

    /// The error for a failed request that would have given the secret.
    pub(crate) fn lost(&self, error: Error) -> Error {
        error.with_lost_secret(self.left)
    }

    /// Writes the secret, or says that it is lost and why. This comes right after the answer, because nothing
    /// that happens later may lose it. `done` says what the service did, which stays done if this fails.
    pub(crate) fn save(self, secret: Result<String, Error>, done: &str) -> Result<PathBuf, Error> {
        let saved = secret.and_then(|secret| self.file.save(&secret));
        saved.map_err(|error| {
            let left = self.left.map(|left| format!("; {left}"));
            Error::Operational(format!(
                "{done}, but its secret is lost, because the service shows it only once: {error}{}",
                left.unwrap_or_default()
            ))
        })
    }
}

/// The name of a file that [`place`] has checked.
fn name_of(path: &Path) -> &str {
    let name = path.file_name().and_then(|name| name.to_str());
    name.unwrap_or_default()
}

/// The folder that a file is to be in, and its name.
fn place(path: &Path) -> io::Result<(Folder, &str)> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("the name is not valid"))?;
    let parent = match path.parent() {
        Some(parent) if parent != Path::new("") => parent,
        _ => Path::new("."),
    };
    let folder = Folder::open(parent, &[])
        .map_err(|_| io::Error::other("its folder cannot be opened"))?
        .ok_or_else(|| io::Error::other("its folder does not exist"))?;
    Ok((folder, name))
}

/// The path is what the user typed, so it is not repeated.
fn unwritable(flag: &str, error: io::Error) -> Error {
    let why = if error.kind() == io::ErrorKind::AlreadyExists {
        "it exists already".into()
    } else {
        error.to_string()
    };
    Error::Operational(format!("cannot write the file that `{flag}` names: {why}"))
}

fn yaml(data: &Value) -> Result<String, Error> {
    serde_saphyr::to_string(data)
        .map_err(|_| Error::Operational("the items cannot be written as YAML".into()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn one(text: &str) -> Value {
        let mut documents = documents(text).unwrap_or_else(|error| panic!("{error}: {text}"));
        assert_eq!(documents.len(), 1, "{text}");
        documents.remove(0)
    }

    fn error(text: &str) -> String {
        match documents(text) {
            Ok(_) => panic!("accepted {text}"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn plain_yaml_values_have_the_types_of_yaml_1_2() {
        let value = one(
            "a: no\nb: true\nc: 12\nd: 1.5\ne: ~\nf: 2001:db8::1\ng: 12:30:45\n\
             h: 2026-12-21\ni: 10.0.0.0/8\nj: '12'\nk: 1.2.3\nl:\n",
        );
        assert_eq!(
            value,
            json!({
                "a": "no", "b": true, "c": 12, "d": 1.5, "e": null, "f": "2001:db8::1",
                "g": "12:30:45", "h": "2026-12-21", "i": "10.0.0.0/8", "j": "12", "k": "1.2.3",
                "l": null,
            })
        );
    }

    #[test]
    fn aliases_and_merge_keys_are_filled_in() {
        let value = one("base: &base {a: 1, b: 2}\ncopy: *base\nmore: {<<: *base, b: 3}\n");
        assert_eq!(value["copy"], json!({"a": 1, "b": 2}));
        assert_eq!(value["more"], json!({"a": 1, "b": 3}));
    }

    #[test]
    fn the_same_field_twice_is_an_error_in_yaml_and_json() {
        for text in [
            "a: 1\nb: 2\na: 3\n",
            "{\"a\": 1, \"a\": 2}",
            "- x: {a: 1, a: 1}\n",
        ] {
            assert!(error(text).contains("the same field twice"), "{text}");
        }
    }

    #[test]
    fn an_error_says_where_and_quotes_nothing() {
        let error = error("name: a\npsk: \"q7zq7z\nother: [\n");
        assert!(error.contains("line "), "{error}");
        assert!(!error.contains("q7z"), "{error}");
        assert!(documents("a: .nan\n").is_err());
    }

    #[test]
    fn aliases_cannot_use_up_the_memory() {
        let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for level in 1..12 {
            let aliases = vec![format!("*a{}", level - 1); 10].join(", ");
            bomb.push_str(&format!("a{level}: &a{level} [{aliases}]\n"));
        }
        assert!(error(&bomb).contains("too"), "{}", error(&bomb));

        let text = "x".repeat(1 << 20);
        let aliases = "- *big\n".repeat(20_000);
        let found = error(&format!("- &big {text}\n{aliases}"));
        assert!(found.contains("too"), "{found}");
    }

    #[test]
    fn a_large_file_is_read() {
        let items: String = (0..60_000)
            .map(|n| format!("- name: item-{n}\n  value: {n}\n  tags: [a, b]\n"))
            .collect();
        assert_eq!(one(&items).as_array().map(Vec::len), Some(60_000));
    }

    #[test]
    fn json_is_read_as_json() {
        let text = "{\"a\": \"\\ud83d\\ude00\",\t\"b\": 18446744073709551615}";
        assert_eq!(one(text), json!({"a": "😀", "b": u64::MAX}));
    }

    #[test]
    fn what_is_written_reads_the_same() {
        let strings = [
            "",
            " ",
            "no",
            "yes",
            "null",
            "~",
            "true",
            "12",
            "012",
            "0x1f",
            "1e3",
            "1_000",
            ".5",
            ".nan",
            "-",
            "- a",
            "a: b",
            "a #b",
            "#",
            "&a",
            "*a",
            "!a",
            "%a",
            "@a",
            "`a`",
            "'a'",
            "\"a\"",
            "a\nb",
            "a\n",
            "\na",
            "a\n\n",
            " a",
            "a ",
            "a\tb",
            "\t",
            "a\r\nb",
            "\u{1b}[2J",
            "\u{85}",
            "\u{2028}",
            "\u{feff}a",
            "東京 🔥",
            "2026-12-21",
            "12:30",
            "---",
            "...",
            "a\n---\nb",
            "<<",
            "=",
            "[redacted]",
            "{a}",
            "[a",
            "?",
            "? a",
            ":",
            "a:",
            "|",
            ">",
            "-----BEGIN KEY-----\nabc\n  indented\n-----END KEY-----\n",
            "\\",
            "a\\nb",
            "\u{0}",
        ];
        let long = "word ".repeat(60) + "\nand  more \n";
        let mut data: Vec<Value> = strings.iter().map(|text| json!({"text": text})).collect();
        data.extend(
            strings
                .iter()
                .map(|text| json!({*text: [text, [text], {}]})),
        );
        data.push(json!({"long": long, "list": [], "object": {}, "nothing": null}));
        data.push(json!({"n": [0, -1, u64::MAX, i64::MIN, 1.5, 1e300, 1.0], "b": [true, false]}));
        let data = Value::from(data);
        let written = yaml(&data).unwrap();
        for (item, read) in data
            .as_array()
            .unwrap()
            .iter()
            .zip(one(&written).as_array().unwrap())
        {
            assert_eq!(item, read, "{written}");
        }
    }
}
