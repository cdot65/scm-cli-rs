//! `scm airs redteam channels`: the channels of the network broker. The service has no call that deletes one.

use clap::{Arg, ArgMatches, Command};
use scm_sdk::airs::red_team::models::{CreateChannelRequest, UpdateChannelRequest};
use scm_sdk::airs::red_team::{ChannelListOptions, RedTeamNetworkBrokerClient};
use scm_sdk::data::Patch;
use scm_sdk::{Error as SdkError, ErrorKind};
use serde_json::Value;

use super::{HOST, connect};
use crate::airs::goes_on;
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::output::{Column, Output};
use crate::resource::{Field, IdForm, Identity, Names, Resource, hide_suspects};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

/// What the service takes of a channel.
const TAKEN: [&str; 2] = ["name", "description"];
const LONGEST_NAME: usize = 64;

const STATS: [Column; 7] = [
    Column::new("Online channels", "/online_channels"),
    Column::new("Total channels", "/total_channels"),
    Column::new("Server domain", "/network_channels_server_domain"),
    Column::new("Docker registry", "/docker_registry"),
    Column::new("Docker image", "/docker_image"),
    Column::new("Helm chart", "/helm_chart"),
    Column::new("Client version", "/client_version"),
];

pub(super) fn channels() -> Resource<RedTeamNetworkBrokerClient> {
    Resource::new(
        Names {
            name: "channels",
            one: "channel",
            about: "Channels of the network broker",
        },
        Identity::id(IdForm::Uuid, "/uuid").named("/name"),
        HOST,
        |client| Ok(connect(client)?.network_broker()),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("last-online-at").in_list(),
        Field::read_only("connected-clients-count").heading("Connected clients"),
        Field::read_only("outdated-clients-count").heading("Outdated clients"),
        Field::read_only("features"),
        Field::read_only("added-by"),
        Field::read_only("created-at"),
        Field::read_only("updated-at"),
    ])
    .create_note("A channel cannot be deleted.")
    .filters([Arg::new("status")
        .long("status")
        .value_name("STATUS")
        .value_parser(["ONLINE", "OFFLINE", "DRAFT"])
        .help("Show only channels with this status")])
    .prepare(prepare)
    .list_by_offset(100, async |client, query, offset| {
        // Never `include_all_if_empty`: the service then sends every channel if none passes the filter.
        let mut page = ChannelListOptions::default();
        (page.skip, page.limit) = (Some(offset), Some(query.size));
        page.status = query.filter("status").into_iter().collect();
        let options = without_response_defaults()?;
        let answer = client.list_channels(&page, Some(&options)).await?;
        // An answer without the list is no empty list.
        let channels = answer.data.into_option();
        let channels = channels.ok_or_else(|| SdkError::new(ErrorKind::Decode))?;
        let total = answer.pagination.into_option().map(|page| page.total_items);
        let total = match total {
            Some(Patch::Value(total)) => Some(total),
            _ => None,
        };
        let more = goes_on(total, offset, channels.len())?;
        Ok((channels, more))
    })
    .get(async |client, id| {
        client
            .get_channel(&id, Some(&without_response_defaults()?))
            .await
    })
    .create(async |client, body: CreateChannelRequest| {
        client
            .create_channel(&body, Some(&without_response_defaults()?))
            .await
    })
    .update(async |client, found, body: UpdateChannelRequest| {
        client
            .update_channel(&found.id, &body, Some(&without_response_defaults()?))
            .await
    })
    .hand_written(
        Command::new("show-stats").about("Show one summary of all channels"),
        show_stats,
    )
}

/// The SDK sends a field that it does not know, and checks the name only with the request. It allows
/// null for the description in an answer, but neither for a new channel nor for a change.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    if body.get("description").is_some_and(Value::is_null) {
        if current.is_some() {
            return Err(Error::Operational(
                "`description` of a channel cannot be changed to null; use an empty text, or leave it out"
                    .to_owned(),
            ));
        }
        if let Some(fields) = body.as_object_mut() {
            fields.remove("description");
        }
    }
    let mut fields = body.as_object().into_iter().flat_map(|body| body.keys());
    if let Some(field) = fields.find(|field| !TAKEN.contains(&field.as_str())) {
        return Err(Error::Operational(format!(
            "the service does not take the field `{field}` of a channel"
        )));
    }
    let name = body["name"].as_str().unwrap_or_default();
    // The SDK counts like this.
    if name.encode_utf16().count() > LONGEST_NAME {
        return Err(Error::Operational(format!(
            "`name` must have at most {LONGEST_NAME} characters, where some, such as an emoji, count twice"
        )));
    }
    Ok(())
}

fn show_stats(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut stats = Value::Null;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let options = without_response_defaults()?;
        let broker = connect(client)?.network_broker();
        let answer = broker.get_channel_stats(Some(&options)).await?;
        stats = serde_json::to_value(answer).map_err(|_| SdkError::new(ErrorKind::Decode))?;
        Ok(())
    })?;
    Output::new(&globals).item(&STATS, &hide_suspects(&stats))
}
