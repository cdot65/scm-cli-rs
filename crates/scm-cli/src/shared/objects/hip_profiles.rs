use scm_sdk::strata::objects::HipProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::tenant::Service;

const MATCH: &str = "\
The match is one text with the names of HIP objects in double quotes, and `and`, `or` and `not`. Put single quotes \
around it, so that the shell keeps the double ones: `--match '\"is-encrypted\" and not \"is-jailbroken\"'`. In a YAML \
file it looks the same after `match: `. scm does not check the text, or whether the HIP objects are there: create them \
first.";

pub(super) fn hip_profiles() -> Resource<HipProfileClient> {
    let resource = Resource::new(
        Names {
            name: "hip-profiles",
            one: "HIP profile",
            about: "HIP profiles for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        HipProfileClient::new,
    )
    .fields([
        Field::text("match", "Which HIP objects a device has to fit")
            .required()
            .in_list(),
        Field::text("description", "What it is for"),
    ])
    .help_note(ONLY_LISTED)
    .create_note(MATCH)
    .change_help(MATCH);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
