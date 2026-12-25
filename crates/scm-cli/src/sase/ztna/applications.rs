use scm_sdk::prisma_access::ztna::{ZtnaApplication, ZtnaApplicationCreate, ZtnaClient};
use serde_json::{Map, Value};

use super::with_groups::{
    PORT, PROBE_TYPES, WithGroups, accept_port, defaults, group_field, has_no_port, is_nothing,
    settle as settle_common, settle_after as settle_common_after,
};
use super::{
    PAGE, check_lengths, connector_groups, filter_values, filter_values_command, options, page,
    resource,
};
use crate::error::Error;
use crate::flags;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource};

/// All that the vendor's document has, and what the flags for one FQDN give.
const KNOWN: [&str; 16] = [
    "oid",
    "name",
    "description",
    "group",
    "spec",
    "app_enabled",
    "icmp_allowed",
    "use_dc_ip",
    "anycast_ip",
    "created_time",
    "updated_time",
    "fqdn",
    "tcp_port",
    "udp_port",
    "probe_type",
    "probe_port",
];
/// What an entry of `spec` has beside its FQDN.
const OF_ENTRY: [&str; 4] = ["tcp_port", "udp_port", "probe_type", "probe_port"];

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nAn application is one or more FQDNs that the connectors of its groups lead to. Each entry of `spec` in a file is \
     one FQDN: `fqdn`, and if needed `tcp_port`, `udp_port`, `probe_type` and `probe_port`, all of them texts. `group` \
     is a list of connector groups, by their names or IDs. `discovered-applications` has what the service found by \
     itself, and `wildcards` is for FQDNs with a `*`."
);

pub(super) fn applications() -> Resource<ZtnaClient> {
    let of_one = |flag, help| Field::text(flag, help).only_on_create().only_if_there();
    resource(
        Names {
            name: "applications",
            one: "application",
            about: "Applications",
        },
        Identity::id(IdForm::Any, "/oid").named("/name"),
    )
    .help_note(ABOUT)
    .fields([
        Field::text(
            "description",
            "What the application is, in at most 64 characters",
        )
        .in_list(),
        group_field("A connector group that leads to it, by its name or ID; give all of them"),
        of_one("fqdn", "The FQDN; for several, use a file with `spec`")
            .heading("FQDN")
            .one_of("spec")
            .required(),
        of_one(
            "tcp-port",
            "The TCP ports of the FQDN, such as 443 or 443,8000-9000",
        )
        .heading("TCP port"),
        of_one("udp-port", "The same for UDP").heading("UDP port"),
        Field::choice(
            "probe-type",
            PROBE_TYPES,
            "How the service probes the FQDN",
        )
        .only_on_create()
        .only_if_there(),
        of_one("probe-port", "The port to probe with `tcp_ping`"),
        Field::only_in_file("spec")
            .heading("FQDNs")
            .one_of("spec")
            .required()
            .in_list(),
        Field::boolean("app-enabled", "Whether it is on; false for a new one if left out")
            .heading("Enabled")
            .in_list(),
        Field::boolean("icmp-allowed", "Whether ICMP is allowed; true for a new one if left out")
            .heading("ICMP allowed"),
        Field::boolean(
            "use-dc-ip",
            "Whether to use the IP address of the data center; false for a new one if left out",
        )
        .heading("Use data center IP"),
        Field::read_only("anycast-ip")
            .heading("Anycast IP")
            .only_if_there(),
        Field::read_only("created-time"),
        Field::read_only("updated-time"),
    ])
    // The flags for one FQDN become an entry of `spec`, in which the SDK takes anything.
    .untyped("/fqdn")
    .untyped("/tcp_port")
    .untyped("/udp_port")
    .untyped("/probe_type")
    .untyped("/probe_port")
    .untyped("/spec")
    .refers_to_several("/group", connector_groups::connector_groups())
    .filters([flags::field_filter()])
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let options = options(&query, offset)?;
        let list = client.applications().list(&options, None).await?;
        let (items, more) = page(list, offset)?;
        let items: Vec<_> = items.into_iter().map(WithGroups).collect();
        Ok::<_, Failure>((items, more))
    })
    .get(async |client, id| client.applications().get(&id, None).await.map(WithGroups))
    .create(async |client, body: WithGroups<ZtnaApplicationCreate>| {
        client.applications().create(&body.0, None).await
    })
    .replace(async |client, found, body: WithGroups<ZtnaApplication>| {
        client.applications().update(&found.id, &body.0, None).await
    })
    .delete(async |client, found| client.applications().delete(&found.id, None).await)
    .finds_new_by_name()
    .deletion_only_requested("`applications list` shows whether it is still there")
    .settle(settle)
    .prepare(|body, _| check_lengths(body))
    .settle_after(settle_after)
    .saved_note(|item| {
        let entries = item["spec"].as_array().into_iter().flatten();
        let portless = entries.filter(|entry| has_no_port(entry));
        let portless: Vec<&str> = portless.filter_map(|entry| entry["fqdn"].as_str()).collect();
        defaults(item, "application", &portless)
    })
    .create_note(
        "The service turns a new application off unless `--app-enabled true` is given, and allows ICMP unless \
         `--icmp-allowed false` is. Without a TCP and a UDP port, the service takes TCP 443. The answer of the service \
         has no ID, so scm looks for the new application by its name, and fails if it cannot tell which one is new.",
    )
    .change_help(
        "The vendor calls the FQDN read-only, so a file has to have the same FQDNs in `spec` as the application. Their \
         ports and probes can change, only in a file. `--group` and `group` are the whole list.",
    )
    .hand_written(filter_values_command(), |program, matches| {
        filter_values(program, matches, async |client, options| {
            client.applications().filters(&options, None).await
        })
    })
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    settle_common(before, after, given, &KNOWN)?;
    if before.is_null() {
        put_flags_into_spec(after)?;
    }
    check_spec(before, after)?;
    if !before.is_null() && in_full(before) == in_full(after) {
        after["spec"] = before["spec"].clone();
    }
    Ok(())
}

/// The entries of `spec` with the port that the service takes for one without. Their order says nothing.
fn in_full(item: &Value) -> Vec<Value> {
    let mut entries = item["spec"].as_array().cloned().unwrap_or_default();
    for entry in &mut entries {
        if let Some(fields) = entry.as_object_mut() {
            fields.retain(|_, value| !is_nothing(value));
            if has_no_port(entry) {
                entry["tcp_port"] = PORT.into();
            }
        }
    }
    sort(&mut entries);
    entries
}

fn sort(entries: &mut [Value]) {
    entries.sort_by_key(|entry| entry["fqdn"].to_string());
}

/// The service may also send the FQDNs in another order than it got them, and fills in their ports.
fn settle_after(before: &mut Value, result: &mut Value, now: &mut Value) {
    settle_common_after(before, result, now);
    for item in [&mut *before, &mut *result, &mut *now] {
        if let Some(entries) = item.get_mut("spec").and_then(Value::as_array_mut) {
            sort(entries);
        }
    }
    if before.is_null() {
        return;
    }
    let asked = result.get_mut("spec").and_then(Value::as_array_mut);
    let has = now["spec"].as_array().into_iter().flatten();
    for (asked, has) in asked.into_iter().flatten().zip(has) {
        accept_port(asked, has);
        if let Some(fields) = asked.as_object_mut() {
            // Or a port that nobody asked for would count as one that the service may add.
            for port in ["tcp_port", "udp_port"] {
                fields.entry(port).or_insert(Value::Null);
            }
        }
    }
}

/// The flags for one FQDN make the only entry of `spec`.
fn put_flags_into_spec(body: &mut Value) -> Result<(), Error> {
    let Some(fields) = body.as_object_mut() else {
        return Ok(());
    };
    let fqdn = fields.remove("fqdn");
    let rest = OF_ENTRY
        .iter()
        .filter_map(|name| fields.remove_entry(*name));
    let mut entry: Map<String, Value> = rest.collect();
    match fqdn {
        Some(fqdn) => {
            entry.insert("fqdn".into(), fqdn);
            fields.insert("spec".into(), vec![Value::Object(entry)].into());
            Ok(())
        }
        None => match entry.keys().next() {
            Some(name) => Err(Error::Operational(format!(
                "`{name}` belongs into an entry of `spec`"
            ))),
            None => Ok(()),
        },
    }
}

/// Checks what the item does not have already, and that a change leaves the FQDNs as they are.
fn check_spec(before: &Value, after: &Value) -> Result<(), Error> {
    let wrong = |why: String| Err(Error::Operational(why));
    if !before.is_null() && before["spec"] == after["spec"] {
        return Ok(());
    }
    let entries = |item: &Value| item["spec"].as_array().cloned().unwrap_or_default();
    let (had, has) = (entries(before), entries(after));
    let fqdns = |entries: &[Value]| {
        let fqdns = entries.iter().map(|entry| entry["fqdn"].to_string());
        let mut fqdns: Vec<String> = fqdns.collect();
        fqdns.sort_unstable();
        fqdns
    };
    if !before.is_null() && fqdns(&had) != fqdns(&has) {
        return wrong(
            "`spec` has other FQDNs than the application, and only `create` can set them; make another application"
                .into(),
        );
    }
    if has.is_empty() {
        return wrong("`spec` must not be empty, and is a list".into());
    }
    for entry in has.iter().filter(|entry| !had.contains(entry)) {
        let fqdn = entry["fqdn"].as_str().unwrap_or_default();
        let (Some(fields), false) = (entry.as_object(), fqdn.trim().is_empty()) else {
            return wrong("each entry of `spec` needs an `fqdn`".into());
        };
        let had = had.iter().find(|had| had["fqdn"] == entry["fqdn"]);
        for (name, value) in fields {
            if had.is_some_and(|had| had.get(name) == Some(value)) || value.is_null() {
                continue;
            }
            if name != "fqdn" && !OF_ENTRY.contains(&name.as_str()) {
                return wrong(format!(
                    "an entry of `spec` has `{name}`, which scm does not know"
                ));
            }
            let Some(text) = value.as_str() else {
                return wrong(format!("`{name}` in `spec` must be text; put it in quotes"));
            };
            if name == "probe_type" && !PROBE_TYPES.contains(&text) {
                return wrong(format!(
                    "`probe_type` in `spec` must be `{}`",
                    PROBE_TYPES.join("` or `")
                ));
            }
        }
    }
    Ok(())
}
