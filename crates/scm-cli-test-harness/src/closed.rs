//! An address where no server is.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use crate::HarnessError;

/// How long the start of another child may take.
const LIMIT: Duration = Duration::from_secs(30);

/// An address on `127.0.0.1` that refuses every connection, for a test of a server that is not there.
///
/// The address of a [`Fixture`](crate::Fixture) that has ended will not do: the system can give its port to the
/// server of another test, which then gets the request. Here an open connection keeps the port until this is dropped.
pub struct ClosedPort {
    address: SocketAddr,
    /// The end that the server accepted has the port. The port of the other end would not do as an address: Linux
    /// may give that one to the program as its own.
    _connection: [TcpStream; 2],
}

impl ClosedPort {
    /// Returns once the port refuses connections.
    pub fn new() -> Result<Self, HarnessError> {
        let failed = || HarnessError::io("keep a port that nothing listens on");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed())?;
        let address = listener.local_addr().map_err(failed())?;
        let client = TcpStream::connect(address).map_err(failed())?;
        let (accepted, _) = listener.accept().map_err(failed())?;
        close(listener, address)?;
        Ok(Self {
            address,
            _connection: [client, accepted],
        })
    }

    /// The base URL of the server that is not there.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }
}

/// Dropping the listener is not enough: a child that another test starts at that moment has a copy of it for a
/// short time, and the system takes connections for as long as there is one.
fn close(listener: TcpListener, address: SocketAddr) -> Result<(), HarnessError> {
    drop(listener);
    let deadline = Instant::now() + LIMIT;
    loop {
        // Nobody accepts, so once the queue of the listener is full, a connection waits.
        match TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => return Ok(()),
            _ if Instant::now() > deadline => {
                return Err(HarnessError::Usage("something still listens on the port"));
            }
            _ => thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_refuses_a_connection() {
        let closed = ClosedPort::new().unwrap();
        let error = TcpStream::connect(closed.address).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
        assert_eq!(closed.url(), format!("http://{}", closed.address));
    }

    #[test]
    fn a_closed_listener_has_no_copy_left() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let copy = listener.try_clone().unwrap();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(copy);
        });
        close(listener, address).unwrap();
        assert!(TcpStream::connect(address).is_err());
    }
}
