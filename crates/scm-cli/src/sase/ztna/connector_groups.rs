use clap::{ArgMatches, Command};
use scm_sdk::Result as SdkResult;
use scm_sdk::prisma_access::ztna::{
    ZtnaClient, ZtnaConnectorGroupsClient, ZtnaListOptions, ZtnaResource,
};
use serde_json::Value;

use super::{
    NOT_TRIED, PAGE, check_lengths, filter_values, filter_values_command, options, page, page_in,
    resource, with_tokens,
};
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{Entries, Failure, Field, IdForm, Identity, Names, Resource};

/// What a file can have as well, because `get` and an export show it.
const ID: &str = "oid";
/// What a request takes, by the vendor's document. A change takes only what it does not call read-only: the description
/// and the project.
const TAKEN: [&str; 6] = [
    "name",
    "description",
    "is_autoscale",
    "preserve_user_id",
    "is_ngfw",
    "pba_project_name",
];
/// What the service sets itself.
const SET_BY_SERVICE: [&str; 11] = [
    "created_time",
    "updated_time",
    "counts",
    "pa_region",
    "anycast_ip",
    "sw_version",
    "user_id_ip",
    "user_id_port",
    "token_secret",
    "token_active",
    "status",
];

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nA connector group has the connectors that lead to the applications, subnets and wildcards in it. \
     Only `list` shows how many of them there are, the region of Prisma Access and the version of the \
     software. scm never shows `token_secret` and `token_active`: if a connector needs one of them to \
     start, look for it in the web interface."
);

pub(super) fn connector_groups() -> Resource<ZtnaClient> {
    let resource = resource(
        Names {
            name: "connector-groups",
            one: "connector group",
            about: "Connector groups",
        },
        Identity::id(IdForm::Any, "/oid")
            .named("/name")
            .name_is_fixed(),
    )
    .help_note(ABOUT)
    .fields([
        Field::text("description", "What the group is for, in at most 64 characters").in_list(),
        Field::boolean("autoscale", "Whether the group is autoscaled; false if left out")
            .at("/is_autoscale")
            .heading("Autoscale")
            .only_on_create()
            .in_list(),
        Field::boolean(
            "preserve-user-id",
            "Whether to preserve the user ID; false if left out",
        )
        .heading("Preserve user ID")
        .only_on_create(),
        Field::boolean(
            "ngfw",
            "Whether it is a group of NGFW connectors and not of ZTNA connectors; false if left out",
        )
        .at("/is_ngfw")
        .heading("NGFW")
        .only_on_create()
        .in_list(),
        Field::text(
            "pba-project-name",
            "The DPA project of the group, which only a tenant with DPA takes, and needs",
        )
        .heading("DPA project")
        .only_if_there(),
        Field::read_only("pa-region")
            .heading("Region")
            .only_if_there()
            .in_list(),
        Field::read_only("sw-version")
            .heading("Software version")
            .only_if_there()
            .in_list(),
        Field::read_only("anycast-ip")
            .heading("Anycast IP")
            .only_if_there(),
        Field::read_only("user-id-ip").only_in_json(),
        Field::read_only("user-id-port").only_in_json(),
        Field::read_only("counts").only_in_json(),
        Field::read_only("status").only_in_json(),
        Field::read_only("created-time"),
        Field::read_only("updated-time"),
    ]);
    let resource = with_tokens(resource)
        .filters([flags::field_filter()])
        .list_by_offset_checked(PAGE, async |client, query, offset| {
            let options = options(&query, offset)?;
            let groups = client.connector_groups().list(&options, None).await?;
            Ok::<_, Failure>(page(groups, offset)?)
        })
        .get(async |client, id| client.connector_groups().get(&id, None).await)
        .create(async |client, body| client.connector_groups().create(&body, None).await)
        .replace(async |client, found, body| {
            let groups = client.connector_groups();
            groups.update(&found.id, &body, None).await
        })
        .delete(async |client, found| client.connector_groups().delete(&found.id, None).await)
        .skips_in_item_lists()
        .finds_new_by_name()
        .deletion_only_requested("`connector-groups list` shows whether it is still there")
        .delete_warning(async |_, found| Ok(Some(what_goes(&found.item))))
        .settle(refuse_unknown)
        .prepare(prepare)
        .settle_after(|before, result, now| {
            for group in [before, result, now] {
                keep_known(group);
            }
        })
        .settle_export(keep_known)
        .create_note(
            "Only the description and the DPA project can change later. The answer of the service has no ID, so scm \
             looks for the new group by its name, and fails if it cannot tell which one is new.",
        )
        .change_help(
            "Only the description and the DPA project can change. The vendor calls the name and the other fields \
             read-only.",
        )
        .export_note(
            "The file has only what `create` takes, and the ID: nothing of the status, and no token.",
        );
    let resource = list_in(
        resource,
        "connectors",
        list_command(
            "list-connectors",
            "List the connectors of one connector group",
        ),
        |_, _| Ok(entries("/oid", CONNECTORS)),
        async |groups, id, options| groups.list_connectors(&id, &options, None).await,
    );
    let resource = list_in(
        resource,
        "applications",
        list_command(
            "list-applications",
            "List the applications of one connector group",
        ),
        |_, _| Ok(entries("/oid", APPLICATIONS)),
        async |groups, id, options| groups.list_applications(&id, &options, None).await,
    );
    let resource = list_in(
        resource,
        "subnets",
        list_command("list-subnets", "List the subnets of one connector group"),
        |_, _| Ok(entries("/oid", SUBNETS)),
        async |groups, id, options| groups.list_subnets(&id, &options, None).await,
    );
    let resource = list_in(
        resource,
        "wildcards",
        list_command(
            "list-wildcards",
            "List the wildcards of one connector group",
        ),
        // Only a wildcard has its ID there.
        |_, _| Ok(entries("/id", WILDCARDS)),
        async |groups, id, options| groups.list_wildcards(&id, &options, None).await,
    );
    resource.hand_written(
        filter_values_command("List the fields that `--filter` takes, or the values of one"),
        |program, matches| {
            filter_values(program, matches, async |client, options| {
                let values = client.connector_groups().filters(&options, None).await?;
                Ok(values
                    .iter()
                    .map(|value| value.as_value().clone())
                    .collect())
            })
        },
    )
}

const NAME: Column = Column::new("Name", "/name");
const DESCRIPTION: Column = Column::new("Description", "/description");
const ENABLED: Column = Column::new("Enabled", "/app_enabled");
const OID: Column = Column::new("ID", "/oid");

const CONNECTORS: &[Column] = &[
    NAME,
    DESCRIPTION,
    Column::new("Tunnel up", "/flags/tunnel_up"),
    Column::new("Control plane up", "/flags/control_plane_up"),
    OID,
];
const APPLICATIONS: &[Column] = &[NAME, DESCRIPTION, ENABLED, OID];
const SUBNETS: &[Column] = &[
    NAME,
    Column::new("Subnets", "/ip_subnets"),
    DESCRIPTION,
    ENABLED,
    OID,
];
const WILDCARDS: &[Column] = &[
    NAME,
    Column::new("FQDN", "/fqdn"),
    DESCRIPTION,
    ENABLED,
    Column::new("ID", "/id"),
];

fn entries(key: &'static str, columns: &'static [Column]) -> Entries {
    Entries {
        key,
        told_apart_by: &[],
        columns,
    }
}

fn list_command(name: &'static str, about: &'static str) -> Command {
    let filter = flags::field_filter().help("Show only those whose field has exactly this value");
    Command::new(name)
        .about(about)
        .arg(filter)
        .after_help(NOT_TRIED)
}

/// Adds `command`, which lists what an answer has in `list` beside the group. The vendor documents no offset for it, but
/// a total: `scm` applies `--offset` itself, asks for the next page if there is more, and fails if the same one comes again.
fn list_in(
    resource: Resource<ZtnaClient>,
    list: &'static str,
    command: Command,
    entries: fn(&Value, &ArgMatches) -> Result<Entries, Error>,
    call: impl AsyncFn(ZtnaConnectorGroupsClient, String, ZtnaListOptions) -> SdkResult<ZtnaResource>
    + 'static,
) -> Resource<ZtnaClient> {
    resource.item_list_by_offset(
        command,
        entries,
        PAGE,
        async move |client, group, query, offset| {
            let options = options(&query, offset)?;
            let answer = call(client.connector_groups(), group.id, options).await?;
            page_in(&answer, list, offset)
        },
    )
}

/// What the question of `delete` says of the group. The list has the numbers.
fn what_goes(group: &Value) -> String {
    let counts = [
        ("connectors", "connector"),
        ("applications", "application"),
        ("ipsubnets", "subnet"),
        ("wildcards", "wildcard"),
    ];
    let counts = counts.map(|(at, one)| {
        let count = group["counts"][at].as_u64()?;
        Some(format!(
            "{count} {one}{}",
            if count == 1 { "" } else { "s" }
        ))
    });
    let has = match counts {
        [
            Some(connectors),
            Some(applications),
            Some(subnets),
            Some(wildcards),
        ] => {
            format!("has {connectors}, {applications}, {subnets} and {wildcards}")
        }
        _ => "can have connectors, applications, subnets and wildcards".into(),
    };
    format!("which {has}; nobody has tried what happens to them")
}

/// A field that no request takes could be a misspelled one. What the service itself has in the group is none.
fn refuse_unknown(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    let is_known =
        |name: &str| name == ID || TAKEN.contains(&name) || SET_BY_SERVICE.contains(&name);
    let mut fields = given.as_object().into_iter().flatten();
    if fields.all(|(name, value)| is_known(name) || before.get(name) == Some(value)) {
        return Ok(());
    }
    let taken = TAKEN.map(|name| format!("`{name}`"));
    Err(Error::Operational(format!(
        "it has a field that scm does not know; it takes {}",
        taken.join(", ")
    )))
}

/// Leaves only what a request takes. In a change, `scm` has taken the name and the rest of a new group out already.
fn prepare(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    keep_known(body);
    check_lengths(body)?;
    // The SDK takes null only in a change.
    if let Some(fields) = body.as_object_mut()
        && fields.contains_key("name")
    {
        fields.retain(|_, value| !value.is_null());
    }
    Ok(())
}

/// The status moves on by itself, and has the tokens.
fn keep_known(group: &mut Value) {
    if let Some(fields) = group.as_object_mut() {
        fields.retain(|name, _| name == ID || TAKEN.contains(&name.as_str()));
    }
}
