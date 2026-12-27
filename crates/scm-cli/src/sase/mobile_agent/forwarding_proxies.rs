use scm_sdk::prisma_access::mobile_agent::ForwardingProfileRegionalAndCustomProxiesClient;

use super::{DELETE_IN_RULES, DELETED_FROM_RULES, IN_RULES, with_id};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn forwarding_proxies() -> Resource<ForwardingProfileRegionalAndCustomProxiesClient> {
    let resource = Resource::new(
        Names {
            name: "forwarding-proxies",
            one: "forwarding proxy",
            about: "Regional and custom proxies for the rules of forwarding profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ForwardingProfileRegionalAndCustomProxiesClient::new,
    )
    .fields([
        Field::choice(
            "type",
            &["gp-and-pac", "ztna-agent"],
            "The kind of forwarding profile that it is for",
        )
        .in_list(),
        Field::text("description", "What it is for"),
        Field::only_in_file("proxy-1").heading("Proxy 1"),
        Field::only_in_file("proxy-2").heading("Proxy 2"),
        Field::only_in_file("connectivity-preference"),
        Field::choice(
            "fallback-option",
            &["fail-open", "fail-safe"],
            "What to do with traffic if no connection works",
        ),
        Field::choice(
            "location-preference",
            &["best-available-pa-location", "specific-pa-location"],
            "How to choose a location of Prisma Access",
        ),
        Field::only_in_file("prisma-access-locations").heading("Prisma Access locations"),
    ])
    .help_note(
        "With one real tenant, only the type `ztna-agent` worked, and only without `--location-preference`: with it, the \
         service answered HTTP 400, and for `gp-and-pac` HTTP 500.",
    )
    .update_note(
        "The two proxies, the connectivity preference and the locations come from a file: use `replace` or `import`.",
    )
    .change_help(IN_RULES)
    .delete_help(DELETE_IN_RULES);
    with_id(changing_calls!(reading_calls!(resource, &[], cause: NO_ID)))
        .delete_warning(async |_, _| Ok(Some(DELETED_FROM_RULES.into())))
}
