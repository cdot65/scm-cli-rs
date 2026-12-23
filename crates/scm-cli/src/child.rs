//! Starts another program (DESIGN section 7).
//!
//! It gets only the environment that it needs, everything it writes goes through [`redact`] to standard error
//! while it runs, and a signal to `scm` ends it and whatever it started. See [`runtime::start`] for that part.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::{self, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use rustix::fs::{Access, access};

use crate::error::Error;
use crate::redact::{self, HIDDEN};
use crate::{runtime, terminal};

/// What any program may need to work on this machine. Nothing else is passed on, because it could be a secret, or
/// change what the program does.
const PASSED_ON: [&str; 16] = [
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    // A relative path in one of these does not count.
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
];

/// Passed on too, each with a path.
const PATHS: [&str; 4] = ["HOME", "TMPDIR", "SSL_CERT_FILE", CERTIFICATE_FOLDERS];

/// The one with several paths, as in `PATH`.
const CERTIFICATE_FOLDERS: &str = "SSL_CERT_DIR";

/// How long output may keep coming after the program has ended, from a process that left its group.
const OUTPUT_TIME: Duration = Duration::from_secs(2);

/// More than this without a line ending is hidden, because nothing is shown before its line is complete.
const LONGEST_LINE: usize = 1024 * 1024;

/// The folders of `PATH`. A relative one, or an empty one, is the folder that `scm` happens to be in or below it,
/// where anybody may have put a program.
fn folders() -> Vec<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = env::split_paths(&path);
    folders.filter(|folder| folder.is_absolute()).collect()
}

/// The first program with this name in the folders of `PATH`.
pub(crate) fn find(name: &str) -> Option<PathBuf> {
    let is_program = |path: &PathBuf| path.is_file() && access(path, Access::EXEC_OK).is_ok();
    let paths = folders().into_iter().map(|folder| folder.join(name));
    paths.into_iter().find(is_program)
}

/// `program` with the environment that every program gets, and what the user has set in the variables `more` and in
/// `paths`. The latter have a path, which means the same in whatever folder the program starts.
pub(crate) fn command(program: &Path, more: &[&str], paths: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.env_clear();
    for name in PASSED_ON.iter().chain(more) {
        if let Some(value) = env::var_os(name) {
            if name.to_ascii_lowercase().ends_with("_proxy") {
                learn_proxy(&value.to_string_lossy());
            }
            command.env(name, value);
        }
    }
    for name in PATHS.iter().chain(paths) {
        if let Some(value) = env::var_os(name) {
            command.env(name, absolute(value, *name == CERTIFICATE_FOLDERS));
        }
    }
    // They were split at the separator, so they can be joined.
    if let Ok(path) = env::join_paths(folders()) {
        command.env("PATH", path);
    }
    command
}

/// `value`, which is a path or a list of them, for a program in another folder.
fn absolute(value: OsString, is_list: bool) -> OsString {
    if is_list {
        let paths = env::split_paths(&value).map(|path| absolute(path.into(), false));
        return env::join_paths(paths).unwrap_or(value);
    }
    // Only an empty one has no absolute form.
    path::absolute(&value).map_or(value, PathBuf::into_os_string)
}

/// Hides the password in the address of a proxy, or the user name if there is no other secret in it. Beside a
/// password it stays, because it is often that of the user on this machine, and then in many paths.
fn learn_proxy(address: &str) {
    let Some((user_info, _)) = address.rsplit_once('@') else {
        return;
    };
    let user_info = user_info
        .split_once("://")
        .map_or(user_info, |(_, rest)| rest);
    let (user_name, password) = user_info.split_once(':').unwrap_or((user_info, ""));
    redact::learn_encoded(if password.is_empty() {
        user_name
    } else {
        password
    });
}

/// Runs the program to its end, inside [`runtime::block_on`]. It has no standard input.
pub(crate) fn run(mut command: Command) -> Result<ExitStatus, Error> {
    let name = command.get_program().to_owned();
    let failed = |error| cannot_start(&name, &error);
    // One pipe for both, so that the lines stay in their order.
    let (reader, writer) = io::pipe().map_err(failed)?;
    command.stdin(Stdio::null());
    command.stdout(writer.try_clone().map_err(failed)?);
    command.stderr(writer);
    let group = runtime::start(&mut command, failed)?;
    // It holds the writing end, and the output would never end.
    drop(command);

    let (ended, end) = mpsc::channel::<()>();
    let show = move || {
        show(reader, io::stderr());
        drop(ended);
    };
    // If the thread cannot be started, the reading end is gone, and the program most likely fails when it writes.
    let shown = thread::Builder::new().spawn(show);
    let status = group.wait();
    if shown.is_ok() {
        let _ = end.recv_timeout(OUTPUT_TIME);
    }
    let what = name.to_string_lossy();
    status.map_err(|error| Error::Operational(format!("cannot wait for `{what}`: {error}")))
}

fn cannot_start(program: &OsStr, error: &io::Error) -> Error {
    let program = program.to_string_lossy();
    Error::Operational(format!("cannot start `{program}`: {error}"))
}

/// Copies what the program writes, until nothing has the other end open.
fn show(mut from: impl Read, to: impl Write) {
    let mut shown = Shown::new(to);
    let mut buffer = [0; 8192];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(length) => shown.take_in(&buffer[..length]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    shown.finish();
}

/// Writes whole lines without the known secrets in them.
struct Shown<Target> {
    target: Target,
    /// What is not shown yet: the start of a line, and the lines before it that may end with a part of a secret.
    waiting: Vec<u8>,
    /// The last characters of what was shown, if a secret starts with them. They are too few to wait for the
    /// next line, but the rest of the secret would not be found without them.
    before: String,
    /// The rest of a line that was too long is left out.
    skips: bool,
}

impl<Target: Write> Shown<Target> {
    fn new(target: Target) -> Self {
        Self {
            target,
            waiting: Vec::new(),
            before: String::new(),
            skips: false,
        }
    }

    fn take_in(&mut self, mut bytes: &[u8]) {
        if self.skips {
            let Some(end) = bytes.iter().position(|byte| *byte == b'\n') else {
                return;
            };
            bytes = &bytes[end + 1..];
            self.skips = false;
        }
        // Without a new line ending there is no new line to show.
        let end = bytes.iter().rposition(|byte| *byte == b'\n');
        let end = end.map(|end| self.waiting.len() + end + 1);
        self.waiting.extend_from_slice(bytes);
        if let Some(end) = end {
            let text = self.with_before(end);
            let unfinished = redact::unfinished(&text);
            if unfinished.as_ref().is_none_or(|part| part.is_short) {
                self.waiting.drain(..end);
                self.write(&text);
                self.before = unfinished.map_or_else(String::new, |part| text[part.start..].into());
            }
        }
        if self.waiting.len() > LONGEST_LINE {
            self.skips = !self.waiting.ends_with(b"\n");
            self.waiting.clear();
            self.before.clear();
            self.write_lines(HIDDEN);
        }
    }

    /// Shows what is left. A secret that was cut off at the end is hidden too.
    fn finish(mut self) {
        let mut text = self.with_before(self.waiting.len());
        if let Some(part) = redact::unfinished(&text).filter(|part| !part.is_short) {
            text.truncate(part.start);
            text.push_str(HIDDEN);
        }
        self.write(&text);
    }

    /// What waits, up to `end`, after what was shown before it.
    fn with_before(&self, end: usize) -> String {
        let waiting = String::from_utf8_lossy(&self.waiting[..end]);
        format!("{}{waiting}", self.before)
    }

    /// Shows `text`, which starts with what was shown before.
    fn write(&mut self, text: &str) {
        let shown = redact::text(text);
        // If it is not there any more, it was the start of a secret.
        let shown = shown.strip_prefix(&self.before).unwrap_or(&shown);
        self.before.clear();
        self.write_lines(shown);
    }

    /// A failed write is ignored, as for every other message.
    fn write_lines(&mut self, text: &str) {
        for line in text.lines() {
            let _ = writeln!(self.target, "{}", terminal::escape(line));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use super::*;

    const SECRET: &str = "unit-halyard-5150";

    /// What is shown of `text` if it comes in pieces of this many bytes.
    fn shown(text: &str, size: usize) -> String {
        redact::learn(SECRET).unwrap();
        let mut target = Vec::new();
        let mut shown = Shown::new(&mut target);
        for piece in text.as_bytes().chunks(size) {
            shown.take_in(piece);
        }
        shown.finish();
        String::from_utf8(target).unwrap()
    }

    #[test]
    fn a_secret_is_hidden_however_it_arrives() {
        for (text, expected) in [
            ("one\n\ntwo", "one\n\ntwo\n"),
            ("a unit-halyard-5150 b\nc\n", "a [redacted] b\nc\n"),
            ("unit-halyard-5150", "[redacted]\n"),
            // Wrapped over lines, after a few characters and after many.
            ("a u\nnit-halyard-5150 b\n", "a u\n[redacted] b\n"),
            ("a unit-h\nalya\nrd-5150 b\n", "a [redacted] b\n"),
            // Over more lines, of which the first ones have only a few.
            ("a u\nnit-hal\nyard-5150 b\n", "a u\n[redacted] b\n"),
            ("u\nn\nit-halyard-5150\n", "u\nn\n[redacted]\n"),
            (
                "u\nn\ni\nt-hal\nyard-\n5150\nb\n",
                "u\nn\ni\n[redacted]\nb\n",
            ),
            // Cut off.
            ("a u\nnit-halyard", "a u\n[redacted]\n"),
            ("a u\nnit-halyard\n", "a u\n[redacted]\n"),
            ("a unit-halyard", "a [redacted]\n"),
            ("a unit-halyard\n", "a [redacted]\n"),
            // Only looks like one.
            ("a u\nb\n", "a u\nb\n"),
            ("a unit-h\nb\n", "a unit-h\nb\n"),
            ("a u\nnit-h\nb\n", "a u\nnit-h\nb\n"),
            ("é\u{1b}[2J\n", "é\\u{1b}[2J\n"),
        ] {
            // In one piece, more of it may be hidden at once.
            for size in [1, 2, 3] {
                assert_eq!(shown(text, size), expected, "{text:?} by {size}");
            }
            assert!(!shown(text, 100).contains("alyard"));
        }
    }

    #[test]
    fn a_path_is_the_same_in_every_folder() {
        let here = env::current_dir().unwrap();
        let here = here.to_str().unwrap();
        for (value, is_list, expected) in [
            ("sail", false, format!("{here}/sail")),
            ("sail:/jib", false, format!("{here}/sail:/jib")),
            ("sail:/jib", true, format!("{here}/sail:/jib")),
            ("/jib:sail", true, format!("/jib:{here}/sail")),
            ("/jib", false, "/jib".into()),
            ("", false, String::new()),
            ("", true, String::new()),
        ] {
            assert_eq!(absolute(value.into(), is_list), *expected, "{value}");
        }
    }

    /// The harness sets the proxies itself, so no test of the built binary can have one with a password.
    #[test]
    fn the_password_of_a_proxy_is_hidden() {
        for (address, text, expected) in [
            (
                "http://bosun:hawser%2B77@quay.example:1",
                "bosun hawser%2B77 hawser+77",
                "bosun [redacted] [redacted]",
            ),
            ("bosun:capstan@88@quay.example", "capstan@88", "[redacted]"),
            ("http://fairlead99@quay.example", "fairlead99", "[redacted]"),
            ("http://bollard66:@quay.example", "bollard66", "[redacted]"),
            (
                "http://quay.example:1",
                "http://quay.example:1",
                "http://quay.example:1",
            ),
        ] {
            learn_proxy(address);
            assert_eq!(redact::text(text), expected, "{address}");
        }
    }

    #[test]
    fn a_line_that_does_not_end_is_not_kept() {
        let long = "x".repeat(LONGEST_LINE * 2);
        let text = format!("a\n{long}\nb\n");
        assert_eq!(shown(&text, 4096), "a\n[redacted]\nb\n");
    }

    /// The harness ends every process that is left, so this one starts the program itself.
    #[test]
    fn nothing_that_the_program_started_is_left() {
        let folder = env::temp_dir().join(format!("scm-cli-child-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let script = "mkfifo \"$0/pipe\"; echo \"$$\" > \"$0/ready\"; \
                      /bin/sh -c 'trap \"\" TERM; exec 3> \"$0/pipe\"; while :; do sleep 0.1; done' \"$0\" & \
                      while [ ! -e \"$0/open\" ]; do sleep 0.05; done; exit 5";
        let mut command = command(Path::new("/bin/sh"), &[], &[]);
        command.args(["-c", script]).arg(&folder);
        let (sender, ended) = mpsc::channel();
        let at = folder.clone();
        thread::spawn(move || {
            while !at.join("ready").exists() {
                thread::sleep(Duration::from_millis(10));
            }
            // Returns when the other side has opened it, and ends when nothing has it open.
            let mut pipe = File::open(at.join("pipe")).unwrap();
            File::create(at.join("open")).unwrap();
            let _ = pipe.read_to_end(&mut Vec::new());
            sender.send(()).unwrap();
        });
        let mut code = None;
        runtime::block_on(|_| async {
            code = run(command)?.code();
            Ok(())
        })
        .unwrap();
        let left = ended.recv_timeout(Duration::from_secs(10));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((code, left), (Some(5), Ok(())));
    }
}
