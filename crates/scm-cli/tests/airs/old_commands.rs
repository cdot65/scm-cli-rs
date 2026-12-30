//! Every old command with its flags: it works as it was typed, or it stops as a wrong command and says what to type
//! now, or why there is nothing. The migration page has to say the same. The commands are in `old_commands/<area>.txt`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::thread;

use scm_cli_test_harness::{Run, Runner, Sandbox};

use super::{SCM, done};

/// Each area, the number of rows in its table, and the table. The number makes sure that no row gets lost.
const TABLES: &[(&str, usize, &str)] = &[
    ("browser", 163, include_str!("old_commands/browser.txt")),
    ("gateway", 335, include_str!("old_commands/gateway.txt")),
    ("mcp", 7, include_str!("old_commands/mcp.txt")),
    (
        "model-security",
        154,
        include_str!("old_commands/model-security.txt"),
    ),
    ("redteam", 128, include_str!("old_commands/redteam.txt")),
    ("runtime", 207, include_str!("old_commands/runtime.txt")),
    ("scopes", 25, include_str!("old_commands/scopes.txt")),
    (
        "supplychain",
        82,
        include_str!("old_commands/supplychain.txt"),
    ),
    ("workflows", 13, include_str!("old_commands/workflows.txt")),
    (
        "workspaces",
        24,
        include_str!("old_commands/workspaces.txt"),
    ),
];

/// What was typed, what the error has to say, and what works now. The last is empty if nothing does.
type Changed<'a> = (&'a str, Vec<&'a str>, &'a str);

/// The old commands of an area, without its name.
struct Table<'a> {
    area: &'a str,
    /// These are right as they are.
    kept: Vec<&'a str>,
    changed: Vec<Changed<'a>>,
}

/// Runs `<area> <words>` in an empty home, as `scm airs` or under the name `airs`. Words that start with `scm`
/// are the whole command.
#[track_caller]
fn typed(area: &str, words: &str, is_airs: bool) -> Run {
    let line = match words.strip_prefix("scm ") {
        Some(whole) => whole.to_owned(),
        None => format!("airs {area} {words}"),
    };
    let sandbox = done(Sandbox::new());
    let runner = Runner::new(&sandbox, SCM);
    let (runner, line) = if is_airs {
        let line = line.strip_prefix("airs ").unwrap_or(&line);
        (runner.through_airs_link(), line)
    } else {
        (runner, line.as_str())
    };
    done(runner.args(line.split(' ')).run())
}

impl Table<'static> {
    #[track_caller]
    fn of(area: &str) -> Self {
        let table = TABLES.iter().find(|(name, _, _)| *name == area);
        let (area, _, text) = table.unwrap_or_else(|| panic!("no table for `{area}`"));
        Self::read(area, text)
    }
}

impl<'a> Table<'a> {
    /// Reads `text`, which has a command on each line. What changed has three parts with `|` between them, and
    /// `;` between the texts of the error.
    fn read(area: &'a str, text: &'a str) -> Self {
        let mut table = Self {
            area,
            kept: Vec::new(),
            changed: Vec::new(),
        };
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        for line in lines.filter(|line| !line.is_empty()) {
            let mut parts = line.split(" | ");
            let typed = parts.next().unwrap_or_default();
            match parts.next() {
                None => table.kept.push(typed),
                Some(says) => {
                    let now = parts.next().unwrap_or_default();
                    table
                        .changed
                        .push((typed, says.split(" ; ").collect(), now));
                }
            }
        }
        table
    }

    /// The program takes the command, and then misses a tenant or something in a file.
    fn does_not_work(&self, words: &str) -> Vec<String> {
        // `airs` does not reach the browser.
        let names: &[bool] = match words.starts_with("scm browser ") {
            true => &[false],
            false => &[false, true],
        };
        let runs = names
            .iter()
            .map(|is_airs| typed(self.area, words, *is_airs));
        let runs: Vec<Run> = runs.collect();
        let wrong = runs.iter().filter(|run| run.code() != Some(1));
        wrong
            .map(|run| format!("{words}: {}", run.stderr_text()))
            .collect()
    }

    /// Each command of the area in the list of the old ones, with what the list says of it.
    fn old_commands(&self) -> Vec<(String, String)> {
        let list = read("docs/airs/old-commands.txt");
        let lines = list
            .lines()
            .filter_map(|line| line.strip_prefix(self.area)?.split_once(" — "));
        lines
            .map(|(command, about)| (command.trim().to_owned(), about.to_owned()))
            .collect()
    }

    /// Everything that was typed.
    fn typed(&self) -> impl Iterator<Item = &'a str> {
        let changed = self.changed.iter().map(|(typed, _, _)| *typed);
        self.kept.iter().copied().chain(changed)
    }

    #[track_caller]
    fn what_is_kept_works(&self) {
        nothing_wrong(&self.kept, |words| self.does_not_work(words));
    }

    #[track_caller]
    fn what_changed_says_what_to_type(&self) {
        nothing_wrong(&self.changed, |(words, says, _)| {
            let runs = [false, true].map(|is_airs| (is_airs, typed(self.area, words, is_airs)));
            let wrong = runs.iter().filter(|(is_airs, run)| {
                let error = run.stderr_text();
                let other = match *is_airs {
                    true if self.area == "browser" => "`airs ",
                    true => "`scm ",
                    false => "`airs ",
                };
                run.code() != Some(2)
                    || !run.stdout().is_empty()
                    || !says.iter().all(|text| error.contains(text))
                    || error.contains(other)
            });
            wrong
                .map(|(_, run)| format!("{words}: not {says:?}: {}", run.stderr_text()))
                .collect()
        });
    }

    #[track_caller]
    fn what_it_became_works(&self) {
        let now = self.changed.iter().map(|(_, _, now)| *now);
        let now: BTreeSet<&str> = now.filter(|now| !now.is_empty()).collect();
        let now: Vec<&str> = now.into_iter().collect();
        nothing_wrong(&now, |words| self.does_not_work(words));
    }

    /// The page has each old command in its first table, with the new forms that the error names, and each old flag
    /// that the error names there or in the section that the row links to.
    #[track_caller]
    fn migration_page_says_the_same(&self) {
        let page = read("docs-site/docs/migration.md");
        nothing_wrong(&self.old_commands(), |(command, _)| {
            let mut wrong = Vec::new();
            let whole = format!("airs {} {command}", self.area);
            let (old, new) = rows_about(&page, &whole);
            let is_same =
                new.contains("he same") || commands(&new).contains(&format!("scm {whole}"));
            if self.kept.iter().any(|kept| starts_with(kept, command)) && !is_same {
                wrong.push(format!("`{whole}` still works: {new}"));
            }
            let text = format!("{old}\n{new}\n{}", section(&page, &new));
            let changed = self.changed.iter().map(|(words, _, _)| *words);
            for words in changed.filter(|words| starts_with(words, command)) {
                let run = typed(self.area, words, false);
                let error = run.stderr_text();
                let error = error.lines().next().unwrap_or_default();
                for flag in words.split(' ').filter(|word| word.starts_with("--")) {
                    // It ends the name of what was typed, or has a part of its own.
                    let is_named = error.contains(&format!("{flag}` "));
                    if is_named && !has_flag(&text, flag) {
                        wrong.push(format!("`{whole}`: no {flag}"));
                    }
                }
                for form in error.split('`').filter(|form| form.starts_with("scm ")) {
                    let form = form.split(" --").next().unwrap_or(form);
                    let is_whole = is_same && form == format!("scm {whole}");
                    let is_there = commands(&text)
                        .iter()
                        .any(|new| starts_with(new, form) || starts_with(form, new));
                    // A section has only the verb: "`import --file`".
                    let (_, verb) = form.rsplit_once(' ').unwrap_or_default();
                    let is_verb = is_same && text.contains(&format!("`{verb}"));
                    if !is_whole && !is_there && !is_verb {
                        wrong.push(format!("`{whole}`: no `{form}` in {new}"));
                    }
                }
            }
            wrong
        });
    }
}

macro_rules! areas {
    ($($name:ident: $area:literal,)*) => {
        /// The areas that have the checks below.
        const CHECKED: &[&str] = &[$($area),*];

        $(mod $name {
            use super::Table;

            #[test]
            fn an_old_command_that_is_still_right_works() {
                Table::of($area).what_is_kept_works();
            }

            #[test]
            fn an_old_command_that_changed_says_what_to_type() {
                Table::of($area).what_changed_says_what_to_type();
            }

            #[test]
            fn what_an_old_command_became_works() {
                Table::of($area).what_it_became_works();
            }

            #[test]
            fn the_migration_page_says_the_same() {
                Table::of($area).migration_page_says_the_same();
            }
        })*
    };
}

areas! {
    browser: "browser",
    gateway: "gateway",
    mcp: "mcp",
    model_security: "model-security",
    redteam: "redteam",
    runtime: "runtime",
    scopes: "scopes",
    supplychain: "supplychain",
    workflows: "workflows",
    workspaces: "workspaces",
}

#[test]
fn each_table_is_checked_and_has_all_its_rows() {
    let areas: Vec<&str> = TABLES.iter().map(|(area, _, _)| *area).collect();
    assert_eq!(areas, CHECKED);
    for (area, rows, _) in TABLES {
        assert_eq!(Table::of(area).typed().count(), *rows, "{area}");
    }
}

/// Everything in the two lists of prisma-airs-cli is typed in a table: each command, also with its short name, and
/// each flag with its command.
#[test]
fn no_old_command_and_no_old_flag_is_missing() {
    let tables = TABLES.iter().map(|(area, _, _)| Table::of(area));
    let typed: Vec<String> = tables
        .flat_map(|table| {
            let area = table.area;
            let typed: Vec<_> = table.typed().map(|row| format!("{area} {row}")).collect();
            typed
        })
        .collect();
    let rows = |command: &str| {
        let rows = typed.iter().filter(|row| starts_with(row, command));
        rows.map(String::as_str).collect::<Vec<_>>()
    };
    let mut missing = Vec::new();
    let mut names = BTreeMap::new();
    for line in read("docs/airs/old-commands.txt").lines() {
        let Some((command, about)) = line.split_once(" —") else {
            continue;
        };
        let (group, last) = command.rsplit_once(' ').unwrap_or(("", command));
        let aliases = about
            .split_once("[aliases: ")
            .map_or("", |(_, names)| names);
        let aliases = aliases.trim_end_matches(']').split(", ");
        let aliases = aliases.filter(|alias| !alias.is_empty());
        let all: Vec<String> = [last]
            .into_iter()
            .chain(aliases)
            .map(|name| format!("{group} {name}"))
            .collect();
        let without = all.iter().filter(|name| rows(name).is_empty());
        missing.extend(without.cloned());
        names.insert(command.to_owned(), all);
    }
    // One for each command of prisma-airs-cli 9.10.0.
    assert_eq!(names.len(), 524);
    let flags = read("docs/airs/old-flags.txt");
    for line in flags.lines().filter(|line| !line.starts_with('#')) {
        let (command, flags) = line.split_once(": ").unwrap_or((line, ""));
        let Some(names) = names.get(command) else {
            missing.push(format!("{command} in old-commands.txt"));
            continue;
        };
        let rows: Vec<&str> = names.iter().flat_map(|name| rows(name)).collect();
        let without = flags
            .split(' ')
            .filter(|flag| !rows.iter().any(|row| has_flag(row, flag)));
        missing.extend(without.map(|flag| format!("{command} {flag}")));
    }
    assert!(missing.is_empty(), "in no table:\n{}", missing.join("\n"));
}

/// Every command took it. It is still there for what belongs to a workspace, and else the error says why not.
#[test]
fn the_old_flag_for_a_workspace_of_redteam_works_or_says_why_there_is_none() {
    const WHY: &str =
        "--workspace` was dropped, because what this is about belongs to no workspace";
    let belongs_to_none = |words: &str| {
        let all = [
            "categories",
            "devices",
            "eula",
            "instances",
            "languages",
            "registry-credentials",
            "targets init",
            "targets metadata",
            "targets templates",
        ];
        all.iter().any(|command| starts_with(words, command))
    };
    let table = Table::of("redteam");
    nothing_wrong(&table.kept, |words| {
        let with_flag = format!("{words} --workspace W");
        if !belongs_to_none(words) {
            return table.does_not_work(&with_flag);
        }
        let run = typed("redteam", &with_flag, false);
        let error = run.stderr_text();
        let is_right = run.code() == Some(2) && error.contains(WHY);
        let wrong = (!is_right).then(|| format!("{words}: {error}"));
        wrong.into_iter().collect()
    });
    // One that has a new form says that first.
    let changed = table.changed.iter();
    let changed: Vec<_> = changed
        .filter(|(words, _, _)| !words.starts_with("--workspace"))
        .collect();
    nothing_wrong(&changed, |(words, says, _)| {
        let run = typed("redteam", &format!("{words} --workspace W"), false);
        let error = run.stderr_text();
        let is_right = run.code() == Some(2)
            && says.iter().all(|text| error.contains(text))
            && (error.contains("`--workspace`") || error.contains(WHY)) == belongs_to_none(words);
        let wrong = (!is_right).then(|| format!("{words}: {error}"));
        wrong.into_iter().collect()
    });
}

/// DESIGN and the migration page list what no error can tell. A command that always stops with its new form is not
/// that. On the page, those of `strata` are there too, because their new forms do something else.
#[test]
fn a_command_that_always_stops_is_not_listed_as_one_that_no_error_can_tell() {
    let design = read("docs/DESIGN.md");
    let page = read("docs-site/docs/migration.md");
    let lists = [
        (design.as_str(), "**Where no error can tell.**", "\n| "),
        (page.as_str(), "\n### Same flag, other meaning", "\n### "),
    ];
    for (text, start, end) in lists {
        let list = text.split(start).nth(1);
        let list = list.and_then(|list| list.split(end).next());
        let list = list.unwrap_or_else(|| panic!("no list {start}"));
        let entries = list.lines().filter_map(|line| {
            let entry = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("| "))?;
            let command = entry.starts_with("`airs ").then(|| commands(entry))?;
            command.into_iter().next()
        });
        let entries: Vec<String> = entries
            .filter(|command| !command.starts_with("airs strata "))
            .collect();
        assert!(entries.len() > 5, "{start} {entries:?}");
        nothing_wrong(&entries, |command| {
            let run = typed("", &format!("scm {command}"), true);
            let error = run.stderr_text();
            let is_moved = error.contains("from prisma-airs-cli is now");
            is_moved.then(|| error.into_owned()).into_iter().collect()
        });
    }
}

/// Runs `check` on each item and fails with all that it found. There are hundreds, and each starts the program.
#[track_caller]
fn nothing_wrong<T: Sync>(items: &[T], check: impl Fn(&T) -> Vec<String> + Sync) {
    let part = items.len().div_ceil(4).max(1);
    let wrong: Vec<String> = thread::scope(|scope| {
        let threads: Vec<_> = items
            .chunks(part)
            .map(|part| scope.spawn(|| part.iter().flat_map(&check).collect::<Vec<_>>()))
            .collect();
        let parts = threads.into_iter().map(|thread| thread.join());
        parts
            .flat_map(|part| part.unwrap_or_else(|_| vec!["a check panicked".to_owned()]))
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Both cells of the rows of the first table that are about this old command. A row can name only its first words.
#[track_caller]
fn rows_about(page: &str, whole: &str) -> (String, String) {
    let table = page.split("\n## From prisma-airs-cli").nth(1);
    let table = table.and_then(|table| table.split("\n### ").next());
    let table = table.unwrap_or_else(|| panic!("no table"));
    let mut most = 0;
    let (mut old_cells, mut new_cells) = (String::new(), String::new());
    for line in table.lines() {
        let Some((old, new)) = line.trim_matches('|').split_once(" | ") else {
            continue;
        };
        let words = commands(old);
        let words = words.iter().filter(|words| starts_with(whole, words));
        let length = words.map(String::len).max().unwrap_or(0);
        if length > most {
            (old_cells, new_cells) = (String::new(), String::new());
        }
        if length > 0 && length >= most {
            most = length;
            old_cells.push_str(old);
            new_cells.push_str(new);
        }
    }
    assert!(most > 0, "`{whole}` is not on the migration page");
    (old_cells, new_cells)
}

/// Whether `words` begins with the words of `start`.
fn starts_with(words: &str, start: &str) -> bool {
    let rest = words.strip_prefix(start);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// Whether `text` has this flag, and not only a longer one that starts with it.
fn has_flag(text: &str, flag: &str) -> bool {
    let mut after = text.split(flag).skip(1);
    after.any(|after| !after.starts_with(|c: char| c == '-' || c.is_ascii_alphanumeric()))
}

/// A file of the repository.
pub(super) fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The commands of a cell without their arguments. A cell has the first one as a whole, and of the next ones only
/// the last words, as in "`airs a list`, `get`".
fn commands(cell: &str) -> Vec<String> {
    let mut commands: Vec<String> = Vec::new();
    for code in cell.split('`').skip(1).step_by(2) {
        let words = code.split(' ');
        let words: Vec<&str> = words
            .take_while(|word| !word.starts_with(['<', '-', '…']))
            .collect();
        if words.is_empty() {
            continue;
        }
        let is_whole = matches!(words[0], "airs" | "scm");
        let mut command: Vec<&str> = match commands.last() {
            Some(last) if !is_whole => last.split(' ').collect(),
            _ => Vec::new(),
        };
        command.truncate(command.len().saturating_sub(words.len()));
        command.extend(words);
        commands.push(command.join(" "));
    }
    commands
}

/// The section of the page that a cell links to.
fn section<'a>(page: &'a str, cell: &str) -> &'a str {
    let Some((_, anchor)) = cell.split_once("](#") else {
        return "";
    };
    let anchor = anchor.split(')').next().unwrap_or_default();
    let mut sections = page.split("\n### ");
    let slug = |section: &&str| {
        let title = section.lines().next().unwrap_or_default();
        title.to_lowercase().replace(' ', "-") == anchor
    };
    let section = sections.find(slug);
    section.unwrap_or_else(|| panic!("no section {anchor}"))
}
