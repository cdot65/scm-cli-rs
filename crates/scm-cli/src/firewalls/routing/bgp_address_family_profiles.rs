use scm_sdk::strata::network::BgpAddressFamilyProfileClient;

use super::NOT_CHECKED;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, tried};
use crate::tenant::Service;

/// The settings of a family of which it has one of several objects, most of them empty. Without a group, an import would
/// leave the old one beside the new one. `pretty` shows them as a part of the family.
macro_rules! kinds {
    ($family:literal, $($object:literal: $($kind:literal)+,)+) => {
        [$($(
            Field::only_in_file(concat!($family, "/", $object, "/", $kind))
                .at(concat!("/ipv4/", $family, "/", $object, "/", $kind))
                .one_of(concat!($family, "/", $object))
                .only_in_json(),
        )+)+]
    };
    ($family:literal) => {
        kinds!(
            $family,
            "allowas_in": "origin" "occurrence",
            "maximum_prefix/action": "warning_only" "restart",
            "next_hop": "self" "self_force",
            "remove_private_AS": "all" "replace_AS",
            "send_community": "all" "both" "extended" "large" "standard",
        )
    };
}

pub(super) fn bgp_address_family_profiles() -> Resource<BgpAddressFamilyProfileClient> {
    let family = |name, pointer| Field::only_in_file(name).at(pointer).only_if_there();
    let resource = Resource::new(
        Names {
            name: "bgp-address-family-profiles",
            one: "BGP address family profile",
            about: "Profiles for what BGP peers tell each other",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpAddressFamilyProfileClient::new,
    )
    .fields([
        family("ipv4-unicast", "/ipv4/unicast").heading("IPv4 unicast"),
        family("ipv4-multicast", "/ipv4/multicast").heading("IPv4 multicast"),
    ])
    .fields(kinds!("unicast"))
    .fields(kinds!("multicast"))
    .create_note(
        "The settings come only from a file. Without one, the profile has none. scm does not check whether a route \
         map in `default_originate_map` is there.",
    )
    .change_help(NOT_CHECKED)
    .update_note("The settings come from a file: use `replace` or `import`.")
    .help_note(concat!(
        tried!(),
        " Only `update --name` did not: the service answered HTTP 404."
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
