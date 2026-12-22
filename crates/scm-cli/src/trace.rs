//! The debug trace that `--debug` writes: a file with one JSON object on each line.
//!
//! It says which requests the program made, never what was sent or received. Messages to the user are
//! left out too, because they may quote an answer. What remains goes through [`redact`], as all
//! output does. The file is new, belongs to the user and is readable by nobody
//! else from the moment it exists.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::error::Error;
use crate::private::{Folder, at, user_folder};
use crate::redact;

/// The folders under the user's state folder that hold traces. Only the user may enter them.
const FOLDERS: [&str; 2] = ["scm-cli", "traces"];

static TRACE: Mutex<Option<Trace>> = Mutex::new(None);

struct Trace {
    file: Box<dyn Write + Send>,
    requests: u64,
    /// The first failed write. Nothing is written after it.
    failed: Option<io::Error>,
}

fn trace() -> MutexGuard<'static, Option<Trace>> {
    TRACE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A name for what this run leaves on the disk: the time in UTC and the process ID.
pub(crate) fn run_name() -> String {
    let now = OffsetDateTime::now_utc();
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z-{}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        process::id()
    )
}

/// Starts the trace of `command`, given by its own name and not as it was typed. Returns the path
/// once the first line is in the file.
pub(crate) fn start(command: &str) -> Result<PathBuf, Error> {
    let name = run_name();
    let started = user_folder("XDG_STATE_HOME", ".local/state").and_then(|folder| {
        let (file, path) = create(&folder, &name)?;
        let mut trace = Trace::new(Box::new(file));
        trace.event(
            "start",
            json!({ "command": command, "version": env!("CARGO_PKG_VERSION") }),
        );
        match trace.failed.take() {
            Some(error) => Err(error),
            None => Ok((trace, path)),
        }
    });
    let (started, path) = started
        .map_err(|error| Error::Operational(format!("cannot write a debug trace: {error}")))?;
    *trace() = Some(started);
    Ok(path)
}

/// Adds an event, if there is a trace. `fields` is a JSON object.
pub(crate) fn event(name: &str, fields: Value) {
    if let Some(trace) = trace().as_mut() {
        trace.event(name, fields);
    }
}

/// A number for the next request, if there is a trace.
pub(crate) fn next_request() -> Option<u64> {
    trace().as_mut().map(|trace| {
        trace.requests += 1;
        trace.requests
    })
}

/// Ends the trace, if there is one. An error says that the file does not hold everything.
pub(crate) fn finish(exit_code: u8) -> Result<(), Error> {
    finish_locked(&mut trace(), exit_code)
}

/// As [`finish`], for a program that must end now: does not wait for a write that hangs.
pub(crate) fn finish_now(exit_code: u8) {
    let mut trace = match TRACE.try_lock() {
        Ok(trace) => trace,
        Err(TryLockError::Poisoned(trace)) => trace.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    let _ = finish_locked(&mut trace, exit_code);
}

fn finish_locked(trace: &mut Option<Trace>, exit_code: u8) -> Result<(), Error> {
    let Some(mut trace) = trace.take() else {
        return Ok(());
    };
    trace.event("end", json!({ "exit_code": exit_code }));
    match trace.failed {
        Some(error) => Err(Error::Operational(format!(
            "the debug trace is incomplete: {error}"
        ))),
        None => Ok(()),
    }
}

impl Trace {
    fn new(file: Box<dyn Write + Send>) -> Self {
        Self {
            file,
            requests: 0,
            failed: None,
        }
    }

    fn event(&mut self, name: &str, mut fields: Value) {
        if self.failed.is_some() {
            return;
        }
        fields["event"] = name.into();
        let mut line = redact::value(&fields);
        // Our own, so it needs no redaction and stays readable whatever the secrets are.
        line["time"] = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default()
            .into();
        // Written at once, so a program that is killed leaves whole lines behind.
        self.failed = self.file.write_all(format!("{line}\n").as_bytes()).err();
    }
}

/// Creates a new file for this user alone in the traces folder under `state`.
fn create(state: &Path, name: &str) -> io::Result<(File, PathBuf)> {
    let folder = Folder::create(state, &FOLDERS)?;
    for attempt in 1..=100 {
        let file = match attempt {
            1 => format!("{name}.jsonl"),
            _ => format!("{name}-{attempt}.jsonl"),
        };
        if let Some(created) = folder.create_file(&file)? {
            return Ok((created, folder.path().join(file)));
        }
    }
    Err(at(&folder.path().join(name), io::ErrorKind::AlreadyExists))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scm_cli_test_harness::Sandbox;
    use std::fs::{self, DirBuilder};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink};

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o7777
    }

    #[test]
    fn the_file_and_its_folders_are_private() {
        let sandbox = Sandbox::new().unwrap();
        let state = sandbox.home().join("a/state");

        let (_, path) = create(&state, "one").unwrap();

        assert_eq!(path, state.join("scm-cli/traces/one.jsonl"));
        assert_eq!(mode(&path), 0o600);
        for folder in path.ancestors().skip(1).take(4) {
            assert_eq!(mode(folder), 0o700, "{}", folder.display());
        }
    }

    #[test]
    fn an_existing_file_or_link_is_left_alone() {
        let sandbox = Sandbox::new().unwrap();
        let (_, first) = create(sandbox.home(), "one").unwrap();
        fs::write(&first, "kept").unwrap();
        let elsewhere = sandbox.home().join("elsewhere");
        symlink(&elsewhere, first.with_file_name("one-2.jsonl")).unwrap();

        let (_, path) = create(sandbox.home(), "one").unwrap();

        assert_eq!(path, first.with_file_name("one-3.jsonl"));
        assert_eq!(fs::read_to_string(&first).unwrap(), "kept");
        assert!(!elsewhere.exists());
    }

    #[test]
    fn a_folder_that_is_a_link_or_open_to_others_is_refused() {
        for part in ["scm-cli", "scm-cli/traces"] {
            let sandbox = Sandbox::new().unwrap();
            let elsewhere = sandbox.root().join("elsewhere");
            DirBuilder::new().mode(0o700).create(&elsewhere).unwrap();
            let folder = sandbox.home().join(part);
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder.parent().unwrap())
                .unwrap();
            symlink(&elsewhere, &folder).unwrap();
            let error = create(sandbox.home(), "one").err().unwrap().to_string();
            let expected = format!("{}: must be a folder, not", folder.display());
            assert!(error.starts_with(&expected), "{part}: {error}");
            assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);

            fs::remove_file(&folder).unwrap();
            fs::create_dir(&folder).unwrap();
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
            let error = create(sandbox.home(), "one").unwrap_err().to_string();
            assert!(error.contains("0700"), "{part}: {error}");
        }
    }

    #[test]
    fn an_error_names_the_path() {
        let sandbox = Sandbox::new().unwrap();
        let file = sandbox.home().join("file");
        fs::write(&file, "").unwrap();
        for state in [file.clone(), file.join("state")] {
            let error = create(&state, "one").err().unwrap().to_string();
            assert!(
                error.starts_with(&format!("{}: ", state.display())),
                "{error}"
            );
        }
    }

    /// Takes one line, then has no space left.
    struct Full(bool);

    impl Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_trace_that_could_not_be_written_is_called_incomplete() {
        let mut trace = Some(Trace::new(Box::new(Full(false))));
        trace.as_mut().unwrap().event("start", json!({}));
        let error = finish_locked(&mut trace, 0).unwrap_err().to_string();
        assert!(error.contains("trace is incomplete"), "{error}");
        assert!(trace.is_none());

        let mut trace = Some(Trace::new(Box::new(io::sink())));
        assert!(finish_locked(&mut trace, 0).is_ok());
    }
}
