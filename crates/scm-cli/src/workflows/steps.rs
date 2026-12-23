//! The report of a workflow: one row for each step, also for those that were not done.

use scm_sdk::{Error as SdkError, ErrorKind, RemoteOutcome};
use serde_json::{Value, json};

use crate::airs::is_refused;
use crate::error::{Error, Undone};
use crate::output::{Column, Output};

const COLUMNS: &[Column] = &[
    Column::new("Step", "/step"),
    Column::new("Result", "/result"),
    Column::new("Detail", "/detail"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    AlreadyThere,
    Failed,
    /// The answer was lost, so the service may have done it.
    NotKnown,
    NotTried,
    /// Only in a dry run.
    WouldDo,
}

impl Outcome {
    /// What the error of a request says about the change that it asked for.
    pub(super) fn of(error: &SdkError) -> Self {
        let is_unsent = error.remote_outcome() == RemoteOutcome::NotSent;
        if is_unsent && error.kind() == ErrorKind::Cancelled {
            Self::NotTried
        } else if is_refused(error) {
            Self::Failed
        } else {
            Self::NotKnown
        }
    }

    pub(super) fn is_there(self) -> bool {
        matches!(self, Self::Done | Self::AlreadyThere)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::AlreadyThere => "there already",
            Self::Failed => "failed",
            Self::NotKnown => "not known",
            Self::NotTried => "not tried",
            Self::WouldDo => "would do",
        }
    }
}

pub(super) struct Step {
    pub(super) what: String,
    pub(super) outcome: Outcome,
    pub(super) detail: Option<String>,
}

impl Step {
    pub(super) fn new(what: impl Into<String>, outcome: Outcome) -> Self {
        Self {
            what: what.into(),
            outcome,
            detail: None,
        }
    }

    pub(super) fn with(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Puts in what became of a request that failed.
    pub(super) fn fail(&mut self, error: SdkError) {
        self.outcome = Outcome::of(&error);
        // There is nothing to say about what was never sent.
        if self.outcome != Outcome::NotTried {
            self.detail = Some(Error::from(error).to_string());
        }
    }

    /// The same for a step that is more than one request. `is_stopped` says that the user ended the run.
    pub(super) fn undone(&mut self, undone: &Undone, is_stopped: bool) {
        self.outcome = match undone.may_have_acted {
            true => Outcome::NotKnown,
            false if is_stopped => Outcome::NotTried,
            false => Outcome::Failed,
        };
        if self.outcome != Outcome::NotTried {
            self.detail = Some(undone.error.to_string());
        }
    }
}

pub(super) fn show(output: &Output, steps: &[Step]) -> Result<(), Error> {
    let row = |step: &Step| json!({"step": step.what, "result": step.outcome.name(), "detail": step.detail});
    let rows: Vec<Value> = steps.iter().map(row).collect();
    output.list(COLUMNS, &rows)
}

/// How many steps are not done, and of how many that is not known, or nothing if all are done.
pub(super) fn unfinished(steps: &[Step]) -> Option<String> {
    let all = steps.len();
    let is_unknown = |step: &&Step| step.outcome == Outcome::NotKnown;
    let unknown = steps.iter().filter(is_unknown).count();
    let there = steps.iter().filter(|step| step.outcome.is_there()).count();
    let open = all - there - unknown;
    let verb = |count: usize| if count == 1 { "is" } else { "are" };
    match (open, unknown) {
        (0, 0) => None,
        (_, 0) => Some(format!("{open} of {all} steps {} not done", verb(open))),
        (0, _) => Some(format!(
            "it is not known whether {unknown} of {all} steps {} done",
            verb(unknown)
        )),
        _ => Some(format!(
            "{open} of {all} steps {} not done, and it is not known whether {unknown} more {}",
            verb(open),
            verb(unknown)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_not_called_not_done() {
        use Outcome::{AlreadyThere, Done, Failed, NotKnown, NotTried};
        for (outcomes, text) in [
            (&[Done, AlreadyThere][..], None),
            (&[Done, Failed], Some("1 of 2 steps is not done")),
            (&[Failed, NotTried], Some("2 of 2 steps are not done")),
            (
                &[Done, NotKnown],
                Some("it is not known whether 1 of 2 steps is done"),
            ),
            (
                &[NotKnown, NotKnown, Failed],
                Some("1 of 3 steps is not done, and it is not known whether 2 more are"),
            ),
        ] {
            let steps = outcomes.iter().map(|outcome| Step::new("x", *outcome));
            let steps: Vec<Step> = steps.collect();
            assert_eq!(unfinished(&steps).as_deref(), text);
        }
    }
}
