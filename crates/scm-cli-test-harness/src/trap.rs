//! A proxy that refuses everything and remembers what it was asked for.

use std::sync::{Arc, Mutex, PoisonError};

use crate::HarnessError;
use crate::http::{Request, Response, Server};

pub(crate) struct Trap {
    server: Server,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Trap {
    pub(crate) fn start() -> Result<Self, HarnessError> {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let server = Server::start(Arc::new({
            let asked = Arc::clone(&asked);
            move |request, _| {
                let destination = request
                    .ok()
                    .and_then(|request| destination(&request))
                    .unwrap_or_else(|| "an unreadable proxy request".to_owned());
                asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(destination);
                Some(Response {
                    status: 403,
                    headers: Vec::new(),
                    body: Vec::new(),
                })
            }
        }))?;
        Ok(Self { server, asked })
    }

    /// The variables that send a well-behaved client to the trap for anything but loopback.
    pub(crate) fn environment(&self) -> Vec<(&'static str, String)> {
        let proxy = format!("http://{}", self.server.address());
        let direct = "127.0.0.1,localhost,::1".to_owned();
        let mut environment = Vec::new();
        for name in PROXY_VARIABLES {
            let value = if name.eq_ignore_ascii_case("no_proxy") {
                &direct
            } else {
                &proxy
            };
            environment.push((name, value.clone()));
        }
        environment
    }

    /// Stops the trap and returns the hosts it was asked for.
    pub(crate) fn finish(&mut self) -> Vec<String> {
        self.server.finish();
        std::mem::take(&mut self.asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(crate) const PROXY_VARIABLES: [&str; 8] = [
    "ALL_PROXY",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "all_proxy",
    "http_proxy",
    "https_proxy",
    "no_proxy",
];

/// The host and port a proxy request names. The rest of the URL may hold secrets.
fn destination(request: &Request) -> Option<String> {
    let authority = if request.method == "CONNECT" {
        request.target.as_str()
    } else {
        let (_, rest) = request.target.split_once("://")?;
        rest.split(['/', '?', '#']).next()?
    };
    let host = authority.rsplit('@').next()?;
    (!host.is_empty()).then(|| host.to_owned())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;

    fn ask(trap: &Trap, request: &str) -> std::io::Result<String> {
        let mut stream = TcpStream::connect(trap.server.address())?;
        stream.write_all(request.as_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    }

    #[test]
    fn it_refuses_requests_and_remembers_only_the_host() {
        let mut trap = Trap::start().unwrap();
        for request in [
            "CONNECT api.example.invalid:443 HTTP/1.1\r\n\r\n",
            "GET http://user:example-secret@plain.example.invalid/example-secret?x=1 HTTP/1.1\r\n\r\n",
            "example-secret",
        ] {
            assert!(ask(&trap, request).unwrap().starts_with("HTTP/1.1 403"));
        }
        assert_eq!(
            trap.finish(),
            [
                "api.example.invalid:443",
                "plain.example.invalid",
                "an unreadable proxy request"
            ]
        );
    }
}
