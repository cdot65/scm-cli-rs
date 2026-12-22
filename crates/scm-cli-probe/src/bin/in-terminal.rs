//! Test-only: runs a program on a terminal of its own and plays the user.
//!
//! Usage: `in-terminal [--terminate | --hang-up | --resume | --slowly |
//! --renaming <from> <to>] <program> [<argument>...]`. Once the terminal shows a text that ends in `: `, this types
//! its own standard input. Standard output gets everything the terminal showed. Standard error says
//! whether the terminal shows typed characters after the program ended, and how many typed bytes the
//! next program would read.
//!
//! With `--terminate`, the program gets SIGTERM after the typing, and with `--hang-up` SIGHUP. With
//! `--slowly`, the lines arrive one after the other, as in a large paste. With `--renaming`, this
//! renames a file while the question is open, before it types. With `--resume`, this
//! first types a part of an answer and then does what a shell does with a program that was stopped: it
//! puts its own settings on the terminal and sends SIGCONT. Then it types at the next `: `. The program is not really stopped, because the network
//! guard traces it and does not let a stop last.
#![forbid(unsafe_code)]

use std::error::Error;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, ioctl_tiocsctty, kill_process, setsid};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, OptionalActions, SpecialCodeIndex, tcgetattr, tcsetattr};
use tokio::signal::unix::{SignalKind, signal};

/// Written to the terminal after everything else. macOS keeps the terminal open for as long as this
/// program lives, so what the terminal showed has no other end there.
const END: u8 = 0;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut program = args.next().ok_or("no program")?;
    let end = match program.to_str() {
        Some("--terminate") => Some(Signal::TERM),
        Some("--hang-up") => Some(Signal::HUP),
        _ => None,
    };
    let mut resume = program == "--resume";
    let slowly = program == "--slowly";
    if end.is_some() || resume || slowly {
        program = args.next().ok_or("no program")?;
    }
    let mut renaming = None;
    if program == "--renaming" {
        let mut next = || args.next().ok_or("needs two files and a program");
        renaming = Some((next()?, next()?));
        program = next()?;
    }
    let mut typed = Vec::new();
    io::stdin().read_to_end(&mut typed)?;

    // Ctrl-C and Ctrl-\ reach every program on the terminal, and so does the end of the terminal.
    // This one carries on.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let _ignored = runtime.block_on(async {
        io::Result::Ok((
            signal(SignalKind::interrupt())?,
            signal(SignalKind::hangup())?,
            signal(SignalKind::quit())?,
        ))
    })?;

    let user = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    grantpt(&user)?;
    unlockpt(&user)?;
    let path = ptsname(&user, Vec::new())?;
    setsid()?;
    let terminal = OpenOptions::new()
        .read(true)
        .write(true)
        .open(OsStr::from_bytes(path.to_bytes()))?;
    ioctl_tiocsctty(&terminal)?;
    // ECHONL shows the end of a line even without ECHO, so a hidden question must turn off both.
    let mut settings = tcgetattr(&terminal)?;
    settings.local_modes.insert(LocalModes::ECHONL);
    tcsetattr(&terminal, OptionalActions::Now, &settings)?;

    let mut child = Command::new(program)
        .args(args)
        .stdin(terminal.try_clone()?)
        .stdout(terminal.try_clone()?)
        .stderr(terminal.try_clone()?)
        .spawn()?;
    let mut user = File::from(user);
    let pid = Pid::from_child(&child);
    let watching = thread::spawn(move || {
        let (mut shown, mut buffer) = (Vec::new(), [0; 1024]);
        let mut typed = Some(typed);
        while let Ok(length @ 1..) = user.read(&mut buffer) {
            shown.extend_from_slice(&buffer[..length]);
            if shown.last() == Some(&END) {
                shown.pop();
                break;
            }
            if !shown.ends_with(b": ") {
                continue;
            }
            if std::mem::take(&mut resume) {
                // The start of an answer, which must not become part of the next one.
                let _ = user.write_all(b"before");
                thread::sleep(Duration::from_millis(100));
                let _ = tcsetattr(&user, OptionalActions::Now, &settings);
                let _ = kill_process(pid, Signal::CONT);
            } else if let Some(typed) = typed.take() {
                if let Some((from, to)) = &renaming
                    && let Err(error) = fs::rename(from, to)
                {
                    eprintln!("cannot rename the file: {error}");
                }
                let lines = typed.split_inclusive(|byte| slowly && *byte == b'\n');
                for line in lines {
                    let _ = user.write_all(line);
                    if slowly {
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                if let Some(signal) = end {
                    // Until the typing has reached the program's side of the terminal.
                    thread::sleep(Duration::from_millis(300));
                    let _ = kill_process(pid, signal);
                }
            }
        }
        shown
    });
    let status = child.wait()?;
    let mut settings = tcgetattr(&terminal)?;
    let shows_typing = settings.local_modes.contains(LocalModes::ECHO);
    // Without lines, and giving up after a tenth of a second, so an unfinished line counts too.
    settings.local_modes.remove(LocalModes::ICANON);
    settings.special_codes[SpecialCodeIndex::VMIN] = 0;
    settings.special_codes[SpecialCodeIndex::VTIME] = 1;
    tcsetattr(&terminal, OptionalActions::Now, &settings)?;
    let left = (&terminal).read(&mut [0; 4096])?;
    (&terminal).write_all(&[END])?;
    let shown = watching.join().map_err(|_| "cannot read the terminal")?;
    io::stdout().write_all(&shown)?;
    eprintln!(
        "typing is {}, {left} bytes are left",
        if shows_typing { "shown" } else { "hidden" }
    );
    Ok(ExitCode::from(
        u8::try_from(status.code().unwrap_or(99)).unwrap_or(98),
    ))
}
