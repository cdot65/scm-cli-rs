//! Waiting for a job that a service does in the background: asks again and again, with pauses that grow, until
//! the job is done, a time limit is reached or a signal comes.
//!
//! The job goes on in the service whatever happens here. So a caller adds to an error how to go on with it.

use std::time::Duration;

use scm_sdk::{Error as SdkError, ErrorKind, Session};
use tokio::time::{Instant, sleep};

use crate::error::Error;

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

/// What one look at the job found.
pub(crate) enum Look<T> {
    Done(T),
    /// Says what is still missing, for the error at the time limit.
    NotYet(String),
}

/// Looks at once, and then after each pause. The last look is at the limit, or the only one if the limit is 0.
/// The limit does not cut off a look, so one that finds the job done counts however long it took.
/// An error of `look` ends the waiting, so what may pass is a [`Look::NotYet`].
pub(crate) async fn until_done<T>(
    session: &Session,
    limit: Duration,
    mut look: impl AsyncFnMut() -> Result<Look<T>, Error>,
) -> Result<T, Error> {
    let end = Instant::now() + limit;
    let mut pause = FIRST_PAUSE;
    loop {
        let missing = match look().await? {
            Look::Done(result) => return Ok(result),
            Look::NotYet(missing) => missing,
        };
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Operational(format!(
                "it is not finished after {} seconds: {missing}",
                limit.as_secs()
            )));
        }
        tokio::select! {
            biased;
            () = session.cancelled() => {
                return Err(Error::Operational(format!("the waiting was stopped: {missing}")));
            }
            () = sleep(pause.min(left)) => {}
        }
        pause = longer(pause);
    }
}

/// Whether asking again later may help. An answer that the SDK cannot read counts too: nobody knows what a
/// service sends for a job that is not finished.
pub(crate) fn may_pass(error: &SdkError) -> bool {
    match error.status() {
        Some(408 | 429 | 500..=599) => true,
        Some(300..=499) => false,
        _ => matches!(
            error.kind(),
            ErrorKind::Decode | ErrorKind::Protocol | ErrorKind::Transport | ErrorKind::Deadline
        ),
    }
}

fn longer(pause: Duration) -> Duration {
    (pause * 2).min(LONGEST_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pauses_grow_up_to_the_longest() {
        let pauses = std::iter::successors(Some(FIRST_PAUSE), |pause| Some(longer(*pause)));
        let seconds: Vec<_> = pauses.take(8).map(|pause| pause.as_secs()).collect();
        assert_eq!(seconds, [1, 2, 4, 8, 16, 30, 30, 30]);
    }
}
