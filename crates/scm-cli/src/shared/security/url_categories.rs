use scm_sdk::strata::security::UrlCategoriesClient;

use super::TRIED;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn url_categories() -> Resource<UrlCategoriesClient> {
    let resource = Resource::new(
        Names {
            name: "url-categories",
            one: "URL category",
            about: "Your own URL categories for rules and URL access profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        UrlCategoriesClient::new,
    )
    .fields([
        Field::choice(
            "type",
            &["URL List", "Category Match"],
            "What the entries are: URLs, or the names of other categories; the service needs it for a new one",
        )
        .in_list(),
        Field::texts("entry", "A URL, or the name of a category")
            .at("/list")
            .heading("Entries")
            .without_commas(),
        Field::text("description", "What it is for"),
    ])
    .help_note(TRIED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
