use scm_sdk::strata::security::FileBlockingProfileClient;

use super::ONLY_LISTED;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn file_blocking() -> Resource<FileBlockingProfileClient> {
    let resource = Resource::new(
        Names {
            name: "file-blocking",
            one: "file blocking profile",
            about: "Profiles for which files may pass",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        FileBlockingProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        Field::only_in_file("rules"),
    ])
    .help_note(ONLY_LISTED)
    .update_note(
        "The rules come from a file, which has the whole list: use `replace` or `import`.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
