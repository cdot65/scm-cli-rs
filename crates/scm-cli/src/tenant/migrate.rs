//! `scm workflows migrate-to-scm-cli`: copies the tenants of prisma-airs-cli, once.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgMatches, Command, value_parser};
use serde_json::{Value, json};

use super::old::{self, Old, OldTenant, Place};
use super::store::{Change, Store};
use super::{Name, Tenant};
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
    Column::new("Filled", "/filled"),
    Column::new("Lost", "/lost"),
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
            "The old folder is only read. A tenant whose name is already registered gets the scanner \
             and inference settings and the region that it lacks, if it has the same TSG ID. It does not get one that \
             would use a credential with another endpoint than before. Every other setting of it \
             stays, but its file is written anew, so comments that you added to it are lost. If there \
             is nothing to add, it is skipped.\n\n\
             With `--force` such a tenant is replaced as a whole, without a question. The values that \
             only `scm` has are then lost, secrets included, and so are comments in its file. Add `--dry-run` to \
             see which values, without a change.",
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

    let output = Output::new(&globals);
    let mut plan = Plan::new(program, &store, &old, force)?;
    if !dry_run && plan.changes_something() {
        let change = store.change()?;
        // Another program may have changed something until now.
        plan = Plan::new(program, &store, &old, force)?;
        // Before the first write, so that the user learns it even if a later one fails.
        plan.announce(&output);
        plan.carry_out(&change)?;
    } else {
        plan.announce(&output);
    }
    plan.report(program, &old, dry_run, &output)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Copy,
    Replace,
    Fill,
    Skip,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Replace => "replace",
            Self::Fill => "fill",
            Self::Skip => "skip",
        }
    }
}

/// What to do with one old tenant. Settings have the names that they have in a tenant file.
struct Step<'a> {
    old: &'a OldTenant,
    action: Action,
    /// What to write. Nothing if it is skipped, or if the old tenant is not valid.
    save: Option<Tenant>,
    /// The settings that a registered tenant gets.
    filled: Vec<String>,
    /// Those of a registered tenant whose values would be gone, or nothing if its file cannot be read.
    lost: Option<Vec<String>>,
    /// Those of a registered tenant that stay although the old ones differ.
    kept: Vec<String>,
    /// Those that it lacks but does not get, because a credential would be used with another endpoint.
    left_out: Vec<String>,
    /// Why a registered tenant does not get what it may lack.
    problem: Option<String>,
    /// Whether the registered tenant after this is the same tenant as the old one.
    is_same: bool,
    /// The old names of the settings whose values `scm` does not have after this.
    not_copied: Option<Vec<&'static str>>,
}

impl<'a> Step<'a> {
    fn copy(old: &'a OldTenant) -> Self {
        Self {
            old,
            action: Action::Copy,
            save: old.tenant.as_ref().ok().cloned(),
            filled: Vec::new(),
            lost: Some(Vec::new()),
            kept: Vec::new(),
            left_out: Vec::new(),
            problem: None,
            is_same: true,
            not_copied: old.no_place.clone(),
        }
    }

    fn replace(old: &'a OldTenant, registered: Result<Tenant, Error>) -> Self {
        let mut step = Self::copy(old);
        step.action = Action::Replace;
        if let Some(new) = &step.save {
            step.lost = registered.ok().map(|registered| lost(&registered, new));
        }
        step
    }

    /// Adds what is missing to a registered tenant, or skips it.
    fn fill(old: &'a OldTenant, registered: Result<Tenant, Error>) -> Self {
        let mut step = Self::copy(old);
        step.action = Action::Skip;
        step.save = None;
        step.is_same = false;
        let after = match registered {
            Ok(registered) => {
                step.is_same = registered.tsg_id == old.tsg_id;
                Some(step.add_missing(registered))
            }
            Err(error) => {
                step.problem = Some(error.to_string());
                None
            }
        };
        if let Some(not_copied) = &mut step.not_copied {
            let left = old.optional.iter().filter(|setting| {
                let after = after.as_ref();
                !after.is_some_and(|after| setting.is_same_in(after))
            });
            not_copied.extend(left.map(|setting| setting.old_key));
            not_copied.sort_unstable();
        }
        step
    }

    /// The tenant as it is after this step.
    fn add_missing(&mut self, registered: Tenant) -> Tenant {
        let old = self.old;
        if old.no_place.is_none() {
            // Its file cannot be read, so nobody knows what is missing.
            self.problem = old.tenant.as_ref().err().cloned();
            return registered;
        }
        if old.optional.is_empty() {
            return registered;
        }
        if !self.is_same {
            self.problem = Some("it is registered with another TSG ID".into());
            return registered;
        }
        if !old.has_one_tsg_id {
            self.problem = Some("the old files do not agree on its TSG ID".into());
            return registered;
        }
        let mut filled = registered.clone();
        for setting in &old.optional {
            if setting.is_same_in(&registered) {
                continue;
            }
            let name = setting.place.setting();
            if setting.is_set_in(&registered) {
                self.kept.push(name);
            } else if !old.fits(&registered, setting.place) {
                self.left_out.push(name);
            } else if let Err(problem) = setting.add_to(&mut filled) {
                self.problem = Some(problem);
            } else {
                self.filled.push(name);
            }
        }
        if self.problem.is_some() {
            self.filled.clear();
            self.left_out.clear();
        }
        if self.filled.is_empty() {
            return registered;
        }
        self.action = Action::Fill;
        self.save = Some(filled.clone());
        filled
    }
}

/// What `--force` would do with a tenant that was skipped, because of `problem` if there is one. It
/// needs the whole old tenant to be valid.
fn force_advice(old: &OldTenant, problem: Option<&String>) -> String {
    match &old.tenant {
        Ok(_) => "`--force` replaces it".into(),
        Err(reason) if Some(reason) == problem => {
            "`--force` cannot replace it until that is corrected in the old folder".into()
        }
        Err(reason) => format!(
            "`--force` cannot replace it until this is corrected in the old folder: {reason}"
        ),
    }
}

/// The settings of `before` whose values are not in `after`.
fn lost(before: &Tenant, after: &Tenant) -> Vec<String> {
    let mut lost = Vec::new();
    for (setting, is_same) in [
        ("tsg_id", before.tsg_id == after.tsg_id),
        ("client_id", before.client_id == after.client_id),
        (
            "client_secret",
            before.client_secret.expose() == after.client_secret.expose(),
        ),
    ] {
        if !is_same {
            lost.push(setting.to_owned());
        }
    }
    if before.region.is_some() && before.region != after.region {
        lost.push(Place::Region.setting());
    }
    for (which, secret) in &before.credentials {
        let after = after.credentials.get(which);
        if after.is_none_or(|after| after.expose() != secret.expose()) {
            lost.push(which.setting());
        }
    }
    for which in before.endpoints.keys() {
        if before.effective_url(*which) != after.effective_url(*which) {
            lost.push(Place::Endpoint(*which).setting());
        }
    }
    lost
}

/// What to do, given the tenants that are registered now.
struct Plan<'a> {
    steps: Vec<Step<'a>>,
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
            .map(|tenant| {
                if !names.contains(&tenant.name) {
                    return Step::copy(tenant);
                }
                let registered = store.load(program, &tenant.name);
                if force {
                    Step::replace(tenant, registered)
                } else {
                    Step::fill(tenant, registered)
                }
            })
            .collect();

        let refused: Vec<String> = steps
            .iter()
            .filter(|step| matches!(step.action, Action::Copy | Action::Replace))
            .filter_map(|step| {
                let problem = step.old.tenant.as_ref().err()?;
                let shown = renamed(step.old).unwrap_or_else(|| step.old.old_name.clone());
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
                 this again without `--force`, which keeps what you registered{selects}",
                refused.join("; "),
                program.spell("tenant add"),
            )));
        }

        let mut select = None;
        if selected.is_none()
            && let Some(wanted) = &old.selected
            && let Some(step) = steps.iter().find(|step| step.old.name == *wanted)
        {
            // One that was there already may be another tenant with the same name, or broken.
            select = step.is_same.then(|| wanted.clone());
        }
        Ok(Self {
            steps,
            selected,
            select,
        })
    }

    fn changes_something(&self) -> bool {
        self.select.is_some() || self.steps.iter().any(|step| step.action != Action::Skip)
    }

    /// Says what happens to the registered tenants, never with a value.
    fn announce(&self, output: &Output) {
        for step in &self.steps {
            let name = step.old.name.as_str();
            match (&step.lost, step.action) {
                (Some(lost), Action::Replace) => {
                    let values = match lost.as_slice() {
                        [] => String::new(),
                        lost => format!("the values that scm has for {}, and ", lost.join(", ")),
                    };
                    output.status(&format!(
                        "replacing {name} loses {values}comments that you added to its file"
                    ));
                }
                (None, _) => output.status(&format!(
                    "replacing {name} loses what is in its file, which scm cannot read"
                )),
                (_, Action::Fill) => output.status(&format!(
                    "filling {name} adds {}; its file is written anew, so comments that you added to \
                     it are lost",
                    step.filled.join(", ")
                )),
                _ => {}
            }
        }
    }

    /// The selection comes last. A program that is killed leaves tenants of which none is selected,
    /// and the next run goes on from there.
    fn carry_out(&self, change: &Change) -> Result<(), Error> {
        if self.selected.is_none() {
            // What a tenant that is gone left must not select a new one of the same name.
            change.deselect()?;
        }
        let mut copied = Vec::new();
        for step in &self.steps {
            if let Some(tenant) = &step.save {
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
        for step in &self.steps {
            let name = step.old.name.as_str();
            if let Some(renamed) = renamed(step.old) {
                output.status(&renamed);
            }
            if step.action == Action::Skip {
                let reason = match &step.problem {
                    Some(problem) => format!(", and added nothing to it: {problem}"),
                    None => " and may differ".into(),
                };
                output.status(&format!(
                    "skipped {name}, which is already registered{reason}; {}",
                    force_advice(step.old, step.problem.as_ref())
                ));
            }
            if !step.kept.is_empty() {
                output.status(&format!(
                    "{name} keeps its own {}, which prisma-airs-cli has with another value",
                    step.kept.join(", ")
                ));
            }
            if !step.left_out.is_empty() {
                output.status(&format!(
                    "{name} does not get {}, because a credential would then be used with another \
                     endpoint than before; if that is what you want, use `{}`",
                    step.left_out.join(", "),
                    program.spell(&format!("tenant update {name}"))
                ));
            }
        }
        let count = |wanted| {
            self.steps
                .iter()
                .filter(|step| step.action == wanted)
                .count()
        };
        let (copy, replace, fill, skip) = (
            count(Action::Copy),
            count(Action::Replace),
            count(Action::Fill),
            count(Action::Skip),
        );
        output.status(&if dry_run {
            format!(
                "dry run, nothing was changed; a real one would copy {copy}, replace {replace}, \
                 fill {fill} and skip {skip}"
            )
        } else {
            format!("copied {copy}, replaced {replace}, filled {fill}, skipped {skip}")
        });
        let selected = self.selected.as_ref().or(self.select.as_ref());
        if let Some(name) = &self.select {
            let selected = if dry_run { "would select" } else { "selected" };
            output.status(&format!("{selected} the tenant {}", name.as_str()));
        } else if selected.is_none() && !self.steps.is_empty() {
            output.status(&format!(
                "no tenant is selected; select one with `{}`",
                program.spell("tenant use <name>")
            ));
        } else if let (Some(selected), Some(wanted)) = (selected, &old.selected)
            && selected != wanted
        {
            let (selected, wanted) = (selected.as_str(), wanted.as_str());
            output.status(&format!(
                "{selected} stays selected, not {wanted} as in prisma-airs-cli; to change that, use \
                 `{}`",
                program.spell(&format!("tenant use {wanted}"))
            ));
        }
        if !dry_run && copy + replace > 0 && selected.is_some() {
            output.status(&format!(
                "to check that the selected tenant works, use `{}`",
                program.spell("doctor")
            ));
        }
        let has_left = |step: &Step| {
            let left = step.not_copied.as_ref();
            step.old.has_unknown || left.is_none_or(|left| !left.is_empty())
        };
        if self.steps.iter().any(has_left) {
            output.status(
                "keep the old folder: it has settings that scm does not have, which are listed as not \
                 copied, or that scm does not know or could not read",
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
            .map(|step| {
                json!({
                    "old_name": step.old.old_name,
                    "name": step.old.name.as_str(),
                    "tsg_id": step.old.tsg_id,
                    "action": step.action.name(),
                    "selected": selected == Some(&step.old.name),
                    "filled": step.filled,
                    "lost": step.lost,
                    "not_copied": step.not_copied,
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
