//! `scm browser applications` and `application-categories`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::raw::{self, MOST, Place};
use super::written::{NAMES, only_ids, rename};
use super::{choice, choices, filter, note, typed};
use crate::resource::{CursorPage, Failure, Field, IdForm, Identity, More, Names, Query, Resource};
use crate::tenant::Service;

const APPLICATIONS: Place = Place::new("/seb-api/v1/applications");
const CATEGORIES: Place = Place::new("/seb-api/v1/applications/categories");

/// The SDK has two others that the document of the vendor does not have, and lacks two.
const TYPES: &[&str] = &[
    "custom",
    "private",
    "non-web",
    "catalog",
    "localdesktopcustom",
    "localdesktopcatalog",
];
const CLASSIFICATIONS: &[&str] = &["Sanctioned", "Tolerated", "Unsanctioned", "Unclassified"];

pub(super) fn applications() -> Resource<PrismaBrowserClient> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "applications",
            one: "application",
            about: "Applications",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .fields([
        shown("type").in_list(),
        shown("category").in_list(),
        shown("classification").in_list(),
        shown("description"),
        shown("urls").heading("URLs").only_if_there(),
        shown("primary-url").at("/primaryUrl").heading("Primary URL").only_if_there(),
        shown("domain-suffix").at("/domainSuffix").only_if_there(),
        shown("cidrs").heading("CIDRs").only_if_there(),
        shown("address").only_if_there(),
        shown("protocol").only_if_there(),
        shown("port").only_if_there(),
        shown("route-to-prisma").at("/routeToPrisma").only_if_there(),
        shown("executables").only_if_there(),
        shown("tag").at("/tagIDs").heading("Tag IDs"),
        shown(NAMES),
        shown("catalog-attributes").at("/catalog_attributes").only_in_json(),
        shown("metadata").only_in_json(),
    ])
    .help_note(note!(
        "The list also has the catalog of Palo Alto Networks, which can be tens of thousands of applications. `--type \
         custom`, `private`, `non-web` or `localdesktopcustom` shows the own ones of that type, and `--name` finds one \
         without reading the whole list, which `--search` does. A name has to have the same capital letters.\n\n\
         `tagIDs` has the IDs of the tags, and `names` their names."
    ))
    .filters([
        choice("type", TYPES, "Show only applications of this type"),
        choices(
            "classification",
            CLASSIFICATIONS,
            "Show only applications with this classification; can be repeated",
        ),
        filter("url", "URL", "Show only applications with this URL, as the service compares it"),
    ])
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, list)
    .get_checked(async |browser, id: String| {
        Ok::<_, Failure>(written(raw::get(&browser, APPLICATIONS, &id).await?))
    })
}

async fn list(
    browser: PrismaBrowserClient,
    query: Query,
    cursor: Option<String>,
) -> Result<CursorPage<Value>, Failure> {
    let mut filters = typed(&query, &[("type", "type"), ("url", "url")]);
    let classes: Vec<String> = query.filter_values("classification");
    if !classes.is_empty() {
        filters.push(("classification".into(), classes.join(",")));
    }
    // The service finds parts of names too, and `scm` takes the exact one. Without this, it would read everything.
    let name = query.name.clone().filter(|name| !name.is_empty());
    filters.extend(name.map(|name| ("name".into(), name)));
    let (items, next, total) = raw::list(&browser, APPLICATIONS, &query, cursor, filters).await?;
    Ok((items.into_iter().map(written).collect(), next, total))
}

/// The tags in the form that a change takes.
fn written(mut application: Value) -> Value {
    only_ids(&mut application, "/tags");
    rename(&mut application, "tags", "tagIDs");
    application
}

pub(super) fn categories() -> Resource<PrismaBrowserClient> {
    Resource::new(
        Names {
            name: "application-categories",
            one: "application category",
            about: "Categories of applications",
        },
        Identity::name("/name"),
        Service::Sase,
        PrismaBrowserClient::new,
    )
    .help_note(note!(
        "These are the categories that an application can have. A category is only a name."
    ))
    .without_get()
    .list_with_total_checked(async |browser, _| {
        let names = raw::whole_list(&browser, CATEGORIES, "data").await?;
        let items = names.into_iter().map(|name| json!({"name": name}));
        Ok::<_, Failure>((items.collect::<Vec<_>>(), More::No))
    })
}
