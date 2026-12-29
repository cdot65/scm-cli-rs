use scm_sdk::strata::network::DnsProxyClient;
use serde_json::Value;

use super::{is_set, spell};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, only_names_tried, reading_calls, with_cause};
use crate::shared::sent::{Sent, refuse_other_than_objects};
use crate::tenant::Service;

/// From the vendor's specification, whose names the service has. Those of the SDK (scm-sdk-rs 0.13.1) have hyphens.
const SENT: Sent = Sent {
    fields: &[
        "device",
        "enabled",
        "interface",
        "default",
        "domain_servers",
        "static_entries",
        "tcp_queries",
        "udp_queries",
        "cache",
    ],
    inside: &[
        ("default", &["inheritance", "primary", "secondary"]),
        ("inheritance", &["source"]),
        (
            "domain_servers",
            &["name", "cacheable", "domain_name", "primary", "secondary"],
        ),
        ("static_entries", &["name", "domain", "address"]),
        ("tcp_queries", &["enabled", "max_pending_requests"]),
        ("udp_queries", &["retries"]),
        ("retries", &["interval", "attempts"]),
        ("cache", &["enabled", "cache_edns", "max_ttl"]),
        ("max_ttl", &["enabled", "time_to_live"]),
    ],
    wrong: &[
        ("domain-servers", Some("domain_servers")),
        (
            "domain_servers.domain-name",
            Some("domain_servers.domain_name"),
        ),
        ("static-entries", Some("static_entries")),
        ("tcp-queries", Some("tcp_queries")),
        (
            "tcp_queries.max-pending-requests",
            Some("tcp_queries.max_pending_requests"),
        ),
        ("udp-queries", Some("udp_queries")),
        ("cache.cache-edns", Some("cache.cache_edns")),
        ("cache.max-ttl", Some("cache.max_ttl")),
        (
            "cache.max_ttl.time-to-live",
            Some("cache.max_ttl.time_to_live"),
        ),
    ],
};

/// What the SDK insists on (scm-sdk-rs 0.13.1).
const CAUSE: &str = "known causes are a DNS proxy without an ID, such as one of the vendor's, one with a `default` \
                     without `primary`, and one with a `cache` without `enabled`, which scm cannot read here yet";

/// For each command that sends something.
macro_rules! names {
    () => {
        "Put the name of an interface that begins with `$` in single quotes, as in `--interface '$lan'`. The servers \
         for single domains and the static entries come only from a file, such as \
         `domain_servers: [{name: own, domain_name: [example.com], primary: 192.0.2.4}]` and \
         `static_entries: [{name: www, domain: www.example.com, address: [192.0.2.5]}]`. Any field that scm does not \
         know is an error, because the service could ignore it without an error."
    };
}

pub(super) fn dns_proxies() -> Resource<DnsProxyClient> {
    let resource = Resource::new(
        Names {
            name: "dns-proxies",
            one: "DNS proxy",
            about: "DNS proxies on the interfaces of a firewall",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DnsProxyClient::new,
    )
    .fields([
        Field::boolean("enabled", "Whether it is on").in_list(),
        Field::texts("interface", "The name of an interface on which it answers")
            .without_commas()
            .heading("Interfaces")
            .in_list(),
        Field::text(
            "default-primary",
            "The address of the first DNS server, or `inherited`",
        )
        .at("/default/primary")
        .required(),
        Field::text(
            "default-secondary",
            "The address of the second DNS server, or `inherited`",
        )
        .at("/default/secondary"),
        Field::text(
            "default-inheritance",
            "The interface from which `inherited` takes the DNS servers",
        )
        .at("/default/inheritance/source")
        .only_if_there(),
        Field::only_in_file("domain-servers"),
        Field::only_in_file("static-entries"),
        Field::boolean(
            "tcp-queries-enabled",
            "Whether it passes on queries over TCP",
        )
        .at("/tcp_queries/enabled")
        .heading("TCP queries"),
        Field::integer(
            "tcp-max-pending-requests",
            "The most queries over TCP at a time, from 64 to 256",
        )
        .at("/tcp_queries/max_pending_requests")
        .heading("TCP max pending requests")
        .only_if_there(),
        Field::integer(
            "udp-interval",
            "The seconds until it asks again over UDP, from 1 to 30",
        )
        .at("/udp_queries/retries/interval")
        .heading("UDP interval")
        .only_if_there(),
        Field::integer(
            "udp-attempts",
            "How often it asks over UDP before the next server, from 1 to 30",
        )
        .at("/udp_queries/retries/attempts")
        .heading("UDP attempts")
        .only_if_there(),
        Field::boolean("cache-enabled", "Whether it keeps answers")
            .at("/cache/enabled")
            .heading("Cache"),
        Field::boolean("cache-edns", "Whether it keeps answers with EDNS")
            .at("/cache/cache_edns")
            .heading("Cache EDNS")
            .only_if_there(),
        Field::boolean(
            "cache-max-ttl-enabled",
            "Whether answers are kept no longer than `--cache-max-ttl`",
        )
        .at("/cache/max_ttl/enabled")
        .heading("Cache max TTL enabled")
        .only_if_there(),
        Field::integer(
            "cache-max-ttl",
            "The most seconds that an answer is kept, from 60 to 86400",
        )
        .at("/cache/max_ttl/time_to_live")
        .heading("Cache max TTL")
        .only_if_there(),
    ])
    .untyped("/domain_servers")
    .untyped("/static_entries")
    .untyped("/tcp_queries/enabled")
    .untyped("/tcp_queries/max_pending_requests")
    .untyped("/udp_queries/retries/interval")
    .untyped("/udp_queries/retries/attempts")
    .untyped("/cache/cache_edns")
    .untyped("/cache/max_ttl/enabled")
    .untyped("/cache/max_ttl/time_to_live")
    .settle(|before, after, _| SENT.refuse_change(before, after))
    .prepare(|body, _| {
        SENT.refuse_others(body)?;
        refuse_other_than_objects(body, "/domain_servers")?;
        refuse_other_than_objects(body, "/static_entries")?;
        refuse_old_inheritance(body)?;
        refuse_without_switch(body)
    })
    .help_note(only_names_tried!())
    .create_note(names!())
    .change_help(concat!(
        names!(),
        " A DNS proxy that has such a field already cannot be changed."
    ));
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
    .delete_warning(async |_, found| Ok(SENT.cannot_make_again(&found.item)))
}

/// The flag of prisma-airs-cli took `source=ethernet1/1` or JSON, which would be sent as the name of an interface.
fn refuse_old_inheritance(body: &Value) -> Result<(), Error> {
    let source = body.pointer("/default/inheritance/source");
    let source = source.and_then(Value::as_str).unwrap_or_default();
    if !source.starts_with("source=") && !source.starts_with('{') {
        return Ok(());
    }
    Err(Error::Operational(
        "`default.inheritance.source`, for which there is `--default-inheritance`, needs only the name of an \
         interface, such as `ethernet1/1`"
            .into(),
    ))
}

/// The vendor's specification requires `enabled` in each of these, and the SDK cannot read a cache without it.
fn refuse_without_switch(body: &Value) -> Result<(), Error> {
    for (at, switch, flag) in [
        ("/cache", "/cache/enabled", "--cache-enabled"),
        (
            "/cache/max_ttl",
            "/cache/max_ttl/enabled",
            "--cache-max-ttl-enabled",
        ),
        (
            "/tcp_queries",
            "/tcp_queries/enabled",
            "--tcp-queries-enabled",
        ),
    ] {
        if is_set(body, at) && !is_set(body, switch) {
            return Err(Error::Operational(format!(
                "`{}` needs `{}`, for which there is `{flag}`",
                spell(at),
                spell(switch)
            )));
        }
    }
    Ok(())
}
