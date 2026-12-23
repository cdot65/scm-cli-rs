//! The file of `topics eval`, CSV with the columns `prompt` and `expected`, and that of `scan-batches`, which has
//! only `prompt`.
//!
//! No message has the text of a cell.

use crate::airs::csv::Records;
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
    let mut records = Records::new(text);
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
