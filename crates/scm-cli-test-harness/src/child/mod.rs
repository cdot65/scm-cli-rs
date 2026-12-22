//! Starts a child and waits for it. On Linux the child is traced, and on macOS it runs in a
//! sandbox. Elsewhere it is only waited for.

use std::ffi::OsString;
use std::fs::File;
use std::path::PathBuf;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use nix::sys::signal::{self, Signal as Kill};
use nix::unistd::Pid;

use crate::HarnessError;

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod traced;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) use traced::start;

// Also built for tests on Linux, so that it cannot rot unnoticed there.
#[cfg(any(
    test,
    not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))
))]
mod untraced;
#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
pub(crate) use untraced::start;

/// A signal to send to a running child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// `SIGINT`, as Ctrl-C sends it.
    Interrupt,
    /// `SIGTERM`.
    Terminate,
}

/// What to start.
pub(crate) struct Plan {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<OsString>,
    pub(crate) environment: Vec<(OsString, OsString)>,
    pub(crate) directory: PathBuf,
    pub(crate) has_input: bool,
    pub(crate) stdout: Option<File>,
}

impl Plan {
    /// Gives `command` the plan's working directory and streams, and no environment.
    fn prepare(&mut self, command: &mut Command) {
        command
            .env_clear()
            .current_dir(&self.directory)
            .stdin(if self.has_input {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(self.stdout.take().map_or_else(Stdio::piped, Stdio::from))
            .stderr(Stdio::piped());
    }
}

/// A started child. Its outcome arrives on `outcome` once it has ended.
pub(crate) struct Child {
    pub(crate) control: Control,
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    pub(crate) stderr: Option<ChildStderr>,
    pub(crate) outcome: Receiver<Result<Outcome, HarnessError>>,
}

/// How a child ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    Code(i32),
    Signal(i32),
}

#[derive(Debug)]
pub(crate) struct Outcome {
    pub(crate) exit: Exit,
    /// Destinations outside this machine that the child tried to reach.
    pub(crate) refused: Vec<String>,
}

/// Sends signals to the child. The process ID is forgotten under the lock when the child is reaped,
/// so a signal can never reach another process that was given the same ID.
#[derive(Clone)]
pub(crate) struct Control(Arc<Mutex<Option<Pid>>>);

impl Control {
    fn new(pid: Pid) -> Self {
        Self(Arc::new(Mutex::new(Some(pid))))
    }

    fn with<T>(&self, action: impl FnOnce(&mut Option<Pid>) -> T) -> T {
        action(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn send(&self, kill: Kill) -> Result<(), HarnessError> {
        self.with(|pid| match pid {
            Some(pid) => signal::kill(*pid, kill)
                .map_err(|error| HarnessError::Io("signal the child", error.into())),
            None => Err(HarnessError::Usage("the child has already ended")),
        })
    }

    pub(crate) fn signal(&self, signal: Signal) -> Result<(), HarnessError> {
        self.send(match signal {
            Signal::Interrupt => Kill::SIGINT,
            Signal::Terminate => Kill::SIGTERM,
        })
    }

    /// Ends the child if it is still running. On macOS this asks `untraced` to do it, because a child
    /// that is killed from here looks like one that the sandbox killed.
    pub(crate) fn kill(&self) {
        let _ = self.send(if cfg!(target_os = "macos") {
            Kill::SIGSTOP
        } else {
            Kill::SIGKILL
        });
    }
}
