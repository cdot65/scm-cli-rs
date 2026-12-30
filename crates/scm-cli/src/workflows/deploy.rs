//! `scm workflows deploy`: `import` for every file of a folder, in the order in which one names the other, and then a
//! push if that was asked for.
//!
//! Everything that can stop it comes before the first change: all files are read and checked, the service is looked at
//! as in a dry run, and all questions are asked. After that, the first file with a failure ends it. Nothing is sent
//! twice. The imports are those of the resources, and the push is that of `commit`.

mod folder;
mod order;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command, value_parser};
use serde_json::Value;

use self::folder::{Source, refuse, sources};
use self::order::OF_MOBILE_USERS;
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::Output;
use crate::prompt::confirm_after;
use crate::resource::{Import, Importer, import_columns, refuse_there};
use crate::shared::{Follower, Push, Typed, push_flags};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{firewalls, flags, runtime, sase};

pub(super) const NAME: &str = "deploy";

const NOTHING: &str = "nothing changed";

const AGAIN: &str = "run the same command again";

/// What was created is there by then.
const AGAIN_WITH_SKIP: &str = "run it again with `--if-exists skip`";

const PUSH_OF_MOBILE_USERS: &str = "\
by the guide of prisma-airs-cli, a push of mobile users needs the folders `Mobile Users`, `Remote Networks` and \
`Service Connections` together and `--admin all`, which also pushes what others have not finished yet; one tenant \
without mobile users took the three folders without it";

const NOTE: &str = "\
A file is what `export` writes, and has the name of its command: `scm firewalls objects addresses export` goes to \
`objects/addresses.yaml`. Rules have one file for each rulebase, such as `security/rules.pre.yaml` and \
`security/rules.post.yaml`. JSON works too, with `.json`. The folder has nothing else in it. It can have what \
`scm firewalls` and `scm sase` can import from `objects`, `identity`, `network`, `security`, `deployment` and \
`mobile-agent`. Folders, snippets, variables and labels of `setup` and everything of `ztna` are not taken.\n\n\
The files go in the order in which one names the other: tags, addresses and services, groups, server profiles, \
authentication profiles, network profiles, interfaces, tunnels, zones, security profiles, rules, and then Prisma Access. \
Each file goes as `import` takes it: what is there and differs is updated, what is missing is created, and nothing is \
deleted. With `--if-exists skip` all that is there stays as it is, also settings that are always there. With \
`--if-exists fail` nothing is imported if anything in the files is there. Rules are not put in order: `move` does that.\n\n\
Every item goes into the container that it names. `--folder`, `--snippet` or `--device` is for items that name none. \
An item that names another one is an error, unless `--retarget` puts all of them there. Settings of the whole tenant, \
and items with one fixed folder, stay out of that.\n\n\
Before the first change, all files are read and checked, and the service is looked at as in a dry run. If something \
is wrong, nothing changes. `--dry-run` stops there. It cannot know whether a name in one file is there or in another \
file. If a location of the mobile users goes away, or with `--commit`, the command asks before the first change.\n\n\
The first file with a failure ends it, and nothing is pushed. The report has every item, also those that were not \
tried. Run the same command again when the cause is gone: what is done is then `unchanged`, but an item with a secret \
can be updated again, because scm cannot always compare it. After `--if-exists fail`, take `--if-exists skip` for that, \
because `fail` would stop at what is done: that is then `skipped`.\n\n\
Without `--commit` nothing is pushed, and the last message has the command for it. With it, `--commit-folder` names \
the folders to push, each only once, and the push is that of `scm firewalls commit`, whose help says what it may reach.\n\n\
On 2026-12-26, this worked with one real tenant, with files of every area, most of them in a snippet, and with files of \
`objects` and `security` in a folder with a push to its one firewall. Not tried with this command: a push of mobile \
users, remote networks or service connections, and `--if-exists` but for dry runs. `--retarget` worked on 2026-12-28 with two files. From single commands it \
is known that a push of these three folders together was delivered, that a push of a folder without a firewall was refused with HTTP 400, and a change of \
a folder directly below `All` with HTTP 500.";

pub(super) fn command() -> Command {
    let of_push = push_flags().map(|flag| flag.requires("commit"));
    Command::new(NAME)
        .about("Import a folder of files in the right order, and push the changes if asked")
        .args([
            Arg::new("dir")
                .long("dir")
                .value_name("PATH")
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("The folder with a file for each resource, such as `objects/addresses.yaml`"),
            flags::folder(),
            flags::snippet(),
            flags::device(),
            flags::retarget().requires("container"),
            flags::if_exists(),
            Arg::new("commit")
                .long("commit")
                .action(ArgAction::SetTrue)
                .requires_all(["commit-folder", "description"])
                .help("Push the changes after everything was imported"),
            Arg::new("commit-folder")
                .long("commit-folder")
                .value_name("FOLDER")
                .action(ArgAction::Append)
                .requires("commit")
                .help("Push the changes in this folder; can be repeated, once for each"),
        ])
        .args(of_push)
        .args([flags::dry_run(), flags::force()])
        .group(ArgGroup::new("container").args(["folder", "snippet", "device"]))
        .after_help(NOTE)
}

/// One file with its import.
struct Step<'a> {
    source: &'a Source,
    import: Import<'a>,
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let has_commit = matches.get_flag("commit");
    let typed = has_commit.then(|| Typed::new(matches, "commit-folder"));
    let typed = typed.transpose()?;
    // Once, because somebody may select another one while a question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let unchanged = |error: Error| error.before_the_change(NOTHING);

    let (firewalls, sase) = (firewalls::area(), sase::area());
    let mut importers = firewalls.importers();
    let is_in_firewalls: BTreeSet<String> = importers.iter().map(|it| it.path.clone()).collect();
    let only_sase = sase.importers().into_iter();
    importers.extend(only_sase.filter(|it| !is_in_firewalls.contains(&it.path)));

    let dir = matches.get_one::<PathBuf>("dir").cloned();
    let sources = sources(&dir.unwrap_or_default(), &importers).map_err(unchanged)?;
    let flags = flags_of(&sources, &importers, matches).map_err(unchanged)?;
    let steps = sources.iter().zip(&flags);
    let steps = steps.map(|(source, (importer, flags))| Step {
        source,
        import: importer.import(program, &globals, &tenant, flags),
    });
    let mut steps: Vec<Step<'_>> = steps.collect();
    read(&mut steps).map_err(unchanged)?;

    let is_shared = |source: &Source| is_in_firewalls.contains(source.resource);
    let follower = Follower {
        program,
        // For the commands that messages name. Both domains have the same `commit` and `jobs`.
        domain: if sources.iter().all(is_shared) {
            "firewalls"
        } else {
            "sase"
        },
        tenant: &tenant,
        output: &output,
        is_new: true,
    };
    let commit = follower.spell("commit --folder <FOLDER> --description <TEXT>");
    let enable = follower.spell("mobile-agent enablement enable");
    let push = typed.map(|typed| Push::new(typed, follower)).transpose();
    let mut push = push.map_err(unchanged)?;

    let is_dry = matches.get_flag("dry-run");
    let force = matches.get_flag("force");
    let has_mobile_users = sources
        .iter()
        .any(|it| OF_MOBILE_USERS.contains(&it.resource));
    let mut plan = Vec::new();
    let mut there = Vec::new();
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        if has_mobile_users && !sase::has_mobile_users(&connection).await? {
            return Err(Error::Operational(format!(
                "mobile users are off for the tenant, and the folder has settings for them; `{enable}` turns them on, \
                 which cannot be undone"
            )));
        }
        if let Some(push) = &mut push {
            push.look(&connection).await?;
        }
        for step in &mut steps {
            let looked = step.import.look(&connection).await;
            let refused = looked.map_err(|error| in_file(step.source, error))?;
            let name = &step.source.name;
            there.extend(refused.into_iter().map(|it| format!("`{name}`: {it}")));
        }
        refuse_there(&there)?;
        if let Some(push) = push.as_ref().filter(|_| is_dry || !force) {
            plan = push.plan(&connection).await;
        }
        Ok(())
    })
    .map_err(unchanged)?;

    let takes_all = push.as_ref().is_some_and(Push::takes_all);
    let needs_hint = has_mobile_users && !takes_all;
    if needs_hint {
        plan.push(PUSH_OF_MOBILE_USERS.into());
    }
    let is_retargeted = matches.get_flag("retarget");
    let show = |steps: &[Step<'_>]| output.list(&import_columns(is_retargeted), &report(steps));
    let problems: Vec<String> = steps.iter().filter_map(Step::problem).collect();
    let questions = steps.iter().filter_map(|step| step.import.question());
    let questions: Vec<String> = questions.map(str::to_owned).collect();
    if is_dry || !problems.is_empty() {
        show(&steps)?;
        tell_notes(&output, &steps);
        if is_dry {
            for line in questions.iter().map(|it| format!("would ask: {it}")) {
                output.status(&line);
            }
            for line in &plan {
                output.status(line);
            }
            output.status(
                "dry run: nothing changed and nothing was pushed; a file can name what an earlier one would only \
                 create, and scm does not look whether such a name is there",
            );
        }
        return refuse(problems).map_err(unchanged);
    }
    if push.is_some() || !questions.is_empty() {
        let mut lines = vec![summary(&steps)];
        lines.extend(questions);
        lines.extend(plan.iter().cloned());
        let question = if push.is_some() {
            "Change all this and push it now?"
        } else {
            "Change all this now?"
        };
        confirm_after(&lines, question, force).map_err(unchanged)?;
    }

    for step in &mut steps {
        step.import.forget_look();
    }
    let changed = runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        for step in &mut steps {
            let changed = step.import.change(&connection).await;
            changed.map_err(|error| in_file(step.source, error))?;
            if step.problem().is_some() {
                break;
            }
        }
        Ok(())
    });
    // Also when something failed: only this says what was changed.
    let shown = show(&steps);
    tell_notes(&output, &steps);
    let how = matches.get_one::<String>(flags::IF_EXISTS);
    let again = if how.is_some_and(|how| how == flags::FAIL) {
        AGAIN_WITH_SKIP
    } else {
        AGAIN
    };
    stopped(&steps, changed, again)?;
    shown.map_err(|error| match error {
        Error::Operational(why) => Error::Operational(format!(
            "{why}; all files were imported, but nothing was pushed; you can {again}"
        )),
        other => other,
    })?;
    // The question of a push had it already.
    if needs_hint && (push.is_none() || force) {
        output.status(PUSH_OF_MOBILE_USERS);
    }
    match push {
        // Always once more: the import took its time, and nobody may have been asked.
        Some(push) => push.start(true, |_, _| Ok(())),
        None => {
            output.status(&format!(
                "nothing was pushed; look at the report, and then push each folder that changed with `{commit}`"
            ));
            Ok(())
        }
    }
}

impl Step<'_> {
    /// What to say if not all of the file was done.
    fn problem(&self) -> Option<String> {
        let problem = self.import.problem()?;
        Some(format!("`{}`: {problem}", self.source.name))
    }
}

fn in_file(source: &Source, error: Error) -> Error {
    match error {
        Error::Operational(why) => Error::Operational(format!("`{}`: {why}", source.name)),
        other => other,
    }
}

/// What each `import` gets, as if it had been typed.
fn flags_of<'a, 'b>(
    sources: &[Source],
    importers: &'b [Importer<'a>],
    matches: &ArgMatches,
) -> Result<Vec<(&'b Importer<'a>, ArgMatches)>, Error> {
    let mut containers = ["folder", "snippet", "device"].into_iter();
    let container = containers.find_map(|kind| Some((kind, matches.get_one::<String>(kind)?)));
    let mut all = Vec::new();
    let mut problems = Vec::new();
    for source in sources {
        let mut importers = importers.iter();
        let Some(importer) = importers.find(|importer| importer.path == source.resource) else {
            continue;
        };
        // In one word, so that a value that begins with `-` is no flag.
        let mut file = OsString::from("--file=");
        file.push(&source.path);
        let mut words = vec![file];
        if let Some(action) = matches.get_one::<String>(flags::IF_EXISTS) {
            words.push(format!("--{}={action}", flags::IF_EXISTS).into());
        }
        if let Some(rulebase) = source.rulebase {
            words.push(format!("--rulebase={rulebase}").into());
        }
        // Only a resource whose items live in a container has this flag.
        if let Some((kind, name)) = container
            && importer.takes("retarget")
        {
            if !importer.takes(kind) {
                problems.push(format!(
                    "`{}` is for items that cannot live in a {kind}, so leave out `--{kind}` or the file",
                    source.name
                ));
                continue;
            }
            words.push(format!("--{kind}={name}").into());
            if matches.get_flag("retarget") {
                words.push("--retarget".into());
            }
        }
        if matches.get_flag("force") && importer.takes("force") {
            words.push("--force".into());
        }
        all.push((importer, importer.matches(words)?));
    }
    refuse(problems)?;
    Ok(all)
}

/// Reads and checks every file, without the service.
fn read(steps: &mut [Step<'_>]) -> Result<(), Error> {
    let mut problems = Vec::new();
    let mut contents = Vec::new();
    // All secrets first, because an error may be about another file.
    for step in &*steps {
        match step.import.read() {
            Ok(items) => contents.push(items),
            Err(error) => problems.push(format!("`{}`: {error}", step.source.name)),
        }
    }
    refuse(problems)?;
    let mut problems = Vec::new();
    for (step, items) in steps.iter_mut().zip(contents) {
        let name = &step.source.name;
        if let Some(key) = key_around(&items).filter(|_| !step.import.is_singleton()) {
            problems.push(format!(
                "`{name}` has its list in the key `{key}`, as a file of prisma-airs-cli does; export again with scm, or \
                 take the list out of the key and look for items that the folder only inherited"
            ));
        } else if let Err(error) = step.import.check(items) {
            problems.push(format!("`{name}`: {error}"));
        }
    }
    refuse(problems)
}

/// The one key of a file that has nothing but a list in it.
fn key_around(items: &[Value]) -> Option<&str> {
    let [Value::Object(only)] = items else {
        return None;
    };
    let mut fields = only.iter();
    match (fields.next(), fields.next()) {
        (Some((key, Value::Array(_))), None) => Some(key),
        _ => None,
    }
}

/// The rows of every file, each with its name.
fn report(steps: &[Step<'_>]) -> Vec<Value> {
    let mut report = Vec::new();
    for step in steps {
        for mut row in step.import.rows() {
            row["file"] = step.source.name.as_str().into();
            report.push(row);
        }
    }
    report
}

/// What a yes would do, after a look without a failure.
fn summary(steps: &[Step<'_>]) -> String {
    let rows = report(steps);
    let count = |result: &str| rows.iter().filter(|row| row["result"] == result).count();
    let items: usize = steps.iter().map(|step| step.import.count()).sum();
    format!(
        "of {items} items in {} files, {} would be created and {} updated; `--dry-run` shows each",
        steps.len(),
        count("would create"),
        count("would update"),
    )
}

/// What the imports say about the order of items, and about a change. Each only once.
fn tell_notes(output: &Output, steps: &[Step<'_>]) {
    let order = steps.iter().filter_map(|step| step.import.order_note());
    let changed = steps.iter().filter(|step| step.import.has_changed());
    let done = changed.filter_map(|step| step.import.done_note());
    let mut told = BTreeSet::new();
    for note in order.chain(done).filter(|note| told.insert(*note)) {
        output.status(note);
    }
}

/// Fails if not every file was done, and says how to go on.
fn stopped(steps: &[Step<'_>], result: Result<(), Error>, again: &str) -> Result<(), Error> {
    let go_on = format!("nothing was pushed; {again} when the cause is gone");
    let place = steps.iter().position(|step| step.problem().is_some());
    let left = place.map_or(0, |place| steps.len() - place - 1);
    let left = match left {
        0 => String::new(),
        1 => "; the file after it was not started".into(),
        more => format!("; the {more} files after it were not started"),
    };
    let problem = place.and_then(|place| steps[place].problem());
    let explained =
        |why: Option<String>| why.map_or(go_on.clone(), |why| format!("{why}{left}; {go_on}"));
    match (result, problem) {
        (Ok(()), None) => Ok(()),
        (Ok(()), problem) => Err(Error::Operational(explained(problem))),
        (Err(Error::Operational(why)), _) => Err(Error::Operational(explained(Some(why)))),
        (Err(Error::Interrupted(signal, _)), problem) => Err(Error::Interrupted(
            signal,
            Some(Box::new(Error::Operational(explained(problem)))),
        )),
        (Err(other), _) => Err(other),
    }
}
