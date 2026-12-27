use scm_sdk::strata::network::BgpRedistributionProfileClient;

use super::NOT_CHECKED;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, tried};
use crate::tenant::Service;

pub(super) fn bgp_redistribution_profiles() -> Resource<BgpRedistributionProfileClient> {
    let resource = Resource::new(
        Names {
            name: "bgp-redistribution-profiles",
            one: "BGP redistribution profile",
            about: "Profiles for which static, OSPF and connected routes BGP passes on",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpRedistributionProfileClient::new,
    )
    .fields([Field::only_in_file("ipv4").heading("IPv4").required()])
    .create_note(NOT_CHECKED)
    .change_help(NOT_CHECKED)
    .update_note("What is passed on comes from a file, in `ipv4`: use `replace` or `import`.")
    .help_note(concat!(
        tried!(),
        " Only `update --name` did not: the service answered HTTP 404."
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
