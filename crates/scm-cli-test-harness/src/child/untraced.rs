//! Waits for a child without watching what it does. On macOS the child runs in a sandbox that keeps
//! it on this machine.

use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nix::sys::signal::{self, Signal as Kill};
use nix::sys::wait::{WaitPidFlag, WaitStatus, waitpid};
use nix::unistd::Pid;

use super::{Child, Control, Exit, Outcome, Plan};
use crate::HarnessError;

/// The last rule that matches counts. An attempt that is denied fails, and also kills the process that
/// made it, so the test fails even if the process would carry on. macOS has no other signal for this.
///
/// Never allow by `local ip`: that matches a socket that is not bound yet, whatever its destination.
///
/// `mach-lookup` is how a process finds system services. Some of them look up names, fetch URLs or
/// check certificates for others, outside this sandbox.
#[cfg(target_os = "macos")]
const PROFILE: &str = r#"(version 1)
(allow default)
(deny mach-lookup)
(deny network-outbound (with send-signal SIGKILL))
(allow network-outbound (remote ip "localhost:*"))
(deny network-outbound (remote ip "localhost:53") (with send-signal SIGKILL))
"#;

/// `sandbox-exec` turns into the program, so the process ID and the environment stay the same.
#[cfg(target_os = "macos")]
fn command(plan: &Plan) -> Command {
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.args(["-p", PROFILE]).arg(&plan.program);
    command
}

#[cfg(not(target_os = "macos"))]
fn command(plan: &Plan) -> Command {
    Command::new(&plan.program)
}

pub(crate) fn start(mut plan: Plan) -> Result<Child, HarnessError> {
    let mut command = command(&plan);
    plan.prepare(&mut command);
    let mut child = command
        .args(&plan.args)
        .envs(plan.environment.iter().map(|(name, value)| (name, value)))
        .spawn()
        .map_err(HarnessError::io("start the child"))?;
    let pid = Pid::from_raw(child.id().cast_signed());
    let control = Control::new(pid);
    let (sender, outcome) = mpsc::channel();
    let started = Child {
        control: control.clone(),
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        stderr: child.stderr.take(),
        outcome,
    };
    thread::spawn(move || {
        let _ = sender.send(wait(pid, &control));
    });
    Ok(started)
}

fn wait(pid: Pid, control: &Control) -> Result<Outcome, HarnessError> {
    let mut stopped = false;
    let exit = loop {
        // Reaping happens under the lock. See `Control`.
        let status = control.with(|running| {
            let status = waitpid(pid, Some(WaitPidFlag::WNOHANG | WaitPidFlag::WUNTRACED));
            if !matches!(status, Ok(WaitStatus::StillAlive | WaitStatus::Stopped(..))) {
                *running = None;
            }
            status
        });
        match status {
            Ok(WaitStatus::Exited(_, code)) => break Exit::Code(code),
            Ok(WaitStatus::Signaled(_, signal, _)) => break Exit::Signal(signal as i32),
            // `Control::kill` asks for the end in this way on macOS. Only a child that was still
            // running can stop, so the sandbox has not killed this one.
            Ok(WaitStatus::Stopped(..)) if cfg!(target_os = "macos") => {
                stopped = true;
                let _ = signal::kill(pid, Kill::SIGKILL);
            }
            Ok(_) => thread::sleep(Duration::from_millis(5)),
            Err(error) => return Err(HarnessError::Io("wait for the child", error.into())),
        }
    };
    let mut refused = Vec::new();
    if cfg!(target_os = "macos") {
        match exit {
            Exit::Signal(signal) if signal == Kill::SIGKILL as i32 && !stopped => {
                refused.push("a destination that the macOS sandbox does not name".to_owned());
            }
            // What `sandbox-exec` returns if it cannot read the profile, set up the sandbox or start
            // the program.
            Exit::Code(code @ (65 | 71)) => {
                return Err(HarnessError::Guard(format!(
                    "sandbox-exec ended with exit code {code}"
                )));
            }
            _ => {}
        }
    }
    Ok(Outcome { exit, refused })
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::Signal;

    fn shell(script: &str) -> Plan {
        Plan {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            environment: vec![("EXAMPLE".into(), "value".into())],
            directory: std::env::temp_dir(),
            has_input: false,
            stdout: None,
        }
    }

    #[test]
    fn it_reports_output_and_exit_code() {
        let mut child = start(shell("echo $EXAMPLE; exit 3")).unwrap();
        let mut output = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut output)
            .unwrap();
        assert_eq!(output, "value\n");
        assert_eq!(child.outcome.recv().unwrap().unwrap().exit, Exit::Code(3));
        assert!(child.control.signal(Signal::Interrupt).is_err());
    }

    #[test]
    fn it_reports_the_signal_that_ended_the_child() {
        let child = start(shell("exec sleep 600")).unwrap();
        child.control.signal(Signal::Terminate).unwrap();
        assert_eq!(
            child.outcome.recv().unwrap().unwrap().exit,
            Exit::Signal(15)
        );
    }
}
