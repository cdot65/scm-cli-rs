//! The AIRS shortcut: started as `airs`, the program is already inside the airs domain (ADR 0001,
//! DESIGN section 4).
//!
//! Its root is made from the `scm` tree, and what was typed is then run as the `scm` command it
//! stands for. So a command cannot differ between the two names.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use clap::{ArgMatches, Command};

use crate::error::Error;
use crate::old_wordings;

const AIRS: &str = "airs";

/// The commands of `scm` that `airs` also reaches. No area of the airs domain may have one of these
/// names, nor that of any other domain; `tests/grammar` checks it.
const FORWARDED: [&str; 5] = ["dlp", "tenant", "doctor", "iam", "workflows"];

/// The name the program was started under.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Scm,
    Airs,
}

impl Program {
    /// `path` is the program's first argument, which the caller may have left out. Only the exact
    /// base name `airs` is the shortcut.
    #[must_use]
    pub fn started_as(path: Option<&OsString>) -> Self {
        match path.and_then(|path| Path::new(path).file_name()) {
            Some(name) if name == OsStr::new(AIRS) => Self::Airs,
            _ => Self::Scm,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Scm => "scm",
            Self::Airs => AIRS,
        }
    }

    /// How to type a command under this name. `command` is its words after `scm`. What `airs` does
    /// not reach is still an `scm` command.
    #[must_use]
    pub fn spell(self, command: &str) -> String {
        let domain = command.split(' ').next().unwrap_or_default();
        match self {
            Self::Airs if domain == AIRS => command.to_owned(),
            Self::Airs if FORWARDED.contains(&domain) => format!("{AIRS} {command}"),
            _ => format!("scm {command}"),
        }
    }
}

/// The root of `airs`: the airs domain of `scm`, with the flags of `scm` and the forwarded commands.
pub(crate) fn root(scm: &Command) -> Command {
    let forwarded = || {
        scm.get_subcommands()
            .filter(|command| FORWARDED.contains(&command.get_name()))
            .cloned()
    };
    // Clap has one list of commands per help text, so the second list is the help of a command that
    // has only these, and they are hidden from the first.
    let list = Command::new("From scm")
        .disable_help_subcommand(true)
        .help_template("{subcommands}")
        .subcommands(forwarded())
        .render_help();
    scm.find_subcommand(AIRS)
        .cloned()
        .unwrap_or_else(|| Command::new(AIRS))
        .bin_name(AIRS)
        .disable_help_subcommand(true)
        .args(scm.get_arguments().cloned())
        .subcommands(forwarded().map(|command| command.hide(true)))
        .after_help(format!("From scm:\n{list}"))
}

/// The error for `args` if they name a domain that `airs` does not reach.
pub(crate) fn find_other_domain(scm: &Command, args: &[OsString]) -> Option<Error> {
    let words = old_wordings::command_words(scm, args);
    let domain = scm.find_subcommand(words.first()?)?.get_name();
    if domain == AIRS {
        return Some(Error::Usage(
            "`airs` is already inside the airs domain; leave out the second `airs`".into(),
        ));
    }
    (!FORWARDED.contains(&domain)).then(|| {
        Error::Usage(format!(
            "`{domain}` is not part of `airs`; use `scm {domain}`"
        ))
    })
}

/// The arguments of the `scm` command that `args` stand for. `matches` is what [`root`] made of them.
pub(crate) fn scm_args(args: &[OsString], matches: &ArgMatches) -> Vec<OsString> {
    let mut args = args.to_vec();
    let forwarded = matches.subcommand().is_some_and(|(name, command)| {
        // A placeholder takes any word after `--` as an external command, even a forwarded name.
        // Clap keeps the arguments of an external command under the empty id.
        let external = command.ids().any(|id| id.as_str().is_empty());
        FORWARDED.contains(&name) && !external
    });
    if !forwarded {
        // Right after the program's name, because the global flags may also follow the domain.
        args.insert(1, AIRS.into());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_is_well_formed() {
        root(&crate::command()).debug_assert();
    }

    #[test]
    fn every_forwarded_command_exists() {
        for name in FORWARDED {
            assert!(crate::command().find_subcommand(name).is_some(), "{name}");
        }
    }

    /// A caller can start a program without even its name.
    #[test]
    fn without_a_name_the_program_is_scm() {
        assert!(Program::started_as(None) == Program::Scm);
        assert!(Program::started_as(Some(&OsString::new())) == Program::Scm);
        let nothing = crate::execute(crate::command(), &[], |_| Ok(()));
        assert_eq!(nothing.unwrap_err().exit_code(), 2);
    }

    /// Nothing is known to be secret this early, so this uses commands that are named like one.
    #[test]
    fn an_error_from_airs_shows_no_secret() {
        const SECRET: &str = "unit-secret-airs";
        crate::redact::learn(SECRET).unwrap();
        let fail = |_: &ArgMatches| Err(Error::Operational(format!("not {SECRET}")));
        let scm = |airs: Command| {
            crate::command()
                .mut_subcommand(AIRS, |_| airs)
                .subcommand(Command::new(SECRET))
        };
        let area = Command::new("area").subcommand(Command::new("list"));
        let areas = Command::new(AIRS)
            .subcommand_required(true)
            .subcommands([area, Command::new("unit-secret-airs-area")]);
        for (typed, expected) in [
            (
                &[AIRS, SECRET][..],
                "`[redacted]` is not part of `airs`; use `scm [redacted]`",
            ),
            (&[AIRS], "commands: area, [redacted]-area"),
            (&[AIRS, "area", "list"], "not [redacted]"),
        ] {
            let args: Vec<OsString> = typed.iter().map(OsString::from).collect();
            let error = crate::execute(scm(areas.clone()), &args, fail).unwrap_err();
            let shown = error.to_string();
            assert!(shown.contains(expected), "{typed:?}: {shown}");
            assert!(!shown.contains(SECRET), "{typed:?}: {shown}");
        }
    }
}
