//! The network guard. Every destination here stays on this machine even if the guard were broken:
//! Linux connects 0.0.0.0 to this machine, and refuses 255.255.255.255 without sending anything.

use std::io::ErrorKind;
use std::net::{TcpListener, UdpSocket};

use scm_cli_test_harness::{HarnessError, Runner, Sandbox};

const PROBE: &str = env!("CARGO_BIN_EXE_harness-probe");

/// Runs the probe and returns the destinations the guard reported, or none if the run was clean.
fn destinations(args: &[&str]) -> Result<Vec<String>, HarnessError> {
    let sandbox = Sandbox::new()?;
    match Runner::new(&sandbox, PROBE).args(args).run() {
        Ok(_) => Ok(Vec::new()),
        Err(HarnessError::Network(destinations)) => Ok(destinations),
        Err(error) => Err(error),
    }
}

#[test]
fn loopback_destinations_are_allowed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    for probe in ["tcp", "tcp-in-thread", "udp-connect", "udp-send"] {
        assert_eq!(
            destinations(&[probe, &address]).unwrap(),
            [""; 0],
            "{probe}"
        );
    }
    assert_eq!(destinations(&["tcp", "[::1]:9"]).unwrap(), [""; 0]);
}

/// The end of a child kills its other threads, also one whose destination the guard is reading.
#[test]
fn a_child_may_end_while_its_threads_send_to_this_machine() {
    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = receiver.local_addr().unwrap().to_string();
    for _ in 0..500 {
        assert_eq!(
            destinations(&["exit-with-sending-threads", &address]).unwrap(),
            [""; 0]
        );
    }
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod kernel {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::OwnedFd;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    #[test]
    fn other_destinations_are_reported() {
        let address = "255.255.255.255:443";
        for probe in ["tcp", "tcp-in-thread", "udp-connect", "udp-send"] {
            assert_eq!(
                destinations(&[probe, address]).unwrap(),
                [address],
                "{probe}"
            );
        }
    }

    /// A test that never calls `finish` still fails. The pipe closes when the guard has ended the
    /// child, so the attempt has been made by the time the child is dropped.
    #[test]
    fn dropping_a_child_reports_its_attempts() {
        let sandbox = Sandbox::new().unwrap();
        let (mut output, child_output) = std::io::pipe().unwrap();
        let running = Runner::new(&sandbox, PROBE)
            .args(["tcp", "255.255.255.255:443"])
            .stdout_to(File::from(OwnedFd::from(child_output)))
            .start()
            .unwrap();
        assert_eq!(output.read(&mut [0]).unwrap(), 0);

        let panic = catch_unwind(AssertUnwindSafe(|| drop(running))).unwrap_err();
        let message = *panic.downcast::<String>().unwrap();
        assert!(message.contains("255.255.255.255:443"), "{message}");
    }

    #[test]
    fn a_child_of_the_child_is_watched_too() {
        let found = destinations(&["spawn", "tcp", "255.255.255.255:443"]).unwrap();
        assert_eq!(found, ["255.255.255.255:443"]);
    }

    /// The attempt is stopped, not only noticed.
    #[test]
    fn the_attempt_never_leaves_the_process() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("0.0.0.0:{}", listener.local_addr().unwrap().port());

        assert_eq!(destinations(&["tcp", &address]).unwrap(), [address]);
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    }

    /// A child may end before its threads make an attempt, so not every run has one to report.
    #[test]
    fn no_attempt_leaves_a_child_that_ends_while_its_threads_send() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_nonblocking(true).unwrap();
        let address = format!("0.0.0.0:{}", receiver.local_addr().unwrap().port());

        let mut reported = 0;
        for _ in 0..200 {
            let found = destinations(&["exit-with-sending-threads", &address]).unwrap();
            assert!(found.iter().all(|found| *found == address), "{found:?}");
            reported += found.len();
        }
        assert!(reported > 0);
        let error = receiver.recv(&mut [0; 5]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::WouldBlock);
    }

    /// A resolver on this machine passes the question on, so asking it is leaving the machine.
    #[test]
    fn name_lookups_are_reported() {
        assert_eq!(
            destinations(&["udp-send", "127.0.0.53:53"]).unwrap().len(),
            1
        );
        assert!(
            !destinations(&["resolve", "scm-cli.invalid"])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn unix_sockets_are_reported() {
        let found = destinations(&["unix", "/nonexistent/resolver"]).unwrap();
        assert_eq!(found, ["Unix socket /nonexistent/resolver"]);
    }
}
