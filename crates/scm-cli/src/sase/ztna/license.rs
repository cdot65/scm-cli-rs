use scm_sdk::prisma_access::ztna::ZtnaClient;

use super::note;
use crate::error::Error;
use crate::resource::{Failure, Field, Names, Resource};
use crate::tenant::Service;

pub(super) fn license() -> Resource<ZtnaClient, ()> {
    Resource::singleton(
        Names {
            name: "license",
            one: "license",
            about: "The license for ZTNA Connector, and how much of it is used",
        },
        Service::Sase,
        ZtnaClient::new,
    )
    .region_of_tenant(ZtnaClient::with_region)
    .help_note(note!())
    .fields([
        Field::read_only("license-name").heading("License"),
        Field::read_only("applications"),
        Field::read_only("max-applications"),
        Field::read_only("connectors"),
        Field::read_only("max-connectors"),
        Field::read_only("expiry"),
    ])
    .get_checked(async |client, ()| {
        let license = client.tenant().license(None).await?;
        if license == Default::default() {
            return Err(Failure::from(Error::Operational(
                "the service sent nothing of a license".into(),
            )));
        }
        Ok(license)
    })
}
