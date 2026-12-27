use scm_sdk::strata::Rulebase;
use scm_sdk::strata::network::NatRuleClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{rule_reading_calls, with_cause};
use crate::shared::settle::{refuse_other_shape, refuse_unknown, settle_choice};
use crate::tenant::Service;

const ORDER: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves one; the \
                     order decides which rule translates the traffic, and only the web interface changes it";

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the service may leave out.
const CAUSE: &str = "known causes are a rule without an ID, such as one of the vendor's, a translation without its \
                     `translated_address`, and a field that is null, which scm cannot read here yet";

/// What a push to a real firewall showed on 2026-12-26 (issue 270).
macro_rules! zones {
    () => {
        "On 2026-12-26, in a folder with a firewall, the service refused a rule with `any` in both `--from` and `--to` \
         with HTTP 400, although the vendor's documents have that as an example. It took the rule with a zone in \
         both, but the firewall refused the push, because that zone had no kind. So name a zone that has a kind: \
         with two layer 3 zones, each with an interface, the push was delivered. Correcting that rule was enough for \
         the next push. A disabled rule with such a zone does not stop one."
    };
}

const DYNAMIC_IP: &str = "/source_translation/dynamic_ip";
const DYNAMIC: &str = "/dynamic_destination_translation";

/// What each object can have. Of the names that only the SDK has, or only the specification, see [`refuse_fallback`].
const KNOWN: [(&str, &[&str]); 5] = [
    (
        "/source_translation/dynamic_ip_and_port/interface_address",
        &["interface", "ip", "floating_ip"],
    ),
    (DYNAMIC_IP, &["translated_address"]),
    (
        "/source_translation/static_ip",
        &["translated_address", "bi_directional"],
    ),
    (
        "/destination_translation",
        &["translated_address", "translated_port", "dns_rewrite"],
    ),
    (
        DYNAMIC,
        &["translated_address", "translated_port", "distribution"],
    ),
];

/// What takes the place of each other.
const FORMS: [[&str; 2]; 6] = [
    [
        "/source_translation/dynamic_ip_and_port",
        "/source_translation/dynamic_ip",
    ],
    [
        "/source_translation/dynamic_ip_and_port",
        "/source_translation/static_ip",
    ],
    [
        "/source_translation/dynamic_ip",
        "/source_translation/static_ip",
    ],
    [
        "/source_translation/dynamic_ip_and_port/translated_address",
        "/source_translation/dynamic_ip_and_port/interface_address",
    ],
    [
        "/source_translation/dynamic_ip_and_port/interface_address/ip",
        "/source_translation/dynamic_ip_and_port/interface_address/floating_ip",
    ],
    ["/destination_translation", DYNAMIC],
];

/// What the SDK cannot send a translation without. It would not say why.
const NEEDED: [(&str, &str); 4] = [
    (
        "/source_translation/dynamic_ip_and_port/interface_address",
        "interface",
    ),
    ("/source_translation/dynamic_ip", "translated_address"),
    ("/source_translation/static_ip", "translated_address"),
    ("/destination_translation/dns_rewrite", "direction"),
];

pub(super) fn nat_rules() -> Resource<(NatRuleClient, Rulebase)> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let translation = |name, pointer, heading| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.only_if_there()
    };
    // What is in it shows as a part of its translation.
    let part = |name, pointer| Field::only_in_file(name).at(pointer).only_in_json();
    let resource = Resource::new(
        Names {
            name: "nat-rules",
            one: "NAT rule",
            about: "NAT rules, which translate addresses and ports",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        // `--rulebase` is required, and takes the place of this one.
        |client| Ok((NatRuleClient::new(client)?, Rulebase::Pre)),
    )
    .fields([
        Field::choice(
            "nat-type",
            &["ipv4", "nat64", "nptv6"],
            "What kind of address becomes which",
        )
        .heading("NAT type")
        .file_takes_any()
        .in_list(),
        Field::boolean("disabled", "Whether the rule does nothing").in_list(),
        Field::text("description", "What it is for"),
        names("from", "A zone that the traffic comes from, or `any`"),
        names("to", "The zone that the traffic goes to, or `any`"),
        Field::text(
            "to-interface",
            "The interface that the traffic goes to, or `any`",
        ),
        names("source", "An address that the traffic comes from, or `any`").in_list(),
        names("destination", "An address that the traffic goes to, or `any`").in_list(),
        Field::text("service", "The one service of the traffic, or `any`"),
        translation(
            "dynamic-ip-and-port",
            "/source_translation/dynamic_ip_and_port",
            "Source translation, dynamic IP and port",
        )
        .one_of("source-translation"),
        translation(
            "dynamic-ip",
            "/source_translation/dynamic_ip",
            "Source translation, dynamic IP",
        )
        .one_of("source-translation"),
        translation(
            "static-ip",
            "/source_translation/static_ip",
            "Source translation, static IP",
        )
        .one_of("source-translation"),
        part(
            "dynamic-ip-and-port-address",
            "/source_translation/dynamic_ip_and_port/translated_address",
        )
        .one_of("port-address"),
        part(
            "dynamic-ip-and-port-interface",
            "/source_translation/dynamic_ip_and_port/interface_address",
        )
        .one_of("port-address"),
        // Without it, the shared implementation would take `interface` for another kind.
        part(
            "interface-address-interface",
            "/source_translation/dynamic_ip_and_port/interface_address/interface",
        ),
        part(
            "interface-address-ip",
            "/source_translation/dynamic_ip_and_port/interface_address/ip",
        )
        .one_of("interface-ip"),
        part(
            "interface-address-floating-ip",
            "/source_translation/dynamic_ip_and_port/interface_address/floating_ip",
        )
        .one_of("interface-ip"),
        translation(
            "destination-translation",
            "/destination_translation",
            "Destination translation",
        )
        .one_of("destination-translation"),
        translation(
            "dynamic-destination-translation",
            DYNAMIC,
            "Dynamic destination translation",
        )
        .one_of("destination-translation"),
        Field::choice(
            "active-active-device-binding",
            &["primary", "both", "0", "1"],
            "Which firewall of an active/active pair has the rule",
        )
        .heading("Active/active device binding")
        .file_takes_any()
        .only_if_there(),
        names("tag", "A tag of the rule"),
        Field::only_in_file("enabled-devices").only_if_there(),
    ])
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped(DYNAMIC)
    .untyped("/enabled_devices")
    .settle(settle)
    .prepare(refuse_incomplete)
    .difference_note(difference)
    .create_note(concat!(
        "The vendor's documents ask for `--from`, `--to`, `--source`, `--destination` and `--service`. The \
         translations come only from a file, and a rule without one translates nothing. A new rule can cut off or \
         misdirect traffic once it is pushed.\n\n",
        zones!(),
    ))
    .update_note(
        "Each flag for a list gives the whole list, and no flag empties one. The translations come from a file: use \
         `replace` or `import`. A kind of translation takes the place of the one that is there.",
    )
    .change_help("A change can cut off or misdirect traffic once it is pushed.")
    .delete_help("This can cut off or misdirect traffic once it is pushed.")
    .delete_warning(async |_, _| Ok(Some("which can cut off or misdirect traffic".into())))
    .export_note(
        "The rules of one container and rulebase are not all of them: those that the container inherits apply as \
         well, and in a folder or on a device those of the other rulebase.",
    )
    .help_note(concat!(
        "On 2026-12-26, every command here worked with one real tenant, though not with every flag, and changes of \
         rules that a firewall had were delivered. A rule that matches traffic was not tried.\n\n",
        zones!()
    ));
    rule_reading_calls!(resource, ContainerKind::ALL, cause: CAUSE, order: ORDER)
        .get_checked(async |(client, _), id| {
            let read = client.get(&id, None).await;
            read.map_err(|error| with_cause(error.into(), CAUSE))
        })
        .create(async |(client, rulebase), body| client.create(&body, rulebase, None).await)
        .replace(async |(client, rulebase), found, body| {
            client.update(&found.id, &body, rulebase, None).await
        })
        // The service finds it by its ID, and takes no rulebase.
        .delete(async |(client, _), found| client.delete(&found.id, None).await)
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_fallback(before, given)?;
    for (at, known) in KNOWN {
        refuse_unknown(at, known, before, given)?;
    }
    settle_choice(
        "/destination_translation/dns_rewrite/direction",
        &["reverse", "forward"],
        before,
        given,
    )?;
    settle_choice(
        "/dynamic_destination_translation/distribution",
        &[
            "round-robin",
            "source-ip-hash",
            "ip-modulo",
            "ip-hash",
            "least-sessions",
        ],
        before,
        given,
    )?;
    // The SDK would send anything in the dynamic one, and any number as the port of the other.
    let is_port = |port: &Value| {
        port.as_u64()
            .is_some_and(|port| (1..=65535).contains(&port))
    };
    for object in ["/destination_translation", DYNAMIC] {
        for (name, is_right, what) in [
            (
                "translated_address",
                Value::is_string as fn(&Value) -> bool,
                "text",
            ),
            ("distribution", Value::is_string, "text"),
            ("translated_port", is_port, "a whole number from 1 to 65535"),
        ] {
            let at = format!("{object}/{name}");
            refuse_other_shape(&at, is_right, what, before.pointer(&at), given.pointer(&at))?;
        }
    }
    Ok(())
}

/// The vendor's specification has an object `fallback`, and the SDK has `fallback_type` and others beside the
/// addresses. The service may ignore the wrong one, so scm sends only what the service has.
fn refuse_fallback(before: &Value, given: &Value) -> Result<(), Error> {
    let at = DYNAMIC_IP;
    let mut names = given
        .pointer(at)
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    let there = |name: &str| before.pointer(at).and_then(|there| there.get(name));
    let new = names
        .find(|(name, value)| is_fallback(name) && !value.is_null() && there(name) != Some(*value));
    match new {
        Some((name, _)) => Err(Error::Operational(format!(
            "scm cannot set or change `source_translation.dynamic_ip.{name}` yet, because the vendor's documents and \
             the SDK have different names for the fallback; set it in the web interface"
        ))),
        None => Ok(()),
    }
}

fn is_fallback(name: &str) -> bool {
    name.starts_with("fallback")
}

fn difference(before: &Value, after: &Value) -> Option<String> {
    let replaced = super::what_is_replaced(before, after, &FORMS);
    let lost = super::what_cannot_come_back(before, after, DYNAMIC_IP, is_fallback);
    super::joined(replaced.into_iter().chain(lost))
}

fn refuse_incomplete(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    for (at, name) in NEEDED {
        let object = body.pointer(at).filter(|object| object.is_object());
        if object.is_some_and(|object| object[name].is_null()) {
            let at = at.trim_start_matches('/').replace('/', ".");
            return Err(Error::Operational(format!("`{at}.{name}` is required")));
        }
    }
    Ok(())
}
