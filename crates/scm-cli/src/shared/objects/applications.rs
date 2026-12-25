use scm_sdk::strata::objects::ApplicationClient;

use super::agreed::{CONTAINERS, cannot_make_again, refuse_change, send_only};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

/// What the SDK and the vendor's specification both have under one name.
const AGREED: [&str; 7] = [
    "category",
    "subcategory",
    "technology",
    "risk",
    "description",
    "prone_to_misuse",
    "used_by_malware",
];

/// What the SDK insists on (scm-sdk-rs 0.13.0). It takes an application without an ID.
const CAUSE: &str = "known causes are an application without a `category` or a `risk`, and one with a setting of another \
                     type than the SDK knows, which scm cannot read here yet";

/// For each command that sends something.
macro_rules! held_back {
    () => {
        "scm sends only the fields that the SDK and the vendor's documents name in the same way: `category`, \
         `subcategory`, `technology`, `risk`, `description`, `prone_to_misuse` and `used_by_malware`. Any other field \
         in a file is an error, such as `ports` or `default` for the ports, `tag`, `timeout`, `parent_app`, \
         `signature` or `evasive`, because the service could ignore it without an error."
    };
}

pub(super) fn applications() -> Resource<ApplicationClient> {
    let resource = Resource::new(
        Names {
            name: "applications",
            one: "application",
            about: "Applications for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ApplicationClient::new,
    )
    .fields([
        Field::text("category", "The category, such as business-systems")
            .required()
            .in_list(),
        Field::text("subcategory", "The subcategory, such as erp-crm")
            .required()
            .in_list(),
        Field::text("technology", "The technology, such as client-server").required(),
        Field::integer("risk", "The risk, from 1 to 5")
            .required()
            .in_list(),
        Field::text("description", "What it is for"),
        Field::boolean("prone-to-misuse", "Whether it is often misused"),
        Field::boolean("used-by-malware", "Whether malware uses it"),
    ])
    .settle(|before, after, _| refuse_change(before, after, &AGREED))
    .prepare(|body, _| send_only(body, &AGREED))
    .help_note(
        "Nobody has tried changes with a real tenant yet. On one, a list had more than 5000 applications, nearly all \
         of the vendor. `list` shows the first 100, `--limit` sets another number, and `--all` reads every one, with a \
         request for each 200. `--name` asks for one application, and `--search` looks in what the table shows. \
         `export` leaves out what the vendor made, so it shows only your own.",
    )
    .create_note(concat!(
        held_back!(),
        " So a new application has no ports and no signature."
    ))
    .change_help(concat!(
        held_back!(),
        " An application that has such a field already cannot be changed. `import` takes it if the file has it \
         unchanged."
    ));
    let resource = reading_calls!(resource, CONTAINERS, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
    .delete_warning(async |_, found| Ok(cannot_make_again(&found.item, &AGREED)))
}
