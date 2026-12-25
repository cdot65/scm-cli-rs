use scm_sdk::prisma_access::deployment::BandwidthAllocationsClient;
use scm_sdk::prisma_access::deployment::models::bandwidth_allocations::{
    BandwidthAllocationCreateModel, BandwidthAllocationUpdateModel,
};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::{Map, Value};

use super::{NOT_LIVE, quoted};
use crate::error::Error;
use crate::resource::{Field, Identity, Names, Resource};
use crate::shared::calls::{PAGE, page};
use crate::tenant::Service;

const NODES: &str = "spn_name_list";
/// The most bytes that the SDK takes for the names of all nodes in the request to delete an allocation.
const LONGEST_NODES: usize = 2048;

/// They have no ID, and the request for a change has the name only in its body.
pub(super) fn bandwidth_allocations() -> Resource<BandwidthAllocationsClient> {
    let resource = Resource::new(
        Names {
            name: "bandwidth-allocations",
            one: "bandwidth allocation",
            about: "Bandwidth allocations for remote networks, by compute region",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        BandwidthAllocationsClient::new,
    )
    .fields([
        Field::integer("allocated-bandwidth", "The bandwidth in Mbps")
            .required()
            .in_list(),
        Field::texts("spn-name", "The name of a termination node")
            .at("/spn_name_list")
            .heading("Termination nodes").without_commas()
            .in_list(),
        Field::boolean("qos-enabled", "Whether to use QoS")
            .at("/qos/enabled")
            .heading("QoS enabled"),
        Field::boolean("qos-customized", "Whether QoS is customized")
            .at("/qos/customized")
            .heading("QoS customized"),
        Field::text("qos-profile", "The name of a QoS profile")
            .at("/qos/profile")
            .heading("QoS profile"),
        Field::number("qos-guaranteed-ratio", "The guaranteed ratio of QoS")
            .at("/qos/guaranteed_ratio")
            .heading("QoS guaranteed ratio"),
    ])
    .help_note("The name of an allocation is a compute region, as `locations list` shows it.")
    .change_help(
        "The termination nodes stay if a file does not name any. Remote networks use them, so taking one away can cut \
         off sites, and a message says which ones go.",
    )
    .delete_help(
        "The request names all termination nodes of the allocation. Nobody knows yet whether the service then deletes \
         the whole allocation or only these. scm cannot delete one without nodes: use the web interface.",
    )
    .settle(keep_nodes)
    .prepare(check)
    .difference_note(lost_nodes);
    with_calls(resource)
}

fn with_calls(
    resource: Resource<BandwidthAllocationsClient>,
) -> Resource<BandwidthAllocationsClient> {
    resource
        .list_by_offset_checked(PAGE, async |client, mut query, offset| {
            // The vendor documents no parameter for a name here, so `scm` compares the names itself.
            query.name = None;
            page(&query, offset, async |options| {
                client.list(&options, None).await
            })
            .await
        })
        .create(async |client, body: BandwidthAllocationCreateModel| {
            client.create(&body, None).await
        })
        // Not the SDK's type, which needs the name.
        .replace(async |client, found, body: Map<String, Value>| {
            let body = with_name(&body.into(), &found.id);
            let body: BandwidthAllocationUpdateModel = serde_json::from_value(body)
                .map_err(|_| SdkError::new(ErrorKind::Validation))?;
            client.update(&body, None).await
        })
        .delete_warning_checked(async |_, found| {
            nodes(&found.item)?;
            let names = quoted(&found.item[NODES]).unwrap_or_default();
            Ok(Some(format!(
                "with its termination nodes {names}, so that sites that use them can lose their connection"
            )))
        })
        .delete_checked(async |client, found| {
            let nodes = nodes(&found.item)?;
            Ok(client.delete(&found.id, &nodes, None).await?)
        })
        .delete_note(async |_, _| {
            Ok(Some(
                "nobody knows yet whether this takes the whole allocation or only its termination nodes; \
                 `bandwidth-allocations list` shows what is left"
                    .into(),
            ))
        })
        .done_note(NOT_LIVE)
}

fn with_name(body: &Value, name: &str) -> Value {
    let mut body = body.clone();
    body["name"] = name.into();
    body
}

/// A file for `replace` that says nothing of the nodes would take them all away.
fn keep_nodes(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    if let Some(nodes) = before.get(NODES)
        && given.get(NODES).is_none()
    {
        after[NODES] = nodes.clone();
    }
    Ok(())
}

/// The body of a change has no name yet, because nobody can change it.
fn check(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    let named = with_name(body, "a");
    let checked = serde_json::from_value::<BandwidthAllocationUpdateModel>(named);
    checked.map(drop).map_err(|_| {
        Error::Operational(
            "the definition does not have the fields and types that the service takes".into(),
        )
    })
}

fn lost_nodes(before: &Value, after: &Value) -> Option<String> {
    let left = after[NODES].as_array();
    let gone = before[NODES].as_array()?.iter();
    let gone: Vec<Value> = gone
        .filter(|node| !left.is_some_and(|left| left.contains(node)))
        .cloned()
        .collect();
    let (many, them) = if gone.len() == 1 {
        ("", "it")
    } else {
        ("s", "them")
    };
    let names = quoted(&gone.into())?;
    Some(format!(
        "this takes away the termination node{many} {names}, so that sites that use {them} can lose their connection"
    ))
}

/// The termination nodes as the request to delete an allocation has them: all of them.
fn nodes(allocation: &Value) -> Result<String, Error> {
    let nodes = allocation[NODES].as_array().into_iter().flatten();
    let nodes: Vec<&str> = nodes.filter_map(Value::as_str).collect();
    let refused = |why: &str| Err(Error::Operational(format!("nothing was deleted: {why}")));
    if nodes.is_empty() || nodes.iter().any(|node| node.trim().is_empty()) {
        return refused(
            "the request has to name the termination nodes of the allocation, and the service shows none; use the web \
             interface of Strata Cloud Manager",
        );
    }
    if nodes.iter().any(|node| node.contains(',')) {
        return refused(
            "a termination node of the allocation has a comma in its name, which the request cannot say; use the web \
             interface of Strata Cloud Manager",
        );
    }
    let nodes = nodes.join(",");
    if nodes.contains(char::is_control) {
        return refused(
            "a termination node of the allocation has a control character in its name, which the request cannot say; \
             use the web interface of Strata Cloud Manager",
        );
    }
    if nodes.len() > LONGEST_NODES {
        return refused(
            "the names of the termination nodes of the allocation are too long for one request; use the web interface \
             of Strata Cloud Manager",
        );
    }
    Ok(nodes)
}
