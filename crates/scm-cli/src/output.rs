//! Where commands write: data to standard output, status to standard error.
//!
//! A command describes its data once, as JSON values and the columns people see. JSON output is the
//! values themselves. `table` prints a row per item, and `pretty` prints a block per item.

use std::borrow::Cow;
use std::io::{self, Write};

use clap::ArgMatches;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use unicode_width::UnicodeWidthStr;

use crate::cli::Globals;
use crate::error::Error;
use crate::{redact, terminal};

/// The value of `--output`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Pretty,
    Table,
    Json,
}

/// One field people see in `pretty` and `table` output. JSON output always has every field.
#[derive(Clone)]
pub struct Column {
    heading: Cow<'static, str>,
    pointer: Cow<'static, str>,
    /// Where the field is in an item that has nothing at `pointer`.
    or: Option<&'static str>,
    /// The field is a time in milliseconds since 1970.
    is_time: bool,
}

impl Column {
    /// `pointer` is the JSON Pointer of the field in each item, such as `/name`.
    #[must_use]
    pub const fn new(heading: &'static str, pointer: &'static str) -> Self {
        Self {
            heading: Cow::Borrowed(heading),
            pointer: Cow::Borrowed(pointer),
            or: None,
            is_time: false,
        }
    }

    /// For a column that is put together while the program runs.
    pub(crate) fn owned(heading: String, pointer: String, or: Option<&'static str>) -> Self {
        Self {
            heading: Cow::Owned(heading),
            pointer: Cow::Owned(pointer),
            or,
            is_time: false,
        }
    }

    /// Shows a time that the service sends in milliseconds since 1970 as a date with a time, if `is_time`.
    pub(crate) fn with_time(self, is_time: bool) -> Self {
        Self { is_time, ..self }
    }

    pub(crate) fn is_at(&self, pointer: &str) -> bool {
        self.pointer == pointer
    }

    /// The field in `item`, if it is there and not null.
    pub(crate) fn value<'a>(&self, item: &'a Value) -> Option<&'a Value> {
        let at = |pointer: &str| item.pointer(pointer).filter(|value| !value.is_null());
        at(&self.pointer).or_else(|| at(self.or?))
    }

    /// What is shown for a time. Services send 0 for one that never was.
    pub(crate) fn time(&self, item: &Value) -> Option<String> {
        let value = self.value(item).filter(|_| self.is_time)?;
        if value.as_i64() == Some(0) {
            return Some("-".into());
        }
        time(value)
    }

    /// The field as one line of text that is safe on a terminal, without the end of a very long text.
    /// Known secrets are hidden first, because cutting and escaping change how they look.
    fn text(&self, item: &Value) -> String {
        if let Some(time) = self.time(item) {
            return time;
        }
        match self.value(item) {
            None => "-".into(),
            Some(value) => match cut(redact::value(value)) {
                Value::String(text) => terminal::escape(&text),
                other => terminal::escape(&other.to_string()),
            },
        }
    }
}

/// Milliseconds since 1970 as a time in UTC, without the parts of a second.
fn time(milliseconds: &Value) -> Option<String> {
    let time = OffsetDateTime::from_unix_timestamp(milliseconds.as_i64()?.div_euclid(1000));
    time.ok()?.format(&Rfc3339).ok()
}

/// Cuts every text in the value.
fn cut(value: Value) -> Value {
    match value {
        Value::String(text) => terminal::cut(text).into(),
        Value::Array(list) => list.into_iter().map(cut).collect(),
        Value::Object(fields) => {
            let fields = fields.into_iter().map(|(key, value)| (key, cut(value)));
            Value::Object(fields.collect())
        }
        other => other,
    }
}

/// Writes what a command produces, in the form the global flags ask for.
pub struct Output {
    format: Format,
    quiet: bool,
}

impl Output {
    #[must_use]
    pub fn new(globals: &Globals) -> Self {
        Self {
            format: globals.format,
            quiet: globals.quiet,
        }
    }

    /// Writes several items. As JSON they are always an array, even when there is one or none.
    pub fn list(&self, columns: &[Column], items: &[Value]) -> Result<(), Error> {
        write_data(&match self.format {
            Format::Json => json(&Value::from(items)),
            Format::Table => table(columns, items),
            Format::Pretty => pretty(columns, items),
        })
    }

    /// Writes one item. As JSON it is the item itself.
    pub fn item(&self, columns: &[Column], item: &Value) -> Result<(), Error> {
        write_data(&self.item_text(columns, item))
    }

    /// What [`Output::item`] writes, for a command to which a closed pipe matters.
    pub(crate) fn item_text(&self, columns: &[Column], item: &Value) -> String {
        let items = std::slice::from_ref(item);
        match self.format {
            Format::Json => json(item),
            Format::Table => table(columns, items),
            Format::Pretty => pretty(columns, items),
        }
    }

    /// Tells the user what is happening, on standard error, unless `--quiet` was given.
    pub fn status(&self, message: &str) {
        if !self.quiet {
            // Nothing depends on a status message, so a failed write is not a failure.
            let _ = writeln!(io::stderr(), "{}", terminal::escape(&redact::text(message)));
        }
    }
}

/// Shows an answer that has a list in it, at the pointer `rows`: first the answer itself, then a row for each. As
/// JSON it is the answer.
pub(crate) fn show_with_rows(
    matches: &ArgMatches,
    answer: &Value,
    columns: &[Column],
    rows: &str,
    row_columns: &[Column],
) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    output.item(columns, answer)?;
    match answer.pointer(rows).and_then(Value::as_array) {
        Some(rows) if !rows.is_empty() && globals.format != Format::Json => {
            write_data("\n")?;
            output.list(row_columns, rows)
        }
        _ => Ok(()),
    }
}

/// Writes `text` to standard output. A closed pipe is not a failure: the reader, such as `head`, has all it wants.
pub(crate) fn write_data(text: &str) -> Result<(), Error> {
    match write_part(text) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Err(Error::Operational(cannot_write(&error)))
        }
        _ => Ok(()),
    }
}

/// Writes a part of the data at once, for a command that has to know whether anybody is still there for the rest.
/// The flush makes a failed write show up here, not get lost at exit.
pub(crate) fn write_part(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes()).and_then(|()| out.flush())
}

pub(crate) fn cannot_write(error: &io::Error) -> String {
    format!("cannot write to standard output: {error}")
}

/// Without known secrets, and indented, with the keys of every object sorted, so the same data always gives
/// the same text. No text in it can control a terminal.
pub(crate) fn json(value: &Value) -> String {
    terminal::escape_json(&format!("{:#}\n", redact::value(value)))
}

/// The value without known secrets.
pub(crate) fn hidden(value: &Value) -> Value {
    redact::value(value)
}

fn table(columns: &[Column], items: &[Value]) -> String {
    let headings = columns
        .iter()
        .map(|column| column.heading.clone().into_owned());
    let mut rows = vec![headings.collect::<Vec<_>>()];
    rows.extend(
        items
            .iter()
            .map(|item| columns.iter().map(|column| column.text(item)).collect()),
    );
    let widths: Vec<usize> = (0..columns.len())
        .map(|index| rows.iter().map(|row| row[index].width()).max().unwrap_or(0))
        .collect();

    let mut text = String::new();
    for row in &rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(&widths) {
            pad(&mut line, cell, width + 2);
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn pretty(columns: &[Column], items: &[Value]) -> String {
    let widest = columns.iter().map(|column| column.heading.width()).max();
    let blocks = items.iter().map(|item| {
        let mut block = String::new();
        for column in columns {
            pad(
                &mut block,
                &format!("{}:", column.heading),
                widest.unwrap_or(0) + 2,
            );
            block.push_str(&column.text(item));
            block.push('\n');
        }
        block
    });
    blocks.collect::<Vec<_>>().join("\n")
}

/// Adds `text`, then spaces until it fills `width` terminal columns.
fn pad(line: &mut String, text: &str, width: usize) {
    line.push_str(text);
    line.extend(std::iter::repeat_n(' ', width.saturating_sub(text.width())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json as value;

    const COLUMNS: &[Column] = &[
        Column::new("Name", "/name"),
        Column::new("Folder", "/scope/folder"),
        Column::new("Tags", "/tags"),
    ];

    fn items() -> Vec<Value> {
        vec![
            value!({"name": "東京", "scope": {"folder": "Texas"}, "tags": ["a", "b"]}),
            value!({"name": "web-01", "tags": null, "id": 7}),
        ]
    }

    #[test]
    fn a_table_has_a_heading_and_aligned_rows() {
        assert_eq!(
            table(COLUMNS, &items()),
            "Name    Folder  Tags\n\
             東京    Texas   [\"a\",\"b\"]\n\
             web-01  -       -\n"
        );
        assert_eq!(table(COLUMNS, &[]), "Name  Folder  Tags\n");
    }

    #[test]
    fn pretty_prints_a_block_per_item() {
        assert_eq!(
            pretty(COLUMNS, &items()),
            "Name:   東京\nFolder: Texas\nTags:   [\"a\",\"b\"]\n\
             \n\
             Name:   web-01\nFolder: -\nTags:   -\n"
        );
        assert_eq!(pretty(COLUMNS, &[]), "");
    }

    #[test]
    fn json_keeps_every_field_and_sorts_the_keys() {
        assert_eq!(
            json(&value!([{"b": 1, "a": {"d": null, "c": "\u{1b}"}}])),
            "[\n  {\n    \"a\": {\n      \"c\": \"\\u001b\",\n      \"d\": null\n    },\n    \"b\": 1\n  }\n]\n"
        );
        assert_eq!(json(&value!([])), "[]\n");
    }

    #[test]
    fn a_field_cannot_forge_a_row_or_reach_the_terminal() {
        let evil = [value!({"name": "a\nb\u{1b}[2J", "tags": ["\u{9b}2J"]})];
        for text in [table(COLUMNS, &evil), pretty(COLUMNS, &evil)] {
            assert!(text.contains(r"a\nb\u{1b}[2J"), "{text}");
            assert!(text.contains(r"\u{9b}2J"), "{text}");
            assert!(text.chars().all(|c| c == '\n' || !c.is_control()));
        }
    }
}
