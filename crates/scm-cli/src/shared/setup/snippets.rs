use scm_sdk::strata::setup::SnippetClient;
use serde_json::Value;

use super::associate::with_commands;
use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn snippets() -> Resource<SnippetClient> {
    let resource = Resource::new(
        Names {
            name: "snippets",
            one: "snippet",
            about: "Snippets of configuration",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        SnippetClient::new,
    )
    .help_note("The list also has the vendor's snippets. No command here changes them.")
    .fields([
        Field::read_only("type").in_list(),
        Field::read_only("display-name").in_list(),
        Field::text("description", "What it is for").in_list(),
        Field::texts("label", "The name of a label")
            .at("/labels")
            .without_commas(),
        Field::boolean("enable-prefix", "Whether to enable the prefix for it"),
        // Not seen with a real tenant. A `-` would say that no folder has it.
        Field::read_only("folders").only_if_there(),
        Field::read_only("shared-in").only_if_there(),
        Field::read_only("created-in").only_if_there(),
        Field::read_only("last-update").only_if_there(),
    ])
    .only_shows(
        "the vendor's, or of a `type` that scm does not know",
        "the vendor's, or of a `type` that scm does not know",
        is_not_surely_own,
    )
    .settle(refuse_new_of_vendor)
    .change_help("A change reaches every folder that has the snippet.")
    .delete_help(
        "This reaches every folder that has the snippet, and `setup folders get` shows the snippets of a folder. On \
         one real tenant, the service refused to delete a snippet that a folder still had, with HTTP 400: detach it \
         first, with `setup snippets disassociate`.",
    )
    .delete_warning(async |_, found| Ok(Some(whom_it_reaches(&found.item))));
    with_commands(changing_calls!(reading_calls!(resource)))
}

/// The vendor's are `predefined` or `readonly`. A new word could be for more of these, so only `custom` and none at
/// all, which a real tenant had, stand for a snippet of the customer.
fn is_not_surely_own(snippet: &Value) -> bool {
    let kind = &snippet["type"];
    !kind.is_null() && kind != "custom"
}

/// No call takes the `type`, so the service would make one of the customer's own from the definition.
fn refuse_new_of_vendor(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    if before.is_null() && is_not_surely_own(given) {
        return Err(Error::Operational(
            "by its `type`, this snippet is the vendor's, or of a `type` that scm does not know; to make one of your \
             own from it, remove `type`"
                .into(),
        ));
    }
    Ok(())
}

/// How many folders the question names.
const MOST: usize = 20;

/// Without names it says nothing of them, because nobody has seen what the service leaves out.
fn whom_it_reaches(snippet: &Value) -> String {
    let folders = snippet["folders"].as_array().into_iter().flatten();
    let names: Vec<_> = folders
        .filter_map(|folder| folder["name"].as_str())
        .collect();
    let mut named = names[..names.len().min(MOST)].join(", ");
    if names.len() > MOST {
        named.push_str(&format!(" and {} more", names.len() - MOST));
    }
    let reaches = "which reaches every folder that has it";
    if named.is_empty() {
        reaches.into()
    } else {
        format!("{reaches} ({named})")
    }
}
