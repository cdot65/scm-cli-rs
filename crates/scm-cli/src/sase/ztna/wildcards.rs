use scm_sdk::prisma_access::ztna::{ZtnaClient, ZtnaWildcard, ZtnaWildcardCreate};

use super::with_groups::{
    PROBE_TYPES, WithGroups, defaults, group_field, has_no_port, settle, settle_after,
};
use super::{
    PAGE, check_lengths, connector_groups, filter_values, filter_values_command, options, page,
    resource,
};
use crate::flags;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};

/// All that the vendor's document has.
const KNOWN: [&str; 16] = [
    "id",
    "name",
    "description",
    "group",
    "fqdn",
    "tcp_port",
    "udp_port",
    "probe_type",
    "probe_port",
    "app_enabled",
    "icmp_allowed",
    "enable_policy",
    "use_dc_ip",
    "applications",
    "created_time",
    "updated_time",
];

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nA wildcard is an FQDN with a `*`, such as *.example.com, that the connectors of its groups lead to. In JSON, \
     `applications` has what the service found below it, by ID and name. `group` in a file is a list of connector \
     groups, by their names or IDs. An FQDN without a `*` is one of the `applications`."
);

pub(super) fn wildcards() -> Resource<ZtnaClient> {
    resource(
        Names {
            name: "wildcards",
            one: "wildcard",
            about: "Wildcards",
        },
        // Only a wildcard has its ID there.
        Identity::id(IdForm::Any, "/id").named("/name"),
    )
    .help_note(ABOUT)
    .fields([
        Field::text("description", "What the wildcard is for, in at most 64 characters").in_list(),
        group_field("A connector group that leads to it, by its name or ID; give all of them"),
        Field::text("fqdn", "The FQDN with a `*`, in quotes, so that the shell leaves it alone")
            .heading("FQDN")
            .required()
            .only_on_create()
            .in_list(),
        Field::text("tcp-port", "The TCP ports, such as 443 or 443,8000-9000").heading("TCP port"),
        Field::text("udp-port", "The same for UDP").heading("UDP port"),
        Field::choice("probe-type", PROBE_TYPES, "How the service probes what it finds"),
        Field::text("probe-port", "The port to probe with `tcp_ping`"),
        Field::boolean("app-enabled", "Whether it is on; false for a new one if left out")
            .heading("Enabled")
            .in_list(),
        Field::boolean("icmp-allowed", "Whether ICMP is allowed; true for a new one if left out")
            .heading("ICMP allowed"),
        Field::boolean("enable-policy", "Whether policy is enabled for it; false for a new one if left out")
            .heading("Policy enabled"),
        Field::boolean(
            "use-dc-ip",
            "Whether to use the IP address of the data center; false for a new one if left out",
        )
        .heading("Use data center IP"),
        Field::read_only("applications").only_in_json(),
        Field::read_only("created-time"),
        Field::read_only("updated-time"),
    ])
    // The vendor's document has these four, and the SDK does not name them.
    .untyped("/tcp_port")
    .untyped("/udp_port")
    .untyped("/probe_type")
    .untyped("/probe_port")
    .refers_to_several("/group", connector_groups::connector_groups())
    .filters([flags::field_filter()])
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let options = options(&query, offset)?;
        let list = client.wildcards().list(&options, None).await?;
        let (items, more) = page(list, offset)?;
        let items: Vec<_> = items.into_iter().map(WithGroups).collect();
        Ok::<_, Failure>((items, more))
    })
    .get(async |client, id| client.wildcards().get(&id, None).await.map(WithGroups))
    .create(async |client, body: WithGroups<ZtnaWildcardCreate>| {
        client.wildcards().create(&body.0, None).await
    })
    .replace(async |client, found, body: WithGroups<ZtnaWildcard>| {
        client.wildcards().update(&found.id, &body.0, None).await
    })
    .delete(async |client, found| client.wildcards().delete(&found.id, None).await)
    .finds_new_by_name()
    .deletion_only_requested("`wildcards list` shows whether it is still there")
    .settle(|before, after, given| settle(before, after, given, &KNOWN))
    .prepare(|body, _| check_lengths(body))
    .settle_after(settle_after)
    .saved_note(|item| {
        let portless = item["fqdn"].as_str().filter(|_| has_no_port(item));
        defaults(item, "wildcard", portless.as_slice())
    })
    .create_note(
        "The service turns a new wildcard off unless `--app-enabled true` is given, and allows ICMP unless \
         `--icmp-allowed false` is. Without a TCP and a UDP port, the service takes TCP 443. The answer of the service \
         has no ID, so scm looks for the new wildcard by its name, and fails if it cannot tell which one is new.",
    )
    .change_help(
        "The vendor calls the FQDN read-only, so only `create` sets it. `--group` and `group` are the whole list.",
    )
    .hand_written(filter_values_command(), |program, matches| {
        filter_values(program, matches, async |client, options| {
            client.wildcards().filters(&options, None).await
        })
    })
}
