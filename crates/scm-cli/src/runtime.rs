//! Runs a command's asynchronous work so that SIGINT and SIGTERM cancel it.
//!
//! Listening for a signal takes away its default action for the rest of the process, so the first
//! [`block_on`] starts a watcher thread that lives as long as the program. Before that, a signal
//! ends the program by its default action.

use std::future::Future;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use scm_sdk::Session;
use tokio::runtime::Builder;
use tokio::signal::unix::{self, SignalKind};

use crate::error::{Error, Signal};

/// How long a command may take to stop after a signal before the program ends without it.
const GRACE: Duration = Duration::from_secs(3);

/// Cancelled once, by the first signal, and never used again after that.
static SESSION: LazyLock<Session> = LazyLock::new(Session::new);

static STATE: Mutex<State> = Mutex::new(State {
    watching: false,
    running: 0,
    received: None,
});

struct State {
    watching: bool,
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
    {
        let mut state = state();
        if !state.watching {
            start_watcher().map_err(cannot_start)?;
            state.watching = true;
        }
        if let Some(signal) = state.received {
            return Err(Error::Interrupted(signal, None));
        }
        state.running += 1;
    }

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

fn cannot_start(error: std::io::Error) -> Error {
    Error::Operational(format!("cannot start: {error}"))
}

/// Returns once signals are being listened for. The watcher has a thread and a runtime of its own,
/// so it works while a command blocks its thread and after the command's runtime is gone.
fn start_watcher() -> std::io::Result<()> {
    let runtime = Builder::new_current_thread().enable_all().build()?;
    let signals = {
        let _context = runtime.enter();
        Signals::listen()?
    };
    std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || runtime.block_on(watch(signals)))?;
    Ok(())
}

async fn watch(mut signals: Signals) {
    let signal = signals.next().await;
    let running = {
        let mut state = state();
        // Stored before cancelling, so the command cannot finish without the signal being known.
        state.received = Some(signal);
        state.running > 0
    };
    if running {
        SESSION.cancel();
        tokio::select! {
            _ = signals.next() => {}
            () = tokio::time::sleep(GRACE) => {}
        }
    }
    std::process::exit(signal.exit_code().into());
}

struct Signals {
    interrupt: unix::Signal,
    terminate: unix::Signal,
}

impl Signals {
    fn listen() -> std::io::Result<Self> {
        Ok(Self {
            interrupt: unix::signal(SignalKind::interrupt())?,
            terminate: unix::signal(SignalKind::terminate())?,
        })
    }

    async fn next(&mut self) -> Signal {
        tokio::select! {
            _ = self.interrupt.recv() => Signal::Interrupt,
            _ = self.terminate.recv() => Signal::Terminate,
        }
    }
}
