//! Where registered tenants are kept: `tenants/<name>.toml` for each, `selected-tenant` with the name
//! of the selected one, and `lock`, which a program holds while it changes something.
//!
//! Every file changes in one step, so a reader needs no lock. Only a listing of the folder can lack a file that
//! is replaced at that moment.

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
            if !is_tenant_file(&entry) {
                continue;
            }
            let name = entry.strip_suffix(EXTENSION).and_then(Name::new);
            names.push(name.ok_or_else(|| {
                let problem = format!(
                    "is not named after a tenant; it must end in `{EXTENSION}`, and a name has {}",
                    Name::RULE
                );
                unreadable(at(&folder.path().join(&entry), problem))
            })?);
        }
        names.sort();
        Ok(names)
    }

    /// Whether `name` is registered, where `names` is what a listing had. That can lack a tenant whose file is
    /// replaced at that moment, so the file itself decides.
    fn has(&self, names: &[Name], name: &Name) -> Result<bool, Error> {
        if names.contains(name) {
            return Ok(true);
        }
        let read = || {
            let folder = Folder::open(&self.base, &[FOLDER, TENANTS])?;
            let file = folder.map(|folder| folder.read(&file_name(name), LONGEST_FILE));
            Ok(file.transpose()?.flatten().is_some())
        };
        read().map_err(unreadable)
    }

    /// Whether no tenant is registered, where `names` is what a listing had. As for [`has`](Self::has), a file
    /// decides: that of the selected tenant. A broken selection says nothing here.
    fn is_empty(&self, names: &[Name]) -> Result<bool, Error> {
        match self.selected() {
            Ok(Some(selected)) if names.is_empty() => Ok(!self.has(names, &selected)?),
            _ => Ok(names.is_empty()),
        }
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
        let names = self.names()?;
        if let Some(name) = Name::new(item)
            && self.has(&names, &name)?
        {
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
            return match Name::new(typed) {
                Some(name) if self.has(&names, &name)? => Ok(name),
                _ => Err(self.not_registered(program, "name")),
            };
        }
        if self.is_empty(&names)? {
            return Err(self.not_registered(program, "name"));
        }
        let problem = match self.marked(program)? {
            Some(name) if self.has(&names, &name)? => return Ok(name),
            Some(_) => "the selected tenant is no longer registered",
            None => "no tenant is selected",
        };
        Err(Error::Operational(format!(
            "{problem}; select one with `{}`, or name one with `--tenant`",
            program.spell("tenant use <name>")
        )))
    }

    /// The name in the selection, which may no longer be registered. Without any tenant nothing is
    /// selected, whatever the file says. A command that writes calls this first, so that a broken
    /// selection stops it before it changes anything.
    pub(super) fn marked(&self, program: Program) -> Result<Option<Name>, Error> {
        if self.is_empty(&self.names()?)? {
            return Ok(None);
        }
        self.selected().map_err(|error| {
            Error::Operational(format!(
                "{}; select a tenant again with `{}`",
                unreadable(error),
                program.spell("tenant use <name>")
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

/// Hidden files are ours while we write, or an editor's. Where the file system ignores case, `lab.TOML` is the
/// file of `lab`, so it counts, and is an error like any other wrong name.
fn is_tenant_file(name: &str) -> bool {
    let is_toml = name.to_ascii_lowercase().ends_with(EXTENSION);
    is_toml && !name.starts_with('.')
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

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicBool, Ordering};

    use scm_cli_test_harness::Sandbox;

    use super::*;

    /// A listing can skip a file that is replaced at that moment, although it is there all the time.
    #[test]
    fn a_tenant_that_is_being_changed_is_always_there() {
        let sandbox = Sandbox::new().unwrap();
        let store = Store {
            base: sandbox.config_home().to_owned(),
        };
        drop(store.change().unwrap());
        let tenants = store.folder().join(TENANTS);
        let files = ["lab", "t1", "t2", "t3"].map(|name| tenants.join(format!("{name}.toml")));
        for file in &files {
            fs::write(file, "").unwrap();
            fs::set_permissions(file, Permissions::from_mode(0o600)).unwrap();
        }
        let is_done = AtomicBool::new(false);
        let missed = thread::scope(|threads| {
            threads.spawn(|| {
                let change = store.change().unwrap();
                // The time is for a reader that fails and says nothing.
                let started = Instant::now();
                while !is_done.load(Ordering::Relaxed) && started.elapsed() < PATIENCE {
                    change.tenants.replace("lab.toml", "").unwrap();
                    // No two changes follow each other faster than this, because each is a program of its own.
                    thread::sleep(Duration::from_millis(1));
                }
            });
            let started = Instant::now();
            let (mut listed, mut found) = (0, 0);
            while started.elapsed() < Duration::from_secs(1) {
                listed += usize::from(store.names().unwrap().len() != files.len());
                found += usize::from(store.find(Program::Scm, "lab").is_err());
            }
            is_done.store(true, Ordering::Relaxed);
            (listed, found)
        });
        assert_eq!(missed, (0, 0));
        fs::remove_file(&files[0]).unwrap();
        assert!(store.find(Program::Scm, "lab").is_err());
    }

    /// The same without chance: the listing had nothing, but the file is there.
    #[test]
    fn the_file_decides_where_a_listing_has_nothing() {
        let sandbox = Sandbox::new().unwrap();
        let store = Store {
            base: sandbox.config_home().to_owned(),
        };
        let lab = Name::new("lab").unwrap();
        let change = store.change().unwrap();
        assert!(store.is_empty(&[]).unwrap());
        change.tenants.replace("lab.toml", "").unwrap();
        assert!(store.has(&[], &lab).unwrap());
        // Nothing says that the listing is wrong.
        assert!(store.is_empty(&[]).unwrap());
        change.select(&lab).unwrap();
        assert!(!store.is_empty(&[]).unwrap());
        change.tenants.remove("lab.toml").unwrap();
        assert!(!store.has(&[], &lab).unwrap());
        assert!(store.is_empty(&[]).unwrap());
        change.folder.replace(SELECTED, "no name").unwrap();
        assert!(store.is_empty(&[]).unwrap());
    }

    #[test]
    fn an_extension_in_capitals_is_an_error() {
        let sandbox = Sandbox::new().unwrap();
        let store = Store {
            base: sandbox.config_home().to_owned(),
        };
        let change = store.change().unwrap();
        change.tenants.replace("lab.TOML", "").unwrap();
        let error = store.names().err().unwrap().to_string();
        assert!(error.contains("must end in `.toml`"), "{error}");
    }
}
