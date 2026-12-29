use scm_sdk::strata::objects::ApplicationClient;

use super::sent::{CONTAINERS, Sent};
use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, tried, with_cause};
use crate::tenant::Service;

const SENT: Sent = Sent {
    fields: &[
        "category",
        "subcategory",
        "technology",
        "risk",
        "description",
        "prone_to_misuse",
        "used_by_malware",
        "default",
        "evasive_behavior",
        "consume_big_bandwidth",
        "able_to_transfer_file",
        "has_known_vulnerability",
        "tunnel_other_application",
        "tunnel_applications",
        "pervasive_use",
        "file_type_ident",
        "virus_ident",
        "data_ident",
        "no_appid_caching",
        "alg_disable_capability",
        "timeout",
        "tcp_timeout",
        "udp_timeout",
        "tcp_half_closed_timeout",
        "tcp_time_wait_timeout",
        "parent_app",
        "signature",
    ],
    // From the vendor's specification.
    inside: &[
        ("ident_by_icmp_type", &["type", "code"]),
        ("ident_by_icmp6_type", &["type", "code"]),
        (
            "signature",
            &["name", "comment", "scope", "order_free", "and_condition"],
        ),
        ("and_condition", &["name", "or_condition"]),
        ("or_condition", &["name", "operator"]),
        (
            "operator",
            &["pattern_match", "greater_than", "less_than", "equal_to"],
        ),
        ("pattern_match", &["context", "pattern", "qualifier"]),
        ("greater_than", &["context", "value", "qualifier"]),
        ("less_than", &["context", "value", "qualifier"]),
        ("equal_to", &["context", "position", "mask", "value"]),
        ("qualifier", &["name", "value"]),
    ],
    wrong: &[
        ("ports", Some("default.port")),
        ("evasive", Some("evasive_behavior")),
        ("excessive_bandwidth_use", Some("consume_big_bandwidth")),
        ("transfers_files", Some("able_to_transfer_file")),
        ("has_known_vulnerabilities", Some("has_known_vulnerability")),
        ("tunnels_other_apps", Some("tunnel_other_application")),
        ("pervasive", Some("pervasive_use")),
        ("no_certifications", None),
        ("tag", None),
    ],
};

/// What the types of the SDK (scm-sdk-rs 0.13.1) do not name. They keep it all the same.
const UNTYPED: [&str; 23] = [
    "/default/port",
    "/default/ident_by_ip_protocol",
    "/default/ident_by_icmp_type",
    "/default/ident_by_icmp6_type",
    "/evasive_behavior",
    "/consume_big_bandwidth",
    "/able_to_transfer_file",
    "/has_known_vulnerability",
    "/tunnel_other_application",
    "/tunnel_applications",
    "/pervasive_use",
    "/file_type_ident",
    "/virus_ident",
    "/data_ident",
    "/no_appid_caching",
    "/alg_disable_capability",
    "/timeout",
    "/tcp_timeout",
    "/udp_timeout",
    "/tcp_half_closed_timeout",
    "/tcp_time_wait_timeout",
    "/parent_app",
    "/signature",
];

/// What the SDK insists on (scm-sdk-rs 0.13.0). It takes an application without an ID.
const CAUSE: &str = "known causes are an application without a `category` or a `risk`, and one with a setting of another \
                     type than the SDK knows, which scm cannot read here yet";

/// For each command that sends something.
macro_rules! names {
    () => {
        "In a file, the ports are in `default.port`, and the switches have the names of the service, such as \
         `evasive_behavior` for `--evasive`: `--output json` shows them. Only a file has the timeouts, `parent_app`, \
         `signature` and a `default` without ports. Any field that scm does not know is an error, because the service \
         could ignore it without an error."
    };
}

pub(super) fn applications() -> Resource<ApplicationClient> {
    let switch = |flag, pointer, help| Field::boolean(flag, help).at(pointer).only_if_there();
    let in_file = |name| Field::only_in_file(name).only_if_there();
    let resource = Resource::new(
        Names {
            name: "applications",
            one: "application",
            about: "Applications for rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        ApplicationClient::new,
    )
    .fields([
        Field::text("category", "The category, such as business-systems")
            .required()
            .in_list(),
        Field::text("subcategory", "The subcategory, such as erp-crm")
            .required()
            .in_list(),
        Field::text("technology", "The technology, such as client-server").required(),
        Field::integer("risk", "The risk, from 1 to 5")
            .required()
            .in_list(),
        Field::text("description", "What it is for"),
        Field::boolean("prone-to-misuse", "Whether it is often misused"),
        Field::boolean("used-by-malware", "Whether malware uses it"),
        Field::texts(
            "port",
            "The ports of one protocol, such as tcp/443, udp/dynamic or tcp/80,8000-8080",
        )
        .at("/default/port")
        .one_of("default")
        .only_if_there()
        .heading("Ports"),
        in_file("ip-protocol")
            .at("/default/ident_by_ip_protocol")
            .one_of("default")
            .heading("IP protocol"),
        in_file("icmp-type")
            .at("/default/ident_by_icmp_type")
            .one_of("default")
            .heading("ICMP type"),
        in_file("icmp6-type")
            .at("/default/ident_by_icmp6_type")
            .one_of("default")
            .heading("ICMPv6 type"),
        switch("evasive", "/evasive_behavior", "Whether it is evasive"),
        switch(
            "excessive-bandwidth-use",
            "/consume_big_bandwidth",
            "Whether it uses much bandwidth",
        ),
        switch(
            "transfers-files",
            "/able_to_transfer_file",
            "Whether it can transfer files",
        ),
        switch(
            "has-known-vulnerabilities",
            "/has_known_vulnerability",
            "Whether it has known vulnerabilities",
        ),
        switch(
            "tunnels-other-apps",
            "/tunnel_other_application",
            "Whether it can carry others",
        ),
        switch("pervasive", "/pervasive_use", "Whether it is widely used"),
        in_file("tunnel-applications"),
        in_file("file-type-ident"),
        in_file("virus-ident"),
        in_file("data-ident"),
        in_file("no-appid-caching").heading("No App-ID caching"),
        in_file("alg-disable-capability").heading("ALG disable capability"),
        in_file("timeout"),
        in_file("tcp-timeout").heading("TCP timeout"),
        in_file("udp-timeout").heading("UDP timeout"),
        in_file("tcp-half-closed-timeout").heading("TCP half-closed timeout"),
        in_file("tcp-time-wait-timeout").heading("TCP time-wait timeout"),
        in_file("parent-app"),
        in_file("signature"),
    ])
    .settle(|before, after, _| SENT.refuse_change(before, after))
    .prepare(|body, _| SENT.refuse_others(body))
    .help_note(concat!(
        tried!(),
        " The service took the ports, the other switches, the timeouts and a signature there on 2026-12-28, in requests \
         of their own and not from these commands. A list there had more than 5000 applications, nearly all \
         of the vendor. `list` shows the first 100, `--limit` sets another number, and `--all` reads every one, with a \
         request for each 200. `--name` asks for one application, and `--search` looks in what the table shows. \
         `export` leaves out what the vendor made, so it shows only your own."
    ))
    .create_note(names!())
    .change_help(concat!(
        names!(),
        " An application that has such a field already cannot be changed. `import` takes it if the file has it \
         unchanged."
    ));
    let resource = UNTYPED.into_iter().fold(resource, Resource::untyped);
    let resource = reading_calls!(resource, CONTAINERS, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
    .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}
