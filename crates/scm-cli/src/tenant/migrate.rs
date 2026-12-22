//! `scm workflows migrate-to-scm-cli`: copies the tenants of prisma-airs-cli, once.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgMatches, Command, value_parser};
use serde_json::{Value, json};

use super::Name;
use super::old::{self, Old, OldTenant};
use super::store::{Change, Store};
use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::private::user_folder;
use crate::shortcut::Program;

pub(crate) const NAME: &str = "migrate-to-scm-cli";

const FROM: &str = "from";

/// Stands for the folder that was typed, which no message repeats.
const TYPED: &str = "<from>";

const COLUMNS: &[Column] = &[
    Column::new("Old name", "/old_name"),
    Column::new("Name", "/name"),
    Column::new("TSG ID", "/tsg_id"),
    Column::new("Action", "/action"),
    Column::new("Selected", "/selected"),
    Column::new("Not copied", "/not_copied"),
];

pub(crate) fn command() -> Command {
    Command::new(NAME)
        .about("Copy the registered tenants of prisma-airs-cli")
        .arg(
            Arg::new(FROM)
                .long(FROM)
                .value_name("DIR")
                .value_parser(value_parser!(PathBuf))
                .help("Folder of prisma-airs-cli [default: ~/.config/airs-cli]"),
        )
        .args([flags::force(), flags::dry_run()])
        .after_help(
            "The old folder is only read. A tenant whose name is already registered is skipped; \
             with `--force` it is replaced.",
        )
}

/// `matches` is what clap made of the words after `scm`.
pub(crate) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    if globals.tenant.is_some() {
        return Err(Error::Usage(
            "`--tenant` cannot be used here, because the command copies every tenant".into(),
        ));
    }
    let force = matches.get_flag("force");
    let dry_run = matches.get_flag("dry-run");
    let store = Store::locate()?;
    let old = match matches.get_one::<PathBuf>(FROM) {
        Some(typed) => old::read(&store, typed, Path::new(TYPED))?,
        None => {
            let folder = user_folder("XDG_CONFIG_HOME", ".config")
                .map_err(|error| Error::Operational(error.to_string()))?
                .join("airs-cli");
            old::read(&store, &folder, &folder)?
        }
    };

    let mut plan = Plan::new(program, &store, &old, force)?;
    if !dry_run && plan.changes_something() {
        let change = store.change()?;
        // Another program may have changed something until now.
        plan = Plan::new(program, &store, &old, force)?;
        plan.carry_out(&change)?;
    }
    plan.report(program, &old, dry_run, &Output::new(&globals))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Copy,
    Replace,
    Skip,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Replace => "replace",
            Self::Skip => "skip",
        }
    }
}

/// What to do, given the tenants that are registered now.
struct Plan<'a> {
    steps: Vec<(&'a OldTenant, Action)>,
    /// The tenant that is selected already.
    selected: Option<Name>,
    /// The one to select, only if none is.
    select: Option<Name>,
}

/// The old name with the new one, if they differ.
fn renamed(tenant: &OldTenant) -> Option<String> {
    let name = tenant.name.as_str();
    (tenant.old_name != name).then(|| format!("{} -> {name}", tenant.old_name))
}

impl<'a> Plan<'a> {
    /// Fails if any tenant that would be copied is not valid, so that nothing is copied then.
    fn new(program: Program, store: &Store, old: &'a Old, force: bool) -> Result<Self, Error> {
        let names = store.names()?;
        // A selection can outlive its tenant, and then selects nothing.
        let selected = store.marked(program)?.filter(|name| names.contains(name));
        let steps: Vec<_> = old
            .tenants
            .iter()
            .map(|tenant| match names.contains(&tenant.name) {
                false => (tenant, Action::Copy),
                true if force => (tenant, Action::Replace),
                true => (tenant, Action::Skip),
            })
            .collect();

        let refused: Vec<String> = steps
            .iter()
            .filter(|(_, action)| *action != Action::Skip)
            .filter_map(|(tenant, _)| {
                let problem = tenant.tenant.as_ref().err()?;
                let shown = renamed(tenant).unwrap_or_else(|| tenant.old_name.clone());
                Some(format!("{shown}: {problem}"))
            })
            .collect();
        if !refused.is_empty() {
            let selects = if names.is_empty() {
                "; the first one registered becomes the selected one"
            } else {
                ""
            };
            return Err(Error::Operational(format!(
                "nothing was copied, because scm cannot take over every tenant: {}; correct it in \
                 prisma-airs-cli, or register it with `{}`, under the new name if one is shown, and run \
                 this again without `--force`, which skips it{selects}",
                refused.join("; "),
                program.spell("tenant add"),
            )));
        }

        let mut select = None;
        if selected.is_none()
            && let Some(wanted) = &old.selected
            && let Some((tenant, action)) = steps.iter().find(|(old, _)| old.name == *wanted)
        {
            // One that was there already may be another tenant with the same name, or broken.
            let is_same = *action != Action::Skip
                || store
                    .load(program, wanted)
                    .is_ok_and(|registered| registered.tsg_id == tenant.tsg_id);
            select = is_same.then(|| wanted.clone());
        }
        Ok(Self {
            steps,
            selected,
            select,
        })
    }

    fn changes_something(&self) -> bool {
        self.select.is_some() || self.steps.iter().any(|(_, action)| *action != Action::Skip)
    }

    /// The selection comes last. A program that is killed leaves tenants of which none is selected,
    /// and the next run goes on from there.
    fn carry_out(&self, change: &Change) -> Result<(), Error> {
        if self.selected.is_none() {
            // What a tenant that is gone left must not select a new one of the same name.
            change.deselect()?;
        }
        let mut copied = Vec::new();
        for (old, action) in &self.steps {
            if *action != Action::Skip
                && let Ok(tenant) = &old.tenant
            {
                change
                    .save(tenant)
                    .map_err(|error| stopped(&error, &copied))?;
                copied.push(tenant.name());
            }
        }
        match &self.select {
            Some(name) => change
                .select(name)
                .map_err(|error| stopped(&error, &copied)),
            None => Ok(()),
        }
    }

    fn report(
        &self,
        program: Program,
        old: &Old,
        dry_run: bool,
        output: &Output,
    ) -> Result<(), Error> {
        for (tenant, action) in &self.steps {
            let name = tenant.name.as_str();
            if let Some(renamed) = renamed(tenant) {
                output.status(&renamed);
            }
            if *action == Action::Skip {
                output.status(&format!(
                    "skipped {name}, which is already registered and may differ; `--force` replaces it"
                ));
            }
        }
        let count = |wanted| {
            self.steps
                .iter()
                .filter(|(_, action)| *action == wanted)
                .count()
        };
        let (copy, replace, skip) = (
            count(Action::Copy),
            count(Action::Replace),
            count(Action::Skip),
        );
        output.status(&if dry_run {
            format!(
                "dry run, nothing was changed; a real one would copy {copy}, replace {replace} and \
                 skip {skip}"
            )
        } else {
            format!("copied {copy}, replaced {replace}, skipped {skip}")
        });
        let selected = self.selected.as_ref().or(self.select.as_ref());
        if let Some(name) = &self.select {
            let selected = if dry_run { "would select" } else { "selected" };
            output.status(&format!("{selected} the tenant {}", name.as_str()));
        } else if selected.is_none() && !self.steps.is_empty() {
            output.status(&format!(
                "no tenant is selected; select one with `{}`",
                program.spell("tenant switch <name>")
            ));
        } else if let (Some(selected), Some(wanted)) = (selected, &old.selected)
            && selected != wanted
        {
            let (selected, wanted) = (selected.as_str(), wanted.as_str());
            output.status(&format!(
                "{selected} stays selected, not {wanted} as in prisma-airs-cli; to change that, use \
                 `{}`",
                program.spell(&format!("tenant switch {wanted}"))
            ));
        }
        if !dry_run && copy + replace > 0 && selected.is_some() {
            output.status(&format!(
                "to check that the selected tenant works, use `{}`",
                program.spell("doctor")
            ));
        }
        let left = |tenant: &OldTenant| {
            tenant
                .not_copied
                .as_ref()
                .is_none_or(|left| !left.is_empty())
        };
        if self.steps.iter().any(|(tenant, _)| left(tenant)) {
            output.status(
                "keep the old folder: it has settings that scm has no place for yet, or could not \
                 read",
            );
        }
        if !old.unlisted.is_empty() {
            output.status(&format!(
                "not copied, because prisma-airs-cli does not list them as tenants: {}",
                old.unlisted.join(", ")
            ));
        }
        let items: Vec<Value> = self
            .steps
            .iter()
            .map(|(tenant, action)| {
                json!({
                    "old_name": tenant.old_name,
                    "name": tenant.name.as_str(),
                    "tsg_id": tenant.tsg_id,
                    "action": action.name(),
                    "selected": selected == Some(&tenant.name),
                    "not_copied": tenant.not_copied,
                })
            })
            .collect();
        output.list(COLUMNS, &items)
    }
}

/// A write that failed after some tenants were copied.
fn stopped(error: &Error, copied: &[&str]) -> Error {
    if copied.is_empty() {
        return Error::Operational(error.to_string());
    }
    Error::Operational(format!(
        "{error}; copied before that: {}; run this again to go on",
        copied.join(", ")
    ))
}
