//! `scm airs runtime exception-patterns`. The SDK knows no call but the one that creates one.

use scm_sdk::airs::management::ExceptionPatternsClient;

use super::{WORKSPACE, connect};
use crate::resource::{Field, IdForm, Identity, Names, Need, Resource, keep_texts};
use crate::tenant::Service;

const ONE: &str = "exception pattern";

pub(super) fn exception_patterns() -> Resource<ExceptionPatternsClient> {
    Resource::new(
        Names {
            name: "exception-patterns",
            one: ONE,
            about: "Exception patterns",
        },
        Identity::id(IdForm::Any, "/pattern_id").named("/label"),
        Service::Apps,
        |client| Ok(connect(client)?.exception_patterns()),
    )
    .workspace(Need::Optional, WORKSPACE, |client, id| client.with_workspace(&id))
    .fields([
        Field::text("label", "The name of the pattern").required(),
        Field::text("pattern", "The text to make an exception for").required(),
        // Nobody says which others there are.
        Field::text("match-type", "How to compare it, such as `exact`").required(),
        Field::text("description", "What it is for"),
        Field::text("performed-by", "Who creates it, such as an email address"),
        Field::read_only("created-by"),
        Field::read_only("created-ts").heading("Created at"),
    ])
    .create_note(
        "scm can neither list nor delete an exception pattern afterwards, because no call for that is \
         known.",
    )
    // The SDK refuses a blank one too, but only with the request.
    .prepare(|body, _| keep_texts(body, None, ONE, &["performed_by"], &["performed_by"]))
    .create(async |client, body| client.create(&body, None).await)
}
