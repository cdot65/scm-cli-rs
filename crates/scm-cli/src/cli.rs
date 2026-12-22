//! The command tree, the global flags and which code runs for which command.

use clap::builder::PossibleValue;
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::error::Error;
use crate::output::Format;

pub(crate) const VERSION: &str = "version";
const OUTPUT: &str = "output";
const QUIET: &str = "quiet";
const DEBUG: &str = "debug";
const TENANT: &str = "tenant";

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
/// adds its own [`Command`] in [`command`] and its own arm in [`dispatch`].
const NOT_AVAILABLE_YET: &[Domain] = &[
    domain("airs", "Prisma AIRS"),
    domain("sase", "Prisma Access"),
    Domain {
        name: "firewalls",
        short: Some("ngfw"),
        about: "Firewalls",
    },
    Domain {
        name: "browser",
        short: Some("seb"),
        about: "Prisma Access Browser",
    },
    domain("dlp", "Enterprise DLP"),
    domain("iam", "Identity and access management"),
    domain("tenancy", "Tenants in the cloud"),
    domain("subscription", "Subscriptions"),
    domain("incidents", "Incidents"),
    domain("tenant", "Registered tenants on this machine"),
    domain("doctor", "Check that this machine is set up to use scm"),
    domain("workflows", "Tasks of several steps"),
];

/// The whole `scm` command tree.
#[must_use]
pub fn command() -> Command {
    Command::new("scm")
        // Usage always says `scm`, whatever the file is called (ADR 0001).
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
        .args(global_flags())
        .subcommands(NOT_AVAILABLE_YET.iter().map(placeholder))
}

fn global_flags() -> [Arg; 4] {
    [
        Arg::new(OUTPUT)
            .long("output")
            .value_name("FORMAT")
            .value_parser([
                PossibleValue::new("pretty"),
                PossibleValue::new("table"),
                PossibleValue::new("json"),
            ])
            .default_value("pretty")
            .global(true)
            .help("How to print data"),
        Arg::new(QUIET)
            .long("quiet")
            .action(ArgAction::SetTrue)
            .global(true)
            .help("Print only data and errors, not status messages"),
        Arg::new(DEBUG)
            .long("debug")
            .action(ArgAction::SetTrue)
            .global(true)
            .help("Write a debug trace (not available yet)"),
        Arg::new(TENANT)
            .long("tenant")
            .value_name("NAME")
            .global(true)
            .help("Use this registered tenant for this command"),
    ]
}

/// Accepts anything after the name, so every command of the domain gets the same answer.
fn placeholder(domain: &Domain) -> Command {
    Command::new(domain.name)
        .visible_aliases(domain.short)
        .about(format!("{} (not available yet)", domain.about))
        .allow_external_subcommands(true)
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

pub(crate) fn dispatch(matches: &ArgMatches) -> Result<(), Error> {
    // Clap requires a command and reports its full name, never what was typed.
    let name = matches.subcommand_name().unwrap_or_default();
    Err(Error::Usage(format!("`scm {name}` is not available yet")))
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

    #[test]
    fn only_domains_that_have_not_landed_are_unavailable() {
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
