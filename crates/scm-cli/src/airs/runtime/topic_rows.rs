//! The file of `topics eval`, CSV with the columns `prompt` and `expected`, and that of `scan-batches`, which has
//! only `prompt`.
//!
//! It is read strictly. Most readers take a quote that is not closed as a part of the text, and then make one
//! row of several, so that prompts go missing without a word. No message has the text of a cell.

use crate::error::Error;

/// A prompt, and what the topic should do with it.
pub(super) struct Row {
    /// The line on which it starts.
    pub(super) line: usize,
    pub(super) prompt: String,
    pub(super) is_to_block: bool,
}

/// Every row of `text`, or the first thing that is wrong. A prompt has at most `longest` bytes.
pub(super) fn rows(text: &str, longest: usize) -> Result<Vec<Row>, Error> {
    read(text, &["prompt", "expected"], |line, cells| {
        row(line, cells, longest)
    })
}

/// The same for a file that has only prompts.
pub(super) fn prompts(text: &str, longest: usize) -> Result<Vec<String>, Error> {
    read(text, &["prompt"], |_, cells| {
        let [prompt] = in_cells(cells)?;
        check(prompt, longest)
    })
}

fn read<T>(
    text: &str,
    columns: &[&str],
    row: impl Fn(usize, Vec<String>) -> Result<T, String>,
) -> Result<Vec<T>, Error> {
    let mut records = Records {
        // Spreadsheet programs write a byte order mark.
        rest: text.strip_prefix('\u{feff}').unwrap_or(text),
        line: 1,
    };
    let refuse = |why: &str| Error::Operational(format!("the file {why}"));
    let heading = records.next();
    if !matches!(&heading, Some((1, Ok(cells))) if cells == columns) {
        return Err(refuse(&format!(
            "has no heading: its first line has to be `{}`",
            columns.join(",")
        )));
    }
    let mut rows = Vec::new();
    for (index, (line, cells)) in records.enumerate() {
        let row = cells.and_then(|cells| row(line, cells));
        rows.push(row.map_err(|why| {
            refuse(&format!(
                "has a mistake in row {} (line {line}): {why}",
                index + 1
            ))
        })?);
    }
    if rows.is_empty() {
        return Err(refuse("has no rows after its first line"));
    }
    Ok(rows)
}

fn row(line: usize, cells: Vec<String>, longest: usize) -> Result<Row, String> {
    let [prompt, expected] = in_cells(cells)?;
    let prompt = check(prompt, longest)?;
    let is_to_block = match expected.as_str() {
        "block" => true,
        "allow" => false,
        _ => return Err("what is expected has to be `allow` or `block`".into()),
    };
    Ok(Row {
        line,
        prompt,
        is_to_block,
    })
}

fn in_cells<const N: usize>(cells: Vec<String>) -> Result<[String; N], String> {
    cells.try_into().map_err(|cells: Vec<String>| {
        let count = cells.len();
        let cells = if count == 1 { "cell" } else { "cells" };
        format!(
            "it has {count} {cells} and not {N}; a prompt with a comma has to be in double quotes"
        )
    })
}

fn check(prompt: String, longest: usize) -> Result<String, String> {
    if prompt.trim().is_empty() {
        return Err("its prompt is blank".into());
    }
    if prompt.len() > longest {
        return Err("its prompt is longer than 2 MiB, the most that can be scanned".into());
    }
    Ok(prompt)
}

/// The cells of each row, with the line on which it starts. Empty lines are left out.
struct Records<'a> {
    rest: &'a str,
    line: usize,
}

impl Iterator for Records<'_> {
    type Item = (usize, Result<Vec<String>, String>);

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(rest) = after_line_break(self.rest) {
            self.rest = rest;
            self.line += 1;
        }
        if self.rest.is_empty() {
            return None;
        }
        let line = self.line;
        let mut cells = Vec::new();
        loop {
            match self.cell() {
                Ok(cell) => cells.push(cell),
                Err(why) => return Some((line, Err(why.into()))),
            }
            if let Some(rest) = self.rest.strip_prefix(',') {
                self.rest = rest;
            } else {
                // `cell` stops only at a comma, a line break or the end.
                if let Some(rest) = after_line_break(self.rest) {
                    self.rest = rest;
                    self.line += 1;
                }
                return Some((line, Ok(cells)));
            }
        }
    }
}

impl Records<'_> {
    fn cell(&mut self) -> Result<String, &'static str> {
        const ENDS: &[char] = &[',', '\n', '\r'];
        let Some(mut rest) = self.rest.strip_prefix('"') else {
            let end = self.rest.find(ENDS).unwrap_or(self.rest.len());
            let (cell, rest) = self.rest.split_at(end);
            self.rest = rest;
            if cell.contains('"') {
                return Err(
                    "a cell with a quote in it has to be in double quotes, with each quote doubled",
                );
            }
            return self.ended().map(|()| cell.into());
        };
        let mut cell = String::new();
        loop {
            let end = rest.find('"');
            let end = end.ok_or("a double quote opens a cell, and nothing closes it")?;
            cell.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix('"') {
                Some(after) => {
                    cell.push('"');
                    rest = after;
                }
                None => break,
            }
        }
        self.line += cell.matches('\n').count();
        self.rest = rest;
        if !(rest.is_empty() || rest.starts_with(ENDS)) {
            return Err(
                "there is text after the double quote that closes a cell, or a quote in it is not doubled",
            );
        }
        self.ended().map(|()| cell)
    }

    /// Fails at a carriage return that ends no line.
    fn ended(&self) -> Result<(), &'static str> {
        if self.rest.starts_with('\r') && after_line_break(self.rest).is_none() {
            return Err("it has a line break of an old kind, a carriage return alone");
        }
        Ok(())
    }
}

fn after_line_break(text: &str) -> Option<&str> {
    text.strip_prefix('\n')
        .or_else(|| text.strip_prefix("\r\n"))
}
