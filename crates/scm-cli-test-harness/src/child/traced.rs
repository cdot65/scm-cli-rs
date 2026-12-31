//! Traces a child with `ptrace` and ends it when it tries to leave this machine.
//!
//! The usual way to be traced from the first instruction needs code between `fork` and `exec`, which
//! Rust calls unsafe. Instead the child starts as a shell that stops itself. The tracer takes hold
//! of it there, lets it go on, and it turns into the program under test through `exec`.

use std::cell::Cell;
use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::sync::mpsc::{self, Sender};
use std::thread;

use nix::errno::Errno;
use nix::libc;
use nix::sys::ptrace::{self, Options};
use nix::sys::signal::{self, Signal as Kill};
use nix::sys::wait::{Id, WaitPidFlag, WaitStatus, waitid, waitpid};
use nix::unistd::Pid;

use super::{Child, Control, Exit, Outcome, Plan};
use crate::HarnessError;
use crate::address::{self, Use, array};

const WAIT_FOR_TRACER: &str = r#"kill -STOP "$$""#;
/// The shell becomes `env`, which becomes the program under test.
const EXECS_BEFORE_PROGRAM: u32 = 2;
/// The kernel reads no more than this many messages in one `sendmmsg` call.
const MAX_MESSAGES: u64 = 1024;

pub(crate) fn start(plan: Plan) -> Result<Child, HarnessError> {
    let (started, starting) = mpsc::channel();
    // Only the thread that takes hold of a process may trace it, so one thread does everything.
    // When it ends, whatever is still running is ended with it (`PTRACE_O_EXITKILL`).
    thread::spawn(move || launch(plan, &started));
    starting
        .recv()
        .map_err(|_| HarnessError::Guard("the tracer ended early".to_owned()))?
}

fn launch(mut plan: Plan, started: &Sender<Result<Child, HarnessError>>) {
    let mut command = match plan.command(WAIT_FOR_TRACER, &[]) {
        Ok(command) => command,
        Err(error) => {
            let _ = started.send(Err(error));
            return;
        }
    };
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = started.send(Err(HarnessError::Io("start the child", error)));
            return;
        }
    };
    let pid = Pid::from_raw(child.id().cast_signed());
    let mut tracer = Tracer {
        root: pid,
        control: Control::new(pid),
        execs: 0,
        refused: Vec::new(),
    };

    let running = tracer.attach().and_then(|()| tracer.run_until_started());
    if let Err(error) = running {
        tracer.control.kill();
        let _ = child.wait();
        let _ = started.send(Err(error));
        return;
    }
    let (sender, outcome) = mpsc::channel();
    let _ = started.send(Ok(Child {
        control: tracer.control.clone(),
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        stderr: child.stderr.take(),
        outcome,
    }));
    let result = tracer.run_until_exit();
    if result.is_err() {
        tracer.control.kill();
    }
    let _ = sender.send(result);
}

struct Tracer {
    root: Pid,
    control: Control,
    execs: u32,
    refused: Vec<String>,
}

impl Tracer {
    /// Takes hold of the child once the shell has stopped itself.
    fn attach(&self) -> Result<(), HarnessError> {
        match waitpid(self.root, Some(WaitPidFlag::WUNTRACED)) {
            Ok(WaitStatus::Stopped(..)) => {}
            _ => return Err(guard("the child did not wait for the tracer")),
        }
        let options = Options::PTRACE_O_EXITKILL
            | Options::PTRACE_O_TRACESYSGOOD
            | Options::PTRACE_O_TRACEEXEC
            | Options::PTRACE_O_TRACECLONE
            | Options::PTRACE_O_TRACEFORK
            | Options::PTRACE_O_TRACEVFORK;
        ptrace::seize(self.root, options).map_err(|error| {
            guard(&format!(
                "the child cannot be traced ({error}); is ptrace blocked here, or a tracer already attached?"
            ))
        })?;
        signal::kill(self.root, Kill::SIGCONT).map_err(|error| guard(&error.to_string()))
    }

    fn run_until_started(&mut self) -> Result<(), HarnessError> {
        while self.execs < EXECS_BEFORE_PROGRAM {
            if self.step()?.is_some() {
                return Err(guard("the child ended before the program started"));
            }
        }
        Ok(())
    }

    fn run_until_exit(&mut self) -> Result<Outcome, HarnessError> {
        loop {
            if let Some(exit) = self.step()? {
                return Ok(Outcome {
                    exit,
                    refused: std::mem::take(&mut self.refused),
                });
            }
        }
    }

    /// Handles the next change in any traced thread. Returns how the child ended, once it has.
    fn step(&mut self) -> Result<Option<Exit>, HarnessError> {
        // `__WNOTHREAD` leaves alone the children of other tests in this process.
        let all = WaitPidFlag::__WALL | WaitPidFlag::__WNOTHREAD;
        let peek = all | WaitPidFlag::WEXITED | WaitPidFlag::WSTOPPED | WaitPidFlag::WNOWAIT;
        let next = match waitid(Id::All, peek) {
            Err(Errno::EINTR) => return Ok(None),
            next => next.map_err(wait_failed)?,
        };
        let Some(pid) = next.pid() else {
            return Ok(None);
        };
        // Only now is the status collected, under the lock. See `Control`.
        //
        // Never wait here. If the child was killed in the meantime, its first thread is no longer stopped, and its
        // end is reported only after that of all others. Only this thread can collect those, so it would wait for
        // itself, and whoever wants the lock for ever.
        let root = self.root;
        let status = self.control.with(|running| {
            let status = waitpid(pid, Some(all | WaitPidFlag::WNOHANG));
            if pid == root
                && matches!(
                    status,
                    Ok(WaitStatus::Exited(..) | WaitStatus::Signaled(..))
                )
            {
                *running = None;
            }
            status
        });
        let deliver = match status.map_err(wait_failed)? {
            WaitStatus::Exited(pid, code) if pid == root => return Ok(Some(Exit::Code(code))),
            WaitStatus::Signaled(pid, signal, _) if pid == root => {
                return Ok(Some(Exit::Signal(signal as i32)));
            }
            WaitStatus::PtraceSyscall(_) => {
                // Until the program starts, the shell and `env` are running, not the code under test.
                if self.execs >= EXECS_BEFORE_PROGRAM
                    && let Some(destination) = refused_call(pid)?
                {
                    // Left at the door of the system call: a killed thread never enters it.
                    self.refused.push(destination);
                    let _ = signal::kill(pid, Kill::SIGKILL);
                    let _ = signal::kill(root, Kill::SIGKILL);
                    return Ok(None);
                }
                None
            }
            WaitStatus::PtraceEvent(_, _, event) => {
                if event == libc::PTRACE_EVENT_EXEC && pid == root {
                    self.execs += 1;
                }
                None
            }
            WaitStatus::Stopped(_, signal) => Some(signal),
            _ => return Ok(None),
        };
        match ptrace::syscall(pid, deliver) {
            // The thread was killed in the meantime. Its end is reported separately.
            Ok(()) | Err(Errno::ESRCH) => Ok(None),
            Err(error) => Err(guard(&error.to_string())),
        }
    }
}

/// `nix` has no names for real-time signals, and reports a wait that returns one as `EINVAL`. The
/// arguments of the calls never change, so they are not the cause.
fn wait_failed(error: Errno) -> HarnessError {
    match error {
        Errno::EINVAL => guard(
            "the child received a signal that the harness cannot handle, such as a real-time signal",
        ),
        error => guard(&error.to_string()),
    }
}

fn guard(message: &str) -> HarnessError {
    HarnessError::Guard(message.to_owned())
}

/// Looks at the system call that the stopped thread is entering or leaving, and describes the
/// destination if it is not allowed.
fn refused_call(pid: Pid) -> Result<Option<String>, HarnessError> {
    let line = match fs::read_to_string(format!("/proc/{pid}/syscall")) {
        Ok(line) => line,
        // The thread was killed in the meantime.
        Err(error) if matches!(error.raw_os_error(), Some(libc::ENOENT | libc::ESRCH)) => {
            return Ok(None);
        }
        Err(error) => return Err(HarnessError::Io("read the child's system call", error)),
    };
    let Some((number, args)) = parse_call(&line) else {
        // The kernel gives no call for a thread that is not stopped.
        return if was_killed(pid) {
            Ok(None)
        } else {
            Err(guard("the child's system call is unreadable"))
        };
    };
    let memory = File::open(format!("/proc/{pid}/mem"));
    let unreadable = Cell::new(false);
    let refused = refused_destination(number, args, |at, length| {
        let mut bytes = vec![0; length];
        let read = memory
            .as_ref()
            .is_ok_and(|memory| memory.read_exact_at(&mut bytes, at).is_ok());
        if !read {
            unreadable.set(true);
        }
        read.then_some(bytes)
    });
    // The memory of a killed thread can be gone. A destination that was read stays refused.
    if refused.is_some() && unreadable.get() && was_killed(pid) {
        return Ok(None);
    }
    Ok(refused)
}

/// Whether a thread that was stopped at a system call has been killed since. Only that takes it out
/// of the stop, and then it never enters the call. `ptrace` has to confirm that the thread is no
/// longer stopped; any other answer counts as no.
fn was_killed(pid: Pid) -> bool {
    matches!(ptrace::getevent(pid), Err(Errno::ESRCH))
}

/// Reads the call number and arguments from `/proc/<pid>/syscall`. A thread that is in no system
/// call has the number -1 and no arguments.
fn parse_call(line: &str) -> Option<(i64, [u64; 6])> {
    let mut fields = line.split_whitespace();
    let number = fields.next()?.parse().ok()?;
    let mut args = [0; 6];
    if number >= 0 {
        for arg in &mut args {
            *arg = u64::from_str_radix(fields.next()?.strip_prefix("0x")?, 16).ok()?;
        }
    }
    Some((number, args))
}

/// Finds the destination in the arguments of a system call. `read` copies the child's memory.
/// Memory that cannot be read counts as a refused destination.
fn refused_destination(
    number: i64,
    args: [u64; 6],
    read: impl Fn(u64, usize) -> Option<Vec<u8>>,
) -> Option<String> {
    let check = |at: u64, length: u64, usage| {
        // No address: the socket is already connected, and that was checked when it was.
        // The kernel takes the length as 32 bits and accepts no address over 128 bytes.
        let length = length & u64::from(u32::MAX);
        if at == 0 || length == 0 {
            return None;
        }
        let bytes = read(at, length.min(128) as usize).unwrap_or_default();
        address::refused(&bytes, usage)
    };
    // The fields of `struct msghdr` on 64-bit Linux: the address, then its length.
    let check_message = |at: u64| match read(at, 16) {
        Some(header) => check(
            array(&header, 0).map_or(0, u64::from_ne_bytes),
            array(&header, 8).map_or(0, u32::from_ne_bytes).into(),
            Use::Send,
        ),
        None => Some("an unreadable message".to_owned()),
    };
    match number {
        libc::SYS_connect => check(args[1], args[2], Use::Connect),
        libc::SYS_sendto => check(args[4], args[5], Use::Send),
        libc::SYS_sendmsg => check_message(args[1]),
        libc::SYS_sendmmsg => {
            let count = (args[2] & u64::from(u32::MAX)).min(MAX_MESSAGES);
            let size = size_of::<libc::mmsghdr>() as u64;
            (0..count).find_map(|index| check_message(args[1].wrapping_add(index * size)))
        }
        libc::SYS_io_uring_setup => Some("io_uring, which the guard cannot read".to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: u64 = 0x1000;
    const REMOTE: u64 = 0x2000;
    const MESSAGES: u64 = 0x3000;

    /// A child's memory with two addresses and two messages, the second one to `REMOTE`.
    fn memory(at: u64, length: usize) -> Option<Vec<u8>> {
        let address = |ip: [u8; 4]| {
            let mut bytes = (libc::AF_INET as u16).to_ne_bytes().to_vec();
            bytes.extend(443_u16.to_be_bytes());
            bytes.extend(ip);
            bytes.resize(16, 0);
            bytes
        };
        let message = |name: u64| {
            let mut bytes = name.to_ne_bytes().to_vec();
            bytes.extend(16_u32.to_ne_bytes());
            bytes.resize(size_of::<libc::mmsghdr>(), 0);
            bytes
        };
        let (start, bytes) = match at {
            LOCAL..REMOTE => (LOCAL, address([127, 0, 0, 1])),
            REMOTE..MESSAGES => (REMOTE, address([192, 0, 2, 1])),
            _ => (MESSAGES, [message(LOCAL), message(REMOTE)].concat()),
        };
        let offset = usize::try_from(at.checked_sub(start)?).ok()?;
        bytes.get(offset..offset + length).map(<[u8]>::to_vec)
    }

    fn check(number: i64, args: [u64; 6]) -> Option<String> {
        refused_destination(number, args, memory)
    }

    #[test]
    fn each_call_that_names_a_destination_is_read() {
        let remote = Some("192.0.2.1:443".to_owned());
        let second = MESSAGES + size_of::<libc::mmsghdr>() as u64;

        assert_eq!(check(libc::SYS_connect, [3, LOCAL, 16, 0, 0, 0]), None);
        assert_eq!(check(libc::SYS_connect, [3, REMOTE, 16, 0, 0, 0]), remote);
        assert_eq!(check(libc::SYS_sendto, [3, 1, 1, 0, LOCAL, 16]), None);
        assert_eq!(check(libc::SYS_sendto, [3, 1, 1, 0, REMOTE, 16]), remote);
        assert_eq!(check(libc::SYS_sendmsg, [3, MESSAGES, 0, 0, 0, 0]), None);
        assert_eq!(check(libc::SYS_sendmsg, [3, second, 0, 0, 0, 0]), remote);
        assert_eq!(check(libc::SYS_sendmmsg, [3, MESSAGES, 1, 0, 0, 0]), None);
        assert_eq!(check(libc::SYS_sendmmsg, [3, MESSAGES, 2, 0, 0, 0]), remote);
        assert!(check(libc::SYS_io_uring_setup, [0; 6]).is_some());
    }

    #[test]
    fn sending_on_a_connected_socket_names_no_destination() {
        assert_eq!(check(libc::SYS_sendto, [3, 1, 1, 0, 0, 0]), None);
        assert_eq!(check(libc::SYS_write, [3, REMOTE, 16, 0, 0, 0]), None);
    }

    #[test]
    fn unreadable_memory_is_refused() {
        assert!(check(libc::SYS_connect, [3, 0x10, 16, 0, 0, 0]).is_some());
        assert!(check(libc::SYS_sendmsg, [3, 0x10, 0, 0, 0, 0]).is_some());
    }

    #[test]
    fn the_kernel_description_of_a_call_is_parsed() {
        let line = "42 0x3 0x7ffc 0x10 0x0 0x0 0x0 0x7ffd 0x7f00\n";
        assert_eq!(parse_call(line), Some((42, [3, 0x7ffc, 0x10, 0, 0, 0])));
        assert_eq!(parse_call("-1 0x7ffd 0x7f00\n"), Some((-1, [0; 6])));
        assert_eq!(parse_call("running\n"), None);
        assert_eq!(parse_call("42 0x3\n"), None);
    }
}
