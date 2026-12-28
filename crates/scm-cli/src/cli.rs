//! The command tree, the global flags and which code runs for which command.

use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::error::Error;
use crate::flags::{self, DEBUG, OUTPUT, QUIET, TENANT};
use crate::output::Format;
use crate::shortcut::Program;
use crate::{
    airs, doctor, firewalls, iam, incidents, sase, shared, subscription, tenant, workflows,
};

pub(crate) const VERSION: &str = "version";

struct Domain {
    name: &'static str,
    short: Option<&'static str>,
    about: &'static str,
}

const fn domain(name: &'static str, about: &'static str) -> Domain {
    Domain {
        name,
        short: None,
        about,
    }
}

/// The domains in DESIGN section 2 that have not landed. A domain that lands leaves this list and
/// adds its own [`Command`] in [`command`] and its own arm in [`dispatch`]. It then has only
/// the areas with a command that works.
const NOT_AVAILABLE_YET: &[Domain] = &[
    Domain {
        name: "browser",
        short: Some("seb"),
        about: "Prisma Access Browser",
    },
    domain("dlp", "Enterprise DLP"),
];

/// The whole `scm` command tree.
#[must_use]
pub fn command() -> Command {
    let root =
        Command::new("scm")
            // Usage says `scm` whatever the file is called; only `airs` has a root of its own (ADR 0001).
            .bin_name("scm")
            .about("One command line for everything managed through Strata Cloud Manager")
            .disable_help_subcommand(true)
            .subcommand_required(true)
            .arg(
                Arg::new(VERSION)
                    .long("version")
                    .short('V')
                    .action(ArgAction::SetTrue)
                    .help("Print the version; takes no other arguments"),
            )
            .args(flags::global())
            .subcommands([
                iam::area().command(),
                incidents::resource().command(),
                subscription::area().command(),
                tenant::command(),
                doctor::command(),
                workflows::command(),
                airs::area().command(),
                sase::area().command(),
                firewalls::area().command(),
            ])
            .subcommands(NOT_AVAILABLE_YET.iter().map(|domain| {
                placeholder(domain.name, domain.about).visible_aliases(domain.short)
            }));
    shared::name_both_spellings(root)
}

/// A domain, or a command in one, that is still to come. It accepts any words after the name, so that
/// they get the same answer.
pub(crate) fn placeholder(name: &'static str, about: &str) -> Command {
    Command::new(name)
        .about(not_available_yet(about))
        .allow_external_subcommands(true)
}

/// How help marks what is still to come.
pub(crate) fn not_available_yet(about: &str) -> String {
    format!("{about} (not available yet)")
}

/// Whether `command`, or any command under it, does something yet.
///
/// Only a placeholder accepts commands it does not know, so that setting identifies one.
#[must_use]
pub fn is_available(command: &Command) -> bool {
    if command.is_allow_external_subcommands_set() {
        return false;
    }
    !command.has_subcommands() || command.get_subcommands().any(is_available)
}

pub(crate) fn dispatch(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    match matches.subcommand() {
        Some(("iam", matches)) => iam::area().run(program, matches),
        Some(("incidents", matches)) => incidents::resource().run(program, matches),
        Some(("subscription", matches)) => subscription::area().run(program, matches),
        Some(("airs", matches)) => airs::area().run(program, matches),
        Some(("sase", matches)) => sase::area().run(program, matches),
        Some(("firewalls", matches)) => firewalls::area().run(program, matches),
        Some(("tenant", matches)) => tenant::run(program, matches),
        Some(("doctor", matches)) => doctor::run(program, matches),
        Some(("workflows", matches)) => workflows::run(program, matches),
        // Clap requires a command and reports its full name, never what was typed.
        other => Err(not_available(program, other.map_or("", |(name, _)| name))),
    }
}

/// The answer of a placeholder. `command` is its words after `scm`.
pub(crate) fn not_available(program: Program, command: &str) -> Error {
    Error::Usage(format!("`{}` is not available yet", program.spell(command)))
}

/// The global flags, which may be written before or after the command.
#[derive(Clone)]
pub struct Globals {
    pub format: Format,
    pub quiet: bool,
    pub debug: bool,
    pub tenant: Option<String>,
}

impl Globals {
    /// Reads the flags from the matches of the command that runs (the innermost one), where clap
    /// collects them from every level.
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        Self {
            format: match matches.get_one::<String>(OUTPUT).map(String::as_str) {
                Some("json") => Format::Json,
                Some("table") => Format::Table,
                _ => Format::Pretty,
            },
            quiet: matches.get_flag(QUIET),
            debug: matches.get_flag(DEBUG),
            tenant: matches.get_one::<String>(TENANT).cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globals(args: &[&str]) -> Globals {
        let root = command().subcommand(Command::new("area").subcommand(Command::new("list")));
        let matches = root.try_get_matches_from(args).unwrap();
        let (_, area) = matches.subcommand().unwrap();
        Globals::from_matches(area.subcommand().unwrap().1)
    }

    #[test]
    fn the_tree_is_well_formed() {
        command().debug_assert();
    }

    /// Commands with code of their own find an item as `get` does.
    #[test]
    fn every_command_on_an_item_says_once_how_it_can_be_named() {
        fn check(resource: &Command, path: &str) -> usize {
            let help = |command: &Command| {
                let help = command.get_after_help();
                help.map(ToString::to_string).unwrap_or_default()
            };
            let has = |command: &Command, id: &str| {
                let mut args = command.get_arguments();
                args.any(|arg| arg.get_id() == id)
            };
            let mut found = 0;
            for command in resource.get_subcommands() {
                found += check(command, &format!("{path} {}", command.get_name()));
            }
            let Some(get) = resource.find_subcommand("get") else {
                return found;
            };
            let get = help(get);
            let notes = [
                "The item can also be given by its slug.",
                "a name finds only",
                "ID changes with every change",
            ];
            for note in notes.into_iter().filter(|note| get.contains(note)) {
                // One with a window of its own says itself where it looks for the item.
                let commands = resource.get_subcommands();
                for command in commands.filter(|command| !has(command, "days")) {
                    let times = help(command).matches(note).count();
                    let expected = usize::from(has(command, "item"));
                    assert_eq!(times, expected, "{path} {}: {note}", command.get_name());
                    found += times;
                }
            }
            found
        }
        assert!(check(&crate::command(), "scm") > 0);
    }

    #[test]
    fn only_domains_without_a_command_that_works_are_unavailable() {
        for domain in command().get_subcommands() {
            let planned = NOT_AVAILABLE_YET
                .iter()
                .any(|planned| planned.name == domain.get_name());
            assert_eq!(is_available(domain), !planned, "{}", domain.get_name());
        }
        assert!(is_available(&Command::new("landed")));
    }

    #[test]
    fn global_flags_mean_the_same_at_every_level() {
        for args in [
            "scm --output table --quiet --debug --tenant lab area list",
            "scm area --output table --quiet --debug --tenant lab list",
            "scm area list --output table --quiet --debug --tenant lab",
            "scm --quiet --output table area --tenant lab list --debug",
        ] {
            let globals = globals(&args.split(' ').collect::<Vec<_>>());
            assert!(globals.format == Format::Table, "{args}");
            assert!(globals.quiet && globals.debug, "{args}");
            assert_eq!(globals.tenant.as_deref(), Some("lab"), "{args}");
        }
    }

    #[test]
    fn global_flags_have_defaults() {
        let globals = globals(&["scm", "area", "list"]);
        assert!(globals.format == Format::Pretty);
        assert!(!globals.quiet && !globals.debug);
        assert_eq!(globals.tenant, None);
    }
}
