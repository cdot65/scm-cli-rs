//! Runs a command's asynchronous work so that SIGINT and SIGTERM cancel it.
//!
//! Listening for a signal takes away its default action for the rest of the process, so the first
//! [`block_on`], or the first question on the terminal, starts a watcher thread that lives as long as
//! the program. Before that, a signal ends the program by its default action. From the first question
//! on, the watcher also hears SIGHUP and SIGQUIT, which must not leave the terminal silent, and
//! SIGCONT, after which a question has to be asked again.

use std::future::Future;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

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
        // Stored before cancelling, so the command cannot finish without the signal being known.
        (*state.received.get_or_insert(signal), wait)
    };
    if wait {
        SESSION.cancel();
        tokio::time::sleep(GRACE).await;
    }
    // Kept until the end, so that no question can hide the user's typing again.
    let _restored = prompt::restore();
    trace::finish_now(first.exit_code());
    std::process::exit(first.exit_code().into());
}
