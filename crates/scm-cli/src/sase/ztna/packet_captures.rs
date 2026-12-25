//! `packet-captures`. The SDK and the vendor's document disagree on `message` in an answer and on `port` in a request
//! (decision C8). So `scm` asks without the SDK's types, shows `message` in either form, and has no flag for the port.

use std::net::Ipv4Addr;

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgMatches, Command, value_parser};
use scm_sdk::prisma_access::ztna::ZtnaClient;
use scm_sdk::{Error as SdkError, ErrorKind, RawRequest, Result as SdkResult};
use serde_json::{Map, Value};

use super::NOT_TRIED;
use super::diagnostic_files::{
    CONNECTORS, Connector, Kind, connector_flag, download, download_command, files, look, note,
    on_connector, stop_command, stop_path, unsure,
};
use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::HIDDEN;
use crate::resource::{Resource, hide_in_addresses};
use crate::shortcut::Program;

const KIND: Kind = Kind {
    name: "packet-captures",
    one: "packet capture",
    about: "Packet captures of a connector",
    path: "pcaps",
    help: concat!(
        note!(),
        "\n\nA capture has the traffic of users in it. It changes no configuration. There is no flag for the port, \
         because the SDK and the vendor's document describe it in different ways."
    ),
    has: "the traffic of users in it",
};

/// What the vendor calls a success. HTTP 200 also comes with `CDBG_ERROR`.
const OK: &str = "CDBG_OK";

const ANSWER: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Status", "/status"),
    Column::new("Message", "/message"),
];

/// The flags of `start` that the request has under the same name.
const SENT: [&str; 2] = ["interface", "protocol"];

pub(super) fn packet_captures() -> Resource<Connector> {
    files(KIND)
        .hand_written(start_command(), start)
        .hand_written(
            stop_command("Stop a packet capture that is in progress").args([
                flags::item(),
                connector_flag(),
                flags::region(),
            ]),
            stop,
        )
        .hand_written(
            download_command("Download a packet capture to a new file", KIND),
            |program, matches| download(program, matches, KIND),
        )
}

fn start_command() -> Command {
    let choice = |name: &'static str, value_name: &'static str, values: &'static [&'static str]| {
        Arg::new(name)
            .long(name)
            .value_name(value_name)
            .value_parser(PossibleValuesParser::new(values))
    };
    Command::new("start")
        .about("Start a packet capture at a connector")
        .args([
            connector_flag(),
            flags::region(),
            choice(
                "interface",
                "INTERFACE",
                &["internal", "external", "tunnel"],
            )
            .required(true)
            .help("The interface of the connector to capture at"),
            Arg::new("host")
                .long("host")
                .value_name("IPV4")
                .value_parser(value_parser!(Ipv4Addr))
                .help("Capture only the traffic of this IPv4 address"),
            choice("protocol", "PROTOCOL", &["TCP", "UDP", "ICMP", "ARP"])
                .help("Capture only this protocol"),
        ])
        .after_help(format!(
            "`packet-captures stop` ends the capture. Whether the connector also ends it by itself is not known. If the \
             answer is lost, scm does not send the request again.\n\nThere is no flag for \
             the port, because the SDK and the vendor's document describe it in different ways. The message in the \
             answer can be a number or a text, for the same reason. What may be a secret in it is hidden.\n\n{NOT_TRIED}"
        ))
}

fn start(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let mut body = Map::new();
    for flag in SENT {
        if let Some(value) = matches.get_one::<String>(flag) {
            body.insert(flag.into(), value.as_str().into());
        }
    }
    if let Some(host) = matches.get_one::<Ipv4Addr>("host") {
        body.insert("host".into(), host.to_string().into());
    }
    let answer = on_connector(program, matches, async |Connector { client, id }| {
        let limit = client.client().limits().max_request_bytes;
        let request = post(CONNECTORS)?
            .segment(&id)?
            .segment(KIND.path)?
            .json_value(&body.into(), limit)?;
        send(&client, request).await
    })?;
    show(matches, &answer)?;
    if answer["id"].as_str().is_none_or(str::is_empty) {
        return Err(Error::Operational(format!(
            "the capture was started, but the service sent no ID for it; look for it with {}",
            look(KIND)
        )));
    }
    Output::new(&Globals::from_matches(matches)).status(
        "the capture was started; `packet-captures stop <ID> --connector <CONNECTOR>` stops it",
    );
    Ok(())
}

fn stop(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let answer = files(KIND).on_items(program, matches, async |connector, found| {
        let id = found.first().and_then(|file| file["id"].as_str());
        let path = stop_path(&connector.id, KIND, id.unwrap_or_default())?;
        send(&connector.client, post(&path)?).await
    })?;
    show(matches, &answer)?;
    Output::new(&Globals::from_matches(matches)).status(&format!(
        "asked the service to stop the capture; {} shows its state",
        look(KIND)
    ));
    Ok(())
}

fn post(path: &str) -> SdkResult<RawRequest> {
    let method = "POST".parse();
    let method = method.map_err(|_| SdkError::new(ErrorKind::Configuration))?;
    Ok(RawRequest::new(method, path))
}

async fn send(client: &ZtnaClient, request: RawRequest) -> Result<Value, Error> {
    let answer = client.client().send_json(request, None).await;
    answer.map_err(|error| unsure(KIND, Error::of_ztna(error)))
}

/// Shows the answer, and fails if it does not say that the connector did what was asked. Nobody knows what else a
/// service may put in it, so only a number and a text are shown, and of an answer in another form nothing.
fn show(matches: &ArgMatches, answer: &Value) -> Result<(), Error> {
    if let Some(fields) = answer.as_object() {
        let fields = fields.iter().map(|(name, value)| {
            let is_known = ["id", "status", "message"].contains(&name.as_str());
            let shown = match value {
                Value::Null => Value::Null,
                Value::Number(_) if is_known => value.clone(),
                Value::String(text) if is_known => hide_in_addresses(text).into(),
                _ => HIDDEN.into(),
            };
            (name.clone(), shown)
        });
        let shown = Value::Object(fields.collect());
        Output::new(&Globals::from_matches(matches)).item(ANSWER, &shown)?;
    }
    if answer["status"] == OK {
        return Ok(());
    }
    Err(Error::Operational(format!(
        "the answer does not have the status {OK}, so the connector may not have done it; look with {}",
        look(KIND)
    )))
}
