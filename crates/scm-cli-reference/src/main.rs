//! Development tool, never shipped: writes the docs site's command reference from the command tree.
//!
//! `cargo run --package scm-cli-reference` replaces everything in `docs-site/docs/commands`, and the page of the
//! guide that lists what `scm` supports. The tests fail when the committed pages differ from what it would write.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use clap::Command;
use clap::error::ErrorKind;

const DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs-site/docs/commands");

const SUPPORTED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/guide/10-supported-commands.md"
);

/// File name to content.
type Pages = BTreeMap<String, String>;

fn main() -> Result<(), Box<dyn Error>> {
    let root = scm_cli::command();
    let pages = pages(&root)?;
    let directory = Path::new(DIRECTORY);
    // Also removes the page of a command that is gone.
    if directory.exists() {
        fs::remove_dir_all(directory)?;
    }
    fs::create_dir_all(directory)?;
    for (name, content) in &pages {
        fs::write(directory.join(name), content)?;
    }
    fs::write(SUPPORTED, supported(&root))?;
    eprintln!(
        "wrote {} page(s) to docs-site/docs/commands, and docs/guide/10-supported-commands.md",
        pages.len()
    );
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

/// The page of the guide that lists every resource with its verbs, in one table for each area.
fn supported(root: &Command) -> String {
    let shared = shared(root);
    let own = own_parts(root, &shared);
    let mut domains = String::new();
    let mut areas = String::new();
    let mut missing = Vec::new();
    let (mut total, mut twice) = (0, 0);
    let mut shared_areas = String::new();
    for area in &shared {
        let name = area.get_name();
        let mut rows = Vec::new();
        list(area, format!("scm {} {name}", SHARING[0]), &mut rows);
        rows.retain(|row| !is_own(&own, &row.path));
        // A command directly in the area can be of one product too.
        for row in &mut rows {
            if row.path == format!("scm {} {name}", SHARING[0]) {
                row.verbs.retain(|verb| !own.contains(&[name, *verb]));
            }
        }
        rows.retain(|row| row.commands() > 0);
        twice += rows.iter().map(Row::commands).sum::<usize>();
        shared_areas.push_str(&format!("\n### Shared `{name}`\n\n"));
        shared_areas.push_str(&table(&rows, &format!("shared-{name}")));
    }
    for domain in visible(root) {
        let name = domain.get_name();
        if !scm_cli::is_available(domain) {
            missing.push(format!("`scm {name}`"));
            continue;
        }
        let mut rows = Vec::new();
        list(domain, format!("scm {name}"), &mut rows);
        let commands: usize = rows.iter().map(Row::commands).sum();
        total += commands;
        let about = about(domain);
        domains.push_str(&format!("| `scm {name}` | {about} | {commands} |\n"));
        let is_sharing = SHARING.contains(&name);
        let is_shared = |row: &Row| {
            let area = row.path.split(' ').nth(2);
            let has_own_verbs = row.path.split(' ').count() == 3 && !row.verbs.is_empty();
            is_sharing
                && !has_own_verbs
                && !is_own(&own, &row.path)
                && shared.iter().any(|shared| Some(shared.get_name()) == area)
        };
        // What stands directly under the domain is shared too, if it is in the list above.
        for row in &mut rows {
            if is_sharing && row.path == format!("scm {name}") {
                row.verbs
                    .retain(|verb| !shared.iter().any(|shared| shared.get_name() == *verb));
            }
            for area in shared.iter().map(|area| area.get_name()) {
                if is_sharing && row.path == format!("scm {name} {area}") {
                    row.verbs.retain(|verb| own.contains(&[area, *verb]));
                }
            }
        }
        rows.retain(|row| !is_shared(row) && row.commands() > 0);
        let only = if is_sharing { "Only in" } else { "All of" };
        areas.push_str(&format!("\n## {only} `scm {name}`\n"));
        // A domain without areas has one resource in each, and one table for all.
        let is_flat = rows
            .windows(2)
            .all(|two| area_of(&two[0].path) != area_of(&two[1].path));
        if is_flat {
            areas.push_str(&format!("\n{}", table(&rows, name)));
            continue;
        }
        while !rows.is_empty() {
            let area = area_of(&rows[0].path);
            let (here, others) = rows.into_iter().partition(|row| area_of(&row.path) == area);
            rows = others;
            areas.push_str(&match area {
                Some(area) => format!("\n### `scm {name} {area}`\n\n"),
                None => "\n".into(),
            });
            areas.push_str(&table(&here, name));
        }
    }
    let different = total - twice;
    let missing = match missing.join(", ") {
        none if none.is_empty() => String::new(),
        missing => format!(
            "**Not available yet:** {missing}. Every command there stops with exit code 2.\n\n"
        ),
    };
    format!(
        "<!-- Written by `cargo run --package scm-cli-reference`. Do not edit. -->\n\n\
         # 10. Supported commands\n\n\
         Everything that `scm` can do today, by domain and area. A program writes this page from the command tree, and \
         a test\nfails if it is out of date. For the flags of a command, add `--help` to it, or open the reference \
         under its table.\n\n\
         | Domain | What it is for | Commands |\n|---|---|---|\n{domains}\n\
         These are {total} commands. {twice} of them are the same in `scm firewalls` and `scm sase`, so {different} \
         are different\nones.\n\n\
         {missing}\"Supported\" means that the command works against a server in the tests. \
         [Page 9](09-mistakes-and-open-points.md#what-was-tried-with-a-real-tenant)\nsays what was tried with a real \
         tenant.\n\n\
         ## In both `scm firewalls` and `scm sase`\n\n\
         Type `sase` in place of `firewalls` if you like: it is the same command. The folder decides what it touches.\n\
         {shared_areas}{areas}"
    )
}

/// A group of commands, such as a resource, or one command that is in no such group.
struct Row<'a> {
    path: String,
    about: String,
    /// The commands directly in it. A command that stands alone has none.
    verbs: Vec<&'a str>,
    is_command: bool,
}

impl Row<'_> {
    fn commands(&self) -> usize {
        self.verbs.len() + usize::from(self.is_command)
    }
}

/// Adds a row for each group in `command` that has commands directly in it.
fn list<'a>(command: &'a Command, path: String, rows: &mut Vec<Row<'a>>) {
    let below = || visible(command).filter(|c| scm_cli::is_available(c));
    let is_group = |c: &&Command| visible(c).next().is_some();
    let verbs = below().filter(|c| !is_group(c)).map(Command::get_name);
    let row = Row {
        about: about(command),
        verbs: verbs.collect(),
        is_command: visible(command).next().is_none(),
        path: path.clone(),
    };
    if row.commands() > 0 {
        rows.push(row);
    }
    for group in below().filter(is_group) {
        list(group, format!("{path} {}", group.get_name()), rows);
    }
}

fn about(command: &Command) -> String {
    let about = command.get_about().map(ToString::to_string);
    let mut about = about
        .unwrap_or_default()
        .replace('|', "\\|")
        .replace('<', "\\<");
    let aliases: Vec<_> = command.get_visible_aliases().collect();
    if !aliases.is_empty() {
        about.push_str(&format!(". Short: `{}`", aliases.join("`, `")));
    }
    about
}

/// Whether `path` is in a part of a shared area that only one product has.
fn is_own(own: &[[&str; 2]], path: &str) -> bool {
    let words: Vec<_> = path.split(' ').skip(2).take(2).collect();
    own.iter().any(|own| own[..] == words[..])
}

/// The word after the domain, if there is one.
fn area_of(path: &str) -> Option<String> {
    path.split(' ').nth(2).map(Into::into)
}

fn table(rows: &[Row], page: &str) -> String {
    let mut table = String::from("| Command | What it is | Verbs |\n|---|---|---|\n");
    for Row {
        path, about, verbs, ..
    } in rows
    {
        let verbs = verbs.join("`, `");
        let verbs = if verbs.is_empty() {
            "none, it is one command".into()
        } else {
            format!("`{verbs}`")
        };
        table.push_str(&format!("| `{path}` | {about} | {verbs} |\n"));
    }
    format!("{table}\n[All flags](../../docs-site/docs/commands/{page}.md)\n")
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

    /// A command that is still to come, which `scm` itself has none of now.
    fn placeholder() -> Command {
        let command = Command::new("planned").about("Planned (not available yet)");
        let command = command.allow_external_subcommands(true);
        assert!(!scm_cli::is_available(&command));
        command
    }

    /// `scm` as it is, plus a domain with one command that works, one that does not and one that
    /// is hidden.
    fn with_a_domain() -> Command {
        let placeholder = placeholder();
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
    fn the_committed_list_of_supported_commands_is_up_to_date() {
        assert!(
            fs::read_to_string(SUPPORTED).unwrap() == supported(&scm_cli::command()),
            "docs/guide/10-supported-commands.md is out of date; run `cargo run --package scm-cli-reference` and \
             commit the result"
        );
    }

    #[test]
    fn the_list_of_supported_commands_has_each_command_and_no_placeholder() {
        let page = supported(&with_a_domain());

        assert!(
            page.contains("| `scm example things` |  | `list` |\n"),
            "{page}"
        );
        assert!(!page.contains("later") && !page.contains("concealed"));
        assert!(page.contains("| `scm doctor` |"));
        // Shared configuration is there once, and what only one product has is with that product.
        assert!(!page.contains("| `scm sase objects tags` |"));
        let (both, only) = page.split_once("\n## Only in").unwrap();
        assert!(both.contains("| `scm firewalls objects tags` |"));
        assert!(both.contains("| `scm firewalls commit` |"));
        assert!(only.contains("| `scm firewalls setup devices` |"));
        assert!(only.contains("| `scm sase ztna connectors` |"));
    }

    #[test]
    fn a_command_of_one_product_in_a_shared_area_is_listed_with_that_product() {
        for domain in SHARING {
            let only_here = Command::new("only-here").about("Only here");
            let page = supported(&with_command(&[domain, "objects"], only_here));

            let (both, only) = page.split_once("\n## Only in").unwrap();
            assert!(!both.contains("only-here"), "{domain}");
            let row = only.lines().find(|line| line.contains("`only-here`"));
            let row = row.unwrap_or_else(|| panic!("not listed for {domain}"));
            assert!(row.starts_with(&format!("| `scm {domain} objects` |")));
        }
    }

    /// The slides group the resources by hand, so they cannot be written by this tool. In a block with `data-lists`,
    /// each `<code data-c>` names what comes after that path: a resource, or a group of them.
    #[test]
    fn the_slides_name_every_supported_command() {
        let root = scm_cli::command();
        let page = supported(&root);
        let mut listed = Vec::new();
        for line in page.lines().filter(|line| line.starts_with("| `scm ")) {
            let cells: Vec<_> = line.split(" | ").collect();
            // The table of the domains has a number there.
            let Some(verbs) = cells
                .get(2)
                .filter(|cell| !cell.starts_with(char::is_numeric))
            else {
                continue;
            };
            let path = cells[0].trim_start_matches("| ").trim_matches('`');
            let verbs: Vec<_> = verbs.split('`').skip(1).step_by(2).collect();
            if verbs.is_empty() {
                listed.push(path.to_string());
            }
            listed.extend(verbs.iter().map(|verb| format!("{path} {verb}")));
        }
        let slides = Path::new(SUPPORTED).with_file_name("presentation.html");
        let slides = fs::read_to_string(slides).unwrap();
        let mut shown = Vec::new();
        for block in slides.split("data-lists=\"").skip(1) {
            let (path, block) = block.split_once('"').unwrap();
            let block = block.split("</section>").next().unwrap();
            for name in block.split("<code data-c>").skip(1) {
                shown.push(format!("{path} {}", name.split_once('<').unwrap().0));
            }
        }
        assert!(!shown.is_empty());
        let covers =
            |shown: &str, path: &str| path == shown || path.starts_with(&format!("{shown} "));
        for shown in &shown {
            assert!(
                listed.iter().any(|path| covers(shown, path)),
                "docs/guide/presentation.html names `{shown}`, which scm does not have"
            );
        }
        for path in listed {
            assert!(
                shown.iter().any(|shown| covers(shown, &path)),
                "docs/guide/presentation.html does not name `{path}` in its command reference"
            );
        }
    }

    #[test]
    fn a_placeholder_is_listed_as_not_available_and_has_no_page() {
        let pages = pages(&with_a_domain().subcommand(placeholder())).unwrap();

        assert!(pages["index.md"].contains("| `scm planned` | Not available yet |\n"));
        assert!(!pages.contains_key("planned.md"));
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
        let own = Command::new("own").subcommand(Command::new("list"));
        let pages = pages(&with_command(&["firewalls"], own)).unwrap();

        assert!(pages["firewalls.md"].contains("Usage: scm firewalls own list"));
        assert!(!pages.contains_key("shared-own.md"));
        assert!(!pages["sase.md"].contains("scm sase own"));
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
        let root = scm_cli::command()
            .subcommand(Command::new("example").subcommand(placeholder().name("later")));

        let pages = pages(&root).unwrap();

        assert!(pages["index.md"].contains("| `scm example` | Not available yet |\n"));
        assert!(!pages.contains_key("example.md"));
    }
}
