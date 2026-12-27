use scm_sdk::strata::security::UrlAccessProfileClient;
use serde_json::Value;

use super::TRIED;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::shared::keep_only_given;
use crate::tenant::Service;

pub(super) fn url_access() -> Resource<UrlAccessProfileClient> {
    let categories = |flag, help| Field::texts(flag, help).without_commas();
    let resource = Resource::new(
        Names {
            name: "url-access",
            one: "URL access profile",
            about: "Profiles for which web sites may be opened",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        UrlAccessProfileClient::new,
    )
    .fields([
        Field::text("description", "What it is for"),
        categories("allow", "A URL category to allow"),
        categories("alert", "A URL category to allow and log"),
        categories("block", "A URL category to block"),
        categories(
            "continue",
            "A URL category that a user can open after a warning",
        ),
        categories("redirect", "A URL category to redirect"),
        categories(
            "mlav-category-exception",
            "A URL category that inline machine learning leaves out",
        )
        .heading("MLAV category exceptions"),
        Field::boolean(
            "cloud-inline-cat",
            "Whether the cloud categorizes URLs while they load",
        )
        .heading("Cloud inline categorization"),
        Field::boolean(
            "local-inline-cat",
            "Whether the firewall categorizes URLs while they load",
        )
        .heading("Local inline categorization"),
        Field::boolean(
            "log-container-page-only",
            "Whether only the page itself is logged, and not what it loads",
        ),
        Field::boolean(
            "log-http-hdr-referer",
            "Whether the HTTP header `Referer` is logged",
        )
        .heading("Log HTTP header Referer"),
        Field::boolean(
            "log-http-hdr-user-agent",
            "Whether the HTTP header `User-Agent` is logged",
        )
        .heading("Log HTTP header User-Agent"),
        Field::boolean(
            "log-http-hdr-xff",
            "Whether the HTTP header `X-Forwarded-For` is logged",
        )
        .heading("Log HTTP header X-Forwarded-For"),
        Field::boolean(
            "safe-search-enforcement",
            "Whether search engines have to use safe search",
        ),
        Field::only_in_file("credential-enforcement").only_if_there(),
    ])
    .settle(settle)
    .help_note(TRIED)
    .update_note(
        "Each flag for categories gives the whole list of one action, and changes no other list: a category that \
         gets another action also has to leave its old list, or the service refuses the change. No flag empties a list. That, and \
         `credential_enforcement`, needs a file: use `replace` or `import`.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

/// The mode that a file has takes the place of the old one: its name is the key of an object.
fn settle(_: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    keep_only_given("/credential_enforcement/mode", after, given);
    Ok(())
}
