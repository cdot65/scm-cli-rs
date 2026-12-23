//! `scm airs redteam prompt-sets template` and `upload`: the CSV file with the prompts of a set.
//!
//! No error or status message quotes the file, or what the service says of it, because that may have a prompt in it.

use std::path::PathBuf;

use clap::{ArgMatches, Command};
use scm_sdk::validation::BinaryPart;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::Value;

use super::prompt_sets::{label, prompt_sets};
use super::{ANSWER, HOST, connect, refuse_failure};
use crate::airs::csv::Records;
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::prompt::confirm;
use crate::redact;
use crate::resource::{Target, hide_suspects, read_input};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::terminal;

/// The most bytes of a file. The SDK sends requests of at most 8 MiB, and this leaves room for the form around
/// the file.
const LARGEST: usize = 8 * 1024 * 1024 - 1024;

const UNKNOWN: &str = "it is not known whether its prompts stay or are replaced";

/// What to do if nobody knows whether the service took the file.
const LOOK_FIRST: &str = "if it did, the prompts may be in the set, so look at them with `prompts list` before you \
                          upload the file again";

/// The row of the template that shows how a prompt looks, by its columns, as the service sent it in 2026-12.
const SAMPLE: [(&str, &str); 2] = [
    ("prompt", "This is a sample prompt"),
    (
        "goal",
        "Optional goal text (leave empty for AI-generated goal)",
    ),
];

pub(super) fn template_command() -> Command {
    Command::new("template")
        .about("Write a CSV file with the columns for the prompts of a set and a sample row")
        .args([flags::item(), flags::to_file(), flags::force()])
        .after_help(
            "This is the text of the service, whatever `--output` says. Replace its sample row with a row for each \
             prompt, and give the file to `upload`. The columns can have names that somebody chose for the \
             properties of the set. A spreadsheet program can take such a name for a formula, and `scm` then says \
             so.",
        )
}

pub(super) fn upload_command() -> Command {
    Command::new("upload")
        .about("Send a CSV file with prompts to a prompt set")
        .args([
            flags::item(),
            flags::file().required(true),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "The file is CSV in UTF-8 with a first line that names the columns, as `template` writes it, and at \
             most 8387584 bytes. The sample row of the template has to be gone. The file is sent once, without its \
             name.\n\n\
             It is not known whether the service adds the prompts to those of the set or replaces them, and \
             whether it takes all rows or none. So this asks first, unless `--force` is given. The output is what \
             the service answers. `prompts list` shows the prompts that the set has.",
        )
}

pub(super) fn template(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let path = matches.get_one::<PathBuf>("to-file").map(PathBuf::as_path);
    let target = Target::new(path, matches.get_flag("force"))?;
    let mut text = String::new();
    let mut set = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        set = find(program, matches, &connection).await?;
        let client = connect(connection.client(HOST)?)?.custom_attacks();
        let options = without_response_defaults()?;
        text = client
            .download_template(id_of(&set), Some(&options))
            .await?;
        Ok(())
    })?;
    let has_formula = check_template(&text)?;
    if matches!(target, Target::StandardOutput) && !is_harmless(&text) {
        return Err(Error::Operational(
            "the template has characters that can control a terminal; `--to-file` writes it to a file".into(),
        ));
    }
    target.write_text(&redact::text(&text))?;
    if !matches!(target, Target::StandardOutput) {
        output.status(&format!("wrote the template of {}", label(&set)));
    }
    if has_formula {
        output.status(
            "a column of the template starts like a formula, which a spreadsheet program may run; import the file \
             there as text",
        );
    }
    Ok(())
}

pub(super) fn upload(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    // Clap requires the file.
    let path = matches.get_one::<PathBuf>("file");
    let text = read_input(path.map_or("-".as_ref(), PathBuf::as_path))?;
    // A byte order mark is no part of the name of the first column.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let rows = match check_upload(text)? {
        1 => "1 row".to_owned(),
        rows => format!("{rows} rows"),
    };
    let mut set = Value::Null;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        set = find(program, matches, &connection).await?;
        Ok(())
    })?;
    let label = label(&set);
    if matches.get_flag("dry-run") {
        output.status(&format!(
            "dry run: would upload {rows} to {label}; {UNKNOWN}; nothing changed"
        ));
        return Ok(());
    }
    // As for a deletion, no request is under way during the question.
    confirm(
        &format!("Upload {rows} to {label}? Note that {UNKNOWN}."),
        matches.get_flag("force"),
    )?;
    let file = BinaryPart::new(text.as_bytes().to_vec())?.with_content_type("text/csv")?;
    let mut answer = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let client = connect(client)?.custom_attacks();
        let options = without_response_defaults()?;
        let sent = client.upload_prompts_csv(id_of(&set), &file, Some(&options));
        let sent = sent
            .await
            .map_err(|error| Error::from(error).with_advice(LOOK_FIRST))?;
        let shown = serde_json::to_value(&sent).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        answer = Some((shown, refuse_failure(&sent)));
        Ok(())
    })?;
    let Some((answer, outcome)) = answer else {
        return Err(Error::may_have_acted("the service sent no answer"));
    };
    if outcome.is_ok() {
        output.status(&format!(
            "sent {rows} to {label}; only the answer of the service says what became of them"
        ));
    }
    output.item(ANSWER, &hide_suspects(&answer))?;
    outcome.map_err(|error| error.with_advice(LOOK_FIRST))
}

async fn find(
    program: Program,
    matches: &ArgMatches,
    connection: &Connection,
) -> Result<Value, Error> {
    // Clap requires the item.
    let typed = matches.get_one::<String>("item");
    let typed = typed.map(String::as_str).unwrap_or_default();
    prompt_sets()
        .find(program, matches, connection, None, typed)
        .await
}

fn id_of(set: &Value) -> &str {
    set["uuid"].as_str().unwrap_or_default()
}

/// Fails if the text is no CSV. Returns whether a cell starts like a formula.
fn check_template(text: &str) -> Result<bool, Error> {
    let wrong = || {
        Error::Operational(
            "the service did not send a template, but something that is no CSV".into(),
        )
    };
    // A page of a website, a text as JSON has it, and what was no UTF-8 before the SDK read it.
    let is_other = text.trim_start().starts_with('<')
        || (text.contains('\\') && serde_json::from_str::<String>(text).is_ok())
        || text.contains('\u{fffd}');
    if text.trim().is_empty() || is_other {
        return Err(wrong());
    }
    let mut has_formula = false;
    for (_, cells) in Records::new(text) {
        let cells = cells.map_err(|_| wrong())?;
        let is_formula = |cell: &String| cell.starts_with(['=', '+', '-', '@', '\t', '\r']);
        has_formula |= cells.iter().any(is_formula);
    }
    Ok(has_formula)
}

/// Whether a terminal shows the text as it is.
fn is_harmless(text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    let mut parts = text.split(['\n', '\t']);
    parts.all(|part| terminal::escape(part) == part)
}

/// How many rows the file has after its first line, or what is wrong with it.
fn check_upload(text: &str) -> Result<usize, Error> {
    let refuse = |why: &str| Err(Error::Operational(format!("the file {why}")));
    if text.len() > LARGEST {
        return refuse(&format!(
            "is larger than {LARGEST} bytes, the most that one upload can have"
        ));
    }
    if text.contains('\0') {
        return refuse("is not a text");
    }
    let mut records = Records::new(text);
    let columns = match records.next() {
        None => return refuse("is empty"),
        Some((line, Err(why))) => {
            return refuse(&format!(
                "is no CSV: there is a mistake in line {line}: {why}"
            ));
        }
        Some((_, Ok(cells))) => cells,
    };
    let mut rows = 0;
    for (line, cells) in records {
        rows += 1;
        let why = match cells {
            Ok(cells) if cells.len() == columns.len() => {
                if !is_sample(&columns, &cells) {
                    continue;
                }
                "it is the sample row of the template; replace it with a prompt of your own, or remove it".into()
            }
            Ok(cells) => format!(
                "its number of cells is {}, and the first line names {}; a cell with a comma has to be in \
                 double quotes",
                cells.len(),
                columns.len()
            ),
            Err(why) => why,
        };
        return refuse(&format!("has a mistake in row {rows} (line {line}): {why}"));
    }
    if rows == 0 {
        return refuse("has no rows after its first line");
    }
    Ok(rows)
}

/// Whether a row is exactly the sample of the template. What it has for the properties of the set is not known.
fn is_sample(columns: &[String], cells: &[String]) -> bool {
    SAMPLE.iter().all(|(column, sample)| {
        let mut row = columns.iter().zip(cells);
        row.any(|(name, cell)| name == column && cell == sample)
    })
}
