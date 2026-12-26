use scm_sdk::strata::network::SecurityZoneClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls};
use crate::tenant::Service;

/// What `network` of a zone has beside its kind.
const SETTINGS: [&str; 3] = [
    "zone_protection_profile",
    "enable_packet_buffer_protection",
    "log_setting",
];

/// The kinds of a zone whose value is a list of interfaces, and `tunnel`, whose value is an empty object.
const KINDS: [&str; 6] = [
    "layer3",
    "layer2",
    "virtual_wire",
    "tap",
    "external",
    "tunnel",
];

pub(super) fn zones() -> Resource<SecurityZoneClient> {
    let kind = |field: Field| field.one_of("kind").only_if_there();
    let interfaces = |flag, pointer, help| {
        kind(Field::texts(flag, help))
            .at(pointer)
            .without_commas()
            .in_list()
    };
    let list = |flag, pointer, heading, help| {
        let field = Field::texts(flag, help).at(pointer).heading(heading);
        field.without_commas().only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "zones",
            one: "zone",
            about: "Zones for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        SecurityZoneClient::new,
    )
    .fields([
        interfaces(
            "layer3",
            "/network/layer3",
            "The name of a layer 3 interface",
        )
        .heading("Layer 3"),
        interfaces(
            "layer2",
            "/network/layer2",
            "The name of a layer 2 interface",
        )
        .heading("Layer 2"),
        interfaces(
            "virtual-wire",
            "/network/virtual_wire",
            "The name of a virtual wire interface",
        ),
        interfaces("tap", "/network/tap", "The name of a tap interface"),
        interfaces(
            "external",
            "/network/external",
            "What a zone of the kind `external` has in the place of interfaces",
        ),
        // Its value is an empty object.
        kind(Field::only_in_file("tunnel").at("/network/tunnel")),
        Field::text(
            "zone-protection-profile",
            "The name of the zone protection profile",
        )
        .at("/network/zone_protection_profile")
        .in_list(),
        Field::boolean(
            "packet-buffer-protection",
            "Whether the zone has packet buffer protection",
        )
        .at("/network/enable_packet_buffer_protection"),
        Field::text("log-setting", "The name of the log forwarding profile")
            .at("/network/log_setting"),
        Field::boolean(
            "enable-user-identification",
            "Whether the firewall finds out which user the traffic is from",
        ),
        Field::boolean(
            "enable-device-identification",
            "Whether the firewall finds out which device the traffic is from",
        ),
        list(
            "user-acl-include",
            "/user_acl/include_list",
            "User ACL include",
            "Whose users are identified, such as a subnet",
        ),
        list(
            "user-acl-exclude",
            "/user_acl/exclude_list",
            "User ACL exclude",
            "Whose users are not identified",
        ),
        list(
            "device-acl-include",
            "/device_acl/include_list",
            "Device ACL include",
            "What is identified as a device, such as a subnet",
        ),
        list(
            "device-acl-exclude",
            "/device_acl/exclude_list",
            "Device ACL exclude",
            "What is not identified as a device",
        ),
        // Only the SDK has these two, and the vendor's specification does not.
        Field::only_in_file("dos-profile")
            .heading("DoS profile")
            .only_if_there(),
        Field::only_in_file("dos-log-setting")
            .heading("DoS log setting")
            .only_if_there(),
    ])
    .settle(refuse_unknown)
    .difference_note(what_leaves)
    .create_note(
        "A zone has one kind of interfaces. The service also takes a zone without a kind, but a firewall refused \
         the push of a NAT rule with such a zone. The kind `tunnel` comes only from a file. Put a name that begins \
         with `$` in single quotes, as in `--layer3 '$wan'`, or a shell takes a part of it away. scm does not check \
         whether the interfaces and profiles are there.",
    )
    .update_note(
        "A flag for interfaces has the whole list, and takes the place of every other kind. Put a name that begins \
         with `$` in single quotes, as in `--layer3 '$wan'`.",
    )
    .change_help(
        "A change can cut off traffic once it is pushed: that of an interface that is no longer in the zone, and what \
         rules let pass by a name that the zone no longer has. scm does not check whether the interfaces and profiles \
         are there.",
    )
    .delete_help(
        "This can cut off the traffic of its interfaces once it is pushed. scm does not look for rules that still \
         name the zone.",
    )
    .help_note(
        "With a real tenant, only the list was read, and a zone with nothing but a name was made and deleted, in a \
         snippet that no folder had and in a folder. Nobody has tried anything else yet.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID)).delete_warning(
        async |_, _| {
            Ok(Some(
                "which can cut off the traffic of its interfaces".into(),
            ))
        },
    )
}

/// A kind with a typo would make a zone without interfaces.
fn refuse_unknown(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    let there = &before["network"];
    let mut names = given["network"].as_object().into_iter().flatten();
    let unknown = names.find(|(name, _)| {
        let name = name.as_str();
        !KINDS.contains(&name) && !SETTINGS.contains(&name) && there.get(name).is_none()
    });
    match unknown {
        Some((name, _)) => Err(Error::Operational(format!(
            "`network.{name}` is not known; a zone has at most one of `{}`, and beside it `{}`",
            KINDS.join("`, `"),
            SETTINGS.join("`, `")
        ))),
        None => Ok(()),
    }
}

fn what_leaves(before: &Value, after: &Value) -> Option<String> {
    let interfaces = |zone: &Value, kind: &str| -> Vec<String> {
        let list = zone["network"][kind].as_array().into_iter().flatten();
        let names = list.filter_map(Value::as_str);
        names.map(|name| format!("`{name}`")).collect()
    };
    KINDS.iter().find_map(|kind| {
        let stay = interfaces(after, kind);
        let mut gone = interfaces(before, kind);
        gone.retain(|name| !stay.contains(name));
        let whose = if gone.len() == 1 { "its" } else { "their" };
        let last = gone.pop()?;
        let names = if gone.is_empty() {
            last
        } else {
            format!("{} and {last}", gone.join(", "))
        };
        Some(format!(
            "this takes {names} out of `network.{kind}`, which can cut off {whose} traffic once it is pushed"
        ))
    })
}
