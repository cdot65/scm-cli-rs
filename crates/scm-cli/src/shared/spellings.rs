//! Both spellings of a shared command, at the end of its help (ADR 0002).

use std::ffi::OsString;

use clap::Command;

use crate::error::Error;
use crate::old_wordings::command_words;
use crate::resource::with_note;

/// Adds to the help of each shared command and group how to type it in each domain. `root` is the finished `scm`
/// tree. The text is the same in both domains, because the command is.
///
/// What is shared comes from the tree: whatever both domains have under the same name. The grammar test makes sure
/// that this is the same command. The last sentence depends on whether the command takes a folder.
///
/// An area can also have parts of one product, such as the devices of `setup`. Its text then names those and where they
/// are, and they themselves get none.
#[must_use]
pub fn name_both_spellings(mut root: Command) -> Command {
    let (mut firewalls, mut sase) = (None, None);
    for domain in root.get_subcommands_mut() {
        match domain.get_name() {
            "firewalls" => firewalls = Some(domain),
            "sase" => sase = Some(domain),
            _ => {}
        }
    }
    if let (Some(firewalls), Some(sase)) = (firewalls, sase) {
        add_to_children(firewalls, sase, "");
    }
    root
}

/// `path` is the words after the domain, each with a space before it. Says whether every shared command below takes a
/// folder.
fn add_to_children(firewalls: &mut Command, sase: &mut Command, path: &str) -> bool {
    let mut all_take_folder = true;
    for here in firewalls.get_subcommands_mut() {
        let mut others = sase.get_subcommands_mut();
        let Some(there) = others.find(|other| other.get_name() == here.get_name()) else {
            continue;
        };
        let path = format!("{path} {}", here.get_name());
        let (commands, takes_folder) = if here.has_subcommands() {
            ("commands", add_to_children(here, there, &path))
        } else {
            let takes_folder = here.get_arguments().any(|arg| arg.get_id() == "folder");
            ("command", takes_folder)
        };
        all_take_folder &= takes_folder;
        let scope = if takes_folder {
            "The folder decides what it touches, not the domain."
        } else {
            "What it touches does not depend on the domain."
        };
        let own = [
            only_in("firewalls", here, there, &path),
            only_in("sase", there, here, &path),
        ]
        .concat();
        let same = if own.is_empty() {
            format!("The same {commands}")
        } else {
            format!("{own}The other commands are the same")
        };
        let note = format!("{same}: `scm firewalls{path}`, `scm sase{path}`.\n{scope}");
        for command in [here, there] {
            *command = with_note(std::mem::take(command), &note);
        }
    }
    all_take_folder
}

/// Names what only `here`, a group in `domain`, has beside what is shared.
fn only_in(domain: &str, here: &Command, there: &Command, path: &str) -> String {
    let own = here.get_subcommands().filter(|c| !has(there, c));
    let own: Vec<String> = own.map(|c| format!("`{}`", c.get_name())).collect();
    if own.is_empty() {
        return String::new();
    }
    format!("Only `scm {domain}{path}` has {}. ", own.join(", "))
}

fn has(group: &Command, command: &Command) -> bool {
    let mut commands = group.get_subcommands();
    commands.any(|other| other.get_name() == command.get_name())
}

/// The error for `args` if they name a part of one product under the other domain. It has only words of the tree.
pub(crate) fn only_in_other_domain(root: &Command, args: &[OsString]) -> Option<Error> {
    let words = command_words(root, args);
    let (domain, words) = words.split_first()?;
    let domain = root.find_subcommand(domain)?.get_name();
    let other = match domain {
        "firewalls" => "sase",
        "sase" => "firewalls",
        _ => return None,
    };
    let mut here = root.find_subcommand(domain)?;
    let mut there = root.find_subcommand(other)?;
    let mut path = format!("scm {other}");
    for word in words {
        there = there.find_subcommand(word)?;
        path = format!("{path} {}", there.get_name());
        let Some(inner) = here.find_subcommand(word) else {
            return Some(Error::Usage(format!(
                "only `scm {other}` has this: use `{path}`"
            )));
        };
        here = inner;
    }
    None
}
