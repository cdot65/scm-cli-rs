//! `scm browser applications` and `application-categories`.

use scm_sdk::prisma_browser::PrismaBrowserClient;
use serde_json::{Value, json};

use super::application_changes::{self as changes, OWN_TYPES};
use super::application_tags::application_tags;
use super::raw::{self, MOST, Place};
use super::version::Versioned;
use super::written::{IN_DRAFT, NAMES, in_draft, only_ids, rename, with_list};
use super::{choice, choices, filter, typed};
use crate::resource::{CursorPage, Failure, Field, IdForm, Identity, More, Names, Query, Resource};
use crate::tenant::Service;

const APPLICATIONS: Place = Place::new("/seb-api/v1/applications");
const OF_TYPE: Place = Place::new("/seb-api/v1/applications/type");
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

pub(super) fn applications() -> Resource<Versioned> {
    let shown = Field::read_only;
    Resource::new(
        Names {
            name: "applications",
            one: "application",
            about: "Applications",
        },
        Identity::id(IdForm::Pulid, "/id").named("/name"),
        Service::Sase,
        Versioned::new,
    )
    .fields([
        Field::choice("type", OWN_TYPES, "What kind of application it is")
            .required()
            .only_on_create()
            .in_list(),
        Field::text(
            "category",
            "The category, as `application-categories list` shows it",
        )
        .in_list(),
        Field::choice("classification", CLASSIFICATIONS, "How far it is trusted")
            .file_takes_any()
            .in_list(),
        Field::text("description", "What the application is for"),
        Field::texts(
            "url",
            "A URL pattern of a custom or private application",
        )
        .at("/urls")
        .heading("URLs")
        .without_commas()
        .file_takes_any()
        .one_by_one()
        .only_if_there(),
        Field::text("primary-url", "The URL that opens a private application")
            .at("/primaryUrl")
            .heading("Primary URL")
            .only_if_there(),
        Field::text(
            "domain-suffix",
            "What a private application adds to a host name without a domain",
        )
        .at("/domainSuffix")
        .only_if_there(),
        Field::texts(
            "cidr",
            "An IPv4 range of a private application",
        )
        .at("/cidrs")
        .heading("CIDRs")
        .without_commas()
        .one_by_one()
        .only_if_there(),
        Field::text("address", "The host of a non-web application").only_if_there(),
        Field::text(
            "protocol",
            "The protocol of a non-web application, such as `ssh` or `rdp`",
        )
        .only_if_there(),
        Field::text("port", "The port of a non-web application").only_if_there(),
        Field::boolean(
            "route-to-prisma",
            "Whether a private or non-web application is reached through Prisma Access",
        )
        .at("/routeToPrisma")
        .only_if_there(),
        Field::only_in_file("rds-gateway-hostname")
            .at("/rdsGatewayHostname")
            .only_if_there(),
        Field::only_in_file("bypass-rds-gateway")
            .at("/bypassRdsGatewayForLocalAddresses")
            .only_if_there(),
        Field::only_in_file("icon-id").at("/iconId").only_if_there(),
        Field::only_in_file("executables").only_if_there(),
        Field::texts("tag", "A tag, by its name or ID")
            .at("/tagIDs")
            .heading("Tag IDs")
            .without_commas()
            .one_by_one(),
        shown(NAMES),
        shown("catalog-attributes").at("/catalog_attributes").only_in_json(),
        shown("metadata").only_in_json(),
    ])
    .help_note(in_draft!(
        "The list also has the catalog of Palo Alto Networks, which can be tens of thousands of applications. `--type \
         custom`, `private`, `non-web` or `localdesktopcustom` shows the own ones of that type, and `--name` finds one \
         without reading the whole list, which `--search` does. A name has to have the same capital letters.\n\n\
         `tagIDs` has the IDs of the tags, and `names` their names.\n\n\
         Of an application of the catalog, only the classification and the tags can be changed. The service brings a URL \
         into a form of its own: `cargo.example` of a custom application becomes `*://cargo.example/*`. `--remove-url` \
         takes it as `get` shows it."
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
    .published(Versioned::published)
    .unknown_id_is_bad_request()
    .id_needs_no_list()
    .cursor_needs_filters()
    .list_by_cursor_checked(MOST, list)
    .get_checked(async |browser, id: String| {
        Ok::<_, Failure>(written(browser.get(APPLICATIONS, &id).await?))
    })
    .refers_to_several("/tagIDs", application_tags())
    .create_note(
        "A `custom` application needs `--url`. A `private` one needs `--url`, `--primary-url` and `--route-to-prisma`, and a \
         `non-web` one `--address`, `--protocol` and `--port`. A `localdesktopcustom` one needs `executables`, which only a \
         file can have, as `{\"data\": [{\"originalFileName\": \"cargo.exe\"}]}`. In a file, a URL can also be \
         `{\"url\": \"...\", \"strict_mode\": true}`, and the service then refuses it if it would have to change it.",
    )
    .change_help("`import` takes only applications of your own. For one of the catalog use `update`.")
    .export_note(
        "The export has only your own applications and not the catalog. It does not say which URLs were given with \
         `strict_mode`, because the service does not show that.",
    )
    .settle_export(changes::settle_export)
    .check_export(changes::check_export)
    .answers_with_receipt()
    .settle(changes::settle)
    .settle_after(changes::settle_after)
    .prepare(changes::prepare)
    .create_checked(async |browser, body: Value| {
        let kind = body["type"].as_str().unwrap_or_default().to_owned();
        raw::change(&browser, "POST", OF_TYPE, &[&kind], &body).await
    })
    .update_checked(async |browser, found, body: Value| {
        let kind = body["type"].as_str().unwrap_or_default().to_owned();
        raw::change(&browser, "PATCH", OF_TYPE, &[&kind, &found.id], &body).await
    })
    .delete_warning_checked(async |_, found| {
        changes::refuse_catalog(&found.item)?;
        Ok(None)
    })
    .delete_checked(async |browser, found| {
        changes::refuse_catalog(&found.item)?;
        Ok(raw::delete(&browser, APPLICATIONS, &found.id).await?)
    })
    .delete_help(
        "An application of the catalog cannot be deleted. `scm` does not know whether a rule or a group still uses the \
         application, so check that first.",
    )
    .done_note(IN_DRAFT)
}

async fn list(
    browser: Versioned,
    query: Query,
    cursor: Option<String>,
) -> Result<CursorPage<Value>, Failure> {
    if query.wants_all() && query.name.is_none() {
        return own_ones(&browser, &query, cursor).await;
    }
    let mut filters = typed(&query, &[("type", "type"), ("url", "url")]);
    let classes: Vec<String> = query.filter_values("classification");
    if !classes.is_empty() {
        filters.push(("classification".into(), classes.join(",")));
    }
    // The service finds parts of names too, and `scm` takes the exact one. Without this, it would read everything.
    let name = query.name.clone().filter(|name| !name.is_empty());
    filters.extend(name.map(|name| ("name".into(), name)));
    let (items, next, total) = browser.list(APPLICATIONS, &query, cursor, filters).await?;
    Ok((items.into_iter().map(written).collect(), next, total))
}

/// For `export` and `import`, which want no catalog: one type after the other, as one list. The cursor says with which
/// type the next page goes on, before what the service gave for it.
async fn own_ones(
    browser: &Versioned,
    query: &Query,
    cursor: Option<String>,
) -> Result<CursorPage<Value>, Failure> {
    let cursor = cursor.unwrap_or_else(|| format!("{}:", OWN_TYPES[0]));
    let (kind, at) = cursor.split_once(':').unwrap_or((&cursor, ""));
    let at = (!at.is_empty()).then(|| at.to_owned());
    let filters = vec![("type".to_owned(), kind.to_owned())];
    let (items, next, _) = browser.list(APPLICATIONS, query, at, filters).await?;
    let mut later = OWN_TYPES.iter().skip_while(|own| **own != kind).skip(1);
    let next = match next {
        Some(next) => Some(format!("{kind}:{next}")),
        None => later.next().map(|kind| format!("{kind}:")),
    };
    Ok((items.into_iter().map(written).collect(), next, None))
}

/// The tags in the form that a change takes.
fn written(mut application: Value) -> Value {
    only_ids(&mut application, "/tags");
    rename(&mut application, "tags", "tagIDs");
    with_list(&mut application, "tagIDs");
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
    .help_note("These are the categories that an application can have. A category is only a name.")
    .without_get()
    .list_with_total_checked(async |browser, _| {
        let names = raw::whole_list(&browser, CATEGORIES, "data").await?;
        let items = names.into_iter().map(|name| json!({"name": name}));
        Ok::<_, Failure>((items.collect::<Vec<_>>(), More::No))
    })
}
