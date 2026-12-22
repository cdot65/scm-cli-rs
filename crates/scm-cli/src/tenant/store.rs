//! Where registered tenants are kept: `tenants/<name>.toml` for each, `selected-tenant` with the name
//! of the selected one, and `lock`, which a program holds while it changes something.
//!
//! Every file changes in one step, so a reader needs no lock.

use std::fs::{File, TryLockError};
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use super::{Name, Tenant, file};
use crate::cli::Globals;
use crate::error::Error;
use crate::private::{Folder, at, user_folder};
use crate::shortcut::Program;

const FOLDER: &str = "scm-cli";
const TENANTS: &str = "tenants";
const EXTENSION: &str = ".toml";
const SELECTED: &str = "selected-tenant";
const LOCK: &str = "lock";

/// More than the longest values need, also when every character is escaped.
const LONGEST_FILE: u64 = 128 * 1024;

/// How long to wait for another program. It holds the lock only while it writes, never at a prompt.
const PATIENCE: Duration = Duration::from_secs(10);

pub(super) struct Store {
    /// The user's configuration folder, which other programs share.
    base: PathBuf,
}

impl Store {
    pub(super) fn locate() -> Result<Self, Error> {
        let base = user_folder("XDG_CONFIG_HOME", ".config").map_err(unreadable)?;
        Ok(Self { base })
    }

    /// The folder that holds everything of ours.
    pub(super) fn folder(&self) -> PathBuf {
        self.base.join(FOLDER)
    }

    pub(super) fn path(&self, name: &Name) -> PathBuf {
        self.folder().join(TENANTS).join(file_name(name))
    }

    /// The folder that holds everything, and each problem with who may open what is in it. For
    /// `doctor`, which goes on where [`names`](Self::names) stops at the first problem. What the
    /// files say is not looked at.
    pub(super) fn inspect(&self, program: Program) -> (PathBuf, Vec<io::Error>) {
        let path = self.base.join(FOLDER);
        let mut problems = Vec::new();
        match Folder::open(&self.base, &[FOLDER]) {
            Ok(Some(folder)) => {
                let files = [SELECTED, LOCK].map(|name| folder.read(name, LONGEST_FILE));
                problems.extend(files.into_iter().filter_map(Result::err));
            }
            Ok(None) => problems.push(at(
                &path,
                format!(
                    "does not exist; `{}` creates it, or `{}` if you have tenants in \
                     prisma-airs-cli",
                    program.spell("tenant add"),
                    program.spell("workflows migrate-to-scm-cli"),
                ),
            )),
            Err(error) => return (path, vec![error]),
        }
        let tenants = || {
            let Some(folder) = Folder::open(&self.base, &[FOLDER, TENANTS])? else {
                return Ok(Vec::new());
            };
            let names = folder
                .names()?
                .into_iter()
                .filter(|name| is_tenant_file(name));
            let files = names.map(|name| folder.read(&name, LONGEST_FILE));
            Ok(files.filter_map(Result::err).collect())
        };
        problems.extend(tenants().unwrap_or_else(|error| vec![error]));
        (path, problems)
    }

    /// The names of all registered tenants, sorted.
    pub(super) fn names(&self) -> Result<Vec<Name>, Error> {
        let folder = Folder::open(&self.base, &[FOLDER, TENANTS]).map_err(unreadable)?;
        let Some(folder) = folder else {
            return Ok(Vec::new());
        };
        let mut names = Vec::new();
        for entry in folder.names().map_err(unreadable)? {
            let Some(name) = entry
                .strip_suffix(EXTENSION)
                .filter(|_| is_tenant_file(&entry))
            else {
                continue;
            };
            names.push(Name::new(name).ok_or_else(|| {
                let problem = format!("is not named after a tenant; a name has {}", Name::RULE);
                unreadable(at(&folder.path().join(&entry), problem))
            })?);
        }
        names.sort();
        Ok(names)
    }

    /// Reads a tenant that has just been found.
    pub(super) fn load(&self, program: Program, name: &Name) -> Result<Tenant, Error> {
        self.read(name)?
            .ok_or_else(|| self.not_registered(program, "name"))
    }

    fn read(&self, name: &Name) -> Result<Option<Tenant>, Error> {
        let read = || {
            let Some(folder) = Folder::open(&self.base, &[FOLDER, TENANTS])? else {
                return Ok(None);
            };
            let Some(contents) = folder.read(&file_name(name), LONGEST_FILE)? else {
                return Ok(None);
            };
            file::parse(name, &contents)
                .map(Some)
                .map_err(|problem| at(&self.path(name), problem))
        };
        read().map_err(unreadable)
    }

    /// Every registered tenant, sorted by name.
    pub(super) fn all(&self) -> Result<Vec<Tenant>, Error> {
        let names = self.names()?;
        let read = names.iter().map(|name| self.read(name));
        // One that is gone was removed after its name was read.
        read.filter_map(Result::transpose).collect()
    }

    /// Finds a registered tenant by its name or its TSG ID.
    pub(super) fn find(&self, program: Program, item: &str) -> Result<Name, Error> {
        if let Some(name) = self.names()?.into_iter().find(|name| name.as_str() == item) {
            return Ok(name);
        }
        // No name looks like a TSG ID, and only for one do all files have to be read.
        if super::tsg_id(item).is_ok() {
            let tenants = self.all()?;
            let mut same = tenants.into_iter().filter(|tenant| tenant.tsg_id == item);
            if let Some(first) = same.next() {
                let others: Vec<Name> = same.map(|tenant| tenant.name).collect();
                if others.is_empty() {
                    return Ok(first.name);
                }
                return Err(Error::Operational(format!(
                    "more than one registered tenant has that TSG ID: {}, {}; use a name",
                    first.name(),
                    join(&others)
                )));
            }
        }
        Err(self.not_registered(program, "name or TSG ID"))
    }

    /// The tenant that `--tenant` names, or else the selected one.
    pub(super) fn active(&self, program: Program, globals: &Globals) -> Result<Name, Error> {
        let names = self.names()?;
        if let Some(typed) = &globals.tenant {
            let found = names.into_iter().find(|name| name.as_str() == typed);
            return found.ok_or_else(|| self.not_registered(program, "name"));
        }
        if names.is_empty() {
            return Err(self.not_registered(program, "name"));
        }
        let problem = match self.marked(program)? {
            Some(name) if names.contains(&name) => return Ok(name),
            Some(_) => "the selected tenant is no longer registered",
            None => "no tenant is selected",
        };
        Err(Error::Operational(format!(
            "{problem}; select one with `{}`, or name one with `--tenant`",
            program.spell("tenant switch <name>")
        )))
    }

    /// The name in the selection, which may no longer be registered. Without any tenant nothing is
    /// selected, whatever the file says. A command that writes calls this first, so that a broken
    /// selection stops it before it changes anything.
    pub(super) fn marked(&self, program: Program) -> Result<Option<Name>, Error> {
        if self.names()?.is_empty() {
            return Ok(None);
        }
        self.selected().map_err(|error| {
            Error::Operational(format!(
                "{}; select a tenant again with `{}`",
                unreadable(error),
                program.spell("tenant switch <name>")
            ))
        })
    }

    fn selected(&self) -> io::Result<Option<Name>> {
        let Some(folder) = Folder::open(&self.base, &[FOLDER])? else {
            return Ok(None);
        };
        let Some(contents) = folder.read(SELECTED, LONGEST_FILE)? else {
            return Ok(None);
        };
        let text = str::from_utf8(&contents).unwrap_or_default();
        let name = Name::new(text.strip_suffix('\n').unwrap_or(text));
        name.map(Some).ok_or_else(|| {
            let path = folder.path().join(SELECTED);
            at(&path, "must hold the name of a tenant and nothing else")
        })
    }

    /// Never repeats what was typed, but lists the names there are.
    pub(super) fn not_registered(&self, program: Program, by: &str) -> Error {
        match self.names() {
            Err(error) => error,
            Ok(names) if names.is_empty() => Error::Operational(format!(
                "no tenant is registered; add one with `{}`, or copy those of prisma-airs-cli with \
                 `{}`",
                program.spell("tenant add"),
                program.spell("workflows migrate-to-scm-cli"),
            )),
            Ok(names) => Error::Operational(format!(
                "there is no registered tenant with that {by}; registered: {}",
                join(&names)
            )),
        }
    }

    /// Waits until no other program changes anything, and keeps others out until the result is gone.
    /// Creates the folders, so a command first looks for what it changes. Also removes a secret that
    /// an interrupted write left. Never ask the user anything while holding this.
    pub(super) fn change(&self) -> Result<Change, Error> {
        let start = || {
            let folder = Folder::create(&self.base, &[FOLDER])?;
            let tenants = folder.create_inner(TENANTS)?;
            let lock = folder.lock_file(LOCK)?;
            let started = Instant::now();
            loop {
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::WouldBlock) if started.elapsed() < PATIENCE => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(TryLockError::WouldBlock) => {
                        let problem = "another scm is changing the registered tenants; try again";
                        return Err(at(&folder.path().join(LOCK), problem));
                    }
                    Err(TryLockError::Error(error)) => {
                        return Err(at(&folder.path().join(LOCK), error));
                    }
                }
            }
            tenants.clean_up()?;
            Ok((folder, tenants, lock))
        };
        let (folder, tenants, lock) = start().map_err(unwritable)?;
        Ok(Change {
            folder,
            tenants,
            _lock: lock,
        })
    }
}

/// The right to change registered tenants, which one program has at a time.
pub(super) struct Change {
    folder: Folder,
    tenants: Folder,
    /// Closing the file gives the lock back, also when the program is killed.
    _lock: File,
}

impl Change {
    pub(super) fn save(&self, tenant: &Tenant) -> Result<(), Error> {
        self.tenants
            .replace(&file_name(&tenant.name), &file::render(tenant))
            .map_err(unwritable)
    }

    pub(super) fn select(&self, name: &Name) -> Result<(), Error> {
        self.folder
            .replace(SELECTED, &format!("{}\n", name.as_str()))
            .map_err(unwritable)
    }

    pub(super) fn deselect(&self) -> Result<(), Error> {
        self.folder.remove(SELECTED).map(drop).map_err(unwritable)
    }

    /// Removes a tenant, and the selection if it was the selected one.
    ///
    /// The selection goes first. If the program is killed in between, no tenant is selected, and a
    /// new tenant of the same name does not become the selected one unseen.
    pub(super) fn remove(&self, name: &Name, selected: bool) -> Result<(), Error> {
        if selected {
            self.deselect()?;
        }
        match self.tenants.remove(&file_name(name)) {
            Ok(_) => Ok(()),
            Err(error) if selected => Err(Error::Operational(format!(
                "{}; the tenant is still registered, but no longer selected",
                unwritable(error)
            ))),
            Err(error) => Err(unwritable(error)),
        }
    }
}

/// Hidden files are ours while we write, or an editor's.
fn is_tenant_file(name: &str) -> bool {
    name.ends_with(EXTENSION) && !name.starts_with('.')
}

fn file_name(name: &Name) -> String {
    format!("{}{EXTENSION}", name.as_str())
}

fn join(names: &[Name]) -> String {
    let names: Vec<&str> = names.iter().map(Name::as_str).collect();
    names.join(", ")
}

fn unreadable(error: io::Error) -> Error {
    Error::Operational(format!("cannot read the registered tenants: {error}"))
}

fn unwritable(error: io::Error) -> Error {
    Error::Operational(format!("cannot change the registered tenants: {error}"))
}
