//! Development tool, never shipped: writes the docs site's command reference from the command tree.
//!
//! `cargo run --package scm-cli-reference` replaces everything in `docs-site/docs/commands`. The
//! tests fail when the committed pages differ from what it would write.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use clap::Command;
use clap::error::ErrorKind;

const DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs-site/docs/commands");

/// File name to content.
type Pages = BTreeMap<String, String>;

fn main() -> Result<(), Box<dyn Error>> {
    let pages = pages(&scm_cli::command())?;
    let directory = Path::new(DIRECTORY);
    // Also removes the page of a command that is gone.
    if directory.exists() {
        fs::remove_dir_all(directory)?;
    }
    fs::create_dir_all(directory)?;
    for (name, content) in &pages {
        fs::write(directory.join(name), content)?;
    }
    eprintln!("wrote {} page(s) to docs-site/docs/commands", pages.len());
    Ok(())
}

/// An overview, a page for each command directly under `scm` that is available, and one for each area of shared
/// configuration.
fn pages(root: &Command) -> Result<Pages, Box<dyn Error>> {
    // Clap fills in the tree it parses with, so parse with one copy and read the other.
    let mut parser = root.clone();
    let mut pages = Pages::new();
    let mut index = front_matter("Overview", "Every scm command, and which ones work.");
    index.push_str(
        "# Command reference\n\n\
         These pages show the text that `--help` prints for each command. A command that is not \
         available yet answers `--help` only; anything else stops with exit code 2.\n\n\
         | Command | Status |\n|---|---|\n",
    );
    let shared = shared(root);
    let own = own_parts(root, &shared);
    for command in visible(root) {
        let name = command.get_name();
        if !scm_cli::is_available(command) {
            index.push_str(&format!("| `scm {name}` | Not available yet |\n"));
            continue;
        }
        index.push_str(&format!("| [`scm {name}`]({name}.md) | Available |\n"));
        let mut page = Page {
            text: front_matter(
                &format!("scm {name}"),
                &format!("Every command under scm {name}."),
            ),
            domains: vec![name],
            shared: Vec::new(),
            own: own.clone(),
        };
        if SHARING.contains(&name) {
            page.shared = shared.iter().map(|area| area.get_name()).collect();
        }
        page.text.push_str(&format!("# `scm {name}`\n"));
        page.add_command(&mut parser, command, &mut Vec::new())?;
        pages.insert(format!("{name}.md"), page.text);
    }
    for command in shared {
        let name = command.get_name();
        let mut page = Page {
            text: front_matter(
                &format!("Shared {name}"),
                &format!("{name} in scm firewalls and scm sase, which are the same commands."),
            ),
            domains: SHARING.to_vec(),
            shared: Vec::new(),
            own: own.clone(),
        };
        let mut path = vec![name];
        page.text.push_str(&format!(
            "# {}\n\n\
             Both domains have the same commands. The help here is that of `scm firewalls`.\n",
            page.spellings(&path)
        ));
        if page.has_own_parts(name) {
            page.text.push_str(
                "\nWhat only one of them has is on its page: [`scm firewalls`](firewalls.md), [`scm sase`](sase.md).\n",
            );
            page.add_commands_in(&mut parser, command, &mut path)?;
        } else {
            page.add_command(&mut parser, command, &mut path)?;
        }
        pages.insert(shared_page(name), page.text);
    }
    index.push_str(&format!(
        "\n## `scm`\n\n{}",
        block(&help(&mut parser, &[])?)
    ));
    pages.insert("index.md".into(), index);
    Ok(pages)
}

/// The domains that have shared configuration (ADR 0002).
const SHARING: [&str; 2] = ["firewalls", "sase"];

/// What is directly under both of them: areas, and commands without an area. The grammar test makes sure that
/// both have the same there, but for the parts that it has registered for one product.
fn shared(root: &Command) -> Vec<&Command> {
    let [Some(firewalls), Some(sase)] = SHARING.map(|name| root.find_subcommand(name)) else {
        return Vec::new();
    };
    let is_shared = |here: &&Command| visible(sase).any(|c| c.get_name() == here.get_name());
    visible(firewalls).filter(is_shared).collect()
}

/// What only one domain has in a shared area, as the name of the area and its own.
fn own_parts<'a>(root: &'a Command, shared: &[&'a Command]) -> Vec<[&'a str; 2]> {
    let mut own = Vec::new();
    for area in shared {
        let [Some(firewalls), Some(sase)] = SHARING.map(|domain| {
            let domain = root.find_subcommand(domain)?;
            domain.find_subcommand(area.get_name())
        }) else {
            continue;
        };
        for (here, there) in [(firewalls, sase), (sase, firewalls)] {
            let names = visible(here).map(Command::get_name);
            let names = names.filter(|name| !visible(there).any(|c| c.get_name() == *name));
            own.extend(names.map(|name| [area.get_name(), name]));
        }
    }
    own
}

fn shared_page(name: &str) -> String {
    format!("shared-{name}.md")
}

struct Page<'a> {
    text: String,
    /// The domains that have the commands on this page.
    domains: Vec<&'a str>,
    /// What is directly under the domain and has a page for both domains.
    shared: Vec<&'a str>,
    /// See [`own_parts`].
    own: Vec<[&'a str; 2]>,
}

impl<'a> Page<'a> {
    /// Adds `command` and every command under it. `path` is its words after the domain. The heading of `command` is
    /// there already.
    fn add_command(
        &mut self,
        parser: &mut Command,
        command: &'a Command,
        path: &mut Vec<&'a str>,
    ) -> Result<(), Box<dyn Error>> {
        if !scm_cli::is_available(command) {
            self.text.push_str("\nNot available yet.\n");
            return Ok(());
        }
        let help = self.help(parser, path)?;
        self.text.push_str(&format!("\n{}", block(&help)));
        self.add_commands_in(parser, command, path)
    }

    /// Adds every command under `command`. In a shared area, the shared page leaves out what only one domain has, and
    /// the page of a domain has nothing else.
    fn add_commands_in(
        &mut self,
        parser: &mut Command,
        command: &'a Command,
        path: &mut Vec<&'a str>,
    ) -> Result<(), Box<dyn Error>> {
        let is_domain_page = path.first().is_some_and(|area| self.shared.contains(area));
        let is_shared_page = self.domains.len() > 1;
        for subcommand in visible(command) {
            let name = subcommand.get_name();
            path.push(name);
            let is_own = self.own.iter().any(|own| own[..] == path[..]);
            if path.len() == 2 && (is_domain_page && !is_own || is_shared_page && is_own) {
                path.pop();
                continue;
            }
            let heading = self.spellings(path);
            self.text.push_str(&format!("\n## {heading}\n"));
            if path.len() == 1 && self.has_own_parts(name) {
                self.text.push_str(&format!(
                    "\nWhat `scm firewalls` and `scm sase` share is in [Shared {name}]({}).\n",
                    shared_page(name)
                ));
                self.add_command(parser, subcommand, path)?;
            } else if path.len() == 1 && self.shared.contains(&name) {
                self.text.push_str(&format!(
                    "\nThe same in `scm firewalls` and `scm sase`: [Shared {name}]({}).\n",
                    shared_page(name)
                ));
            } else {
                self.add_command(parser, subcommand, path)?;
            }
            path.pop();
        }
        Ok(())
    }

    fn has_own_parts(&self, area: &str) -> bool {
        self.own.iter().any(|[of, _]| *of == area)
    }

    fn spellings(&self, path: &[&str]) -> String {
        let path = path.join(" ");
        let domains = self.domains.iter();
        let spellings =
            domains.map(|domain| format!("`{}`", format!("scm {domain} {path}").trim()));
        spellings.collect::<Vec<_>>().join(", ")
    }

    /// The help in the first domain, which has to say the same in the others. That of an area with parts of one
    /// product does not, so it is only on the pages of the domains.
    fn help(&self, parser: &mut Command, path: &[&str]) -> Result<String, Box<dyn Error>> {
        let mut helps = Vec::new();
        for domain in &self.domains {
            helps.push(help(parser, &[&[*domain], path].concat())?);
        }
        let first = helps.swap_remove(0);
        let plain = |help: &str| help.replace("scm sase ", "scm firewalls ");
        if helps.iter().any(|help| plain(help) != plain(&first)) {
            let spellings = self.spellings(path);
            return Err(format!(
                "the help of {spellings} differs, and a shared page has only one of them"
            )
            .into());
        }
        Ok(first)
    }
}

fn visible(command: &Command) -> impl Iterator<Item = &Command> {
    command.get_subcommands().filter(|c| !c.is_hide_set())
}

/// What `scm <path> --help` prints.
fn help(parser: &mut Command, path: &[&str]) -> Result<String, Box<dyn Error>> {
    let args = ["scm"].iter().chain(path).chain(&["--help"]);
    match parser.try_get_matches_from_mut(args) {
        Err(error) if error.kind() == ErrorKind::DisplayHelp => Ok(error.to_string()),
        _ => Err(format!("`scm {} --help` does not print help", path.join(" ")).into()),
    }
}

/// Help in a code block, so that the site shows it unchanged.
fn block(help: &str) -> String {
    format!("```text\n{help}```\n")
}

fn front_matter(title: &str, description: &str) -> String {
    format!(
        "---\n\
         # Generated by `cargo run --package scm-cli-reference`. Do not edit.\n\
         title: {title}\n\
         description: {description}\n\
         ---\n\n"
    )
}

#[cfg(test)]
mod tests {
    use clap::Arg;

    use super::*;

    /// `scm` as it is, plus a domain with one command that works, one that does not and one that
    /// is hidden.
    fn with_a_domain() -> Command {
        // The real tree marks its placeholders, so borrow one instead of imitating it.
        let placeholder = scm_cli::command().find_subcommand("dlp").unwrap().clone();
        let list = Command::new("list")
            .about("List <things> in {braces}")
            .arg(Arg::new("limit").long("limit").value_name("N"));
        scm_cli::command().subcommand(
            Command::new("example")
                .about("An example")
                .subcommand_required(true)
                .subcommand(Command::new("things").subcommand(list))
                .subcommand(placeholder.name("later"))
                .subcommand(Command::new("concealed").hide(true)),
        )
    }

    #[test]
    fn the_committed_reference_is_up_to_date() {
        let mut committed = Pages::new();
        for entry in fs::read_dir(DIRECTORY).unwrap() {
            let entry = entry.unwrap();
            committed.insert(
                entry.file_name().into_string().unwrap(),
                fs::read_to_string(entry.path()).unwrap(),
            );
        }
        assert!(
            committed == pages(&scm_cli::command()).unwrap(),
            "docs-site/docs/commands is out of date; run `cargo run --package scm-cli-reference` \
             and commit the result"
        );
    }

    #[test]
    fn a_placeholder_is_listed_as_not_available_and_has_no_page() {
        let pages = pages(&with_a_domain()).unwrap();

        assert!(pages["index.md"].contains("| `scm dlp` | Not available yet |\n"));
        assert!(!pages.contains_key("dlp.md"));
    }

    #[test]
    fn a_command_that_works_is_shown_with_the_help_it_prints() {
        let mut root = with_a_domain();
        let pages = pages(&root).unwrap();
        let help = root
            .try_get_matches_from_mut(["scm", "example", "things", "list", "--help"])
            .unwrap_err()
            .to_string();

        assert!(help.contains("--limit <N>"));
        assert!(pages["index.md"].contains("| [`scm example`](example.md) | Available |\n"));
        assert!(pages["example.md"].contains(&format!(
            "## `scm example things list`\n\n```text\n{help}```\n"
        )));
    }

    #[test]
    fn a_placeholder_inside_a_domain_is_shown_as_not_available() {
        let pages = pages(&with_a_domain()).unwrap();

        assert!(pages["example.md"].contains("## `scm example later`\n\nNot available yet.\n"));
        assert!(!pages["example.md"].contains("Usage: scm example later"));
    }

    #[test]
    fn hidden_commands_are_left_out() {
        for page in pages(&with_a_domain()).unwrap().values() {
            assert!(!page.contains("concealed"));
        }
    }

    /// `scm` with a command added to the group at `path`.
    fn with_command(path: &[&str], command: Command) -> Command {
        fn add(group: Command, path: &[&str], command: Command) -> Command {
            match path {
                [] => group.subcommand(command),
                [name, rest @ ..] => group.mut_subcommand(name, |c| add(c, rest, command)),
            }
        }
        add(scm_cli::command(), path, command)
    }

    #[test]
    fn no_help_text_is_there_twice() {
        let pages = pages(&scm_cli::command()).unwrap();
        let mut seen = BTreeMap::new();
        for (name, page) in &pages {
            for block in page.split("```text\n").skip(1) {
                let (help, _) = block.split_once("```").unwrap();
                // The domain that was typed makes no other text.
                let help = help.replace("scm sase", "scm firewalls");
                if let Some(other) = seen.insert(help.clone(), name) {
                    panic!("{other} and {name} both have:\n{help}");
                }
            }
        }
        assert!(!seen.is_empty());
    }

    #[test]
    fn a_shared_area_has_one_page_and_both_domains_link_to_it() {
        let mut root = scm_cli::command();
        let pages = pages(&root).unwrap();
        let help = root
            .try_get_matches_from_mut(["scm", "firewalls", "objects", "tags", "list", "--help"])
            .unwrap_err();

        let shared = &pages["shared-objects.md"];
        assert!(shared.contains("\ntitle: Shared objects\n"));
        assert!(shared.contains("\n# `scm firewalls objects`, `scm sase objects`\n"));
        assert!(shared.contains(&format!(
            "## `scm firewalls objects tags list`, `scm sase objects tags list`\n\n\
             ```text\n{help}```\n"
        )));
        for domain in ["firewalls", "sase"] {
            let page = &pages[&format!("{domain}.md")];
            // The heading stays, so that links to it still work.
            let link = format!(
                "## `scm {domain} objects`\n\nThe same in `scm firewalls` and `scm sase`: [Shared objects](shared-objects.md).\n"
            );
            assert!(page.contains(&link), "{page}");
            assert!(!page.contains("objects tags"), "{page}");
        }
    }

    #[test]
    fn a_part_of_one_product_stays_on_the_page_of_its_domain() {
        let operations = Command::new("operations").subcommand(Command::new("list"));
        let pages = pages(&with_command(&["firewalls"], operations)).unwrap();

        assert!(pages["firewalls.md"].contains("Usage: scm firewalls operations list"));
        assert!(!pages.contains_key("shared-operations.md"));
        assert!(!pages["sase.md"].contains("operations"));
    }

    /// The help of the area lists other commands in each domain, so it is on the page of each, with what only that one
    /// has. The shared page has the rest.
    #[test]
    fn a_shared_area_with_a_part_of_one_product_is_split() {
        for (domain, other) in [("firewalls", "sase"), ("sase", "firewalls")] {
            let own = Command::new("own").subcommand(Command::new("list").about("Only here"));
            let pages = pages(&with_command(&[domain, "objects"], own)).unwrap();

            let page = &pages[&format!("{domain}.md")];
            let link = format!(
                "## `scm {domain} objects`\n\nWhat `scm firewalls` and `scm sase` share is in [Shared objects](shared-objects.md).\n"
            );
            assert!(page.contains(&link), "{page}");
            assert!(page.contains(&format!("Usage: scm {domain} objects [OPTIONS] <COMMAND>")));
            assert!(page.contains(&format!("## `scm {domain} objects own list`\n")));
            assert!(!page.contains("objects tags list"), "{page}");

            let page = &pages[&format!("{other}.md")];
            assert!(page.contains(&format!("Usage: scm {other} objects [OPTIONS] <COMMAND>")));
            assert!(!page.contains("objects own"), "{page}");

            let page = &pages["shared-objects.md"];
            assert!(page.contains("\n## `scm firewalls objects tags`, `scm sase objects tags`\n"));
            assert!(!page.contains("objects own"), "{page}");
            assert!(!page.contains(" objects [OPTIONS]"), "{page}");
            assert!(page.contains("(firewalls.md)") && page.contains("(sase.md)"));
        }
    }

    /// Deeper than that needs another split. Until there is one, nothing may be left out without a word.
    #[test]
    fn a_shared_resource_with_a_part_of_one_product_is_an_error() {
        for domain in SHARING {
            let own = Command::new("own").about("Only here");
            let root = with_command(&[domain, "objects", "tags"], own);
            let error = pages(&root).unwrap_err();
            assert!(
                error.to_string().contains("`scm sase objects tags`"),
                "{error}"
            );
        }
    }

    #[test]
    fn a_domain_with_only_placeholders_is_not_called_available() {
        let placeholder = scm_cli::command().find_subcommand("dlp").unwrap().clone();
        let root = scm_cli::command()
            .subcommand(Command::new("example").subcommand(placeholder.name("later")));

        let pages = pages(&root).unwrap();

        assert!(pages["index.md"].contains("| `scm example` | Not available yet |\n"));
        assert!(!pages.contains_key("example.md"));
    }
}
