use scm_sdk::strata::network::RoutePrefixListClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, page_without_limit, reading_calls, tried_since};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::tenant::Service;

const ENTRIES: &str = "/type/ipv4/ipv4_entry";

/// From the vendor's specification, whose names the service has. The SDK (scm-sdk-rs 0.13.1) has no `type`.
const SENT: Sent = Sent {
    fields: &["device", "description", "type"],
    inside: &[
        ("type", &["ipv4"]),
        ("ipv4", &["ipv4_entry"]),
        ("ipv4_entry", &["name", "action", "prefix"]),
        ("prefix", &["network", "entry"]),
        (
            "entry",
            &["network", "greater_than_or_equal", "less_than_or_equal"],
        ),
    ],
    wrong: &[("ipv4", Some("type.ipv4"))],
};

/// For each command that sends something.
macro_rules! names {
    () => {
        "In a file, the entries are in `type.ipv4.ipv4_entry`, such as \
         `{\"name\": 10, \"action\": \"permit\", \"prefix\": {\"entry\": {\"network\": \"192.0.2.0/24\", \
         \"less_than_or_equal\": 28}}}`. `name` is the place in the order, a whole number, and `prefix` is \
         `{\"network\": \"any\"}` for every network. Any field that scm does not know is an error, because the service \
         could ignore it without an error."
    };
}

pub(super) fn route_prefix_lists() -> Resource<RoutePrefixListClient> {
    let resource = Resource::new(
        Names {
            name: "route-prefix-lists",
            one: "route prefix list",
            about: "Lists of networks that a route may lead to",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        RoutePrefixListClient::new,
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::only_in_file("entries")
            .at(ENTRIES)
            .heading("IPv4 entries")
            .required(),
    ])
    .untyped(ENTRIES)
    .settle(|before, after, _| SENT.refuse_change(before, after))
    .prepare(|body, _| {
        SENT.refuse_others(body)?;
        refuse_other_than_objects(body, ENTRIES)?;
        refuse_none(body)
    })
    .create_note(concat!(
        "The entries come only from a file, and the service takes no list without one. ",
        names!()
    ))
    .update_note(
        "The entries come from a file, which has the whole list: use `replace` or `import`.",
    )
    .change_help(concat!(
        names!(),
        " A list that has such a field already cannot be changed."
    ))
    .delete_help("scm does not check which profiles and route maps still name it.")
    .help_note(concat!(super::in_one_answer!(), " ", tried_since!()));
    changing_calls!(
        reading_calls!(resource, ContainerKind::ALL, cause: NO_ID, page: page_without_limit)
    )
    .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}

/// The service answers it with HTTP 400 (2026-12-29).
fn refuse_none(body: &Value) -> Result<(), Error> {
    let entries = body.pointer(ENTRIES).and_then(Value::as_array);
    if entries.is_some_and(|entries| !entries.is_empty()) {
        return Ok(());
    }
    Err(Error::Operational(
        "a route prefix list needs at least one entry in `type.ipv4.ipv4_entry`".into(),
    ))
}
