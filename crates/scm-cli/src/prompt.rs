//! Asks on the terminal: for a secret, without showing it, and for a yes before something is destroyed.
//!
//! The terminal does not repeat a secret while it is typed. It belongs to the user's
//! shell, so its settings go back on every way out: an answer, an error, and a signal, for which
//! [`crate::runtime`] calls [`restore`]. What was typed and not read goes with them, or the shell
//! would show it and run it as a command.
//!
//! A shell that gets the terminal back while the program is stopped puts its own settings on it. So
//! the suspend keys are off while the question is open, and [`resume`] asks again after a stop that
//! came from elsewhere.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustix::process::getpgrp;
use rustix::termios::{
    LocalModes, OptionalActions, QueueSelector, SpecialCodeIndex, Termios, tcflush, tcgetattr,
    tcgetpgrp, tcsetattr,
};

use crate::error::Error;
use crate::{redact, runtime, terminal};

/// macOS drops the Enter too when a line is too long for it, so the question would never end. There
/// the terminal hands over each character as it comes, and [`Typed`] does what the terminal does
/// elsewhere.
const EDITS_LINES: bool = cfg!(target_os = "macos");

/// A terminal keeps no more than this of one line and drops the rest without a word. Where the program
/// edits the line itself, this is only to give both systems the same limit.
const LONGEST_LINE: usize = if cfg!(target_os = "linux") || EDITS_LINES {
    4095
} else {
    1023
};

/// The keys that stop the program. The second one does so when the program reads it.
#[cfg(not(target_os = "macos"))]
const SUSPEND_KEYS: [SpecialCodeIndex; 1] = [SpecialCodeIndex::VSUSP];
#[cfg(target_os = "macos")]
const SUSPEND_KEYS: [SpecialCodeIndex; 2] = [SpecialCodeIndex::VSUSP, SpecialCodeIndex::VDSUSP];

/// The value of a special key that turns it off.
const NO_KEY: u8 = if cfg!(target_os = "linux") { 0 } else { 0xff };

static OPEN: Mutex<Option<Question>> = Mutex::new(None);

/// A question that waits for its answer.
pub(crate) struct Question {
    terminal: File,
    /// The terminal's own settings.
    settings: Termios,
    /// The settings that hide what is typed.
    silent: Termios,
    label: String,
    /// How many times the question was asked. An answer starts again each time.
    asked: usize,
}

/// Holds the lock on the open question, so none can be opened while it lives.
pub(crate) type Restored = MutexGuard<'static, Option<Question>>;

fn open_question() -> Restored {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives the terminal its settings back, if a question is open, and drops what was not read.
pub(crate) fn restore() -> Restored {
    let mut open = open_question();
    if let Some(question) = open.take() {
        // In the background the terminal has the shell's settings already, and changing them would
        // stop the program.
        if question.in_foreground() {
            // Nothing more can be done if this fails.
            let _ = tcsetattr(
                &question.terminal,
                OptionalActions::Flush,
                &question.settings,
            );
        }
    }
    open
}

/// Hides the typing again and repeats the question, if one is open. For a program that was stopped
/// and goes on. In the background there is nothing to do: reading the answer stops the program again.
pub(crate) fn resume() {
    if let Some(question) = open_question().as_mut()
        && question.in_foreground()
    {
        // If this fails the terminal is gone, and so is the answer.
        let _ = question.ask();
    }
}

impl Question {
    fn in_foreground(&self) -> bool {
        tcgetpgrp(&self.terminal).is_ok_and(|group| group == getpgrp())
    }

    fn ask(&mut self) -> io::Result<()> {
        self.asked += 1;
        // Also drops what was typed before the question, which the terminal has already shown.
        tcsetattr(&self.terminal, OptionalActions::Flush, &self.silent)?;
        write!(&self.terminal, "{}: ", self.label)
    }
}

/// Restores the terminal when the question ends, however it ends.
struct Hidden;

impl Hidden {
    fn start(terminal: &File, label: &str) -> io::Result<Self> {
        let settings = tcgetattr(terminal)?;
        let mut silent = settings.clone();
        silent
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ECHONL);
        for key in SUSPEND_KEYS {
            silent.special_codes[key] = NO_KEY;
        }
        if EDITS_LINES {
            silent.local_modes.remove(LocalModes::ICANON);
            silent.special_codes[SpecialCodeIndex::VMIN] = 1;
            silent.special_codes[SpecialCodeIndex::VTIME] = 0;
        }
        let mut open = open_question();
        let question = open.insert(Question {
            terminal: terminal.try_clone()?,
            settings,
            silent,
            label: label.to_owned(),
            asked: 0,
        });
        let hidden = Self;
        let asked = question.ask();
        // Dropping `hidden` takes this lock.
        drop(open);
        asked?;
        Ok(hidden)
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        drop(restore());
    }
}

pub(crate) fn hidden(label: &str) -> Result<String, Error> {
    // The question itself goes to the terminal, but a script that did not mean to be asked anything
    // must fail instead of waiting.
    if !io::stdin().is_terminal() {
        return Err(Error::Operational(
            "a secret is needed and there is no terminal to ask on; give it on standard input or in \
             a file"
                .into(),
        ));
    }
    runtime::watch_terminal()?;
    let label = terminal::escape(&redact::text(label));
    let answer = ask(&label).map_err(|error| {
        Error::Operational(format!(
            "cannot ask for the secret on the terminal: {error}"
        ))
    })?;
    let refused = |why| Err(Error::Operational(format!("the secret {why}")));
    if answer.more {
        return refused("has more than one line; give it on standard input or in a file");
    }
    if answer.line.len() >= LONGEST_LINE {
        return refused("is too long to type; give it on standard input or in a file");
    }
    let Ok(line) = String::from_utf8(answer.line) else {
        return refused("is not valid UTF-8");
    };
    // The user wanted to stop the program and may not know that the key became part of the secret.
    if answer.has_suspend_key {
        return refused("has the suspend key in it, which does not work here; try again");
    }
    Ok(line)
}

/// Asks the user to agree to something that cannot be undone. Every command that deletes or removes
/// something calls this first, with the value of [`crate::flags::force`], which skips the question.
///
/// `question` is a whole question that names what will be gone. Anything but `y` or `yes` is an
/// error, and so is a standard input that is not a terminal, whatever it holds.
pub fn confirm(question: &str, force: bool) -> Result<(), Error> {
    confirm_after(&[], question, force)
}

/// [`confirm`] for what needs more than one line: shows `lines` on the terminal before the question, also if
/// standard error goes elsewhere.
pub(crate) fn confirm_after(lines: &[String], question: &str, force: bool) -> Result<(), Error> {
    if force {
        return Ok(());
    }
    if !io::stdin().is_terminal() {
        return Err(Error::Operational(
            "this needs a confirmation and there is no terminal to ask on; use `--force` to do it \
             without one"
                .into(),
        ));
    }
    runtime::watch_terminal()?;
    let lines = lines.iter().map(String::as_str).chain([question]);
    let lines: Vec<String> = lines
        .map(|line| terminal::escape(&redact::text(line)))
        .collect();
    let question = lines.join("\n");
    let agreed = agrees(&question).map_err(|error| {
        Error::Operational(format!(
            "cannot ask for a confirmation on the terminal: {error}"
        ))
    })?;
    if agreed {
        Ok(())
    } else {
        Err(Error::Operational("not confirmed; nothing changed".into()))
    }
}

fn agrees(question: &str) -> io::Result<bool> {
    let terminal = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    // What was typed before the question is no answer to it.
    tcflush(&terminal, QueueSelector::IFlush)?;
    write!(&terminal, "{question} [y/N]: ")?;
    let mut line = Vec::new();
    BufReader::new(&terminal).read_until(b'\n', &mut line)?;
    // Nor is what follows the answer a command for the shell.
    tcflush(&terminal, QueueSelector::IFlush)?;
    if !line.ends_with(b"\n") {
        writeln!(&terminal)?;
    }
    let answer = line.trim_ascii();
    Ok(answer.eq_ignore_ascii_case(b"y") || answer.eq_ignore_ascii_case(b"yes"))
}

struct Answer {
    line: Vec<u8>,
    /// Something came after the first line, as when a whole key is pasted.
    more: bool,
    has_suspend_key: bool,
}

fn ask(label: &str) -> io::Result<Answer> {
    let mut terminal = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    let settings = tcgetattr(&terminal)?;
    let suspend = SUSPEND_KEYS.map(|key| settings.special_codes[key]);
    let hidden = Hidden::start(&terminal, label)?;
    let mut line = Vec::new();
    // Not as text: what follows must be read even if this line turns out not to be text.
    let read = if EDITS_LINES {
        read_edited(&terminal, &settings).map(|typed| {
            line = typed.line;
            typed.more
        })
    } else {
        BufReader::new(&terminal)
            .read_until(b'\n', &mut line)
            .map(|_| false)
    };
    let more = match read {
        Ok(more) => read_rest(&terminal)? || more,
        Err(_) => false,
    };
    drop(hidden);
    // The user's own Enter was not shown.
    writeln!(terminal)?;
    read?;
    if line.ends_with(b"\n") {
        line.pop();
    }
    Ok(Answer {
        more,
        has_suspend_key: suspend
            .iter()
            .any(|key| *key != NO_KEY && line.contains(key)),
        line,
    })
}

/// Reads a line from a terminal that does not edit it. `settings` has the keys that do.
fn read_edited(mut terminal: &File, settings: &Termios) -> io::Result<Typed> {
    let asked = || {
        open_question()
            .as_ref()
            .map_or(0, |question| question.asked)
    };
    let mut typed = Typed::default();
    let mut question = asked();
    let mut buffer = [0; 1024];
    loop {
        let length = match terminal.read(&mut buffer) {
            Ok(length) => length,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        // The question was repeated, so the user starts again.
        let now = asked();
        if now != question {
            question = now;
            typed = Typed::default();
        }
        if length == 0 || typed.take(&buffer[..length], settings) {
            return Ok(typed);
        }
    }
}

/// A line while it is typed.
#[derive(Default)]
struct Typed {
    line: Vec<u8>,
    /// Something came after the line.
    more: bool,
    /// The last key was the one for the end of the input, which needs a second one after some text.
    ending: bool,
}

impl Typed {
    /// Takes in what was typed, and says whether that ends the line.
    fn take(&mut self, input: &[u8], settings: &Termios) -> bool {
        let is = |byte: u8, key| byte != NO_KEY && byte == settings.special_codes[key];
        for (index, &byte) in input.iter().enumerate() {
            let ends = is(byte, SpecialCodeIndex::VEOF);
            if byte == b'\n' || ends && (self.ending || self.line.is_empty()) {
                self.more = index + 1 < input.len();
                return true;
            }
            self.ending = ends;
            if ends {
                continue;
            }
            if is(byte, SpecialCodeIndex::VERASE) {
                self.erase();
            } else if is(byte, SpecialCodeIndex::VKILL) {
                self.line.clear();
            } else if is(byte, SpecialCodeIndex::VWERASE) {
                while self.line.last().is_some_and(u8::is_ascii_whitespace) {
                    self.line.pop();
                }
                while self
                    .line
                    .last()
                    .is_some_and(|byte| !byte.is_ascii_whitespace())
                {
                    self.line.pop();
                }
            } else {
                self.line.push(byte);
            }
        }
        false
    }

    /// Removes one character, which may have several bytes.
    fn erase(&mut self) {
        while let Some(byte) = self.line.pop() {
            if byte & 0xc0 != 0x80 {
                break;
            }
        }
    }
}

/// Takes in what follows the first line, until nothing has come for a moment. Says if there was any.
fn read_rest(mut terminal: &File) -> io::Result<bool> {
    // Under the lock, and only while the question is open. A signal may have ended it, and then the
    // terminal must stay as it was given back.
    if let Some(Question { silent, .. }) = open_question().as_mut() {
        // A last line without a line ending can only be read this way.
        silent.local_modes.remove(LocalModes::ICANON);
        // A read returns nothing after a tenth of a second.
        silent.special_codes[SpecialCodeIndex::VMIN] = 0;
        silent.special_codes[SpecialCodeIndex::VTIME] = 1;
        tcsetattr(terminal, OptionalActions::Now, silent)?;
    }
    let mut any = false;
    let mut buffer = [0; 1024];
    loop {
        match terminal.read(&mut buffer) {
            Ok(0) => return Ok(any),
            Ok(_) => any = true,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::fd::OwnedFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    use std::thread;
    use std::time::Duration;

    use rustix::fs::OFlags;
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    use super::*;

    /// The user's side of a new terminal, and the program's.
    fn open_terminal() -> io::Result<(OwnedFd, File)> {
        let user = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        grantpt(&user)?;
        unlockpt(&user)?;
        let path = ptsname(&user, Vec::new())?;
        let terminal = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(OFlags::NOCTTY.bits().cast_signed())
            .open(OsStr::from_bytes(path.to_bytes()))?;
        Ok((user, terminal))
    }

    /// Runs on every system, although only macOS needs it.
    #[test]
    fn a_line_is_edited_as_a_terminal_does_it() {
        let (_user, terminal) = open_terminal().unwrap();
        let mut settings = tcgetattr(&terminal).unwrap();
        for (key, byte) in [
            (SpecialCodeIndex::VERASE, 0x7f),
            (SpecialCodeIndex::VKILL, 0x15),
            (SpecialCodeIndex::VWERASE, 0x17),
            (SpecialCodeIndex::VEOF, 0x04),
        ] {
            settings.special_codes[key] = byte;
        }
        for (input, line, more) in [
            ("typed\n", "typed", false),
            ("typed\nnext", "typed", true),
            ("\n", "", false),
            ("typo\x7fed\n", "typed", false),
            ("\x7fa\u{e9}\x7f\n", "a", false),
            ("wrong\x15typed\n", "typed", false),
            ("one two \x17typed\n", "one typed", false),
            ("\x04", "", false),
            ("a\x04b\n", "ab", false),
            ("typed\x04\x04", "typed", false),
        ] {
            // In one piece, and one byte at a time.
            let mut whole = Typed::default();
            assert!(whole.take(input.as_bytes(), &settings), "{input:?}");
            assert_eq!((&*whole.line, whole.more), (line.as_bytes(), more));
            let mut pieces = Typed::default();
            let ended = input
                .bytes()
                .position(|byte| pieces.take(&[byte], &settings));
            assert!(ended.is_some(), "{input:?}");
            assert_eq!(pieces.line, line.as_bytes());
        }
        assert!(!Typed::default().take(b"typed", &settings));
    }

    /// The signal watcher keeps what `restore` returns until the program ends.
    #[test]
    fn a_terminal_that_was_given_back_is_not_changed_again() {
        let (_user, terminal) = open_terminal().unwrap();
        let reader = terminal.try_clone().unwrap();

        let restored = restore();
        let reading = thread::spawn(move || read_rest(&reader));
        thread::sleep(Duration::from_millis(200));
        let settings = tcgetattr(&terminal).unwrap();
        assert!(settings.local_modes.contains(LocalModes::ICANON));
        assert!(!reading.is_finished());
        drop(restored);
    }
}
