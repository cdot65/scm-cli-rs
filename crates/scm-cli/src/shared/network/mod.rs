//! The area `network`: how traffic gets from one place to another. Here is what both domains have. What only
//! firewalls have, such as interfaces and routing, is in `firewalls/network/` and `firewalls/routing/`, which add
//! it to this area.

mod ike_crypto_profiles;
mod ike_gateways;
mod ipsec_crypto_profiles;
mod ipsec_tunnels;
mod qos_profiles;
mod qos_rules;
mod zones;

use crate::resource::{Area, Field};

pub(crate) fn area() -> Area {
    Area::new("network", "VPN tunnels, bandwidth and zones")
        .short("net")
        .help_note("The help of each resource says what was tried with a real tenant.")
        .resource(ike_crypto_profiles::ike_crypto_profiles())
        .resource(ike_gateways::ike_gateways())
        .resource(ipsec_crypto_profiles::ipsec_crypto_profiles())
        .resource(ipsec_tunnels::ipsec_tunnels())
        .resource(qos_profiles::qos_profiles())
        .resource(qos_rules::qos_rules())
        .resource(zones::zones())
}

/// How long a key lasts. A profile has it in one unit at a time.
fn lifetime() -> [Field; 4] {
    let unit = |flag, pointer, help| Field::integer(flag, help).at(pointer).one_of("lifetime");
    [
        unit(
            "lifetime-seconds",
            "/lifetime/seconds",
            "How long a key lasts in seconds, from 180 to 65535",
        ),
        unit(
            "lifetime-minutes",
            "/lifetime/minutes",
            "How long a key lasts in minutes, from 3 to 65535",
        ),
        unit(
            "lifetime-hours",
            "/lifetime/hours",
            "How long a key lasts in hours, from 1 to 65535",
        ),
        unit(
            "lifetime-days",
            "/lifetime/days",
            "How long a key lasts in days, from 1 to 365",
        ),
    ]
    .map(Field::only_if_there)
}
