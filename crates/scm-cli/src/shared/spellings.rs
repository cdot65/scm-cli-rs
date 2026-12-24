//! Both spellings of a shared command, at the end of its help (ADR 0002).

use clap::Command;

use crate::resource::with_note;

/// Adds to the help of each shared command and group how to type it in each domain. `root` is the finished `scm`
/// tree. The text is the same in both domains, because the command is.
///
/// What is shared comes from the tree: whatever both domains have under the same name. The grammar test makes sure
/// that this is the same command. So in an area that also has parts of one product, such as `network`, the area and
/// its shared resources name both spellings, and the other parts do not. The first such area needs a sentence of its
/// own here for the group, because its commands are not all the same, and its own way in `scm-cli-reference`.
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

/// `path` is the words after the domain, each with a space before it.
fn add_to_children(firewalls: &mut Command, sase: &mut Command, path: &str) {
    for here in firewalls.get_subcommands_mut() {
        let mut others = sase.get_subcommands_mut();
        let Some(there) = others.find(|other| other.get_name() == here.get_name()) else {
            continue;
        };
        let path = format!("{path} {}", here.get_name());
        add_to_children(here, there, &path);
        let commands = if here.has_subcommands() {
            "commands"
        } else {
            "command"
        };
        let note = format!(
            "The same {commands}: `scm firewalls{path}`, `scm sase{path}`.\n\
             The folder decides what it touches, not the domain."
        );
        for command in [here, there] {
            *command = with_note(std::mem::take(command), &note);
        }
    }
}
