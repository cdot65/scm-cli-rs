//! A small HTTP/1.1 server on a random loopback port. It answers one request per connection.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::HarnessError;

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 32 * 1024 * 1024;
const MAX_HEADERS: usize = 128;
/// How long a client may take to send a whole request.
const REQUEST_TIME: Duration = Duration::from_secs(10);
/// How often a waiting read looks whether the server is stopping.
const POLL: Duration = Duration::from_millis(50);

pub(crate) struct Request {
    pub(crate) method: String,
    /// The target as sent: a path with its query, or a whole URL or authority if sent to a proxy.
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, Vec<u8>)>,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

/// Answers a request, or drops the connection. A request that cannot be read arrives as an error
/// that says why, without any of its contents.
pub(crate) type Handler =
    dyn Fn(Result<Request, &'static str>, &Stop) -> Option<Response> + Send + Sync;

/// Tells waiting handlers that the server is stopping.
#[derive(Default)]
pub(crate) struct Stop {
    stopping: Mutex<bool>,
    changed: Condvar,
}

impl Stop {
    fn set(&self) {
        *self.stopping.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_all();
    }

    /// Waits until the server stops, or until `limit` has passed. Returns whether it is stopping.
    pub(crate) fn wait(&self, limit: Option<Duration>) -> bool {
        let stopping = self.stopping.lock().unwrap_or_else(PoisonError::into_inner);
        match limit {
            Some(limit) => {
                *self
                    .changed
                    .wait_timeout_while(stopping, limit, |stopping| !*stopping)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => *self
                .changed
                .wait_while(stopping, |stopping| !*stopping)
                .unwrap_or_else(PoisonError::into_inner),
        }
    }
}

pub(crate) struct Server {
    address: SocketAddr,
    stop: Arc<Stop>,
    accepting: Option<JoinHandle<()>>,
}

impl Server {
    pub(crate) fn start(handler: Arc<Handler>) -> Result<Self, HarnessError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(HarnessError::io("start a local server"))?;
        let address = listener
            .local_addr()
            .map_err(HarnessError::io("start a local server"))?;
        let stop = Arc::new(Stop::default());
        let accepting = thread::spawn({
            let stop = Arc::clone(&stop);
            move || accept(&listener, &handler, &stop)
        });
        Ok(Self {
            address,
            stop,
            accepting: Some(accepting),
        })
    }

    pub(crate) fn address(&self) -> SocketAddr {
        self.address
    }

    /// Stops the server once it has handled every request that has already been sent to it.
    /// Delayed and stalled replies are dropped.
    pub(crate) fn finish(&mut self) {
        let Some(accepting) = self.accepting.take() else {
            return;
        };
        self.stop.set();
        // Wakes the accepting thread. If this fails, waiting for that thread could take forever.
        if TcpStream::connect(self.address).is_ok() {
            let _ = accepting.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.finish();
    }
}

fn accept(listener: &TcpListener, handler: &Arc<Handler>, stop: &Arc<Stop>) {
    let mut connections: Vec<JoinHandle<()>> = Vec::new();
    loop {
        // After the stop, take the connections that are already waiting, then end.
        let stopping = stop.wait(Some(Duration::ZERO));
        if stopping && listener.set_nonblocking(true).is_err() {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                connections.retain(|connection| !connection.is_finished());
                let (handler, stop) = (Arc::clone(handler), Arc::clone(stop));
                connections.push(thread::spawn(move || {
                    let _ = serve(stream, &*handler, &stop);
                }));
            }
            Err(_) if stopping => break,
            Err(_) => thread::sleep(Duration::from_millis(5)),
        }
    }
    for connection in connections {
        let _ = connection.join();
    }
}

fn serve(mut stream: TcpStream, handler: &Handler, stop: &Stop) -> io::Result<()> {
    // On some systems an accepted connection inherits this from the listener.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(POLL))?;
    let request = match read_request(&mut stream, stop) {
        Ok(None) => return Ok(()),
        Ok(Some(request)) => Ok(request),
        Err(reason) => Err(reason),
    };
    let Some(response) = handler(request, stop) else {
        return Ok(());
    };
    let mut bytes = format!("HTTP/1.1 {} Fixture\r\n", response.status).into_bytes();
    for (name, value) in &response.headers {
        bytes.extend(format!("{name}: {value}\r\n").into_bytes());
    }
    // These statuses never have a body, and a length would be wrong.
    if !matches!(response.status, 204 | 304) {
        bytes.extend(format!("content-length: {}\r\n", response.body.len()).into_bytes());
    }
    bytes.extend(b"connection: close\r\n\r\n");
    bytes.extend(response.body);
    stream.write_all(&bytes)
}

/// Reads one request. `None` means the client sent nothing at all.
fn read_request(stream: &mut TcpStream, stop: &Stop) -> Result<Option<Request>, &'static str> {
    let deadline = Instant::now() + REQUEST_TIME;
    let mut received = Vec::new();
    let mut chunk = [0; 16 * 1024];
    let mut wanted = None;
    loop {
        if wanted.is_none() {
            wanted = parse_head(&received)?;
        }
        if let Some((request, start, length)) = &mut wanted
            && received.len() - *start >= *length
        {
            if received.len() - *start > *length {
                return Err("more bytes than its length says");
            }
            let mut request = std::mem::replace(request, Request::empty());
            request.body = received.split_off(*start);
            return Ok(Some(request));
        }
        if wanted.is_none() && received.len() > MAX_HEAD {
            return Err("a head that is too large");
        }
        match stream.read(&mut chunk) {
            Ok(0) if received.is_empty() => return Ok(None),
            Ok(0) => return Err("a connection closed too early"),
            Ok(count) => received.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if received.is_empty() && stop.wait(Some(Duration::ZERO)) {
                    return Ok(None);
                }
                if Instant::now() > deadline {
                    return Err("a request that never ended");
                }
            }
            Err(_) if received.is_empty() => return Ok(None),
            Err(_) => return Err("a connection that broke"),
        }
    }
}

impl Request {
    fn empty() -> Self {
        Self {
            method: String::new(),
            target: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// The values of every header called `name`, in the order they were sent.
    pub(crate) fn header(&self, name: &str) -> Vec<&[u8]> {
        self.headers
            .iter()
            .filter(|(sent, _)| sent.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_slice())
            .collect()
    }
}

/// Parses the head once it is complete. Returns the request without its body, where the body starts
/// and how long it is.
fn parse_head(received: &[u8]) -> Result<Option<(Request, usize, usize)>, &'static str> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut head = httparse::Request::new(&mut headers);
    let start = match head.parse(received) {
        Ok(httparse::Status::Complete(start)) => start,
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(_) => return Err("something that is not HTTP/1.1"),
    };
    let request = Request {
        method: head.method.unwrap_or_default().to_owned(),
        target: head.path.unwrap_or_default().to_owned(),
        headers: head
            .headers
            .iter()
            .map(|header| (header.name.to_ascii_lowercase(), header.value.to_vec()))
            .collect(),
        body: Vec::new(),
    };
    if !request.header("transfer-encoding").is_empty() {
        return Err("a chunked body, which the server does not read");
    }
    let length = match request.header("content-length").as_slice() {
        [] => 0,
        [value] => std::str::from_utf8(value)
            .ok()
            .and_then(|value| value.parse().ok())
            .ok_or("an unreadable length")?,
        _ => return Err("more than one length"),
    };
    if length > MAX_BODY {
        return Err("a body that is too large");
    }
    Ok(Some((request, start, length)))
}
