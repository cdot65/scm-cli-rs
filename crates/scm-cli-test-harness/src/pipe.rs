//! Pipes that a test closes.

use std::io::{ErrorKind, PipeReader, PipeWriter, Write};
use std::thread;
use std::time::{Duration, Instant};

use crate::HarnessError;

/// How long the start of another child may take.
const LIMIT: Duration = Duration::from_secs(30);

/// Closes the reading end of a pipe, and returns once a write to the pipe fails.
///
/// Dropping it is not enough for a test in which one certain write has to fail: a child that another test starts
/// at that moment has a copy of it for a short time. This writes single bytes, which nobody reads, until there is
/// no copy left.
pub fn close_reader(reader: PipeReader, mut writer: &PipeWriter) -> Result<(), HarnessError> {
    drop(reader);
    let deadline = Instant::now() + LIMIT;
    loop {
        match writer.write(b".") {
            Err(error) if error.kind() == ErrorKind::BrokenPipe => return Ok(()),
            Err(error) if error.kind() != ErrorKind::Interrupted => {
                return Err(HarnessError::Io("close the pipe", error));
            }
            _ if Instant::now() > deadline => {
                return Err(HarnessError::Usage(
                    "something still holds the reading end of the pipe",
                ));
            }
            _ => thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_reader_has_no_copy_left() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let copy = reader.try_clone().unwrap();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(copy);
        });
        close_reader(reader, &writer).unwrap();
        assert!(writer.write(b".").is_err());
    }
}
