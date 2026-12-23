//! Runs a command's asynchronous work so that SIGINT and SIGTERM cancel it.
//!
//! Listening for a signal takes away its default action for the rest of the process, so the first
//! [`block_on`], or the first question on the terminal, starts a watcher thread that lives as long as
//! the program. Before that, a signal ends the program by its default action. From the first question
//! on, the watcher also hears SIGHUP and SIGQUIT, which must not leave the terminal silent, and
//! SIGCONT, after which a question has to be asked again.

use std::future::Future;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rustix::process::{Pid, WaitId, WaitIdOptions, kill_process_group, waitid};
use scm_sdk::Session;
use tokio::runtime::{Builder, Handle};
use tokio::signal::unix::{self, SignalKind};

use crate::error::{Error, Signal};
use crate::{prompt, trace};

/// How long a command may take to stop after a signal before the program ends without it.
const GRACE: Duration = Duration::from_secs(3);

/// Cancelled once, by the first signal, and never used again after that.
static SESSION: LazyLock<Session> = LazyLock::new(Session::new);

static STATE: Mutex<State> = Mutex::new(State {
    watcher: None,
    asking: false,
    running: 0,
    received: None,
    group: None,
});

struct State {
    /// Where signals are handled, once they are.
    watcher: Option<Handle>,
    /// The signals that matter to a question are handled too.
    asking: bool,
    /// How many [`block_on`] calls have not returned.
    running: usize,
    /// The first signal.
    received: Option<Signal>,
    /// The process group of the program that [`start`] started, for as long as its number is taken.
    group: Option<Pid>,
}

impl State {
    /// Fails without harm if every process in the group has ended.
    fn signal_group(&self, signal: rustix::process::Signal) {
        if let Some(group) = self.group {
            let _ = kill_process_group(group, signal);
        }
    }
}

/// A panic elsewhere cannot leave the state half changed, so a poisoned lock is still good.
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `command` to its end and returns its result.
///
/// `command` must give the [`Session`] to every SDK client it builds. The first signal cancels the
/// session, so requests in flight stop and the command returns; the result is then
/// [`Error::Interrupted`], as it is for any later call. A second signal, or a program still running
/// after a few seconds, ends the program at once with the first signal's exit code.
///
/// A signal that arrives after this has returned, for example while output is written or a prompt
/// waits, has nothing to cancel and ends the program at once.
pub fn block_on<F, Work>(command: F) -> Result<(), Error>
where
    F: FnOnce(Session) -> Work,
    Work: Future<Output = Result<(), Error>>,
{
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(cannot_start)?;
    watched()?.running += 1;

    let result = runtime.block_on(command(SESSION.clone()));
    // Does not wait for blocking calls that are still running.
    runtime.shutdown_background();

    let mut state = state();
    state.running -= 1;
    match state.received {
        Some(signal) => Err(Error::Interrupted(signal, result.err().map(Box::new))),
        None => result,
    }
}

/// Starts another program inside [`block_on`], in a process group of its own.
///
/// The first signal to this program goes to the whole group, and `block_on` then waits for the command as it
/// does for a request. Whatever is left of the group is killed before this program ends. As for a question, that
/// is also so for SIGHUP and SIGQUIT, whose default action would leave the group behind.
pub(crate) fn start(
    command: &mut Command,
    failed: impl FnOnce(io::Error) -> Error,
) -> Result<Group, Error> {
    watch_terminal()?;
    // Held until the group is known, so no signal can come in between.
    let mut state = watched()?;
    let child = command.process_group(0).spawn().map_err(failed)?;
    let group = Pid::from_child(&child);
    state.group = Some(group);
    Ok(Group { child, group })
}

/// A program that was started, and what it started. Dropping this kills all of it.
pub(crate) struct Group {
    child: Child,
    group: Pid,
}

impl Group {
    /// Waits until the program ends, and kills what it left behind.
    pub(crate) fn wait(mut self) -> io::Result<ExitStatus> {
        // Leaves the program there as a zombie: until it is collected, no other group can have its number.
        let ended = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        while let Err(error) = waitid(WaitId::Pid(self.group), ended) {
            if error != rustix::io::Errno::INTR {
                return Err(error.into());
            }
        }
        self.end();
        self.child.wait()
    }

    fn end(&self) {
        let mut state = state();
        state.signal_group(rustix::process::Signal::KILL);
        state.group = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // Nothing is left to do after `wait`.
        let is_left = state().group.is_some();
        if is_left {
            self.end();
            let _ = self.child.wait();
        }
    }
}

/// From here on a signal ends the program through the watcher, which leaves the terminal as it was.
/// For a question on the terminal.
///
/// SIGHUP and SIGQUIT keep their default action until then. Listening for SIGHUP earlier would undo
/// `nohup`.
pub(crate) fn watch_terminal() -> Result<(), Error> {
    let mut state = watched()?;
    if !state.asking
        && let Some(watcher) = &state.watcher
    {
        let listen = || {
            on_signal(watcher, SignalKind::hangup(), || stop(Signal::Hangup))?;
            on_signal(watcher, SignalKind::quit(), || stop(Signal::Quit))?;
            let resumed = SignalKind::from_raw(rustix::process::Signal::CONT.as_raw());
            on_signal(watcher, resumed, || async { prompt::resume() })
        };
        listen().map_err(cannot_start)?;
        state.asking = true;
    }
    Ok(())
}

/// The state, with the watcher running. Fails if a signal has already arrived.
fn watched() -> Result<MutexGuard<'static, State>, Error> {
    let mut state = state();
    if state.watcher.is_none() {
        state.watcher = Some(start_watcher().map_err(cannot_start)?);
    }
    match state.received {
        Some(signal) => Err(Error::Interrupted(signal, None)),
        None => Ok(state),
    }
}

fn cannot_start(error: std::io::Error) -> Error {
    Error::Operational(format!("cannot start: {error}"))
}

/// Returns once signals are being listened for. The watcher has a thread and a runtime of its own,
/// so it works while a command blocks its thread and after the command's runtime is gone.
fn start_watcher() -> std::io::Result<Handle> {
    let runtime = Builder::new_current_thread().enable_all().build()?;
    let watcher = runtime.handle().clone();
    on_signal(&watcher, SignalKind::interrupt(), || {
        stop(Signal::Interrupt)
    })?;
    on_signal(&watcher, SignalKind::terminate(), || {
        stop(Signal::Terminate)
    })?;
    std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || runtime.block_on(std::future::pending::<()>()))?;
    Ok(watcher)
}

/// Starts `act` on the watcher each time the signal arrives, without waiting for the last one.
fn on_signal<Act>(
    watcher: &Handle,
    kind: SignalKind,
    act: impl Fn() -> Act + Send + 'static,
) -> std::io::Result<()>
where
    Act: Future<Output = ()> + Send + 'static,
{
    let _context = watcher.enter();
    let mut signals = unix::signal(kind)?;
    watcher.spawn(async move {
        while signals.recv().await.is_some() {
            tokio::spawn(act());
        }
    });
    Ok(())
}

/// Ends the program, after the command had time to stop if this is the first signal.
async fn stop(signal: Signal) {
    let (first, wait) = {
        let mut state = state();
        let wait = state.received.is_none() && state.running > 0;
        if wait {
            state.signal_group(signal.to_pass_on());
        }
        // Stored before cancelling, so the command cannot finish without the signal being known.
        (*state.received.get_or_insert(signal), wait)
    };
    if wait {
        SESSION.cancel();
        tokio::time::sleep(GRACE).await;
    }
    state().signal_group(rustix::process::Signal::KILL);
    // Kept until the end, so that no question can hide the user's typing again.
    let _restored = prompt::restore();
    trace::finish_now(first.exit_code());
    std::process::exit(first.exit_code().into());
}
