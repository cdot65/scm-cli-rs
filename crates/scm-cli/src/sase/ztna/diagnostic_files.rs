//! What `packet-captures` and `tech-support-files` have in common: files that one connector makes of itself. They have
//! the traffic of users or the state of the connector in them, so one goes only to a new private file.

use std::path::PathBuf;
use std::time::Duration;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgMatches, Command};
use scm_sdk::prisma_access::ztna::ZtnaClient;
use scm_sdk::{Client, Error as SdkError, ErrorKind, RawRequest, RequestOptions};
use serde::de::IgnoredAny;
use serde_json::Value;

use super::{NOT_TRIED, PAGE, options, page, with_tokens};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::Output;
use crate::resource::{Failure, Field, IdForm, Identity, More, Names, NewFile, Resource};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

pub(super) const CONNECTORS: &str = "/sse/connector/v2.0/api/connectors";

/// The most bytes in a file. Nobody knows how large one can be, and the SDK holds all of it in memory.
const LARGEST: usize = 512 * 1024 * 1024;

/// How long a download may take. Other requests have less, which is not enough for a large one.
const DOWNLOAD_TIME: Duration = Duration::from_secs(15 * 60);

/// The state of a file that is not whole yet, by the vendor's document.
const IN_PROGRESS: &str = "inprogress";

/// What the help of both resources begins with.
macro_rules! note {
    () => {
        "\
Nobody has tried this with a real tenant yet, neither to read nor to start something.

`--connector` takes the name or the ID of a connector, as `connector-groups list-connectors` shows them. scm looks \
for it in the region of the registered tenant, which `scm tenant update <name> --region <region>` sets, or in the one \
of `--region`. Without either it stops. The requests for the files themselves do not name a region, because the \
vendor's document has none there. Whether they reach the right one is not known."
    };
}
pub(super) use note;

/// The client, and the ID of the connector.
pub(super) struct Connector {
    pub(super) client: ZtnaClient,
    pub(super) id: String,
}

/// One of the two kinds of file.
#[derive(Clone, Copy)]
pub(super) struct Kind {
    pub(super) name: &'static str,
    pub(super) one: &'static str,
    pub(super) about: &'static str,
    /// Its name in the path.
    pub(super) path: &'static str,
    pub(super) help: &'static str,
    /// What is in a file, to say why it is private.
    pub(super) has: &'static str,
}

/// The connectors, only to find the one that is meant.
pub(super) fn connectors() -> Resource<ZtnaClient> {
    let connectors = Resource::new(
        Names {
            name: "connectors",
            one: "connector",
            about: "Connectors",
        },
        Identity::id(IdForm::Any, "/oid").named("/name"),
        Service::Sase,
        ZtnaClient::new,
    )
    .region_of_tenant(ZtnaClient::with_region)
    .list_by_offset_checked(PAGE, async |client, query, offset| {
        let options = options(&query, offset)?;
        let connectors = client.connectors().list(&options, None).await?;
        Ok::<_, Failure>(page(connectors, offset)?)
    });
    with_tokens(connectors)
}

/// The list, which has all that is known of a file.
pub(super) fn files(kind: Kind) -> Resource<Connector> {
    Resource::new(
        Names {
            name: kind.name,
            one: kind.one,
            about: kind.about,
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Sase,
        |client| {
            let (client, id) = (ZtnaClient::new(client)?, String::new());
            Ok(Connector { client, id })
        },
    )
    .region_of_tenant(|Connector { client, id }, region| {
        let client = client.with_region(region)?;
        Ok(Connector { client, id })
    })
    .parent("connector", connectors(), |Connector { client, .. }, id| {
        Ok(Connector { client, id })
    })
    .help_note(kind.help)
    .fields([
        Field::read_only("state").in_list(),
        Field::read_only("date").in_list(),
        Field::read_only("filename").heading("File name").in_list(),
        Field::read_only("filesize").heading("File size").in_list(),
        // The ID of the connector, which `list` adds.
        Field::read_only("connector").only_in_json(),
    ])
    // One could be an address with a token in it.
    .hides_unknown_fields()
    .list_with_total_checked(async move |connector, _| {
        list(connector.client.client(), kind, &connector.id).await
    })
    .without_get()
}

/// Asks without the SDK's client, which makes an empty list of an answer that has none.
pub(super) async fn list(
    client: &Client,
    kind: Kind,
    connector: &str,
) -> Result<(Vec<Value>, More), Failure> {
    let request = RawRequest::read(CONNECTORS)
        .segment(connector)?
        .segment(kind.path)?;
    let answer = client.send_json(request, None).await;
    let mut answer: Value = answer.map_err(Error::of_ztna)?;
    let Value::Array(mut files) = answer["data"].take() else {
        return Err(
            Error::Operational("the service sent an answer without the list".into()).into(),
        );
    };
    // So that whoever finds a file knows its connector too.
    for file in &mut files {
        if let Some(fields) = file.as_object_mut() {
            fields.insert("connector".into(), connector.into());
        }
    }
    // The vendor documents no total, but one that comes counts.
    let more = answer["total"].as_u64().map_or(More::No, More::Total);
    Ok((files, more))
}

/// The end of a path such as `<id>:stop`, which the SDK would encode in a segment. It takes the same IDs.
pub(super) fn stop_path(connector: &str, kind: Kind, id: &str) -> Result<String, Error> {
    let is_plain = |id: &str| {
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte);
        !id.is_empty() && !id.starts_with(['.', '-']) && id.bytes().all(is_allowed)
    };
    if !is_plain(connector) || !is_plain(id) {
        return Err(SdkError::new(ErrorKind::Validation).into());
    }
    Ok(format!("{CONNECTORS}/{connector}/{}/{id}:stop", kind.path))
}

/// How to see what came of a request.
pub(super) fn look(kind: Kind) -> String {
    format!("`{} list --connector <CONNECTOR>`", kind.name)
}

/// The error of a request that starts or stops something, with what to do if the service did act on it.
pub(super) fn unsure(kind: Kind, error: impl Into<Error>) -> Error {
    let advice = format!("look with {} before you try again", look(kind));
    error.into().with_advice(&advice)
}

pub(super) fn connector_flag() -> Arg {
    Arg::new("connector")
        .long("connector")
        .value_name("NAME_OR_ID")
        .value_parser(NonEmptyStringValueParser::new())
        .required(true)
        .help("Name or ID of the connector")
}

fn text<'a>(matches: &'a ArgMatches, flag: &str) -> &'a str {
    matches.get_one::<String>(flag).map_or("", String::as_str)
}

/// Runs `work` with the connector that `--connector` names.
pub(super) fn on_connector<T>(
    program: Program,
    matches: &ArgMatches,
    work: impl AsyncFnOnce(Connector) -> Result<T, Error>,
) -> Result<T, Error> {
    let tenant = Tenant::for_command(program, &Globals::from_matches(matches))?;
    let mut done = None;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let id = connector_id(program, matches, &connection).await?;
        let client = ZtnaClient::new(connection.client(Service::Sase)?)?;
        done = Some(work(Connector { client, id }).await?);
        Ok(())
    })?;
    done.ok_or_else(|| Error::Operational("nothing was done".into()))
}

async fn connector_id(
    program: Program,
    matches: &ArgMatches,
    connection: &Connection,
) -> Result<String, Error> {
    let typed = text(matches, "connector");
    let connectors = connectors();
    let connector = connectors.find(program, matches, connection, None, typed);
    let connector = connector.await?;
    let id = connector["oid"].as_str().map(str::to_owned);
    id.ok_or_else(|| Error::Operational("the service sent the connector without its ID".into()))
}

pub(super) fn stop_command(about: &'static str) -> Command {
    Command::new("stop").about(about).after_help(NOT_TRIED)
}

pub(super) fn download_command(about: &'static str, kind: Kind) -> Command {
    Command::new("download")
        .about(about)
        .args([
            flags::item(),
            connector_flag(),
            flags::region(),
            flags::to_file().required(true),
        ])
        .after_help(format!(
            "The item is the ID, as `list` shows it, and has to be complete or stopped. The file has {}, so it \
             never goes to standard output, only you can read it, and one that is there already is never \
             overwritten. scm takes at most 512 MiB. It follows no redirect and no address in an answer.\n\n\
             {NOT_TRIED}",
            kind.has
        ))
}

pub(super) fn download(program: Program, matches: &ArgMatches, kind: Kind) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    // Clap requires it.
    let path = matches.get_one::<PathBuf>("to-file");
    let mut file = NewFile::for_data(
        path.map_or("-".as_ref(), PathBuf::as_path),
        &format!(
            "this has {}, so it is never written to standard output",
            kind.has
        ),
    )?;
    let tenant = Tenant::for_command(program, &globals)?;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        let found = files(kind)
            .find(program, matches, &connection, None, text(matches, "item"))
            .await?;
        let part = |name: &str| found[name].as_str().unwrap_or_default();
        let (connector, id) = (part("connector"), part("id"));
        let client = connection.client_for_answers_of(Service::Sase, LARGEST)?;
        if found["state"] == IN_PROGRESS {
            return Err(Error::Operational(format!(
                "the {} is still in progress; stop it with `{} stop`, or wait until `list` shows another state",
                kind.one, kind.name
            )));
        }
        let session = client.session();
        let time = RequestOptions::with_timeout(DOWNLOAD_TIME)?;
        let connectors = ZtnaClient::new(client)?.connectors();
        let bytes = if kind.path == "pcaps" {
            connectors.download_pcap(connector, id, Some(&time)).await
        } else {
            connectors
                .download_tech_support_file(connector, id, Some(&time))
                .await
        }?;
        check_file(&bytes)?;
        file.write_unless(&bytes, || session.is_cancelled())
    })?;
    // Only now, so that a signal before this leaves no file.
    file.keep();
    Output::new(&globals).status(&format!(
        "the {} is in the file, which only you can read; it has {}",
        kind.one, kind.has
    ));
    Ok(())
}

/// The vendor does not say what the answer is. An address in it could have a token, and an error could look like a file.
fn check_file(bytes: &[u8]) -> Result<(), Error> {
    if bytes.is_empty() {
        return Err(Error::Operational(
            "the service answered with an empty file".into(),
        ));
    }
    let text = bytes.trim_ascii_start();
    // A log can start with a bracket too, and a number can be a whole file.
    let is_json = text.starts_with(b"{") || text.starts_with(b"[") || text.starts_with(b"\"");
    let is_json = is_json && serde_json::from_slice::<IgnoredAny>(text).is_ok();
    if is_json || text.starts_with(b"http://") || text.starts_with(b"https://") {
        return Err(Error::Operational(
            "the service answered with JSON or an address and not the file; scm does not show or follow it, because \
             it could have a secret in it"
                .into(),
        ));
    }
    Ok(())
}
