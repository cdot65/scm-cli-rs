//! Folders and files that belong to the user and are closed to everyone else.
//!
//! Each step starts from the folder opened before it and refuses a symbolic link, so nobody can swap
//! in another place in between. An error names the folder or file at fault.

use std::collections::BTreeSet;
use std::env;
use std::fs::{DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Dir, Mode, OFlags, mkdirat, open, openat, renameat, unlinkat};
use rustix::io::Errno;
use rustix::process::geteuid;

const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// What [`Folder::replace`] writes before the file gets its name. A program that is killed may leave
/// it behind.
const UNFINISHED: &str = ".unfinished";

/// The folder in the environment variable `name`, or `fallback` in the home folder. The XDG
/// specification says to ignore a relative path, and an empty one is relative.
pub(crate) fn user_folder(name: &str, fallback: &str) -> io::Result<PathBuf> {
    let folder = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    // Not `env::home_dir`, which would look elsewhere when `HOME` is missing.
    folder(name)
        .or_else(|| Some(folder("HOME")?.join(fallback)))
        .ok_or_else(|| io::Error::other("there is no home folder; set HOME"))
}

/// Reads a listing until it is the same twice in a row. Gives up after some tries, with what any of them had.
fn settled(read: impl Fn() -> Result<BTreeSet<String>, Errno>) -> Result<Vec<String>, Errno> {
    let mut last = read()?;
    let mut all = last.clone();
    for _ in 0..20 {
        let next = read()?;
        if next == last {
            return Ok(next.into_iter().collect());
        }
        all.extend(next.iter().cloned());
        last = next;
    }
    Ok(all.into_iter().collect())
}

/// An open folder that only the user may enter.
pub(crate) struct Folder {
    handle: File,
    path: PathBuf,
}

impl Folder {
    /// Opens `parts` under `base`, and creates what is missing.
    pub(crate) fn create(base: &Path, parts: &[&str]) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base)
            .map_err(|error| at(base, error))?;
        let mut folder = Self::base(base).map_err(|error| at(base, error))?;
        for part in parts {
            folder = folder.create_inner(part)?;
        }
        Ok(folder)
    }

    /// Opens `parts` under `base`, or returns nothing if there is no such folder.
    pub(crate) fn open(base: &Path, parts: &[&str]) -> io::Result<Option<Self>> {
        let mut folder = match Self::base(base) {
            Ok(folder) => folder,
            Err(Errno::NOENT) => return Ok(None),
            Err(error) => return Err(at(base, error)),
        };
        for part in parts {
            match folder.inner(part)? {
                Some(inner) => folder = inner,
                None => return Ok(None),
            }
        }
        Ok(Some(folder))
    }

    /// The user may have moved this one, so it may be a link. It is not checked: others may read it.
    fn base(path: &Path) -> Result<Self, Errno> {
        Ok(Self {
            handle: open(path, DIRECTORY, Mode::empty())?.into(),
            path: path.to_owned(),
        })
    }

    /// Opens a folder of another program, only to read it. Like `base`, it may be a link, but it must
    /// belong to the user and nobody else may change it. `shown` stands for its path in errors.
    pub(crate) fn open_other(path: &Path, shown: &Path) -> io::Result<Option<Self>> {
        match Self::base(path) {
            Ok(Self { handle, .. }) => {
                check_writers(&handle, shown)?;
                let path = shown.to_owned();
                Ok(Some(Self { handle, path }))
            }
            Err(Errno::NOENT) => Ok(None),
            Err(error) => Err(at(shown, error)),
        }
    }

    /// Opens a folder inside one from [`open_other`](Self::open_other), by the same rule.
    pub(crate) fn other_inner(&self, name: &str) -> io::Result<Option<Self>> {
        let folder = self.enter(name)?;
        if let Some(folder) = &folder {
            check_writers(&folder.handle, &folder.path)?;
        }
        Ok(folder)
    }

    pub(crate) fn create_inner(&self, name: &str) -> io::Result<Self> {
        match mkdirat(&self.handle, name, Mode::RWXU) {
            // A file in it that is synced is lost with the folder, if the folder itself is not.
            Ok(()) => self.sync()?,
            Err(Errno::EXIST) => {}
            Err(error) => return Err(at(&self.path.join(name), error)),
        }
        self.inner(name)?
            .ok_or_else(|| at(&self.path.join(name), Errno::NOENT))
    }

    /// Opens a folder in this one, by the same rule, or returns nothing if there is none.
    pub(crate) fn inner(&self, name: &str) -> io::Result<Option<Self>> {
        let Some(folder) = self.enter(name)? else {
            return Ok(None);
        };
        let metadata = folder.handle.metadata();
        let metadata = metadata.map_err(|error| at(&folder.path, error))?;
        if !is_private(metadata.uid(), metadata.mode(), geteuid().as_raw()) {
            return Err(at(
                &folder.path,
                "must belong to you and be closed to others (mode 0700)",
            ));
        }
        Ok(Some(folder))
    }

    /// Opens a folder in this one that is not a symbolic link. The caller checks whose it is.
    fn enter(&self, name: &str) -> io::Result<Option<Self>> {
        let path = self.path.join(name);
        let opened = openat(
            &self.handle,
            name,
            DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        );
        let handle = match opened {
            Ok(handle) => File::from(handle),
            Err(Errno::NOENT) => return Ok(None),
            // Which of the two a symbolic link gives depends on the system.
            Err(Errno::NOTDIR | Errno::LOOP) => {
                return Err(at(&path, "must be a folder, not a file or a symbolic link"));
            }
            Err(error) => return Err(at(&path, error)),
        };
        Ok(Some(Self { handle, path }))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The names of everything in the folder. One that is not UTF-8 gets replacement characters.
    ///
    /// A listing can skip a file that another program replaces at that moment, so this reads until two
    /// listings are the same.
    pub(crate) fn names(&self) -> io::Result<Vec<String>> {
        let read = || {
            Dir::read_from(&self.handle)?
                .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
                .filter(|name| !matches!(name.as_deref(), Ok("." | "..")))
                .collect::<Result<_, Errno>>()
        };
        settled(read).map_err(|error| at(&self.path, error))
    }

    /// Creates a file, or returns nothing if the name is taken, even by a broken symbolic link.
    pub(crate) fn create_file(&self, name: &str) -> io::Result<Option<File>> {
        match self.new_file(name) {
            Ok(file) => Ok(Some(file)),
            Err(Errno::EXIST) => Ok(None),
            Err(error) => Err(at(&self.path.join(name), error)),
        }
    }

    /// Creates a file that only the user may read. Whatever has the name already, even a broken
    /// symbolic link, is an error.
    pub(crate) fn new_file(&self, name: &str) -> Result<File, Errno> {
        let new = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
        self.open_file(name, new)
    }

    fn open_file(&self, name: &str, flags: OFlags) -> Result<File, Errno> {
        let mode = Mode::RUSR | Mode::WUSR;
        openat(&self.handle, name, flags | OFlags::CLOEXEC, mode).map(File::from)
    }

    /// Reads a file of at most `limit` bytes, or returns nothing if it does not exist. Refuses a file
    /// that others may read or change.
    pub(crate) fn read(&self, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
        let path = self.path.join(name);
        // Without NONBLOCK, opening a named pipe would wait for a writer.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let file = match self.open_file(name, flags) {
            Ok(file) => file,
            Err(Errno::NOENT) => return Ok(None),
            Err(Errno::LOOP) => return Err(at(&path, "must be a file, not a symbolic link")),
            Err(error) => return Err(at(&path, error)),
        };
        check_file(&file).map_err(|error| at(&path, error))?;
        let mut contents = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut contents)
            .map_err(|error| at(&path, error))?;
        if contents.len() as u64 > limit {
            return Err(at(&path, "is too large"));
        }
        Ok(Some(contents))
    }

    /// Opens an empty file for locking, and creates it if it is missing.
    pub(crate) fn lock_file(&self, name: &str) -> io::Result<File> {
        let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        // In two steps: with CREATE alone, macOS says that the file does not exist when several
        // programs create it at once.
        self.open_file(name, flags | OFlags::CREATE | OFlags::EXCL)
            .or_else(|error| match error {
                Errno::EXIST => self.open_file(name, flags),
                error => Err(error),
            })
            .map_err(io::Error::from)
            .and_then(|file| check_file(&file).map(|()| file))
            .map_err(|error| at(&self.path.join(name), error))
    }

    /// Gives `name` new contents in one step: whoever reads it, also after a crash, finds either the
    /// old file or the whole new one. Only one program at a time may do this in a folder.
    ///
    /// An error names the folder and not the file, whose name may just have been typed.
    pub(crate) fn replace(&self, name: &str, contents: &str) -> io::Result<()> {
        let write = || {
            self.unlink(UNFINISHED)?;
            let mut file = self.new_file(UNFINISHED)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            renameat(&self.handle, UNFINISHED, &self.handle, name)?;
            self.handle.sync_all()
        };
        write().map_err(|error| {
            // It may hold a secret. The first error is the one to report.
            let _ = self.unlink(UNFINISHED);
            at(&self.path, error)
        })
    }

    /// Writes a new file for the user into a folder of theirs, or replaces the one of that name if
    /// `exists`. A failed write leaves no part of the new file, and an old one stays as it was.
    pub(crate) fn write_new(&self, name: &str, contents: &str, exists: bool) -> io::Result<()> {
        // Another program may do the same here, so the hidden file is for this one only.
        // The name may be as long as a name can be, so only its start is in the hidden one.
        let start: String = name.chars().take(40).collect();
        let hidden = format!(".{start}.{}{UNFINISHED}", std::process::id());
        let first = if exists { &hidden } else { name };
        let mut file = self.new_file(first)?;
        let written = file
            .write_all(contents.as_bytes())
            .and_then(|()| file.sync_all())
            .and_then(|()| match exists {
                true => Ok(renameat(&self.handle, first, &self.handle, name)?),
                false => Ok(()),
            });
        written.inspect_err(|_| {
            // The first error is the one to report.
            let _ = self.unlink(first);
        })
    }

    /// Removes what a program that was killed left of [`replace`](Self::replace), which may hold a
    /// secret. The same rule applies: only one program at a time.
    pub(crate) fn clean_up(&self) -> io::Result<()> {
        self.remove(UNFINISHED).map(drop)
    }

    /// Removes a file, or a symbolic link itself. Says whether there was one.
    pub(crate) fn remove(&self, name: &str) -> io::Result<bool> {
        self.unlink(name)
            .and_then(|existed| self.handle.sync_all().map(|()| existed))
            .map_err(|error| at(&self.path, error))
    }

    /// Removes an empty folder in this one.
    pub(crate) fn remove_inner(&self, name: &str) -> io::Result<()> {
        unlinkat(&self.handle, name, AtFlags::REMOVEDIR)
            .map_err(|error| at(&self.path.join(name), error))?;
        self.sync()
    }

    /// Puts on the disk which files and folders there are.
    pub(crate) fn sync(&self) -> io::Result<()> {
        self.handle
            .sync_all()
            .map_err(|error| at(&self.path, error))
    }

    /// Whether `name` is still this file, and not another that took its place.
    pub(crate) fn has(&self, name: &str, file: &File) -> io::Result<bool> {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let found = match self.open_file(name, flags) {
            Ok(found) => found.metadata()?,
            Err(Errno::NOENT | Errno::LOOP) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let own = file.metadata()?;
        Ok((found.dev(), found.ino()) == (own.dev(), own.ino()))
    }

    fn unlink(&self, name: &str) -> io::Result<bool> {
        match unlinkat(&self.handle, name, AtFlags::empty()) {
            Ok(()) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

fn check_file(file: &File) -> io::Result<()> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("must be an ordinary file"));
    }
    if !is_private(metadata.uid(), metadata.mode(), geteuid().as_raw()) {
        return Err(io::Error::other(
            "must belong to you and be closed to others (mode 0600)",
        ));
    }
    Ok(())
}

/// For a folder that is only read. Others may look into it, because its files are checked as well.
fn check_writers(folder: &File, path: &Path) -> io::Result<()> {
    let metadata = folder.metadata().map_err(|error| at(path, error))?;
    if metadata.uid() != geteuid().as_raw() || metadata.mode() & 0o022 != 0 {
        return Err(at(path, "must belong to you and not be writable by others"));
    }
    Ok(())
}

/// Whether something belongs to `user` and is closed to everyone else.
fn is_private(owner: u32, mode: u32, user: u32) -> bool {
    owner == user && mode & 0o077 == 0
}

/// Says which path is at fault.
pub(crate) fn at(path: &Path, problem: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{}: {problem}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scm_cli_test_harness::Sandbox;
    use std::cell::RefCell;
    use std::sync::Barrier;
    use std::thread;

    #[test]
    fn a_listing_that_lacks_a_file_is_read_again() {
        let read = |listings: &[&[&str]]| {
            let mut listings = listings.iter();
            let next = RefCell::new(|| {
                listings
                    .next()
                    .unwrap()
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect()
            });
            settled(|| Ok((next.borrow_mut())())).unwrap()
        };
        assert_eq!(read(&[&["b", "a"], &["a", "b"]]), ["a", "b"]);
        assert_eq!(read(&[&["b"], &["a", "b"], &["a", "b"]]), ["a", "b"]);
        // One that was removed is gone.
        assert_eq!(read(&[&["a", "b"], &["a"], &["a"]]), ["a"]);
        // It ends, also if something always changes.
        let restless: Vec<&[&str]> = [&["a"][..], &["b"]].repeat(11);
        assert_eq!(read(&restless), ["a", "b"]);
    }

    #[test]
    fn a_folder_of_another_user_is_not_private() {
        assert!(is_private(1000, 0o40700, 1000));
        assert!(!is_private(1001, 0o40700, 1000));
        assert!(!is_private(0, 0o40700, 1000));
        assert!(!is_private(1000, 0o40710, 1000));
        assert!(!is_private(1000, 0o40701, 1000));
    }

    #[test]
    fn programs_that_create_the_lock_file_together_all_open_it() {
        let sandbox = Sandbox::new().unwrap();
        let folder = Folder::create(sandbox.home(), &["scm-cli"]).unwrap();
        let together = Barrier::new(8);
        for _ in 0..200 {
            thread::scope(|scope| {
                let open = || {
                    together.wait();
                    folder.lock_file("lock").map(|_| ())
                };
                let threads: Vec<_> = (0..8).map(|_| scope.spawn(open)).collect();
                for thread in threads {
                    thread.join().unwrap().unwrap();
                }
            });
            assert!(folder.remove("lock").unwrap());
        }
    }
}
