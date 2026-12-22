//! Old wordings stop with an error that names their new form (DESIGN section 5). Nothing old keeps
//! working silently.

use std::ffi::OsString;

use clap::Command;

use crate::error::Error;

/// The migration guide in the repository, until the docs site is published (DESIGN section 8).
const MIGRATION_GUIDE: &str =
    "https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs-site/docs/migration.md";

struct Moved {
    /// The first words of a prisma-airs-cli command, without the program name. The longest match wins.
    old: &'static [&'static str],
    /// The commands that replace them.
    new: &'static [&'static str],
}

/// Each domain adds its own entries here when it lands.
const MOVED: &[Moved] = &[
    Moved {
        old: &["strata"],
        new: &["firewalls", "sase"],
    },
    Moved {
        old: &["strata", "objects"],
        new: &["firewalls objects", "sase objects"],
    },
    Moved {
        old: &["strata", "network", "zones"],
        new: &["firewalls network zones"],
    },
    Moved {
        old: &["strata", "deployment"],
        new: &["sase deployment"],
    },
    Moved {
        old: &["strata", "incidents"],
        new: &["incidents"],
    },
    Moved {
        old: &["strata", "operations", "commit"],
        new: &["firewalls commit", "sase commit"],
    },
    Moved {
        old: &["strata", "operations", "jobs"],
        new: &["firewalls jobs", "sase jobs"],
    },
    Moved {
        old: &["runtime", "dlp"],
        new: &["dlp"],
    },
    Moved {
        old: &["scopes"],
        new: &["iam scopes"],
    },
    // These three are still right without `airs`.
    Moved {
        old: &["airs", "browser"],
        new: &["browser"],
    },
    Moved {
        old: &["airs", "tenancy"],
        new: &["tenancy"],
    },
    Moved {
        old: &["airs", "subscription"],
        new: &["subscription"],
    },
    Moved {
        old: &["tenant", "create"],
        new: &["tenant add"],
    },
    Moved {
        old: &["tenant", "delete"],
        new: &["tenant remove"],
    },
    Moved {
        old: &["workflows", "strata-deploy"],
        new: &["workflows deploy"],
    },
];

/// How every command of the Python CLI began. None of them is a domain.
const PYTHON_VERBS: &[&str] = &["show", "set", "delete", "load", "backup"];

/// The error for `args` if they are an old wording. It repeats only words from the tables above.
pub(crate) fn find(root: &Command, args: &[OsString]) -> Option<Error> {
    let words = command_words(root, args);
    if let Some(moved) = longest_match(&words) {
        return Some(Error::Usage(format!(
            "`{}` from prisma-airs-cli is now `scm {}`\nMigration guide: {MIGRATION_GUIDE}",
            moved.old.join(" "),
            moved.new.join("` or `scm "),
        )));
    }
    if words
        .first()
        .is_some_and(|word| PYTHON_VERBS.contains(word))
    {
        return Some(Error::Usage(format!(
            "commands no longer start with a verb; they are now `scm <domain> <area> <resource> \
             <verb>`\nMigration guide: {MIGRATION_GUIDE}"
        )));
    }
    None
}

/// `airs X` was also typed as `scm X`, so an old wording may follow a leading `airs`.
fn longest_match(words: &[&str]) -> Option<&'static Moved> {
    let inside_airs = words.strip_prefix(&["airs"]).unwrap_or(words);
    MOVED
        .iter()
        .filter(|moved| words.starts_with(moved.old) || inside_airs.starts_with(moved.old))
        .max_by_key(|moved| moved.old.len())
}

/// The words that name the command: everything but the root's own flags, up to the first argument
/// that is something else.
fn command_words<'a>(root: &Command, args: &'a [OsString]) -> Vec<&'a str> {
    let mut words = Vec::new();
    let mut args = args.iter().map_while(|arg| arg.to_str());
    while let Some(arg) = args.next() {
        if !arg.starts_with('-') {
            words.push(arg);
            continue;
        }
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };
        let known = root.get_arguments().find(|known| {
            name.strip_prefix("--")
                .is_some_and(|name| known.get_long() == Some(name))
        });
        match known {
            Some(flag) if flag.get_action().takes_values() && value.is_none() => {
                args.next();
            }
            Some(_) => {}
            // It may take a value, which must not be read as a command word.
            None => break,
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_new_form_starts_with_a_domain() {
        let root = crate::command();
        for moved in MOVED {
            assert!(!moved.new.is_empty());
            for new in moved.new {
                let domain = new.split(' ').next().unwrap();
                assert!(root.find_subcommand(domain).is_some(), "{new}");
                let words: Vec<&str> = new.split(' ').collect();
                assert!(longest_match(&words).is_none(), "{new} is itself old");
            }
        }
    }

    #[test]
    fn the_migration_guide_is_a_page_of_the_docs_site() {
        let page = MIGRATION_GUIDE
            .strip_prefix("https://git.cdot.io/cdot.io/scm-cli-rs/src/branch/main/docs-site/")
            .unwrap();
        let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs-site");
        assert!(site.join(page).is_file(), "{page}");
    }

    #[test]
    fn no_domain_is_an_old_wording() {
        for domain in crate::command().get_subcommands() {
            assert!(!PYTHON_VERBS.contains(&domain.get_name()));
            assert!(longest_match(&[domain.get_name()]).is_none());
        }
    }
}
