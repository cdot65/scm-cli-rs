//! Every old command of an area with its flags: it works as it was typed, or it stops as a wrong command and says
//! what to type now, or why there is nothing. The migration page has to say the same.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::thread;

use scm_cli_test_harness::{Run, Runner, Sandbox};

use super::{SCM, done};

/// What was typed, what the error has to say, and what works now. The last is empty if nothing does.
type Changed<'a> = (&'a str, Vec<&'a str>, &'a str);

/// The old commands of an area, without its name.
pub(super) struct Table<'a> {
    pub(super) area: &'a str,
    /// These are right as they are.
    pub(super) kept: Vec<&'a str>,
    pub(super) changed: Vec<Changed<'a>>,
}

/// Runs `<area> <words>` in an empty home, as `scm airs` or under the name `airs`. Words that start with `scm`
/// are the whole command.
#[track_caller]
pub(super) fn typed(area: &str, words: &str, is_airs: bool) -> Run {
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

impl<'a> Table<'a> {
    /// Reads `text`, which has a command on each line. What changed has three parts with `|` between them, and
    /// `;` between the texts of the error.
    pub(super) fn read(area: &'a str, text: &'a str) -> Self {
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
        let runs = [false, true].map(|is_airs| typed(self.area, words, is_airs));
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

    #[track_caller]
    pub(super) fn has_every_old_command(&self, count: usize) {
        let old = self.old_commands();
        assert_eq!(old.len(), count);
        for (command, about) in old {
            let (before, last) = command.rsplit_once(' ').unwrap_or(("", &command));
            let aliases = about.split_once("[aliases: ").map(|(_, names)| names);
            let aliases = aliases.map(|names| names.trim_end_matches(']'));
            for name in [last].into_iter().chain(aliases) {
                let command = format!("{before} {name}");
                let command = command.trim();
                let rows = self.changed.iter().map(|(typed, _, _)| typed);
                let mut rows = self.kept.iter().chain(rows);
                assert!(
                    rows.any(|row| starts_with(row, command)),
                    "`{command}` is in no table"
                );
            }
        }
    }

    #[track_caller]
    pub(super) fn what_is_kept_works(&self) {
        nothing_wrong(&self.kept, |words| self.does_not_work(words));
    }

    #[track_caller]
    pub(super) fn what_changed_says_what_to_type(&self) {
        nothing_wrong(&self.changed, |(words, says, _)| {
            let runs = [false, true].map(|is_airs| (is_airs, typed(self.area, words, is_airs)));
            let wrong = runs.iter().filter(|(is_airs, run)| {
                let error = run.stderr_text();
                let other = if *is_airs { "`scm " } else { "`airs " };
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
    pub(super) fn what_it_became_works(&self) {
        let now = self.changed.iter().map(|(_, _, now)| *now);
        let now: BTreeSet<&str> = now.filter(|now| !now.is_empty()).collect();
        let now: Vec<&str> = now.into_iter().collect();
        nothing_wrong(&now, |words| self.does_not_work(words));
    }

    /// The page has each old command in its first table, with the new forms that the error names, and each old flag
    /// that the error names there or in the section that the row links to.
    #[track_caller]
    pub(super) fn migration_page_says_the_same(&self) {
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
fn read(path: &str) -> String {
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
