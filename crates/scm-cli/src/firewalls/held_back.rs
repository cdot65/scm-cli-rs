//! What `scm` can only show and delete, because the vendor's documents and the SDK describe it in different ways.

use crate::shared::calls::only_listed;

/// A macro, because `concat!` takes no constant.
macro_rules! held_back {
    () => {
        "\
The vendor's documents and the SDK describe it in different ways, so `create`, `update`, `replace`, `export` and \
`import` are held back until the SDK has the forms that the service takes: a change could write fields that the service \
does not know. \
`list --folder <folder> --all --output json` has the data, with secrets hidden."
    };
}
pub(super) use held_back;

pub(super) const HELD_BACK: &str = concat!(held_back!(), " ", only_listed!());

pub(super) const DELETE: &str = "scm cannot make it again, and does not check what still names it.";

pub(super) const CAUSE: &str = "known causes are an item without an ID, such as one of the vendor's, and a field in the form of the \
                     vendor's documents where the SDK has another one, which scm cannot read here yet";

/// The calls of what the vendor and the SDK describe in different ways (decision C8 of the PRD): nothing that could
/// lose or misspell a field. `page:` is that of `reading_calls!`.
macro_rules! held_back_calls {
    ($resource:expr) => {
        $crate::firewalls::held_back::held_back_calls!($resource, page: $crate::shared::calls::page)
    };
    ($resource:expr, page: $page:path) => {
        $crate::shared::calls::reading_calls!(
            $resource,
            $crate::resource::ContainerKind::ALL,
            cause: $crate::firewalls::held_back::CAUSE,
            page: $page
        )
        .get_checked(async |client, id| {
            let read = client.get(&id, None).await;
            read.map_err(|error| {
                $crate::shared::calls::with_cause(error.into(), $crate::firewalls::held_back::CAUSE)
            })
        })
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_help($crate::firewalls::held_back::DELETE)
        .delete_warning(async |_, _| Ok(Some("which scm cannot make again".into())))
        .done_note($crate::shared::calls::NOT_LIVE)
        .help_note($crate::firewalls::held_back::HELD_BACK)
    };
}
pub(super) use held_back_calls;
