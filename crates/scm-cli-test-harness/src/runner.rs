use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use crate::child::{self, Child, Exit, Outcome, Plan, Signal};
use crate::trap::{PROXY_VARIABLES, Trap};
use crate::{HarnessError, Sandbox};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long output may keep coming after the child has ended.
const OUTPUT_TIME: Duration = Duration::from_secs(5);

/// Runs a binary in a sandbox, under the network guard described in the crate documentation.
#[must_use = "nothing runs until `run` or `start` is called"]
pub struct Runner<'a> {
    sandbox: &'a Sandbox,
    binary: PathBuf,
    args: Vec<OsString>,
    environment: Vec<(OsString, OsString)>,
    input: Option<Vec<u8>>,
    stdout: Option<File>,
    timeout: Duration,
    airs: bool,
    without_home: bool,
    /// Replaces the sandbox's `XDG_CONFIG_HOME`; the inner `None` leaves the variable out.
    config_home: Option<Option<OsString>>,
}

impl<'a> Runner<'a> {
    /// `binary` is the absolute path of the program. Cargo gives a package's own tests the path of
    /// its binaries, so a test of `scm` passes `env!("CARGO_BIN_EXE_scm")`.
    pub fn new(sandbox: &'a Sandbox, binary: impl Into<PathBuf>) -> Self {
        Self {
            sandbox,
            binary: binary.into(),
            args: Vec::new(),
            environment: Vec::new(),
            input: None,
            stdout: None,
            timeout: DEFAULT_TIMEOUT,
            airs: false,
            without_home: false,
            config_home: None,
        }
    }

    pub fn args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));
        self
    }

    /// Adds a variable to the child's environment, which otherwise holds only what the sandbox and
    /// the network guard need. Use made-up values: other users of this machine may be able to see
    /// them.
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.environment
            .push((name.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    /// What the child reads from standard input. Without it, standard input is empty.
    pub fn stdin(mut self, input: impl Into<Vec<u8>>) -> Self {
        self.input = Some(input.into());
        self
    }

    /// Sends standard output to a file instead of capturing it.
    pub fn stdout_to(mut self, file: File) -> Self {
        self.stdout = Some(file);
        self
    }

    /// How long the child may take, 30 seconds unless changed. After that it is killed and the run
    /// fails.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Starts the binary through a link named `airs`. A sandbox has one such link, so it cannot be
    /// used for two binaries.
    pub fn through_airs_link(mut self) -> Self {
        self.airs = true;
        self
    }

    /// Leaves `HOME` out of the child's environment.
    pub fn without_home(mut self) -> Self {
        self.without_home = true;
        self
    }

    /// Changes the child's `XDG_CONFIG_HOME`, or leaves it out. The run fails if the value is an
    /// absolute path outside the sandbox or has `..` in it.
    pub fn config_home(mut self, value: Option<impl AsRef<OsStr>>) -> Self {
        self.config_home = Some(value.map(|value| value.as_ref().to_owned()));
        self
    }

    /// Runs the child to its end.
    pub fn run(self) -> Result<Run, HarnessError> {
        self.start()?.finish()
    }

    /// Starts the child and returns while it runs, so the test can signal it.
    pub fn start(self) -> Result<Running<'a>, HarnessError> {
        let trap = Trap::start()?;
        let plan = Plan {
            environment: self.child_environment(&trap)?,
            program: self.program()?,
            args: self.args,
            directory: self.sandbox.home().to_owned(),
            has_input: self.input.is_some(),
            stdout: self.stdout,
        };
        let mut child = child::start(plan)?;
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), self.input) {
            // The child may close its input early, so a failed write is not an error.
            thread::spawn(move || stdin.write_all(&input));
        }
        Ok(Running {
            _sandbox: self.sandbox,
            stdout: child.stdout.take().map(capture),
            stderr: child.stderr.take().map(capture),
            child,
            trap,
            deadline: Instant::now() + self.timeout,
            timeout: self.timeout,
            finished: false,
        })
    }

    fn child_environment(&self, trap: &Trap) -> Result<Vec<(OsString, OsString)>, HarnessError> {
        let mut environment: Vec<(OsString, OsString)> =
            vec![("TMPDIR".into(), self.sandbox.temporary().into())];
        if !self.without_home {
            environment.push(("HOME".into(), self.sandbox.home().into()));
        }
        match &self.config_home {
            None => {
                environment.push(("XDG_CONFIG_HOME".into(), self.sandbox.config_home().into()));
            }
            Some(None) => {}
            Some(Some(value)) => {
                let path = Path::new(value);
                let leaves = path.is_absolute() && !path.starts_with(self.sandbox.root());
                if leaves || path.components().any(|part| part == Component::ParentDir) {
                    return Err(HarnessError::Usage(
                        "the configuration folder must be in the sandbox",
                    ));
                }
                environment.push(("XDG_CONFIG_HOME".into(), value.clone()));
            }
        }
        for (name, value) in trap.environment() {
            environment.push((name.into(), value.into()));
        }
        for (name, value) in &self.environment {
            let text = name.to_string_lossy();
            if text.is_empty() || text.contains('=') {
                return Err(HarnessError::Usage("this is not a variable name"));
            }
            if ["HOME", "XDG_CONFIG_HOME", "TMPDIR"].contains(&&*text)
                || PROXY_VARIABLES.contains(&&*text)
            {
                return Err(HarnessError::Usage(
                    "the sandbox and the network guard set this variable themselves",
                ));
            }
            environment.push((name.clone(), value.clone()));
        }
        Ok(environment)
    }

    fn program(&self) -> Result<PathBuf, HarnessError> {
        let binary = self
            .binary
            .canonicalize()
            .map_err(HarnessError::io("find the binary"))?;
        if !self.airs {
            return Ok(self.binary.clone());
        }
        let link = self.sandbox.root().join("airs");
        match std::os::unix::fs::symlink(&binary, &link) {
            Ok(()) => Ok(link),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let target =
                    std::fs::read_link(&link).map_err(HarnessError::io("read the airs link"))?;
                if target != binary {
                    return Err(HarnessError::Usage(
                        "the airs link in this sandbox starts another binary; use a new sandbox",
                    ));
                }
                Ok(link)
            }
            Err(error) => Err(HarnessError::Io("create the airs link", error)),
        }
    }
}

/// Output that a thread of its own reads, so the child never waits for the test.
struct Capture {
    /// Closed at the end of the stream.
    chunks: Receiver<io::Result<Vec<u8>>>,
    read: Vec<u8>,
}

fn capture(mut stream: impl Read + Send + 'static) -> Capture {
    let (sender, chunks) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0; 8192];
        loop {
            let chunk = match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(length) => Ok(buffer[..length].to_vec()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => Err(error),
            };
            let failed = chunk.is_err();
            if sender.send(chunk).is_err() || failed {
                break;
            }
        }
    });
    Capture {
        chunks,
        read: Vec::new(),
    }
}

impl Capture {
    /// Takes in the next piece of output. Returns false at the end of the stream.
    fn next(&mut self, deadline: Instant, limit: Duration) -> Result<bool, HarnessError> {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.chunks.recv_timeout(left) {
            Ok(chunk) => {
                let chunk = chunk.map_err(HarnessError::io("read the child's output"))?;
                self.read.extend(chunk);
                Ok(true)
            }
            Err(RecvTimeoutError::Disconnected) => Ok(false),
            Err(RecvTimeoutError::Timeout) => Err(HarnessError::Timeout(limit)),
        }
    }

    fn wait_for(
        &mut self,
        text: &str,
        deadline: Instant,
        limit: Duration,
    ) -> Result<(), HarnessError> {
        while !String::from_utf8_lossy(&self.read).contains(text) {
            if !self.next(deadline, limit)? {
                return Err(HarnessError::Usage(
                    "the output ended without the text the test waits for",
                ));
            }
        }
        Ok(())
    }
}

/// Collects output. A process that the child left behind may still hold the stream open, so this
/// waits no longer than `limit`.
fn collect(stream: Option<Capture>, limit: Duration) -> Result<Vec<u8>, HarnessError> {
    let Some(mut stream) = stream else {
        return Ok(Vec::new());
    };
    let deadline = Instant::now() + limit;
    while stream.next(deadline, limit)? {}
    Ok(stream.read)
}

/// A child that is still running. Call [`finish`](Self::finish) to wait for it: dropping it kills
/// the child, and panics if the child had tried to leave this machine.
#[must_use = "dropping this kills the child"]
pub struct Running<'a> {
    /// Keeps the child's home in place for as long as it runs.
    _sandbox: &'a Sandbox,
    child: Child,
    trap: Trap,
    stdout: Option<Capture>,
    stderr: Option<Capture>,
    deadline: Instant,
    timeout: Duration,
    finished: bool,
}

impl Running<'_> {
    /// Sends a signal. The child is already running its own code, but may not have installed its
    /// signal handlers yet, so first wait for something it does, such as a request or a line on
    /// [standard error](Self::wait_for_stderr).
    pub fn signal(&self, signal: Signal) -> Result<(), HarnessError> {
        self.child.control.signal(signal)
    }

    /// Waits until the child has written `text` to standard error. The run's time limit applies, and
    /// it is an error if standard error ends first. The finished [`Run`] still holds all of it.
    pub fn wait_for_stderr(&mut self, text: &str) -> Result<(), HarnessError> {
        let Some(stderr) = &mut self.stderr else {
            return Err(HarnessError::Usage("standard error is not captured"));
        };
        stderr.wait_for(text, self.deadline, self.timeout)
    }

    /// The same for standard output, for a program that shows its data in parts.
    pub fn wait_for_stdout(&mut self, text: &str) -> Result<(), HarnessError> {
        let Some(stdout) = &mut self.stdout else {
            return Err(HarnessError::Usage("standard output is not captured"));
        };
        stdout.wait_for(text, self.deadline, self.timeout)
    }

    /// Waits for the child to end. An attempt to leave this machine is an error, whatever the child
    /// made of it.
    pub fn finish(mut self) -> Result<Run, HarnessError> {
        let Outcome { exit, .. } = self.end(self.deadline)?;
        Ok(Run {
            exit,
            stdout: collect(self.stdout.take(), OUTPUT_TIME)?,
            stderr: collect(self.stderr.take(), OUTPUT_TIME)?,
        })
    }

    fn end(&mut self, deadline: Instant) -> Result<Outcome, HarnessError> {
        self.finished = true;
        let left = deadline.saturating_duration_since(Instant::now());
        let mut late = false;
        let mut outcome = self.child.outcome.recv_timeout(left);
        if matches!(outcome, Err(RecvTimeoutError::Timeout)) {
            late = true;
            self.child.control.kill();
            outcome = self.child.outcome.recv().map_err(RecvTimeoutError::from);
        }
        let mut outcome =
            outcome.map_err(|_| HarnessError::Guard("the tracer ended early".to_owned()))??;
        outcome.refused.extend(self.trap.finish());
        if !outcome.refused.is_empty() {
            return Err(HarnessError::Network(outcome.refused));
        }
        if late {
            return Err(HarnessError::Timeout(self.timeout));
        }
        Ok(outcome)
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        self.child.control.kill();
        let ended = self.end(Instant::now() + DEFAULT_TIMEOUT);
        if let Err(error @ HarnessError::Network(_)) = ended {
            if thread::panicking() {
                // A second panic would end the whole test process.
                eprintln!("{error}");
            } else {
                panic!("{error}");
            }
        }
    }
}

/// What a finished child left behind.
pub struct Run {
    exit: Exit,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Run {
    /// The exit code, or `None` if a signal ended the child.
    pub fn code(&self) -> Option<i32> {
        match self.exit {
            Exit::Code(code) => Some(code),
            Exit::Signal(_) => None,
        }
    }

    /// The number of the signal that ended the child, if one did.
    pub fn signal(&self) -> Option<i32> {
        match self.exit {
            Exit::Code(_) => None,
            Exit::Signal(signal) => Some(signal),
        }
    }

    pub fn stdout(&self) -> &[u8] {
        &self.stdout
    }

    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }

    pub fn stdout_text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stdout)
    }

    pub fn stderr_text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stderr)
    }
}

/// Shows sizes only, because the output may hold a secret.
impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("exit", &self.exit)
            .field("stdout_bytes", &self.stdout.len())
            .field("stderr_bytes", &self.stderr.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_that_never_ends_is_given_up() {
        let (stream, _held_open) = std::os::unix::net::UnixStream::pair().unwrap();
        let limit = Duration::from_millis(50);
        assert!(matches!(
            collect(Some(capture(stream)), limit),
            Err(HarnessError::Timeout(_))
        ));
    }
}
