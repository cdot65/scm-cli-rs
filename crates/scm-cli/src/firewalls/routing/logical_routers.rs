use scm_sdk::strata::network::LogicalRouterClient;
use serde_json::Value;

use crate::firewalls::held_back::held_back_calls;
use crate::resource::{Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::tenant::Service;

/// Where the vendor's specification has a key. `ospfv3` is open for the SDK, and `ah` also for the vendor.
const SECRETS: [&str; 6] = [
    "/vrf/*/ospf/auth_profile/*/password",
    "/vrf/*/ospf/auth_profile/*/md5/*/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/authentication/*/key",
    "/vrf/*/ospfv3/auth_profile/*/esp/encryption/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/key",
    "/vrf/*/ospfv3/auth_profile/*/ah/*/key",
];

/// What has settings for signing in below it. A text with one of these names is that of a profile.
const SIGN_IN: [&str; 7] = [
    "auth",
    "auth_profile",
    "authentication",
    "encryption",
    "esp",
    "ah",
    "md5",
];

pub(super) fn logical_routers() -> Resource<LogicalRouterClient> {
    let mut resource = Resource::new(
        Names {
            name: "logical-routers",
            one: "logical router",
            about: "Logical routers with their routes, BGP and OSPF",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LogicalRouterClient::new,
    )
    .fields([
        Field::read_only("description").only_if_there(),
        Field::read_only("routing-stack").in_list(),
        Field::read_only("vrf").heading("VRFs"),
    ])
    // Only the vendor has it.
    .untyped("/description");
    for pointer in SECRETS {
        resource = resource.secret_at(pointer, WhenUnchanged::Refuse);
    }
    held_back_calls!(resource.secret_text_unless("/**", WhenUnchanged::Refuse, is_public))
}

/// Much of a router has no type in the SDK, so a secret can be in places that nobody names. Whatever is called `key` is
/// one, and so is each text in settings for signing in that is not known to be none.
fn is_public(_: &Value, place: &str, _: &str) -> bool {
    let (around, name) = place.rsplit_once('/').unwrap_or_default();
    let signs_in = around.split('/').any(|part| SIGN_IN.contains(&part));
    name != "key" && (!signs_in || ["name", "spi", "algorithm"].contains(&name))
}
