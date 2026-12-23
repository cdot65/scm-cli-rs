//! The child process for the harness's own tests. It does on request what `scm` cannot do yet, or
//! must never do, so the tests can show that the runner and the network guard notice.
#![forbid(unsafe_code)]

use std::error::Error;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::unix::net::UnixStream;
use std::process::{Command, ExitCode};
use std::time::Duration;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [name, "name"] => println!("{name}"),
        [_, "environment"] => {
            for (name, value) in std::env::vars() {
                println!("{name}={value}");
            }
        }
        [_, "directory"] => println!("{}", std::env::current_dir()?.display()),
        [_, "home"] => {
            println!("{}", std::env::home_dir().unwrap_or_default().display());
        }
        // The numbers of its open descriptors.
        [_, "descriptors"] => {
            let mut open = Vec::new();
            for entry in std::fs::read_dir("/dev/fd")? {
                open.push(entry?.path());
            }
            // Reading the folder opens one more, which is closed again by now.
            open.retain(|path| path.metadata().is_ok());
            open.sort();
            for path in open {
                println!("{}", path.display());
            }
        }
        [_, "echo"] => {
            let mut input = Vec::new();
            io::stdin().read_to_end(&mut input)?;
            io::stdout().write_all(&input)?;
            io::stderr().write_all(b"done")?;
        }
        [_, "exit", code] => return Ok(ExitCode::from(code.parse::<u8>()?)),
        [_, "sleep"] => std::thread::sleep(Duration::from_secs(600)),
        // Ends while its other threads are busy with system calls.
        [_, "exit-with-busy-threads"] => {
            for _ in 0..2 {
                std::thread::spawn(|| {
                    loop {
                        std::thread::yield_now();
                    }
                });
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        // Never ends. The first thread is busy with system calls, and another one is there.
        [_, "stay-busy"] => {
            std::thread::spawn(|| std::thread::sleep(Duration::from_secs(600)));
            println!("busy");
            loop {
                std::thread::yield_now();
            }
        }
        // Ends while its other threads send, which are calls whose destination the guard has to read from memory.
        [_, "exit-with-sending-threads", address] => {
            let address = address.parse::<SocketAddr>()?;
            for _ in 0..4 {
                let socket = UdpSocket::bind("0.0.0.0:0")?;
                std::thread::spawn(move || {
                    loop {
                        let _ = socket.send_to(b"probe", address);
                    }
                });
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        // The errors are dropped: only the guard may notice, whatever the process makes of it.
        [_, "tcp", address] => {
            let _ = TcpStream::connect(address.parse::<SocketAddr>()?);
        }
        [_, "tcp-in-thread", address] => {
            let address = address.parse::<SocketAddr>()?;
            let _ = std::thread::spawn(move || TcpStream::connect(address)).join();
        }
        [_, "udp-connect", address] => {
            let _ = UdpSocket::bind("0.0.0.0:0")?.connect(address);
        }
        [_, "udp-send", address] => {
            let _ = UdpSocket::bind("0.0.0.0:0")?.send_to(b"probe", address);
        }
        [_, "unix", path] => {
            let _ = UnixStream::connect(path);
        }
        [_, "resolve", name] => {
            let _ = (*name, 443).to_socket_addrs();
        }
        [_, "spawn", rest @ ..] => {
            let status = Command::new(std::env::current_exe()?).args(rest).status()?;
            println!("{status}");
        }
        [_, "spawn-and-leave", rest @ ..] => {
            let _ = Command::new(std::env::current_exe()?).args(rest).spawn()?;
        }
        _ => return Err("unknown probe".into()),
    }
    Ok(ExitCode::SUCCESS)
}
