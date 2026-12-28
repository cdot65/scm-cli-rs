//! What was matched in an incident or a report. It is private, and the name of its field is not known for incidents:
//! no real one was seen. So whatever the documents of the vendor do not name counts as content. It is taken out of
//! every answer, and only the command `content` can show it.

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::Client;
use serde_json::{Map, Value};

use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Format, Output};
use crate::redact::PRIVATE;
use crate::resource::{Failure, NewFile, Resource, hide_suspects};
use crate::shortcut::Program;
use crate::terminal;

/// A field that the vendor documents, with the names of what is in it if that is an object or a list of objects.
pub(super) type Known = (&'static str, &'static [&'static str]);

/// An item with marks in the place of its content, and the content by its JSON Pointers.
pub(super) struct Parted {
    pub(super) item: Value,
    pub(super) content: Map<String, Value>,
}

pub(super) fn part(mut item: Value, known: &[Known]) -> Parted {
    let mut content = Map::new();
    for (name, value) in item.as_object_mut().into_iter().flatten() {
        let at = format!("/{}", escaped(name));
        match known.iter().find(|(known, _)| known == name) {
            Some((_, [])) if is_simple(value) => {}
            Some((_, inside)) if !inside.is_empty() && !value.is_null() => match value {
                Value::Object(fields) => part_inside(fields, &at, inside, &mut content),
                Value::Array(list) => {
                    for (number, one) in list.iter_mut().enumerate() {
                        let at = format!("{at}/{number}");
                        match one {
                            Value::Object(fields) => part_inside(fields, &at, inside, &mut content),
                            other => take(other, at, &mut content),
                        }
                    }
                }
                other => take(other, at, &mut content),
            },
            _ => take(value, at, &mut content),
        }
    }
    Parted { item, content }
}

fn part_inside(
    fields: &mut Map<String, Value>,
    at: &str,
    known: &[&str],
    content: &mut Map<String, Value>,
) {
    for (name, value) in fields {
        if !known.contains(&name.as_str()) || !is_simple(value) {
            take(value, format!("{at}/{}", escaped(name)), content);
        }
    }
}

fn take(value: &mut Value, at: String, content: &mut Map<String, Value>) {
    let is_empty = match &*value {
        Value::Null => true,
        Value::Array(list) => list.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    };
    if !is_empty {
        content.insert(at, std::mem::replace(value, PRIVATE.into()));
    }
}

/// Whether there is nothing in `value` that could have a name of its own.
fn is_simple(value: &Value) -> bool {
    match value {
        Value::Object(_) => false,
        Value::Array(list) => !list.iter().any(|one| one.is_array() || one.is_object()),
        _ => true,
    }
}

fn escaped(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

const HELP: &str = "\
What was matched is private: it can have card numbers, names and other parts of a file in it, also if the service masks \
the match itself. Without `--show-content` or `--to-file`, this says only whether there is any. The file is JSON, is new \
and only you can read it.

No real one was seen yet. So `content` has every field of the answer that the documents of the vendor do not name, by its \
place in the answer, and that can be more than what was matched.";

pub(super) fn command(one: &str) -> Command {
    Command::new("content")
        .about(format!(
            "Say whether the service has the matched content of one {one}, or show it"
        ))
        .args([
            flags::item(),
            Arg::new("show-content")
                .long("show-content")
                .action(ArgAction::SetTrue)
                .help("Show the matched content"),
            flags::to_file().conflicts_with("show-content"),
        ])
        .after_help(HELP)
}

/// Runs `content` for the item that was typed. `read` gets its ID and asks for the item with its content, which has
/// the ID at `key`.
pub(super) fn show(
    program: Program,
    matches: &ArgMatches,
    resource: &Resource<Client>,
    key: (&'static str, &'static str),
    read: impl AsyncFnOnce(Client, String) -> Result<Parted, Failure>,
) -> Result<(), Error> {
    let (heading, key) = key;
    // Before the request, so that a path that does not work costs nothing.
    let file = matches.get_one::<PathBuf>("to-file").map(|path| {
        NewFile::for_data(
            path,
            "`--show-content` shows the content on standard output",
        )
    });
    let file = file.transpose()?;
    let (id, content) = resource.on_items(program, matches, async |client, found| {
        let id = found[0][key].as_str().unwrap_or_default().to_owned();
        let Parted { item, content } = read(client, id.clone()).await?;
        if !item[key]
            .as_str()
            .is_some_and(|own| own.eq_ignore_ascii_case(&id))
        {
            return Err(Error::Operational(
                "the service answered with another one than the one asked for".into(),
            ));
        }
        Ok((id, content))
    })?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    const NONE: &str = "the service sent no matched content";
    let has_content = !content.is_empty();
    let mut shown = Map::from_iter([
        (key.to_owned(), id.into()),
        ("has_content".to_owned(), has_content.into()),
    ]);

    if let Some(file) = file {
        if !has_content {
            return Err(Error::Operational(format!("{NONE}, so there is no file")));
        }
        shown.insert("content".into(), content.into());
        // As it is: whoever reads the file wants to know what was really sent.
        let path = file.save(format!("{:#}\n", Value::from(shown)))?;
        output.status(&format!("wrote the content to {}", path.display()));
        return Ok(());
    }

    let mut columns = vec![
        Column::owned(heading.to_owned(), format!("/{key}"), None),
        Column::new("Has content", "/has_content"),
    ];
    let is_asked = matches.get_flag("show-content");
    let is_long = terminal::is_too_long(&Value::from(content.clone()).to_string());
    if is_asked && has_content {
        columns.push(Column::new("Content", "/content"));
        shown.insert("content".into(), content.into());
    }
    output.item(&columns, &hide_suspects(&shown.into()))?;
    if !has_content {
        output.status(NONE);
    } else if !is_asked {
        output.status(
            "the content is not shown, because it may be private; `--show-content` shows it, and `--to-file` writes it \
             to a new file that only you can read",
        );
    } else if is_long && globals.format != Format::Json {
        output.status("a very long text is cut; `--to-file` writes all of it");
    }
    Ok(())
}
