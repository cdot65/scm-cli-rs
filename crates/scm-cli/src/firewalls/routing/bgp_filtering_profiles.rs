use scm_sdk::strata::network::BgpFilteringProfileClient;
use serde_json::Value;

use super::NOT_CHECKED;
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, tried};
use crate::tenant::Service;

pub(super) fn bgp_filtering_profiles() -> Resource<BgpFilteringProfileClient> {
    let unicast = |flag, pointer, help| Field::text(flag, help).at(pointer).only_if_there();
    let in_file = |name, pointer| Field::only_in_file(name).at(pointer).only_if_there();
    let resource = Resource::new(
        Names {
            name: "bgp-filtering-profiles",
            one: "BGP filtering profile",
            about: "Profiles for which routes BGP takes and passes on",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpFilteringProfileClient::new,
    )
    .fields([
        Field::only_in_file("description").only_if_there(),
        unicast(
            "inbound-route-map",
            "/ipv4/unicast/route_maps/inbound",
            "The name of the route map for routes that come in",
        ),
        unicast(
            "outbound-route-map",
            "/ipv4/unicast/route_maps/outbound",
            "The name of the route map for routes that go out",
        ),
        unicast(
            "inbound-prefix-list",
            "/ipv4/unicast/inbound_network_filters/prefix_list",
            "The name of the prefix list for routes that come in",
        ),
        unicast(
            "outbound-prefix-list",
            "/ipv4/unicast/outbound_network_filters/prefix_list",
            "The name of the prefix list for routes that go out",
        ),
        in_file(
            "inbound-distribute-list",
            "/ipv4/unicast/inbound_network_filters/distribute_list",
        ),
        in_file(
            "outbound-distribute-list",
            "/ipv4/unicast/outbound_network_filters/distribute_list",
        ),
        unicast(
            "inbound-filter-list",
            "/ipv4/unicast/filter_list/inbound",
            "The name of the filter list for routes that come in",
        ),
        unicast(
            "outbound-filter-list",
            "/ipv4/unicast/filter_list/outbound",
            "The name of the filter list for routes that go out",
        ),
        unicast(
            "unsuppress-map",
            "/ipv4/unicast/unsuppress_map",
            "The name of the route map for routes that go out although an aggregate has them",
        ),
        in_file(
            "conditional-advertisement",
            "/ipv4/unicast/conditional_advertisement",
        ),
        in_file("ipv4-multicast", "/ipv4/multicast").heading("IPv4 multicast"),
    ])
    // The vendor's specification has it, and the SDK sends it as it is.
    .untyped("/description")
    .settle(settle)
    .difference_note(says_what_is_lost)
    .create_note(
        "The flags are only for IPv4 unicast. All else comes from a file. scm does not check whether the route maps \
         and lists that a profile names are there.",
    )
    .change_help(NOT_CHECKED)
    .update_note(
        "The flags are only for IPv4 unicast. All else comes from a file: use `replace` or `import`.",
    )
    .help_note(concat!(
        tried!(),
        " The service refused a profile with a route map or an access list that was not there."
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

const MULTICAST: &str = "/ipv4/multicast";

fn inherits(profile: &Value) -> bool {
    let multicast = profile.pointer(MULTICAST);
    multicast.is_some_and(|multicast| multicast["inherit"] == true)
}

/// Whether multicast has filters of its own.
fn has_own(profile: &Value) -> bool {
    let multicast = profile.pointer(MULTICAST).and_then(Value::as_object);
    let mut parts = multicast.into_iter().flatten();
    parts.any(|(name, part)| name != "inherit" && !part.is_null())
}

/// Multicast has the filters of unicast or its own, and the vendor's specification does not allow both. So the one that
/// a file gives takes the place of the other. The service may have both already.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if given.pointer(MULTICAST) == before.pointer(MULTICAST) {
        return Ok(());
    }
    if inherits(given) && has_own(given) {
        return Err(Error::Operational(
            "`ipv4.multicast` needs `inherit` or filters of its own, not both".into(),
        ));
    }
    if let Some(multicast) = after.pointer_mut(MULTICAST).and_then(Value::as_object_mut) {
        if inherits(given) {
            multicast.retain(|name, _| name == "inherit");
        } else if has_own(given) && multicast.get("inherit") == Some(&true.into()) {
            multicast.remove("inherit");
        }
    }
    Ok(())
}

fn says_what_is_lost(before: &Value, after: &Value) -> Option<String> {
    let is_lost = has_own(before) && inherits(after) && !has_own(after);
    is_lost.then(|| "multicast now inherits the filters of unicast, and its own are gone".into())
}
