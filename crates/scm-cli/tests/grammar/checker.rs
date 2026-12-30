//! Walks a command tree and reports every break of the common grammar (ADR 0003, DESIGN section 3).

use std::collections::BTreeMap;
use std::fmt;

use clap::{Arg, Command};
use scm_cli::flags;

use crate::registry::{
    BANNED_COMMANDS, BANNED_FLAGS, DOMAINS, FIREWALLS_ONLY, Item, Registry, SASE_ONLY,
    SINGLETON_VERBS, VERBS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Domain,
    Verb,
    Item,
    CommonFlag,
    BeforeVerb,
    BannedSpelling,
    ShortName,
    Help,
    SharedConfiguration,
    BothSpellings,
    Registration,
    AirsShortcut,
}

#[derive(Debug)]
pub struct Violation {
    /// The full command, such as `scm iam roles list`.
    pub path: String,
    pub rule: Rule,
    pub message: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {:?}: {}", self.path, self.rule, self.message)
    }
}

/// Every violation in the tree under `root`, hidden commands included. `root` is the tree as it was
/// defined: clap adds commands and flags of its own to one that has parsed arguments.
pub fn check(root: &Command, registry: &Registry) -> Vec<Violation> {
    let mut checker = Checker {
        root: root.get_name(),
        registry,
        common: common_flags(),
        violations: Vec::new(),
    };
    checker.domains(root);
    checker.global_flags(root);
    checker.command(root, "");
    checker.shared_configuration(root);
    checker.registered_resources(root);
    checker.airs_shortcut(root);
    checker.violations
}

struct Checker<'a> {
    root: &'a str,
    registry: &'a Registry,
    common: Vec<Arg>,
    violations: Vec<Violation>,
}

impl Checker<'_> {
    /// `path` is the command's words without the root, as in the registry.
    fn report(&mut self, path: &str, rule: Rule, message: impl Into<String>) {
        self.violations.push(Violation {
            path: join(self.root, path),
            rule,
            message: message.into(),
        });
    }

    fn domains(&mut self, root: &Command) {
        for domain in DOMAINS {
            if root.get_subcommands().all(|c| c.get_name() != *domain) {
                self.report(domain, Rule::Domain, "this domain is missing");
            }
        }
        for command in root.get_subcommands() {
            if !DOMAINS.contains(&command.get_name()) {
                self.report(
                    command.get_name(),
                    Rule::Domain,
                    "not a domain in DESIGN section 2",
                );
            }
        }
    }

    fn global_flags(&mut self, root: &Command) {
        for flag in flags::global() {
            if root
                .get_arguments()
                .all(|arg| arg.get_id() != flag.get_id())
            {
                self.report(
                    "",
                    Rule::CommonFlag,
                    format!("the global flag `--{}` is missing", flag.get_id()),
                );
            }
        }
    }

    fn command(&mut self, command: &Command, path: &str) {
        if command
            .get_about()
            .is_none_or(|about| about.to_string().trim().is_empty())
        {
            self.report(path, Rule::Help, "it has no help text");
        }
        self.names(command, path);
        for flag in command.get_arguments().filter(|arg| !arg.is_positional()) {
            self.flag(flag, path);
        }
        if command.has_subcommands() {
            self.group(command, path);
        } else if !path.is_empty() && !is_placeholder(command) {
            self.leaf(command, path);
        }
        for subcommand in command.get_subcommands() {
            self.command(subcommand, &join(path, subcommand.get_name()));
        }
    }

    fn names(&mut self, command: &Command, path: &str) {
        let name = command.get_name();
        // A flag such as `-S` or `--sync` can also stand for a command.
        let flag_names = command
            .get_long_flag()
            .into_iter()
            .chain(command.get_all_long_flag_aliases());
        let other_names: Vec<&str> = command.get_all_aliases().chain(flag_names).collect();
        for spelling in [name].iter().chain(&other_names) {
            if BANNED_COMMANDS.contains(spelling) || spelling.starts_with("bulk-") {
                self.report(
                    path,
                    Rule::BannedSpelling,
                    format!("`{spelling}` is banned"),
                );
            }
        }
        for alias in command.get_all_aliases() {
            if !self.registry.short_names.contains(&(name, alias)) {
                self.report(
                    path,
                    Rule::ShortName,
                    format!("`{alias}` is not an agreed short name for `{name}`"),
                );
            }
        }
        if command.get_long_flag().is_some()
            || command.get_short_flag().is_some()
            || command.get_all_long_flag_aliases().next().is_some()
            || command.get_all_short_flag_aliases().next().is_some()
        {
            self.report(
                path,
                Rule::ShortName,
                "a command cannot be written as a flag",
            );
        }
    }

    fn flag(&mut self, flag: &Arg, path: &str) {
        let name = flag.get_long().unwrap_or(flag.get_id().as_str());
        let aliases = flag.get_all_aliases().unwrap_or_default();
        for spelling in [name].iter().chain(&aliases) {
            if BANNED_FLAGS.contains(spelling) {
                self.report(
                    path,
                    Rule::BannedSpelling,
                    format!("`--{spelling}` is banned"),
                );
            }
        }
        for alias in &aliases {
            self.report(
                path,
                Rule::ShortName,
                format!("`--{name}` has a second name, `--{alias}`"),
            );
        }
        let letters = flag
            .get_short()
            .into_iter()
            .chain(flag.get_all_short_aliases().unwrap_or_default());
        for letter in letters {
            if !self.registry.short_flags.contains(&(name, letter)) {
                self.report(
                    path,
                    Rule::ShortName,
                    format!("`-{letter}` is not an agreed letter for `--{name}`"),
                );
            }
        }

        let id = flag.get_id();
        let is = |common: &&Arg| {
            common.get_id() == id
                || common.get_id() == name
                || aliases.iter().any(|a| common.get_id() == *a)
        };
        // The setting of a registered tenant, not where a command acts.
        let own_region = flags::own_region();
        let is_setting = ["tenant add", "tenant update"].contains(&path);
        // On these verbs, `--name` is the name that the item gets.
        let new_name = flags::new_name();
        let names_the_item = ["create", "update"].contains(&last_word(path));
        let common = match self.common.iter().find(is) {
            Some(common) if common.get_id() == "name" && names_the_item => Some(&new_name),
            Some(common) if common.get_id() == "region" && is_setting => Some(&own_region),
            common => common,
        };
        let Some(common) = common else {
            return;
        };
        let common_name = common.get_id().to_string();
        let mut common = common.clone();
        if self.registry.repeated.contains(&(path, &common_name)) {
            common = match common_name.as_str() {
                "folder" => flags::folders(),
                "device" => flags::devices(),
                _ => common,
            };
        }
        let mut is_right = true;
        if common_name == "days" {
            // Each API takes other numbers, and each command has a default of its own.
            let takes = flag.get_value_parser();
            if takes.possible_values().is_some() {
                common = flags::days(&["1"], "1");
            }
            is_right = takes.type_id() == common.get_value_parser().type_id()
                && !flag.get_default_values().is_empty();
            common = common
                .value_parser(takes.clone())
                .default_values(flag.get_default_values().iter().cloned());
        }
        let mut differences = differences(flag, &common);
        if !is_right {
            differences.push("numbers of days".into());
        }
        if !differences.is_empty() {
            self.report(
                path,
                Rule::CommonFlag,
                format!(
                    "`--{name}` is not `--{common_name}` as scm_cli::flags defines it: different {}",
                    differences.join(", ")
                ),
            );
        } else if flag.is_global_set() && !path.is_empty() {
            self.report(
                path,
                Rule::CommonFlag,
                format!("only the root defines the global flag `--{name}`"),
            );
        }
    }

    fn group(&mut self, command: &Command, path: &str) {
        let name = command.get_name();
        if item_of(self.registry, name).is_some() {
            self.report(
                path,
                Rule::Verb,
                format!("the verb `{name}` has commands after it"),
            );
        }
        if self.registry.tasks.contains(&path) {
            self.report(path, Rule::Verb, "a task has no commands after it");
        }
        for arg in command.get_arguments() {
            if !(path.is_empty() && is_root_flag(arg)) {
                self.report(
                    path,
                    Rule::BeforeVerb,
                    format!("`{}` belongs on the commands under this one", arg.get_id()),
                );
            }
        }
        if command.is_allow_external_subcommands_set() {
            self.report(path, Rule::Verb, "it accepts commands it does not know");
        }
        if !command.is_subcommand_required_set() {
            self.report(path, Rule::Verb, "it can be run without a verb");
        }
    }

    fn leaf(&mut self, command: &Command, path: &str) {
        if command.is_allow_external_subcommands_set() {
            self.report(
                path,
                Rule::Verb,
                "it accepts commands it does not know, but it is not a bare placeholder",
            );
        }
        if self.registry.tasks.contains(&path) {
            return;
        }
        let name = command.get_name();
        let Some(mut item) = item_of(self.registry, name) else {
            self.report(
                path,
                Rule::Verb,
                format!("`{name}` is not a verb or a registered action"),
            );
            return;
        };
        let resource = path.rsplit_once(' ').map_or("", |(resource, _)| resource);
        let is_everyday = VERBS.iter().any(|(verb, _)| *verb == name);
        if self.registry.singletons.contains(&resource) {
            if is_everyday && !SINGLETON_VERBS.contains(&name) {
                self.report(
                    path,
                    Rule::Verb,
                    format!("a singleton has no `{name}`, because it is always exactly one item"),
                );
            }
            item = Item::No;
        } else if name == "get" && self.registry.selected.contains(&resource) {
            item = Item::Optional;
        }
        // `add` names the new thing, and what an action works on depends on the action.
        let only_item = is_everyday && name != "add";
        self.item(command, path, item, only_item);
    }

    /// With `only_item`, the item is the only argument that is not a flag.
    fn item(&mut self, command: &Command, path: &str, expected: Item, only_item: bool) {
        let first = first_positional(command);
        let misplaced = |arg: &Arg| only_item || is_item(arg);
        let message = if expected == Item::No {
            if !command.get_positionals().any(misplaced) {
                return;
            }
            "it does not act on one existing item, so it takes no such argument".into()
        } else if let Some(first) = first.filter(|first| is_item(first)) {
            let differences = differences(first, &flags::item());
            if !differences.is_empty() {
                format!(
                    "its item is not the one scm_cli::flags defines: different {}",
                    differences.join(", ")
                )
            } else if expected == Item::Required && !first.is_required_set() {
                "its item must be required".into()
            } else if only_item && command.get_positionals().count() > 1 {
                "it takes another argument besides its item; use a flag".into()
            } else {
                return;
            }
        } else if expected == Item::Required || command.get_positionals().any(misplaced) {
            "its first argument must be `<NAME_OR_ID>`".into()
        } else {
            return;
        };
        self.report(path, Rule::Item, message);
    }

    fn registered_resources(&mut self, root: &Command) {
        for (path, flag) in self.registry.repeated {
            let found = path
                .split(' ')
                .try_fold(root, |command, name| child(command, name));
            let mut flags = found.into_iter().flat_map(Command::get_arguments);
            let can_repeat = ["folder", "device"].contains(flag);
            if !can_repeat || !flags.any(|own| own.get_long() == Some(*flag)) {
                self.report(
                    path,
                    Rule::Registration,
                    format!("it is registered to repeat `--{flag}`, but it has no such flag"),
                );
            }
        }
        let singletons = self
            .registry
            .singletons
            .iter()
            .map(|path| (path, "a singleton"));
        let selected = self.registry.selected.iter();
        let selected = selected.map(|path| (path, "having a selected item"));
        for (path, what) in singletons.chain(selected) {
            let found = path
                .split(' ')
                .try_fold(root, |command, name| child(command, name));
            if !found.is_some_and(Command::has_subcommands) {
                self.report(
                    path,
                    Rule::Registration,
                    format!("it is registered as {what}, but there is no such resource"),
                );
            }
        }
    }

    /// Started as `airs`, the program takes an area of `airs` and a domain in the same place, so they
    /// share no name (ADR 0001, DESIGN section 4).
    fn airs_shortcut(&mut self, root: &Command) {
        for area in child(root, "airs")
            .into_iter()
            .flat_map(Command::get_subcommands)
        {
            for domain in root.get_subcommands() {
                for name in names(area).filter(|name| names(domain).any(|other| other == *name)) {
                    self.report(
                        &join("airs", area.get_name()),
                        Rule::AirsShortcut,
                        format!("`airs {name}` would also mean `scm {}`", domain.get_name()),
                    );
                }
            }
        }
    }

    /// Everything under `firewalls` and `sase` that is not one product's own must be in both, and
    /// the same (ADR 0002).
    fn shared_configuration(&mut self, root: &Command) {
        // A missing domain is already reported.
        if let (Some(firewalls), Some(sase)) = (child(root, "firewalls"), child(root, "sase")) {
            self.shared_children(firewalls, sase, "");
        }
    }

    /// `path` is the words after the domain.
    fn shared_children(&mut self, firewalls: &Command, sase: &Command, path: &str) {
        let sides = [
            (
                ("firewalls", firewalls, FIREWALLS_ONLY),
                ("sase", sase, SASE_ONLY),
            ),
            (
                ("sase", sase, SASE_ONLY),
                ("firewalls", firewalls, FIREWALLS_ONLY),
            ),
        ];
        for ((domain, here, own), (other, there, others_own)) in sides {
            for command in here.get_subcommands() {
                let path = join(path, command.get_name());
                if own.contains(&path.as_str()) {
                    self.own_command(domain, other, command, &path);
                    continue;
                }
                let counterpart = child(there, command.get_name())
                    .filter(|_| !others_own.contains(&path.as_str()));
                match counterpart {
                    None => self.report(
                        &join(domain, &path),
                        Rule::SharedConfiguration,
                        format!("it is not shared with `{other}`, and not registered as a part of only `{domain}`"),
                    ),
                    // Compare each pair once.
                    Some(shared) if domain == "firewalls" => {
                        self.shared_command(command, shared, &path);
                    }
                    Some(_) => {}
                }
            }
        }
    }

    fn shared_command(&mut self, firewalls: &Command, sase: &Command, path: &str) {
        let has_own_parts = FIREWALLS_ONLY.iter().chain(SASE_ONLY).any(|own| {
            own.strip_prefix(path)
                .is_some_and(|rest| rest.starts_with(' '))
        });
        let same = firewalls.has_subcommands() == sase.has_subcommands()
            && if firewalls.has_subcommands() {
                let help = |c: &Command| (!has_own_parts).then(|| group_help(c));
                group_surface(firewalls) == group_surface(sase) && help(firewalls) == help(sase)
            } else {
                definition(firewalls) == definition(sase)
            };
        if !same {
            self.report(
                &join("sase", path),
                Rule::SharedConfiguration,
                format!("it differs from `firewalls {path}`"),
            );
        } else {
            for (domain, command) in [("firewalls", firewalls), ("sase", sase)] {
                self.both_spellings(domain, command, path, takes_folder(firewalls, sase));
            }
        }
        if firewalls.has_subcommands() && sase.has_subcommands() {
            self.shared_children(firewalls, sase, path);
        }
    }

    /// Help of a shared command or group ends with how to type it in each domain.
    fn both_spellings(&mut self, domain: &str, command: &Command, path: &str, by_folder: bool) {
        let scope = if by_folder {
            "The folder decides what it touches, not the domain."
        } else {
            "What it touches does not depend on the domain."
        };
        let end = format!("`scm firewalls {path}`, `scm sase {path}`.\n{scope}");
        if !end_of_help(command).ends_with(&end) {
            self.report(
                &join(domain, path),
                Rule::BothSpellings,
                "it is shared, and its help does not end with both spellings",
            );
        }
    }

    /// Nothing under a part of only `domain` says that `other` has it too.
    fn own_command(&mut self, domain: &str, other: &str, command: &Command, path: &str) {
        let elsewhere = format!("`scm {other} {path}`");
        if end_of_help(command).contains(&elsewhere) {
            self.report(
                &join(domain, path),
                Rule::BothSpellings,
                format!("only `{domain}` has it, but its help names {elsewhere}"),
            );
        }
        for command in command.get_subcommands() {
            let path = join(path, command.get_name());
            self.own_command(domain, other, command, &path);
        }
    }
}

/// Whether a shared command, or each one in a group, has `--folder`.
fn takes_folder(firewalls: &Command, sase: &Command) -> bool {
    if !firewalls.has_subcommands() {
        return firewalls
            .get_arguments()
            .any(|arg| arg.get_long() == Some("folder"));
    }
    firewalls.get_subcommands().all(|command| {
        child(sase, command.get_name()).is_none_or(|shared| takes_folder(command, shared))
    })
}

/// What `--help` prints after the flags.
fn end_of_help(command: &Command) -> String {
    let help = command.get_after_long_help().or(command.get_after_help());
    help.map(ToString::to_string).unwrap_or_default()
}

fn join(path: &str, name: &str) -> String {
    format!("{path} {name}").trim().to_owned()
}

/// Finds a command by its name only, not by an alias.
fn last_word(path: &str) -> &str {
    path.rsplit(' ').next().unwrap_or_default()
}

fn child<'a>(command: &'a Command, name: &str) -> Option<&'a Command> {
    command.get_subcommands().find(|c| c.get_name() == name)
}

/// A command's name and its short names, hidden ones included.
fn names(command: &Command) -> impl Iterator<Item = &str> {
    std::iter::once(command.get_name()).chain(command.get_all_aliases())
}

/// The form `scm_cli::is_available` recognises, with nothing in it that would need checking. A hidden
/// argument only takes in what is typed after the name.
fn is_placeholder(command: &Command) -> bool {
    command.is_allow_external_subcommands_set()
        && !command.has_subcommands()
        && command
            .get_arguments()
            .all(|arg| arg.is_positional() && arg.is_hide_set())
}

/// The global flags and `--version`, which is not global because it takes no command.
fn is_root_flag(arg: &Arg) -> bool {
    !arg.is_positional()
        && (flags::global().iter().any(|f| f.get_id() == arg.get_id())
            || (arg.get_id() == "version" && !arg.is_global_set()))
}

/// Whether the verb or registered action `name` acts on one item, or `None` if it is neither.
fn item_of(registry: &Registry, name: &str) -> Option<Item> {
    VERBS
        .iter()
        .chain(registry.actions)
        .find(|(verb, _)| *verb == name)
        .map(|(_, item)| *item)
}

fn is_item(arg: &Arg) -> bool {
    let item = flags::item();
    arg.is_positional()
        && (arg.get_id() == item.get_id() || arg.get_value_names() == item.get_value_names())
}

/// Clap numbers the positional arguments without an index of their own in the order they were added.
fn first_positional(command: &Command) -> Option<&Arg> {
    let mut counted = 0;
    command.get_positionals().find(|arg| {
        let index = arg.get_index().unwrap_or_else(|| {
            counted += 1;
            counted
        });
        index == 1
    })
}

/// The parts of an argument, as clap's debug text names them, that a definition does not fix. Second
/// names and letters are checked on their own. The rest say where help shows the argument and how it
/// combines with others, which each command decides.
const NOT_COMPARED: &[&str] = &[
    "short",
    "aliases",
    "short_aliases",
    "index",
    "disp_ord",
    "help_heading",
    "conflicts",
    "overrides",
    "groups",
    "requires",
    "r_ifs",
    "r_unless",
];

/// The parts that differ between two definitions of an argument. It compares clap's debug text, so
/// that a setting nobody thought of still counts. That text does not show the limits of a number.
fn differences(found: &Arg, defined: &Arg) -> Vec<String> {
    // Being required or exclusive is also how an argument combines with others.
    let found = found
        .clone()
        .required(defined.is_required_set())
        .exclusive(defined.is_exclusive_set());
    let (found_parts, defined_parts) = (parts(&found), parts(defined));
    let mut names: Vec<&String> = found_parts.keys().chain(defined_parts.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|name| !NOT_COMPARED.contains(&name.as_str()))
        .filter(|name| found_parts.get(*name) != defined_parts.get(*name))
        .cloned()
        .collect()
}

/// Each part of an argument by its name in clap's debug text, which has one part per line at the
/// first level of indentation, and the lines that belong to a part deeper than that.
fn parts(arg: &Arg) -> BTreeMap<String, String> {
    let mut parts = BTreeMap::new();
    let mut name = "";
    let text = format!("{arg:#?}");
    for line in text.lines() {
        let start = line
            .strip_prefix("    ")
            .filter(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()))
            .and_then(|rest| rest.split_once(": "));
        if let Some((part, _)) = start {
            name = part;
        }
        let value: &mut String = parts.entry(name.to_owned()).or_default();
        value.push_str(line);
    }
    // The debug text of a parser leaves out the values it accepts.
    let values = format!("{:?}", arg.get_possible_values());
    parts.insert("accepted values".into(), values);
    parts
}

/// Everything clap knows about a command, except its place in the list it is shown in.
fn definition(command: &Command) -> String {
    format!("{:?}", command.clone().display_order(0))
}

/// A group's names and visibility, without its help and the commands in it. It has no arguments.
fn group_surface(command: &Command) -> String {
    let aliases: Vec<&str> = command.get_all_aliases().collect();
    let visible: Vec<&str> = command.get_visible_aliases().collect();
    format!("{:?}", (aliases, visible, command.is_hide_set()))
}

fn group_help(command: &Command) -> [Option<String>; 6] {
    [
        command.get_about(),
        command.get_long_about(),
        command.get_before_help(),
        command.get_before_long_help(),
        command.get_after_help(),
        command.get_after_long_help(),
    ]
    .map(|help| help.map(ToString::to_string))
}

/// Every common flag as the library defines it.
pub fn common_flags() -> Vec<Arg> {
    let mut common = vec![
        flags::file(),
        flags::name(),
        flags::search(),
        flags::limit(),
        flags::all(),
        flags::offset(),
        flags::cursor(),
        flags::any_days("1"),
        flags::start(),
        flags::end(),
        flags::force(),
        flags::dry_run(),
        flags::to_file(),
        flags::wait_timeout(),
        flags::timeout(),
        flags::secret_output(),
        flags::updated_by(),
        flags::workspace(),
        flags::all_in_tenant(),
        flags::folder(),
        flags::snippet(),
        flags::device(),
        flags::retarget(),
        flags::if_exists(),
        flags::region(),
        flags::rulebase(),
        flags::validate(),
        flags::draft(),
        flags::published(),
    ];
    common.extend(flags::global());
    common
}
