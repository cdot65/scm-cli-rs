//! Starts a child and waits for it. On Linux the child is traced, and on macOS it runs in a
//! sandbox. Elsewhere it is only waited for.

use std::ffi::OsString;
use std::fs::File;
use std::path::PathBuf;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use nix::sys::signal::{self, Signal as Kill};
use nix::unistd::Pid;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;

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

/// Closes every descriptor but the three streams. The test process has others, and a child that starts at the
/// wrong moment inherits them: macOS cannot create a pipe or a socket and mark it close-on-exec in one step.
/// The child would then hold open what another test waits to see closed.
///
/// The list also has the descriptor that reads the folder. It is closed by the time the loop starts, and closing
/// it again does nothing. Without a list there is one word that is no number, and the child does not start.
const CLOSE_OTHERS: &str = r#"for fd in /dev/fd/*; do
    fd=${fd##*/}
    case $fd in
        [012]) ;;
        *[!0-9]*) echo "cannot list the open descriptors" >&2; exit 71 ;;
        *) eval "exec $fd>&-" ;;
    esac
done
"#;
/// `env -i` sets exactly the environment asked for; the shell would add variables of its own.
const BECOME_PROGRAM: &str = r#"exec /usr/bin/env -i -- "$@""#;

/// Lets the signals of [`Signal`] end the children of this process.
///
/// A shell without job control starts what is behind a `&` with `SIGINT` ignored. A program that starts from one
/// that ignores a signal ignores it too, and a shell cannot change that. But a signal with a handler has its
/// default again in a new program. This handler does in the test process what the default would do.
fn let_signals_end_children() -> Result<(), HarnessError> {
    static IS_DONE: Mutex<bool> = Mutex::new(false);
    let mut is_done = IS_DONE.lock().unwrap_or_else(PoisonError::into_inner);
    if !*is_done {
        for signal in [SIGINT, SIGTERM] {
            flag::register_conditional_default(signal, Arc::new(AtomicBool::new(true)))
                .map_err(HarnessError::io("handle a signal"))?;
        }
        *is_done = true;
    }
    Ok(())
}

impl Plan {
    /// The child starts as a shell, which closes what it should not have and runs `step`. It turns into
    /// `env` and then into the program, through `wrapper` if there is one, and keeps its process ID.
    ///
    /// The shell is bash, also where `sh` is another one: dash cannot close a descriptor above 9.
    fn command(&mut self, step: &str, wrapper: &[&str]) -> Result<Command, HarnessError> {
        let_signals_end_children()?;
        let mut command = Command::new("/bin/bash");
        command
            .args([
                "-c",
                &format!("{CLOSE_OTHERS}{step}\n{BECOME_PROGRAM}"),
                "bash",
            ])
            .args(self.environment.iter().map(|(name, value)| {
                let mut pair = name.clone();
                pair.push("=");
                pair.push(value);
                pair
            }))
            .args(wrapper)
            .arg(&self.program)
            .args(&self.args)
            .env_clear()
            .current_dir(&self.directory)
            .stdin(if self.has_input {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(self.stdout.take().map_or_else(Stdio::piped, Stdio::from))
            .stderr(Stdio::piped());
        Ok(command)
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
