use clap::Command;
use scm_sdk::prisma_access::ztna::{ZtnaClient, ZtnaConnectorQuiesce};
use serde_json::Value;

use super::connector_groups::connector_groups;
use super::upgrades::{self, Kind};
use super::{
    PAGE, check_lengths, filter_values, filter_values_command, hide_tokens, keep_only, options,
    page, refuse_unknown, resource, with_tokens,
};
use crate::error::Error;
use crate::flags;
use crate::output::Column;
use crate::resource::{Failure, Field, IdForm, Identity, Names, Resource, Shows};

/// What a file can have, because a request takes it or an export shows it. A change takes only the description.
const TAKEN: [&str; 4] = ["oid", "name", "description", "group"];
/// What the service sets itself, by the vendor's document.
const SET_BY_SERVICE: [&str; 24] = [
    "created_time",
    "updated_time",
    "cgnx_sw_version",
    "cgnx_vion_ip",
    "cgnx_location",
    "cidr",
    "local_ip",
    "sc_id",
    "sc_name",
    "token_active",
    "token_secret",
    "state_bits",
    "flags",
    "error",
    "cgnx_scheduled_sw_version",
    "cgnx_scheduled_download",
    "cgnx_scheduled_upgrade",
    "cgnx_upgrade_state",
    "cgnx_upgrade_description",
    "cgnx_upgrade_failure_info",
    "cgnx_upgrade_download_percent",
    "cgnx_upgrade_retry_count",
    "cgnx_upgrade_status_last_updated",
    "status",
];

const ABOUT: &str = concat!(
    super::note!(),
    "\n\nA connector is a machine of yours that connects Prisma Access with private applications. By the vendor's \
     document only `list` shows its status, such as whether its tunnel is up. scm never shows `token_secret` and \
     `token_active`: if a connector needs one of them to start, look for it in the web interface."
);

const MODE: &[Column] = &[Column::new("Mode", "/mode")];
/// The vendor documents any text. These two are the ones that prisma-airs-cli names.
const QUIESCED: &str = "QUIESCE";
const ACTIVE: &str = "ACTIVE";
const LOOK: &str = "`connectors show-state` shows its mode";

pub(super) fn connectors() -> Resource<ZtnaClient> {
    let resource = resource(
        Names {
            name: "connectors",
            one: "connector",
            about: "Connectors",
        },
        Identity::id(IdForm::Any, "/oid")
            .named("/name")
            .name_is_fixed(),
    )
    .help_note(ABOUT)
    .fields([
        Field::text(
            "description",
            "What the connector is for, in at most 64 characters",
        )
        .in_list(),
        Field::text(
            "connector-group",
            "The connector group that it belongs to: its name or ID",
        )
        .at("/group")
        .heading("Connector group")
        .required()
        .only_on_create()
        .in_list(),
        Field::read_only("tunnel-up")
            .at("/flags/tunnel_up")
            .only_if_there()
            .in_list(),
        Field::read_only("control-plane-up")
            .at("/flags/control_plane_up")
            .only_if_there()
            .in_list(),
        Field::read_only("software-version")
            .at("/cgnx_sw_version")
            .only_if_there()
            .in_list(),
        Field::read_only("created-time").only_if_there(),
        Field::read_only("updated-time").only_if_there(),
    ]);
    let resource = with_tokens(resource)
        .refers_to("/group", connector_groups())
        .filters([flags::field_filter()])
        .list_by_offset_checked(PAGE, async |client, query, offset| {
            let options = options(&query, offset)?;
            let connectors = client.connectors().list(&options, None).await?;
            Ok::<_, Failure>(page(connectors, offset)?)
        })
        .get(async |client, id| client.connectors().get(&id, None).await)
        .create(async |client, body| client.connectors().create(&body, None).await)
        .replace(async |client, found, body| {
            client.connectors().update(&found.id, &body, None).await
        })
        .delete(async |client, found| client.connectors().delete(&found.id, None).await)
        .finds_new_by_name()
        .deletion_only_requested("`connectors list` shows whether it is still there")
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which nothing goes through it any more; nobody has tried what happens to its open sessions"
                    .into(),
            ))
        })
        .settle(|before, _, given| refuse_unknown(before, given, &TAKEN, &SET_BY_SERVICE))
        .prepare(|body, _| {
            keep_only(body, &TAKEN);
            check_lengths(body)?;
            // The SDK takes null only in a change, which has no name.
            if let Some(fields) = body.as_object_mut()
                && fields.contains_key("name")
            {
                fields.retain(|_, value| !value.is_null());
            }
            Ok(())
        })
        .settle_after(|before, result, now| {
            for connector in [before, result, now] {
                keep_only(connector, &TAKEN);
            }
        })
        .settle_export(|connector| keep_only(connector, &TAKEN))
        .create_note(
            "Only the description can change later. The answer of the service has no ID, so scm looks for the new \
             connector by its name, and fails if it cannot tell which one is new.",
        )
        .change_help(
            "Only the description can change. The vendor calls the name and the connector group read-only.",
        )
        .export_note(
            "The file has only what `create` takes, and the ID: nothing of the status, and no token. The connector \
             group is there with its ID, which another tenant does not have.",
        );
    upgrades::add(with_modes(resource), Kind::Connector).hand_written(
        filter_values_command(),
        |program, matches| {
            filter_values(program, matches, async |client, options| {
                client.connectors().filters(&options, None).await
            })
        },
    )
}

fn with_modes(resource: Resource<ZtnaClient>) -> Resource<ZtnaClient> {
    const HELP: &str = concat!(
        super::note!(),
        "\n\nThe service only says that it took the request, and the vendor's document does not say which modes there \
         are. scm sends the words that prisma-airs-cli names, `QUIESCE` and `ACTIVE`. Look with `show-state` \
         afterwards."
    );
    resource
        .action(
            Command::new("quiesce")
                .about("Take traffic away from one connector")
                .args([flags::force(), flags::dry_run()])
                .after_help(HELP),
            Shows::Item,
            async |client, found, _| set_mode(&client, &found.id, QUIESCED).await,
        )
        .plan("quiesce", |connector, _| {
            Ok(format!(
                "{}, which takes traffic away from it; nobody has tried what happens to its open sessions",
                Kind::Connector.label(connector)
            ))
        })
        .only_requested("quiesce", LOOK)
        .action(
            Command::new("activate")
                .about("Let one connector that was quiesced work again")
                .arg(flags::dry_run())
                .after_help(HELP),
            Shows::Item,
            async |client, found, _| set_mode(&client, &found.id, ACTIVE).await,
        )
        .only_requested("activate", LOOK)
        .action(
            Command::new("show-state")
                .about("Show the mode of one connector, such as whether it is quiesced")
                .after_help(super::note!()),
            Shows::Other(MODE),
            async |client, found, _| {
                let state = client.connectors().get_quiesce(&found.id, None).await?;
                let mut state = upgrades::to_value(state)?;
                hide_tokens(&mut state);
                Ok(state)
            },
        )
}

/// One request, which is never repeated.
async fn set_mode(client: &ZtnaClient, id: &str, mode: &str) -> Result<Value, Error> {
    let body = ZtnaConnectorQuiesce::new(mode);
    let answer = client.connectors().set_quiesce(id, &body, None).await;
    answer.map_err(|error| {
        Error::from(error).with_advice("look with `connectors show-state` before you try again")
    })?;
    Ok(Value::Null)
}
