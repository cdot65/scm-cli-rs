//! Makes the commands of a resource from its description.

use clap::{Arg, ArgGroup, Command, Id};

use super::api::{Offers, Paging};
use super::describe::{ContainerKind, Field, Need, WorkspaceForm, spell, spell_all};
use super::{PREFER_THE_NAME, Spec, WITHOUT_THE_FLAG};
use crate::flags;

/// The group of `--folder`, `--snippet` and `--device`, of which an item has one.
const CONTAINER: &str = "container";

/// Every flag that a resource can have besides those of its fields.
pub(super) fn common_flags() -> Vec<Arg> {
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

pub(super) fn build(spec: &Spec, offers: Offers) -> Command {
    let names = &spec.names;
    let one = names.one;
    let many = names.many();
    let is_singleton = spec.identity.is_none();
    let verb = |name: &'static str, about: String, container: Need| {
        scope(spec, Command::new(name).about(about), container)
    };
    // `Show the settings`, but `Show one address`.
    let the = if is_singleton { "the" } else { "one" };
    let on_item = |name, about| {
        // An ID says enough, and only the user knows whether it is one.
        let command = verb(name, about, Need::Optional);
        if is_singleton {
            command
        } else {
            command.arg(flags::item())
        }
    };
    let mut commands = Vec::new();

    if let Some(paging) = offers.list {
        let parent = spec.parent.iter().filter(|parent| parent.only_to_list);
        let list = verb("list", format!("List {many}"), Need::Required)
            .visible_alias("ls")
            .args(parent.map(|parent| parent.arg()))
            .args(&spec.filters)
            .args(&spec.days)
            .args(
                spec.has_start_and_end
                    .then(|| [flags::start(), flags::end()])
                    .into_iter()
                    .flatten()
                    .map(|time| time.required(spec.needs_start_and_end)),
            )
            .args(name_pointer(spec).then(flags::name))
            .arg(flags::search());
        commands.push(pages(spec, list, paging));
    }
    if (offers.get || offers.list.is_some()) && !spec.no_get {
        commands.push(on_item("get", format!("Show {the} {one}")));
    }
    if offers.create {
        let mut create = verb("create", format!("Create one {one}"), Need::Optional)
            .args([flags::file(), flags::dry_run()]);
        if let Some(note) = spec.create_note {
            create = create.after_help(note);
        }
        // What the flags give would never be enough.
        let needs_file = spec.takes_a_file_to_create();
        if needs_file {
            create = create.mut_arg("file", |file| file.required(true));
        }
        if name_pointer(spec) && !spec.has_name_field() && !needs_file {
            create = create.arg(
                flags::new_name()
                    .required_unless_present("file")
                    .conflicts_with("file"),
            );
        }
        for field in spec.fields.iter().filter(|_| !needs_file) {
            create = create.args(field.flags().into_iter().map(|flag| {
                let flag = flag.conflicts_with("file");
                let flag = match finding_limit(spec, field) {
                    Some(limit) => flag.help(format!("{}; {limit}", field.help)),
                    None => flag,
                };
                match (field.required, field.group) {
                    // A group of flags is required together, below.
                    (true, None) if field.flag_ids().len() == 1 => {
                        flag.required_unless_present("file")
                    }
                    _ => flag,
                }
            }));
        }
        if !needs_file {
            create = groups(spec, create, true);
        }
        commands.push(secret_output(spec, create));
    }
    // An item whose fields all come from a file has nothing that a flag could change.
    let has_flags = spec.fields.iter().any(|field| !field.flag_ids().is_empty());
    let has_new_name = spec
        .identity
        .is_some_and(|identity| identity.name.is_some() && !identity.has_fixed_name);
    let can_say = has_flags || has_new_name || spec.update_from_file;
    if (offers.update || offers.replace) && can_say {
        let about = format!("Change the given fields of {the} {one}");
        let mut update = on_item("update", about).arg(flags::dry_run());
        if spec.asks.is_some() {
            update = update.arg(flags::force());
        }
        if let Some(note) = spec.update_note {
            update = update.after_help(note);
        }
        if has_new_name {
            update = update.arg(flags::new_name());
        }
        let changing = spec.fields.iter().filter(|field| !field.only_on_create);
        update = update.args(changing.flat_map(|field| {
            let flags = field.flags().into_iter();
            flags.map(|flag| flag.required(field.never_returned))
        }));
        update = update.args(spec.fields.iter().flat_map(|field| {
            let is_other = |other: &&Field| {
                other.flag == field.flag || (field.group.is_some() && other.group == field.group)
            };
            let others = spec.fields.iter().filter(is_other);
            let others: Vec<String> = others.flat_map(Field::flag_ids).collect();
            field.single_flags(&others)
        }));
        if spec.update_from_file {
            let own: Vec<_> = spec.fields.iter().flat_map(Field::flag_ids).collect();
            update = update.mut_args(|flag| {
                let id = flag.get_id().as_str();
                let is_field = id == "name" || own.iter().any(|own| own == id);
                if is_field {
                    flag.conflicts_with("file")
                } else {
                    flag
                }
            });
            update = update.arg(flags::file());
        }
        commands.push(groups(spec, update, false));
    }
    if offers.replace {
        let about = format!("Replace {the} {one} with a whole new definition");
        let mut replace =
            on_item("replace", about).args([flags::file().required(true), flags::dry_run()]);
        if spec.asks.is_some() {
            replace = replace.arg(flags::force());
        }
        commands.push(replace);
    }
    if offers.delete && !is_singleton {
        commands.push(
            on_item("delete", format!("Delete one {one}"))
                .visible_alias("rm")
                .args([flags::force(), flags::dry_run()]),
        );
    }
    for (action, _) in &spec.actions {
        // The item comes first, because an action has no other arguments than flags.
        let action = scope(spec, secret_output(spec, action.clone()), Need::Optional);
        commands.push(if is_singleton {
            action
        } else {
            action.arg(flags::item())
        });
    }
    for list in &spec.item_lists {
        let command = scope(spec, list.command.clone(), Need::Optional)
            .args([flags::item(), flags::search()]);
        commands.push(pages(spec, command, list.paging));
    }
    if can_import(spec, offers) && !spec.no_export {
        let (export, import) = if is_singleton {
            (
                format!("Write the {one} to a file"),
                format!("Change the {one} as a file says"),
            )
        } else {
            (
                format!("Write {many} to a file; all of them unless one is named"),
                if !spec.shown_once("create").is_empty() {
                    format!("Update {many} from a file; new ones need `create`")
                } else {
                    format!("Create and update {many} from a file")
                },
            )
        };
        let mut command = verb("export", export, Need::Optional)
            .args([flags::to_file(), flags::force()])
            .after_help(
                "The file is YAML, or JSON with `--output json`. Secrets are written \
                 as `[redacted]`.",
            );
        if !is_singleton {
            command = command.arg(flags::item().required(false));
        }
        commands.push(command);
        let mut command = verb("import", import, Need::Optional)
            .args([flags::file().required(true), flags::dry_run()]);
        if spec.asks.is_some() {
            command = command.arg(flags::force());
        }
        if !is_singleton && !spec.containers.is_empty() {
            command = command.arg(flags::retarget().requires(CONTAINER));
        }
        // Without an item that it could create, there is nothing to choose.
        if !is_singleton && spec.shown_once("create").is_empty() {
            command = command.arg(flags::if_exists());
        }
        commands.push(command);
    }
    for command in &mut commands {
        if spec.updated_by(command.get_name()).is_some() {
            *command = std::mem::take(command).arg(flags::updated_by());
        }
        let is_change = ["update", "replace", "import"].contains(&command.get_name());
        let test = spec
            .test
            .filter(|_| is_change || command.get_name() == "create");
        if test.is_some() {
            *command = std::mem::take(command).arg(flags::validate());
        }
        if spec.has_published && ["list", "get"].contains(&command.get_name()) {
            *command = std::mem::take(command).arg(flags::published());
        }
        let draft = spec.draft.as_ref();
        let draft = draft.filter(|_| is_change || command.get_name() == "create");
        if draft.is_some() {
            *command = std::mem::take(command).arg(flags::draft());
        }
        let sends_item = is_change || spec.sends_item.contains(&command.get_name());
        let is_import = command.get_name() == "import";
        let is_file = ["export", "import"].contains(&command.get_name());
        let is_delete = command.get_name() == "delete";
        let shows_all = match spec.identity {
            Some(_) => command.get_name() == "list",
            None => command.get_name() == "get",
        };
        let is_export = command.get_name() == "export";
        let has_default = spec.workspace.is_some_and(WorkspaceForm::has_default);
        let on_item = command.get_positionals().next().is_some();
        let notes = [
            spec.help_note.filter(|_| shows_all).map(str::to_owned),
            spec.get_help
                .filter(|_| command.get_name() == "get")
                .map(str::to_owned),
            spec.delete_help.filter(|_| is_delete).map(str::to_owned),
            spec.deleted_mark.filter(|_| is_delete).map(|_| {
                if spec.deleted_text.is_some() {
                    return format!("The service archives the {one}. `get` with its ID still shows it.");
                }
                format!(
                    "The service only marks the {one} as deleted, which may take a while. `get` with its ID \
                     still shows it."
                )
            }),
            spec.deletion_requested.filter(|_| is_delete).map(|how_to_tell| {
                format!("The service only takes the request, so the {one} may be there for a while: {how_to_tell}.")
            }),
            item_note(spec).filter(|_| on_item),
            spec.change_help.filter(|_| is_change).map(str::to_owned),
            spec.change_note.filter(|_| sends_item).map(str::to_owned),
            // `create` is about nothing that is there.
            spec.only_shows
                .and_then(|shown| shown.no_items)
                .filter(|_| command.get_name() != "create")
                .map(str::to_owned),
            spec.workspace.filter(|_| is_export).map(|_| {
                "The file does not say which workspace it comes from, and `import` takes it for any.".into()
            }),
            has_default.then(|| WITHOUT_THE_FLAG.to_owned()),
            spec.has_rulebase.then(|| RULES_OF_SNIPPETS.to_owned()),
            spec.export_note.filter(|_| is_file).map(str::to_owned),
            spec.order_note
                .filter(|_| is_import || command.get_name() == "create")
                .map(sentence),
            spec.no_new_in_post
                .filter(|_| is_import || command.get_name() == "create")
                .map(sentence),
            test.map(|test| {
                format!(
                    "With `--validate` the service contacts {} and sends it {}. Without the flag, scm asks it not \
                     to.",
                    test.whom, test.what
                )
            }),
            draft.map(|draft| {
                let each = if is_import {
                    " It does so one after another, and not for one that is like that already."
                } else {
                    ""
                };
                format!(
                    "The service runs {}.{each} With `--draft` it runs nothing, and what is saved is \
                     a DRAFT, also if it was ACTIVE before.",
                    draft.runs
                )
            }),
        ];
        for note in notes.into_iter().flatten() {
            *command = with_note(std::mem::take(command), &note);
        }
    }
    let command = Command::new(names.name)
        .about(names.about)
        .subcommand_required(true)
        .subcommands(commands);
    match spec.help_note {
        Some(note) => command.after_help(note),
        None => command,
    }
}

/// See `Call::rulebase_of`.
const RULES_OF_SNIPPETS: &str = "In a snippet, `--rulebase` only decides where a new rule goes: the service gives the rules of \
                                 both rulebases there in one list, and does not say which rule is in which. So \
                                 `list` shows both, every other command finds a rule of either, and an export does \
                                 not say the rulebase.";

/// What the help of each command on an item says at its end. The item argument itself is the same
/// everywhere.
fn item_note(spec: &Spec) -> Option<String> {
    let slug = spec.identity?.slug;
    let slug = slug.map(|_| "The item can also be given by its slug.".to_owned());
    let limit = spec.finding_limit();
    let limit = limit.map(|limit| format!("Note that {limit}."));
    let changes = spec.id_changes().then(|| format!("The {PREFER_THE_NAME}."));
    let notes: Vec<String> = slug.into_iter().chain(limit).chain(changes).collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

/// The command with that note at the end of its own help, if it is about an item.
pub(super) fn with_item_note(spec: &Spec, command: Command) -> Command {
    let has = |id: &str| command.get_arguments().any(|arg| arg.get_id() == id);
    // One with a window of its own says itself where it looks for the item.
    match item_note(spec).filter(|_| has("item") && !has("days")) {
        Some(note) => with_note(command, &note),
        None => command,
    }
}

/// A note as a sentence of its own.
fn sentence(note: &str) -> String {
    let mut letters = note.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

/// Adds a paragraph to the end of the help.
pub(crate) fn with_note(command: Command, note: &str) -> Command {
    let own = command.get_after_help().map(|help| format!("{help}\n\n"));
    let help = own.unwrap_or_default() + note;
    command.after_help(help)
}

/// Which items of another resource the name in `field` finds, if `create` looks one up by it.
fn finding_limit(spec: &Spec, field: &Field) -> Option<String> {
    let lookup = spec.lookup.as_ref()?;
    let is_by = field.pointer == lookup.by;
    is_by.then(|| lookup.spec.finding_limit()).flatten()
}

/// Adds the flags that say how much of a list to show.
fn pages(spec: &Spec, command: Command, paging: Paging) -> Command {
    let command = command.args([flags::limit(), flags::all().conflicts_with("limit")]);
    match paging {
        Paging::Offset { .. } => command.arg(flags::offset()),
        Paging::Cursor { .. } if spec.cursor_needs_filters => command
            .arg(flags::cursor())
            .after_help("With `--cursor`, give the filters of that list again."),
        Paging::Cursor { .. } => {
            // They would change nothing: the cursor belongs to the list that it came from.
            let own = |flag: &&Arg| {
                let mut own = spec.own_filters.iter();
                own.any(|(name, _)| flag.get_id() == *name)
            };
            let flags = spec.filters.iter().filter(|flag| !own(flag));
            let flags = flags.chain(&spec.days).map(|flag| flag.get_id().clone());
            let times = spec.has_start_and_end && !spec.needs_start_and_end;
            let times = times.then(|| ["start", "end"].map(Id::from));
            let others: Vec<Id> = flags.chain(times.into_iter().flatten()).collect();
            command.arg(flags::cursor().conflicts_with_all(others))
        }
        Paging::Whole | Paging::Number { .. } => command,
    }
}

/// What is exported can be imported, or there is no `export` either. A file does not say which parent its
/// items belong to, so they could end up in another one.
pub(super) fn can_import(spec: &Spec, offers: Offers) -> bool {
    let can_change = (offers.update || offers.replace) && spec.parent.is_none();
    can_change && (spec.identity.is_none() || (offers.create && offers.list.is_some()))
}

/// Whether the items have a name.
fn name_pointer(spec: &Spec) -> bool {
    spec.identity
        .is_some_and(|identity| identity.name_pointer().is_some())
}

/// Adds the flags that say where the command acts.
fn scope(spec: &Spec, command: Command, container: Need) -> Command {
    let parent = spec.parent.iter().filter(|parent| !parent.only_to_list);
    let command = command
        .args(parent.map(|parent| parent.arg()))
        .args(&spec.scopes);
    if spec.containers.is_empty() {
        return command;
    }
    command
        .args(spec.containers.iter().copied().map(ContainerKind::flag))
        .group(
            ArgGroup::new(CONTAINER)
                .args(spec.containers.iter().map(|kind| kind.key()))
                .required(container == Need::Required),
        )
}

/// Adds `--secret-output` if the service shows a secret only in the answer to this command, and says in the help
/// what the file has if there are several. A dry run has no answer.
fn secret_output(spec: &Spec, command: Command) -> Command {
    let secrets = spec.shown_once(command.get_name());
    if secrets.is_empty() {
        return command;
    }
    let is_one = secrets.len() == 1;
    let flag = flags::secret_output();
    let is_dry_run = |other: &Arg| other.get_id() == "dry-run";
    let flag = if command.get_arguments().any(is_dry_run) {
        flag.required_unless_present("dry-run")
    } else {
        flag.required(true)
    };
    let command = command.arg(flag);
    if is_one {
        return command;
    }
    let beside = spec.saved_beside(command.get_name());
    let note = format!(
        "The file of `--secret-output` is one JSON object with {}, each in its place as in the answer of the service.",
        spell_all(beside.into_iter().chain(secrets), "and")
    );
    let optional = spec.shown_if_sent(command.get_name());
    let optional = optional.iter().map(|(pointer, why)| {
        format!(
            " It lacks `{}` if the service does not send that: {why}.",
            spell(pointer)
        )
    });
    let own = command.get_after_help().map(|help| format!("{help}\n\n"));
    command.after_help(own.unwrap_or_default() + &note + &optional.collect::<String>())
}

/// Lets only one flag of each group be used, and asks for one if the group is required.
fn groups(spec: &Spec, command: Command, creating: bool) -> Command {
    let mut command = command;
    let mut done: Vec<&str> = Vec::new();
    for group in spec.fields.iter().filter_map(|field| field.group) {
        if done.contains(&group) {
            continue;
        }
        done.push(group);
        let members = spec
            .fields
            .iter()
            .filter(|field| field.group == Some(group) && (creating || !field.only_on_create));
        let ids: Vec<String> = members.clone().flat_map(Field::flag_ids).collect();
        let mut args = ArgGroup::new(format!("one-of-{group}")).args(ids.clone());
        if creating && members.clone().any(|field| field.required) {
            // `--file` is one more way to say it.
            args = args.arg("file").required(true);
        }
        if !ids.is_empty() {
            command = command.group(args);
        }
    }
    command
}

/// The flags of a container as they are typed, for a message.
pub(super) fn container_flags(spec: &Spec) -> String {
    let flags: Vec<String> = spec
        .containers
        .iter()
        .map(|kind| format!("`--{}`", kind.key()))
        .collect();
    match flags.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}
