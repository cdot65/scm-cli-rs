//! Waits for a child without watching what it does.

use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nix::unistd::Pid;

use super::{Child, Control, Exit, Outcome, Plan};
use crate::HarnessError;

pub(crate) fn start(mut plan: Plan) -> Result<Child, HarnessError> {
    let mut command = Command::new(&plan.program);
    plan.prepare(&mut command);
    let mut child = command
        .args(&plan.args)
        .envs(plan.environment.iter().map(|(name, value)| (name, value)))
        .spawn()
        .map_err(HarnessError::io("start the child"))?;
    let control = Control::new(Pid::from_raw(child.id().cast_signed()));
    let (sender, outcome) = mpsc::channel();
    let started = Child {
        control: control.clone(),
        stdin: child.stdin.take(),
        stdout: child.stdout.take(),
        stderr: child.stderr.take(),
        outcome,
    };
    thread::spawn(move || {
        let result = loop {
            // Reaping happens under the lock. See `Control`.
            let status = control.with(|pid| {
                let status = child.try_wait();
                if !matches!(status, Ok(None)) {
                    *pid = None;
                }
                status
            });
            match status {
                Ok(None) => thread::sleep(Duration::from_millis(5)),
                Ok(Some(status)) => {
                    let exit = match (status.code(), status.signal()) {
                        (Some(code), _) => Exit::Code(code),
                        (None, signal) => Exit::Signal(signal.unwrap_or_default()),
                    };
                    break Ok(Outcome {
                        exit,
                        refused: Vec::new(),
                    });
                }
                Err(error) => break Err(HarnessError::Io("wait for the child", error)),
            }
        };
        let _ = sender.send(result);
    });
    Ok(started)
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
