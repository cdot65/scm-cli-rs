use scm_sdk::prisma_access::ztna::ZtnaClient;

use super::{PAGE, filter_values, filter_values_command, options, page, resource};
use crate::flags;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nEach item is one tenant with the applications that the service found for it, and not one application. \
     `applications` has their names, FQDNs, ports, protocols and providers, and `--output json` shows all of it. \
     `--limit` and `--offset` count tenants."
);

pub(super) fn discovered_applications() -> Resource<ZtnaClient> {
    resource(
        Names {
            name: "discovered-applications",
            one: "tenant with discovered applications",
            about: "Applications that the service found by itself",
        },
        Identity::id(IdForm::Any, "/tenant_id"),
    )
    .help_note(ABOUT)
    .fields([
        Field::read_only("count").in_list(),
        Field::read_only("cie-tenant-id")
            .heading("CIE tenant ID")
            .in_list(),
        Field::read_only("applications").in_list(),
    ])
    // The SDK names only a `name`, which the vendor's document does not have.
    .untyped("/tenant_id")
    .untyped("/count")
    .untyped("/cie_tenant_id")
    .untyped("/applications")
    .filters([flags::field_filter()])
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let options = options(&query, offset)?;
        let found = client.discovered_applications();
        Ok::<_, Failure>(page(found.list(&options, None).await?, offset)?)
    })
    .without_get()
    .hand_written(filter_values_command(), |program, matches| {
        filter_values(program, matches, async |client, options| {
            client
                .discovered_applications()
                .filters(&options, None)
                .await
        })
    })
}
