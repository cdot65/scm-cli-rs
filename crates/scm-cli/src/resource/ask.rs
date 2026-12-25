//! A change that asks first (see [`Resource::asks_before_change`](super::Resource::asks_before_change) and
//! [`Resource::asks_if`](super::Resource::asks_if)).

use serde_json::Value;

use super::api::Link;
use super::run::{CHANGED, Call, Change};
use crate::error::Error;
use crate::prompt::confirm;

/// What the description says about a change that can do harm.
pub(super) struct Ask {
    /// The end of `the door, which`.
    pub(super) danger: &'static str,
    /// What to do if nobody knows what became of the change.
    pub(super) advice: &'static str,
    /// Whether a change from the first to the second can do it. Without this, every change can.
    pub(super) only_if: Option<fn(&Value, &Value) -> bool>,
}

/// What the user was asked, and what it was about.
pub(super) struct Asked {
    question: String,
    current: Value,
    body: Value,
}

impl Call<'_> {
    /// Runs `work`, which makes a change and calls [`agree`](Self::agree) right before. If that has a question, this
    /// asks it and runs `work` again.
    ///
    /// No request can be in flight at the question, so a signal ends the program at once. That is why the change
    /// signs in again.
    pub(super) fn changing<T>(
        &self,
        work: impl AsyncFn(&Link) -> Result<T, Error>,
    ) -> Result<T, Error> {
        match (self.online(&work), self.asked.get()) {
            (Err(Error::Operational(_)), Some(asked)) => {
                confirm(&asked.question, false)?;
                self.online(&work)
            }
            (result, _) => result,
        }
    }

    /// Fails unless the user agreed to exactly this change of `current`, or need not be asked. `note` says what
    /// changes.
    pub(super) fn agree(
        &self,
        current: &Value,
        change: &Change,
        note: Option<&str>,
    ) -> Result<(), Error> {
        let Some(ask) = &self.spec.asks else {
            return Ok(());
        };
        let only_looks = self.only_looks.get();
        if self.dry_run() && !only_looks || self.matches.get_flag("force") {
            return Ok(());
        }
        let now = self.new_body(current);
        let Some(asked) = self.asked.get() else {
            if ask.only_if.is_some_and(|can| !can(current, &change.result)) {
                return Ok(());
            }
            let (label, danger) = (self.label(current), ask.danger);
            let what = note.map(|note| format!(": {note}")).unwrap_or_default();
            let _ = self.asked.set(Asked {
                question: format!("Change {label}, which {danger}{what}?"),
                current: now,
                body: change.body.clone(),
            });
            if only_looks {
                return Ok(());
            }
            return Err(Error::Operational("this change was not confirmed".into()));
        };
        if asked.current == now && asked.body == change.body {
            return Ok(());
        }
        Err(Error::Operational(format!("nothing changed: {CHANGED}")))
    }

    /// What was found that needs a yes.
    pub(super) fn question(&self) -> Option<&str> {
        self.asked.get().map(|asked| asked.question.as_str())
    }

    /// Whether the question said already what changes.
    pub(super) fn has_asked(&self) -> bool {
        self.asked.get().is_some()
    }

    /// `error` with what to do now, if it is about a change that can do harm.
    pub(super) fn with_way_out(&self, error: String) -> String {
        match &self.spec.asks {
            Some(ask) => format!("{error}; {}", ask.advice),
            None => error,
        }
    }
}
