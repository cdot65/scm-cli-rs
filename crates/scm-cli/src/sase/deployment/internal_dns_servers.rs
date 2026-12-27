use scm_sdk::prisma_access::deployment::InternalDnsServersClient;

use super::{NOT_LIVE, page, quoted};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn internal_dns_servers() -> Resource<InternalDnsServersClient> {
    let resource = Resource::new(
        Names {
            name: "internal-dns-servers",
            one: "internal DNS server",
            about: "Internal DNS servers, for domains of your own",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        InternalDnsServersClient::new,
    )
    .fields([
        Field::texts("domain-name", "A domain whose names these servers resolve")
            .heading("Domain names")
            .without_commas()
            .required()
            .in_list(),
        Field::text("primary", "The address of the first server")
            .required()
            .in_list(),
        Field::text("secondary", "The address of the second server").in_list(),
    ]);
    changing_calls!(reading_calls!(resource, &[], cause: NO_ID, page: page))
        .delete_warning(async |_, found| {
            let domains = quoted(&found.item["domain_name"]);
            let of = domains.map_or(String::new(), |domains| format!(" of {domains}"));
            Ok(Some(format!(
                "after which names{of} may no longer be resolved for users and sites"
            )))
        })
        .done_note(NOT_LIVE)
}
