use scm_sdk::strata::network::PbfRuleClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, with_places_of_snippets};
use crate::shared::settle::refuse_unknown;
use crate::tenant::Service;

const ORDER: &str = "the service chooses the place of a new rule, and neither `create` nor `import` moves one; the \
                     order decides which rule forwards the traffic, and only the web interface changes it";

/// Only the SDK has it, so `scm` sends only what the service has.
const HELD_BACK: &str = "destination_application";

/// What each object can have. The shared implementation knows the kinds in the others.
const KNOWN: [(&str, &[&str]); 3] = [
    (
        "/action/forward",
        &["egress_interface", "nexthop", "monitor"],
    ),
    (
        "/action/forward/monitor",
        &["profile", "disable_if_unreachable", "ip_address"],
    ),
    (
        "/enforce_symmetric_return",
        &["enabled", "nexthop_address_list"],
    ),
];

/// What takes the place of each other.
const FORMS: [[&str; 2]; 5] = [
    ["/from/zone", "/from/interface"],
    ["/action/forward", "/action/discard"],
    ["/action/forward", "/action/no_pbf"],
    ["/action/discard", "/action/no_pbf"],
    [
        "/action/forward/nexthop/ip_address",
        "/action/forward/nexthop/fqdn",
    ],
];

pub(super) fn pbf_rules() -> Resource<PbfRuleClient> {
    let names = |flag, help| Field::texts(flag, help).without_commas();
    let kind = |name, pointer, heading, group| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.one_of(group).only_if_there()
    };
    // Both show in `forward`.
    let next_hop = |name, pointer| {
        let field = Field::only_in_file(name).at(pointer).only_in_json();
        field.one_of("nexthop")
    };
    let resource = Resource::new(
        Names {
            name: "pbf-rules",
            one: "PBF rule",
            about: "PBF rules, which forward traffic past the routing table",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        PbfRuleClient::new,
    )
    .fields([
        Field::boolean("disabled", "Whether the rule does nothing").in_list(),
        Field::text("description", "What it is for"),
        kind("from-zone", "/from/zone", "From zones", "from"),
        kind("from-interface", "/from/interface", "From interfaces", "from"),
        names("source", "An address that the traffic comes from, or `any`").in_list(),
        // The name of a user in a directory has commas.
        Field::texts(
            "source-user",
            "A user or a group that the traffic comes from, or `any`",
        ),
        names("destination", "An address that the traffic goes to, or `any`").in_list(),
        names("application", "An application, or `any`"),
        names("service", "A service, or `any`"),
        Field::text("schedule", "The schedule in which the rule applies"),
        kind("forward", "/action/forward", "Forward", "action"),
        kind("discard", "/action/discard", "Discard", "action"),
        kind("no-pbf", "/action/no_pbf", "No PBF", "action"),
        next_hop("nexthop-ip", "/action/forward/nexthop/ip_address"),
        next_hop("nexthop-fqdn", "/action/forward/nexthop/fqdn"),
        Field::only_in_file("enforce-symmetric-return").only_if_there(),
        names("tag", "A tag of the rule"),
        Field::only_in_file("enabled-devices").only_if_there(),
        // Only the SDK has it, so `settle` refuses a new one.
        Field::only_in_file("destination-application").only_if_there(),
    ])
    // The vendor's specification has it, and the SDK sends it as it is.
    .untyped("/enabled_devices")
    .settle(settle)
    .difference_note(difference)
    .order_note(ORDER)
    .create_note(
        "Where the traffic comes from, `from.zone` or `from.interface`, and what happens to it, `action`, come only \
         from a file. What you leave out is for the service to decide. A new rule can cut off or misdirect traffic once \
         it is pushed. These rules have no rulebase.",
    )
    .update_note(
        "Each flag for a list gives the whole list, and no flag empties one. `from` and `action` come from a file: use \
         `replace` or `import`. One kind of them takes the place of the one that is there.",
    )
    .change_help("A change can cut off or misdirect traffic once it is pushed.")
    .delete_help("This can cut off or misdirect traffic once it is pushed.")
    .delete_warning(async |_, _| Ok(Some("which can cut off or misdirect traffic".into())))
    .export_note("The rules that the container inherits apply as well.")
    .help_note(
        "On 2026-12-26, every command here worked with one real tenant, though not with every flag, for disabled rules \
         in a snippet that no folder had. Rules that a firewall uses were not tried.",
    );
    let resource = with_places_of_snippets(resource);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    let name = HELD_BACK;
    if !given[name].is_null() && given[name] != before[name] {
        return Err(Error::Operational(format!(
            "scm cannot set or change `{name}` yet, because the vendor's documents do not have it and the SDK does; set \
             it in the web interface"
        )));
    }
    for (at, known) in KNOWN {
        refuse_unknown(at, known, before, given)?;
    }
    Ok(())
}

fn difference(before: &Value, after: &Value) -> Option<String> {
    let replaced = super::what_is_replaced(before, after, &FORMS);
    let lost = super::what_cannot_come_back(before, after, "", |name| name == HELD_BACK);
    super::joined(replaced.into_iter().chain(lost))
}
