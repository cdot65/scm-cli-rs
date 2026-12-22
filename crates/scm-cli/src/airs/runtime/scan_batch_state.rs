//! What this machine knows about a batch of scans (DESIGN section 6), so that no prompt is sent twice.
//!
//! Each batch has a folder with `state.json`, which changes in one step, and `lock`, which a program holds for as
//! long as it works on the batch. The state has no prompt, no result and no credential.

use std::fs::{File, TryLockError};
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::scan_batches::MOST_PROMPTS;
use crate::error::Error;
use crate::private::{Folder, at, user_folder};
use crate::resource::IdForm;
use crate::trace::run_name;

/// The folders under the user's state folder. Debug traces are beside them.
const FOLDERS: [&str; 2] = ["scm-cli", "scan-batches"];
const STATE: &str = "state.json";
const LOCK: &str = "lock";
pub(super) const VERSION: u64 = 1;

/// More than the longest state needs: an ID for each of the most prompts, and what was typed.
const LONGEST: u64 = 8 * 1024 * 1024;

/// The most prompts that the scanner takes in one request.
pub(super) const MOST_IN_REQUEST: usize = 20;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    pub(super) version: u64,
    /// The name of the registered tenant.
    pub(super) tenant: String,
    pub(super) tsg_id: String,
    /// The endpoint of the scanner.
    pub(super) scanner: String,
    pub(super) profile: String,
    pub(super) session_id: Option<String>,
    pub(super) prompts: usize,
    pub(super) batch_size: usize,
    /// The [`digest`] of the input file.
    pub(super) input: String,
    /// For each request that was begun, in order: the ID of its scan, or nothing as long as it is about to be
    /// sent. If the program that wrote that is gone, nobody knows whether the scanner got it.
    pub(super) scan_ids: Vec<Option<String>>,
}

impl State {
    pub(super) fn requests(&self) -> usize {
        self.prompts.div_ceil(self.batch_size)
    }

    /// The numbers of the prompts in a request, which count from 1.
    pub(super) fn rows(&self, request: usize) -> RangeInclusive<usize> {
        let before = request * self.batch_size;
        before + 1..=(before + self.batch_size).min(self.prompts)
    }

    /// Fails if it says something that this program never writes.
    fn check(&self) -> bool {
        let ids = self.scan_ids.iter().flatten();
        self.version == VERSION
            && (1..=MOST_PROMPTS).contains(&self.prompts)
            && (1..=MOST_IN_REQUEST).contains(&self.batch_size)
            && self.scan_ids.len() <= self.requests()
            && ids.into_iter().all(|id| IdForm::Uuid.fits(id))
            && !self.profile.trim().is_empty()
    }
}

/// A batch that this program alone works on.
pub(super) struct Batch {
    pub(super) id: String,
    pub(super) state: State,
    all: Folder,
    folder: Folder,
    /// Closing the file gives the lock back, also when the program is killed.
    _lock: File,
}

impl Batch {
    /// Saves a new batch, before anything is sent. If that fails, nothing is left of it.
    pub(super) fn create(state: State) -> Result<Self, Error> {
        let create = || {
            let all = Folder::create(&base()?, &FOLDERS)?;
            let name = run_name();
            for attempt in 1..=100 {
                let id = match attempt {
                    1 => name.clone(),
                    _ => format!("{name}-{attempt}"),
                };
                let folder = all.create_inner(&id)?;
                // Another machine or container can have the same process ID and share this folder.
                let lock = lock(&folder).inspect_err(|_| {
                    // Only an empty folder goes, so not one of another program.
                    let _ = all.remove_inner(&id);
                })?;
                if let Some(lock) = lock
                    && folder.read(STATE, LONGEST)?.is_none()
                {
                    return Ok((id, all, folder, lock));
                }
            }
            Err(at(all.path(), io::ErrorKind::AlreadyExists))
        };
        let (id, all, folder, lock) = create().map_err(unwritable)?;
        let batch = Self {
            id,
            state,
            all,
            folder,
            _lock: lock,
        };
        match batch.save() {
            Ok(()) => Ok(batch),
            Err(error) => {
                // The first error is the one to report.
                let _ = batch.remove();
                Err(unwritable(error))
            }
        }
    }

    /// Finds the batch with the ID that was typed, which no error repeats.
    pub(super) fn open(typed: &str) -> Result<Self, Error> {
        let all = Folder::open(&base().map_err(unreadable)?, &FOLDERS).map_err(unreadable)?;
        let Some(all) = all else {
            return Err(unknown(&[]));
        };
        let ids = ids_in(&all).map_err(unreadable)?;
        let Some(id) = ids.iter().find(|id| *id == typed).cloned() else {
            return Err(unknown(&ids));
        };
        let folder = all.inner(&id).map_err(unreadable)?;
        let folder = folder.ok_or_else(|| unknown(&[]))?;
        let lock = lock(&folder).map_err(unreadable)?.ok_or_else(|| {
            Error::Operational(
                "another scm is working on this scan batch; wait until it has ended".into(),
            )
        })?;
        let state = folder.read(STATE, LONGEST).map_err(unreadable)?;
        let state = parse(state.as_deref(), folder.path())?;
        Ok(Self {
            id,
            state,
            all,
            folder,
            _lock: lock,
        })
    }

    /// Returns once the state is on the disk. If it fails, the state before is still there.
    pub(super) fn save(&self) -> io::Result<()> {
        let state = serde_json::to_value(&self.state).map_err(io::Error::other)?;
        self.folder.replace(STATE, &format!("{state:#}\n"))
    }

    /// Forgets the batch. The state goes first, so that what a crash leaves is no batch.
    pub(super) fn remove(self) -> io::Result<()> {
        self.folder.remove(STATE)?;
        self.folder.clean_up()?;
        self.folder.remove(LOCK)?;
        self.all.remove_inner(&self.id)
    }

    pub(super) fn path(&self) -> &Path {
        self.folder.path()
    }
}

/// The IDs of the batches on this machine.
pub(super) fn batch_ids() -> io::Result<Vec<String>> {
    let all = Folder::open(&base()?, &FOLDERS)?;
    all.map_or_else(|| Ok(Vec::new()), |all| ids_in(&all))
}

fn ids_in(all: &Folder) -> io::Result<Vec<String>> {
    let mut ids = all.names()?;
    ids.retain(|id| is_id(id));
    ids.sort();
    Ok(ids)
}

fn base() -> io::Result<PathBuf> {
    user_folder("XDG_STATE_HOME", ".local/state")
}

/// Nothing if another program has it.
fn lock(folder: &Folder) -> io::Result<Option<File>> {
    let file = folder.lock_file(LOCK)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(at(&folder.path().join(LOCK), error)),
    }
}

/// The form of [`run_name`], also with a number after it.
fn is_id(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_digit() || "TZ-".contains(c);
    name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(allowed)
}

fn parse(contents: Option<&[u8]>, folder: &Path) -> Result<State, Error> {
    let refuse = |why: &str| {
        Error::Operational(format!(
            "{}: {why}, so nothing was sent",
            folder.join(STATE).display()
        ))
    };
    let contents = contents.unwrap_or_default();
    let value: Option<Value> = serde_json::from_slice(contents).ok();
    // The fields of a newer version may be other ones.
    let version = value.as_ref().and_then(|value| value["version"].as_u64());
    if version.is_some_and(|version| version > VERSION) {
        return Err(refuse(
            "a newer scm has written this state; go on with that one",
        ));
    }
    let state = value.and_then(|value| serde_json::from_value(value).ok());
    state.filter(State::check).ok_or_else(|| {
        refuse(
            "the state is missing or damaged, and nobody else knows which prompts were sent; to give up the \
             batch, delete the folder",
        )
    })
}

fn unknown(ids: &[String]) -> Error {
    let others = if ids.is_empty() {
        "there is none on this machine for this user".into()
    } else {
        format!("on this machine there are: {}", ids.join(", "))
    };
    Error::Operational(format!(
        "there is no scan batch with that ID, and one that has its results is gone; {others}"
    ))
}

fn unreadable(error: io::Error) -> Error {
    Error::Operational(format!(
        "cannot read the state of the scan batch, so nothing was sent: {error}"
    ))
}

fn unwritable(error: io::Error) -> Error {
    Error::Operational(format!(
        "cannot save the state of the scan batch, so nothing was sent: {error}"
    ))
}

/// Tells whether the input file is still the same: FNV-1a with 128 bits. It finds accidents and is no protection
/// against somebody who makes another file with the same digest: who can do that can change the state too.
pub(super) fn digest(input: &str) -> String {
    const START: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = (1 << 88) + 0x13b;
    let hash = input.bytes().fold(START, |hash, byte| {
        (hash ^ u128::from(byte)).wrapping_mul(PRIME)
    });
    format!("{hash:032x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values that the authors of the algorithm publish.
    #[test]
    fn the_digest_is_the_published_one() {
        assert_eq!(digest(""), "6c62272e07bb014262b821756295c58d");
        assert_eq!(digest("a"), "d228cb696f1a8caf78912b704e4a8964");
        assert_ne!(digest("ab"), digest("ba"));
    }
}
