//! Turns clap's errors into messages that never repeat what was typed, because any argument may be a
//! secret. Clap's own text does repeat it, so this uses only the parts that come from the command
//! tree: the definition of a known argument, accepted values, suggestions and the usage line.

use clap::error::{ContextKind, ContextValue, ErrorKind};

use crate::error::Error;
use crate::shortcut::Program;

pub(crate) fn describe(program: Program, error: &clap::Error) -> Error {
    // A common first command, for which clap would suggest an unrelated name.
    if names(error, ContextKind::InvalidSubcommand) == ["help"] {
        return Error::Usage(format!(
            "there is no `help` command; use `{} --help`, or add `--help` to any command",
            program.name()
        ));
    }
    // For these kinds clap sets the argument from its definition, such as `--output <FORMAT>`.
    // For any other kind it may be the text that was typed.
    let known_argument = || names(error, ContextKind::InvalidArg).join("`, `");
    let mut message = match error.kind() {
        ErrorKind::InvalidSubcommand => "unknown command".into(),
        ErrorKind::MissingSubcommand => "a command is required".into(),
        ErrorKind::UnknownArgument => "unexpected argument".into(),
        ErrorKind::InvalidUtf8 => "an argument is not valid UTF-8".into(),
        ErrorKind::MissingRequiredArgument => format!("`{}` is required", known_argument()),
        ErrorKind::ArgumentConflict => format!(
            "`{}` is given more than once or cannot be used with the other arguments",
            known_argument()
        ),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            format!("invalid or missing value for `{}`", known_argument())
        }
        ErrorKind::NoEquals
        | ErrorKind::TooFewValues
        | ErrorKind::TooManyValues
        | ErrorKind::WrongNumberOfValues => {
            format!("wrong number of values for `{}`", known_argument())
        }
        _ => "the arguments are not valid".into(),
    };

    // Clap does not list these. Its own error for a number that is not among them repeats what was typed.
    if error.kind() == ErrorKind::ValueValidation && known_argument() == "--days <N>" {
        message.push_str("\n  accepted values: whole numbers from 1");
    }
    if error.kind() == ErrorKind::ValueValidation && known_argument().ends_with(" <TIME>") {
        message.push_str(
            "\n  accepted values: a date and time with its offset from UTC, such as 2026-03-01T00:00:00Z",
        );
    }
    if error.kind() == ErrorKind::ValueValidation && known_argument() == "--tag <KEY=VALUE>" {
        message.push_str("\n  accepted values: <key>=<value>");
    }
    if error.kind() == ErrorKind::ValueValidation && known_argument() == "--timeout <SECONDS>" {
        message.push_str("\n  accepted values: whole numbers from 1 to 3600");
    }
    if error.kind() == ErrorKind::ValueValidation && known_argument() == "--transition <DURATION>" {
        message.push_str(
            "\n  accepted values: a whole number up to 9999 with its unit, `m` for minutes, `h` for hours or `d` \
             for days, such as 30m, 2h or 7d, and at least 30m",
        );
    }
    if error.kind() == ErrorKind::ValueValidation && known_argument().ends_with(" <NUMBER>") {
        message.push_str(
            "\n  accepted values: a number such as 12.5, with up to 15 digits and neither an exponent nor a comma",
        );
    }
    // `prisma-airs-cli` took both, and the flags won.
    let others = names(error, ContextKind::PriorArg);
    let is_file = |arg: &str| arg == "--file <PATH>";
    let is_flag = |arg: &&str| arg.starts_with("--") && !is_file(arg);
    let has_file = is_file(&known_argument()) || others.iter().any(|arg| is_file(arg));
    let has_flag = is_flag(&known_argument().as_str()) || others.iter().any(is_flag);
    if error.kind() == ErrorKind::ArgumentConflict && has_file && has_flag {
        message.push_str("\n  put what the other flags say into the file of `--file`");
    }
    let of_labels = match known_argument().as_str() {
        "--label <KEY=VALUE>" => {
            "<key>=<value>, where the key has up to 128 and the value up to 256"
        }
        "--key <KEY>" => "up to 128",
        _ => "",
    };
    if error.kind() == ErrorKind::ValueValidation && !of_labels.is_empty() {
        message.push_str(&format!(
            "\n  accepted values: {of_labels} letters, digits, `-` and `_`"
        ));
    }
    for (kind, label) in [
        (ContextKind::ValidSubcommand, "commands"),
        (ContextKind::ValidValue, "accepted values"),
    ] {
        let accepted = names(error, kind);
        if !accepted.is_empty() {
            message.push_str(&format!("\n  {label}: {}", accepted.join(", ")));
        }
    }
    for kind in [
        ContextKind::SuggestedSubcommand,
        ContextKind::SuggestedArg,
        ContextKind::SuggestedValue,
    ] {
        let similar = names(error, kind);
        if !similar.is_empty() {
            message.push_str(&format!("\n  did you mean `{}`?", similar.join("` or `")));
        }
    }
    if let Some(ContextValue::StyledStr(usage)) = error.get(ContextKind::Usage) {
        message.push_str(&format!("\n\n{usage}"));
    }
    message.push_str("\n\nFor more information, try `--help`.");
    Error::Usage(message)
}

fn names(error: &clap::Error, kind: ContextKind) -> Vec<&str> {
    match error.get(kind) {
        Some(ContextValue::String(name)) => vec![name],
        Some(ContextValue::Strings(names)) => names.iter().map(String::as_str).collect(),
        _ => Vec::new(),
    }
}
