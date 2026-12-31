//! Runs the built `scm` binary against a fixture server on this machine, and fails the test if the
//! binary tries to reach anything else. For tests only.
//!
//! A [`Sandbox`] holds the child's home and configuration folders, and a [`Runner`] starts a binary
//! in it. A [`Fixture`] plays the Strata Cloud Manager API: it answers the requests a test expects,
//! and fails the test on any other request and on any that never came.
//!
//! The child gets its three streams and no other descriptor of the test process. It starts as `/bin/bash`,
//! which closes the others, and then turns into the program. `SIGINT` and `SIGTERM` end it even if the tests
//! themselves run where these are ignored.
//!
//! # The network guard
//!
//! Every run is guarded, and there is no way to turn the guard off. It has two layers, the proxy trap
//! and one that depends on the system:
//!
//! - **The kernel guard** (Linux on x86-64 and Arm64) traces the child, its threads and every
//!   process they start. It reads the destination of each `connect`, `sendto`, `sendmsg` and
//!   `sendmmsg` before the kernel acts on it. Anything but a loopback address ends the child before
//!   a packet is sent, and the run returns [`HarnessError::Network`]. Two kinds of local
//!   destination count as leaving the machine, because a resolver there passes the question on:
//!   port 53 and Unix sockets. So use `127.0.0.1` in tests, not `localhost`. A child that sets up
//!   `io_uring` is ended too, because its requests cannot be read this way. If the child cannot be
//!   traced, the run fails instead of going on without the guard.
//! - **The macOS sandbox** (macOS) starts the child through `sandbox-exec`, with a profile that lets it
//!   and every process it starts connect and send only to this machine. The first attempt at anything
//!   else fails and kills the process that made it. If that is the child itself, the run returns
//!   [`HarnessError::Network`], which cannot name the destination, because macOS does not tell. Port 53
//!   and Unix sockets count as leaving the machine here too. The child cannot ask system services for
//!   anything either, because some of them use the network for others. If the sandbox cannot be set
//!   up, the child does not start and the run fails.
//! - **The proxy trap** (every platform) points the proxy variables at a listener on this machine.
//!   A client that honours them, as the SDK's default transport does, hands its request to the trap,
//!   which records the host name and refuses it.
//!
//! What it does not cover:
//!
//! - On other systems there is only the proxy trap, so a client that ignores the proxy variables is not
//!   noticed.
//! - On macOS, an attempt by a process that the child started is stopped, but the run reports it only
//!   through what the child makes of it. A process that the child leaves behind is not ended with it.
//!   Both systems connect `0.0.0.0` to this machine, and only Linux refuses it.
//! - The guard watches the child, not the test process. An SDK client built inside a test is not
//!   guarded, so run it in a child.
//! - On Linux, a 32-bit child of a 64-bit test uses other system call numbers and is not read correctly.
//! - On Linux, a child that receives a real-time signal cannot be followed, so the run fails. The C library
//!   uses such signals itself, for example to cancel a thread or to change the user of a process
//!   with several threads.
//! - Another process on this machine that listens on a loopback port may pass on what it is sent.
//! - It is a check on our own code, not a cage for hostile code, which could change an address
//!   after it was read.
#![forbid(unsafe_code)]

#[cfg(not(unix))]
compile_error!("the test harness needs a Unix system");

// Only the tracer reads raw addresses.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod address;
mod child;
mod closed;
mod error;
mod expect;
mod fixture;
mod http;
mod pipe;
mod redact;
mod runner;
mod sandbox;
mod trap;

pub use child::Signal;
pub use closed::ClosedPort;
pub use error::HarnessError;
pub use expect::{Expect, Reply};
pub use fixture::{Fixture, Recorded, TestTenant};
pub use pipe::close_reader;
pub use runner::{Run, Runner, Running};
pub use sandbox::Sandbox;
