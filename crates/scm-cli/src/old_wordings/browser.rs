//! The old commands of `browser`, which had 123 of them.

use clap::Command;

use super::command_of;
use crate::shortcut::Program;

/// Old words that stood for another one.
const SHORT: &[(&str, &str)] = &[
    ("user", "users"),
    ("user-group", "user-groups"),
    ("device", "devices"),
    ("device-group", "device-groups"),
    ("apps", "applications"),
    ("app-groups", "application-groups"),
    ("app-tags", "application-tags"),
    ("asset", "assets"),
    ("requests", "user-requests"),
    ("evidence", "evidences"),
    ("integration", "integrations"),
    ("configuration", "config"),
    ("policies", "policy"),
    ("access", "access-and-data"),
    ("signin", "sign-in"),
    ("rule", "rules"),
    ("section", "sections"),
    ("ls", "list"),
    ("rm", "delete"),
];

const PLANE: &str = "<plane>";
const PLANES: &[&str] = &["access-and-data", "customization", "security", "sign-in"];

/// A flag, and how the sentence about it goes on.
type Flags = &'static [(&'static str, &'static str)];

struct Entry {
    old: &'static str,
    /// What it is now, with `|` between two commands that take its place.
    new: &'static str,
    /// If nothing takes its place, why. Then `new` is where to look.
    why: Option<&'static str>,
    flags: Flags,
}

const fn entry(old: &'static str, new: &'static str, flags: Flags) -> Entry {
    Entry {
        old,
        new,
        why: None,
        flags,
    }
}

impl Entry {
    const fn without(self, why: &'static str) -> Self {
        Self {
            why: Some(why),
            ..self
        }
    }
}

/// What became of the flags that several commands had, where an entry does not say it.
const FLAGS: Flags = &[
    ("--set", "is gone; use the flag of the field, or a file"),
    (
        "--set-string",
        "is gone; use the flag of the field, or a file",
    ),
    ("--clear", "is gone; use the flag of the field, or a file"),
    ("--sort", "is gone"),
    ("--order", "is gone"),
    (
        "--include-total-count",
        "is gone; `scm` says by itself when there are more",
    ),
    ("--config-version", "is gone; `scm` reads the draft"),
    ("--param", "is gone"),
    (
        "--id",
        "is gone; name one item after the command, and run it once for each",
    ),
    ("--delete-rules", "is gone; the rules stay"),
    ("--content-type", "is gone"),
];

/// The same for a command that can show what is published.
const VERSION: (&str, &str) = (
    "--config-version",
    "is now `--published` for `active`; `scm` reads the draft by itself",
);

#[rustfmt::skip]
const ENTRIES: &[Entry] = &[
    entry("users list", "users list", &[("--include-deleted", "is now `--with-deleted`"), ("--email", "is now `--name`, which wants the whole address"), ("--name", "is now `--search`, because the name of a user is the email address"), ("--group-id", "is now `--user-group-id`")]),
    entry("users get", "users get", &[]),
    entry("users suspend", "users suspend", &[]),
    entry("users resume", "users resume", &[]),
    entry("users force-reauth", "users force-reauth", &[]),
    entry("user-groups list", "user-groups list", &[]),
    entry("user-groups get", "user-groups get", &[]),
    entry("user-groups create", "user-groups create", &[("--user-id", "is now `--user`")]),
    entry("user-groups update", "user-groups update", &[("--file", "is now `--file` of `import`")]),
    entry("user-groups delete", "user-groups delete", &[]),
    entry("user-groups members", "user-groups get", &[]),
    entry("devices list", "devices list", &[("--hostname", "is now `--name`, which wants the whole name; `--search` finds a part")]),
    entry("devices get", "devices get", &[]),
    entry("devices suspend", "devices suspend", &[]),
    entry("devices resume", "devices resume", &[]),
    entry("devices force-reauth", "devices force-reauth", &[]),
    entry("devices archive", "devices archive", &[]),
    entry("devices restore", "devices unarchive", &[]),
    entry("devices delete", "devices delete", &[]),
    entry("device-groups list", "device-groups list", &[("--name", "now wants the whole name; `--search` finds a part")]),
    entry("device-groups get", "device-groups get", &[]),
    entry("device-groups create", "device-groups create", &[("--description", "is gone, because the service has none here")]),
    entry("device-groups update", "device-groups replace", &[("--description", "is gone, because the service has none here")]),
    entry("device-groups patch", "device-groups update", &[("--file", "is now `--file` of `replace`, which wants the whole group"), ("--description", "is gone, because the service has none here")]),
    entry("device-groups delete", "device-groups delete", &[]),
    entry("applications list", "applications list", &[("--name", "now wants the whole name; `--search` finds a part"), ("--by-type", "is now `--type`"), ("--tag-id", "is gone, because no list has a filter for it"), ("--tag-name", "is gone, because no list has a filter for it"), ("--include-catalog-attributes", "is gone")]),
    entry("applications get", "applications get", &[("--type", "is gone, because the ID is enough")]),
    entry("applications create", "applications create", &[]),
    entry("applications patch", "applications update", &[("--type", "is gone, because the ID is enough"), ("--file", "is now `--file` of `import`")]),
    entry("applications delete", "applications delete", &[("--type", "is gone, because the ID is enough")]),
    entry("applications bulk-create", "applications import", &[("--type", "is now the field `type` of each item in the file")]),
    entry("applications bulk-delete", "applications delete", &[]),
    entry("applications categories", "application-categories list", &[]),
    entry("applications plugins list", "application-plugins list", &[]),
    entry("applications plugins get", "application-plugins get", &[]),
    entry("applications plugins create", "application-plugins create", &[]),
    entry("applications plugins update", "application-plugins replace", &[]),
    entry("applications plugins delete", "application-plugins delete", &[]),
    entry("application-groups list", "application-groups list", &[("--name", "now wants the whole name; `--search` finds a part")]),
    entry("application-groups get", "application-groups get", &[]),
    entry("application-groups create", "application-groups create", &[]),
    entry("application-groups patch", "application-groups update", &[("--file", "is now `--file` of `import`")]),
    entry("application-groups delete", "application-groups delete", &[]),
    entry("application-tags list", "application-tags list", &[("--name", "now wants the whole name; `--search` finds a part")]),
    entry("application-tags get", "application-tags get", &[]),
    entry("application-tags create", "application-tags create", &[("--description", "is gone, because the service has none here")]),
    entry("application-tags update", "application-tags update", &[("--description", "is gone, because the service has none here"), ("--file", "is now `--file` of `import`")]),
    entry("application-tags delete", "application-tags delete", &[]),
    entry("application-tags bulk-update", "applications update", &[]),
    entry("assets upload-background-image", "assets create --kind background-image", &[]),
    entry("assets upload-browser-icon", "assets create --kind browser-icon", &[]),
    entry("assets upload-company-logo", "assets create --kind company-logo", &[]),
    entry("assets upload-eula", "assets create --kind eula", &[]),
    entry("assets upload-pac-file", "assets create --kind pac-file", &[]),
    entry("assets upload-web-app-icon", "assets create --kind web-app-icon", &[]),
    entry("user-requests list", "user-requests list", &[("--request-type", "is now `--type`")]),
    entry("user-requests get", "user-requests get", &[]),
    entry("user-requests action", "user-requests approve|user-requests decline", &[("--action", "is now the command itself"), ("--bypass-timeframe", "belongs to `approve`, as `--duration`"), ("--reason", "is gone, because the service has no such field"), ("--bypass-app-scope", "is gone")]),
    entry("user-requests revoke", "user-requests revoke", &[("--file", "is gone; use `--comment`")]),
    entry("evidences recordings list", "recordings list", &[("--user-id", "is now `--user`, which wants the email address or the ID of `users list`"), ("--start-time", "is now `--start`"), ("--end-time", "is now `--end`")]),
    entry("evidences recordings download", "recordings list", &[]).without("has no new form yet, because nobody has seen how the service hands out the file"),
    entry("evidences screenshots list", "screenshots list", &[("--user-id", "is now `--user`, which wants the email address or the ID of `users list`"), ("--start-time", "is now `--start`"), ("--end-time", "is now `--end`")]),
    entry("evidences screenshots download", "screenshots list", &[]).without("has no new form yet, because nobody has seen how the service hands out the file"),
    entry("integrations cloud-storage list", "cloud-storage list", &[]),
    entry("integrations cloud-storage get", "cloud-storage get", &[]),
    entry("integrations cloud-storage create", "cloud-storage create", &[]),
    entry("integrations cloud-storage update", "cloud-storage update", &[("--file", "is gone; use the flag of each field")]),
    entry("integrations cloud-storage delete", "cloud-storage delete", &[]),
    entry("integrations idp-application-sync list", "idp-application-sync list", &[]),
    entry("integrations idp-application-sync get", "idp-application-sync get", &[]),
    entry("config pending-changes", "pending-changes list", &[("--entity-type", "is now `--type`"), ("--last-updated-by", "is now `--changed-by`")]),
    entry("config publish", "publish", &[]),
    entry("config partial-publish", "publish --change", &[("--entity-id", "is now `--change`")]),
    entry("config discard", "discard", &[]),
    entry("config export-terraform", "export-terraform", &[("--include-baseline-rules", "is now `--without-baseline-rules`, if it was `false`"), ("--output-file", "is now `--to-file`")]),
    entry("policy <plane> overview", "policy <plane>-rules list|policy <plane>-sections list", &[("--name", "now wants the whole name; `--search` finds a part"), ("--id", "is now the item after `get`"), ("--control", "is gone, because no list has a filter for it"), ("--user", "is gone, because no list has a filter for it"), ("--user-group", "is gone, because no list has a filter for it"), ("--device-group", "is gone, because no list has a filter for it"), ("--application", "is gone, because no list has a filter for it"), ("--application-group", "is gone, because no list has a filter for it")]),
    entry("policy <plane> positions replace", "policy <plane>-rules move|policy <plane>-sections move", &[]).without("was dropped, because a rule or a section now moves one at a time"),
    entry("policy <plane> positions patch", "policy <plane>-rules move|policy <plane>-sections move", &[("--file", "is gone; `--top`, `--bottom`, `--before` or `--after` says where to")]),
    entry("policy <plane> rules create", "policy <plane>-rules create", &[]),
    entry("policy <plane> rules get", "policy <plane>-rules get", &[]),
    entry("policy <plane> rules patch", "policy <plane>-rules update", &[]),
    entry("policy <plane> rules delete", "policy <plane>-rules delete", &[]),
    entry("policy <plane> sections create", "policy <plane>-sections create", &[("--description", "is gone, because the service has none here")]),
    entry("policy <plane> sections get", "policy <plane>-sections get", &[]),
    entry("policy <plane> sections update", "policy <plane>-sections update", &[("--description", "is gone, because the service has none here"), ("--file", "is gone; use `--name`")]),
    entry("policy <plane> sections patch", "policy <plane>-sections update|policy <plane>-sections move", &[("--description", "is gone, because the service has none here"), ("--file", "is gone; use `--name`, and `move` for the place")]),
    entry("policy <plane> sections delete", "policy <plane>-sections delete", &[]),
];

/// The error for `words`, which came after `browser`, without the link to the guide. Nothing if they do not name an
/// old command. If `may_be_new`, that is so too for a command that is right as it was typed. It repeats only what is in
/// the tables above.
pub(super) fn find(
    program: Program,
    root: &Command,
    words: &[&str],
    flags: &[&str],
    may_be_new: bool,
) -> Option<String> {
    let (entry, plane) = entry_of(words)?;
    let in_plane = |text: &str| text.replace(PLANE, plane);
    let old = in_plane(entry.old);
    let forms: Vec<String> = in_plane(entry.new)
        .split('|')
        .map(|form| format!("browser {form}"))
        .collect();
    let typed = format!("browser {}", words.join(" "));
    let now = command_of(root, &typed).filter(|now| may_be_new && !now.has_subcommands());
    let is_there = |flag: &str| {
        let mut known = now.into_iter().flat_map(Command::get_arguments);
        known.any(|known| known.get_long() == flag.strip_prefix("--"))
    };
    let common = FLAGS
        .iter()
        .filter(|(flag, _)| !entry.flags.iter().any(|(own, _)| own == flag));
    let changed = entry.flags.iter().chain(common);
    let changed = changed.filter(|(flag, _)| flags.contains(flag) && !is_there(flag));
    let has_versions = forms.iter().all(|form| {
        let now = command_of(root, form);
        now.is_some_and(|now| now.get_arguments().any(|flag| flag.get_id() == "published"))
    });
    let changed: String = changed
        .map(|known| match known.0 == VERSION.0 && has_versions {
            true => &VERSION,
            false => known,
        })
        .map(|(flag, now)| format!("; `{flag}` {now}"))
        .collect();
    if now.is_some() && changed.is_empty() {
        return None;
    }
    let spelled: Vec<String> = forms.iter().map(|form| program.spell(form)).collect();
    let spelled = format!("`{}`", spelled.join("` or `"));
    let are_there = forms.iter().all(|form| command_of(root, form).is_some());
    let later = if are_there {
        ""
    } else {
        ", which is still to come"
    };
    Some(match entry.why {
        Some(why) => format!("`browser {old}` {why}; see {spelled}{later}"),
        None => format!("`browser {old}` from prisma-airs-cli is now {spelled}{later}{changed}"),
    })
}

/// Whether `words`, which came after `browser`, name an old command.
pub(super) fn is_old(words: &[&str]) -> bool {
    entry_of(words).is_some()
}

/// The entry that `words` begin with, and the policy that they name.
fn entry_of(words: &[&str]) -> Option<(&'static Entry, &'static str)> {
    let whole = words.iter().map(|word| {
        let short = SHORT.iter().find(|(short, _)| short == word);
        short.map_or(*word, |(_, whole)| whole)
    });
    let mut whole: Vec<&str> = whole.collect();
    let plane = match whole.as_mut_slice() {
        ["policy", plane, ..] => {
            let found = PLANES.iter().find(|known| *known == plane)?;
            *plane = PLANE;
            found
        }
        _ => "",
    };
    let is_typed = |entry: &&Entry| {
        let mut words = whole.iter();
        entry.old.split(' ').all(|old| words.next() == Some(&old))
    };
    Some((ENTRIES.iter().find(is_typed)?, plane))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_an_entry_for_each_old_command() {
        let of = |entry: &Entry| if entry.old.contains(PLANE) { 4 } else { 1 };
        assert_eq!(ENTRIES.iter().map(of).sum::<usize>(), 123);
        for entry in ENTRIES {
            let words: Vec<&str> = entry.old.split(' ').collect();
            let words: Vec<&str> = words
                .iter()
                .map(|word| if *word == PLANE { "security" } else { word })
                .collect();
            let (found, _) = entry_of(&words).unwrap();
            assert_eq!(found.old, entry.old);
        }
    }

    /// As soon as a command is there, its flags have to be those that the errors name.
    #[test]
    fn each_new_flag_of_a_command_that_is_there_exists() {
        let root = crate::command();
        for entry in ENTRIES {
            for form in entry.new.replace(PLANE, "security").split('|') {
                let Some(command) = command_of(&root, &format!("browser {form}")) else {
                    continue;
                };
                let has = |flag: &str| {
                    let mut known = command.get_arguments();
                    known.any(|known| known.get_long() == flag.strip_prefix("--"))
                };
                let named = entry.flags.iter().filter_map(|(_, now)| {
                    // The file belongs to another command than the one that is named.
                    if now.starts_with("is now `--file` of `") {
                        return None;
                    }
                    let new = now.strip_prefix("is now `")?.split('`').next()?;
                    new.starts_with("--").then_some(new)
                });
                let in_form = form.split(' ').filter(|word| word.starts_with("--"));
                for flag in named.chain(in_form) {
                    assert!(has(flag), "`{form}` has no {flag}");
                }
            }
        }
    }

    #[test]
    fn the_version_has_a_new_flag_only_where_there_are_two() {
        let root = crate::command();
        for (words, has_two) in [
            (&["application-groups", "list"][..], true),
            (&["policy", "sign-in", "overview"], true),
            (&["policy", "security", "sections", "get"], true),
            (&["users", "list"], false),
            (&["config", "pending-changes"], false),
        ] {
            let error = find(Program::Scm, &root, words, &["--config-version"], true);
            let error = error.unwrap_or_default();
            assert_eq!(error.contains("`--published`"), has_two, "{error}");
            assert!(error.contains("reads the draft"), "{error}");
        }
    }

    #[test]
    fn a_command_that_is_right_is_no_old_wording() {
        let root = crate::command();
        let error = |words: &[&str], flags: &[&str], may_be_new| {
            let error = find(Program::Scm, &root, words, flags, may_be_new);
            error.unwrap_or_default()
        };
        assert_eq!(error(&["users", "ls"], &["--limit", "--name"], true), "");
        assert_eq!(error(&["users", "s3cret"], &["--email"], true), "");
        assert_eq!(error(&["users"], &[], false), "");
        let flag = error(&["users", "list"], &["--email", "--name"], true);
        assert!(flag.contains("`--email` is now `--name`"), "{flag}");
        assert!(!flag.contains("`--search`"), "{flag}");
        let group = error(&["user", "list"], &[], true);
        assert!(group.contains("`scm browser users list`"), "{group}");
        assert!(!error(&["users", "list"], &[], false).is_empty());
    }
}
