//! `scm airs gateway guardrail-checks`: the catalog of what a guardrail can check. Nothing changes it.

use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::Value;

use super::{Gateway, HOST};
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, More, Names, Resource};

pub(super) fn guardrail_checks() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "guardrail-checks",
            one: "guardrail check",
            about: "Checks that a guardrail can have",
        },
        Identity::id(IdForm::Any, "/id").named("/name"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::read_only("category")
            .at("/guardrailCategory")
            .in_list(),
        Field::read_only("targets").in_list(),
        Field::read_only("supported-hooks")
            .at("/supportedHooks")
            .in_list(),
        Field::read_only("type").only_in_json(),
        Field::read_only("deny"),
        Field::read_only("source"),
        Field::read_only("description"),
        Field::read_only("parameters"),
    ])
    .list_with_total(async |gateway, _| {
        let defaults = without_response_defaults()?;
        let guardrails = gateway.client.guardrails();
        let catalog = guardrails.get_catalog(Some(&defaults)).await?;
        let answer =
            serde_json::to_value(&catalog).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        let received = catalog.evals.len() as u64;
        // The vendor documents neither. One that comes anyway still counts.
        let more = match &answer["total"] {
            _ if answer["has_more"] == true => More::Yes,
            Value::Null => More::Total(received),
            total => match total.as_u64() {
                Some(total) if total >= received => More::Total(total),
                _ => More::Passed,
            },
        };
        Ok((catalog.evals, more))
    })
}
