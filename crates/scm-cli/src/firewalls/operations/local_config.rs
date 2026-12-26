//! `operations local-config`: the configurations that the service has saved of one firewall. One can have password
//! hashes and keys in it, so it goes only to a new file, and nothing else says anything of what is in it.

use std::path::PathBuf;
use std::time::Duration;

use clap::{ArgMatches, Command};
use scm_sdk::strata::operations::LocalConfigClient;
use scm_sdk::strata::operations::models::local_config::LocalConfigVersionModel;
use scm_sdk::{Client, RawRequest, RequestOptions};
use serde::{Deserialize, Serialize, Serializer, ser};

use super::{check_serial, text};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::Output;
use crate::resource::{
    ContainerKind, Failure, Field, IdForm, Identity, More, Names, NewFile, Resource,
};
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};
use crate::{flags, runtime};

/// The most bytes in a configuration. Nobody knows how large one can be.
const LARGEST: usize = 256 * 1024 * 1024;

/// How long a download may take. Other requests have less, which is not enough for a large one.
const DOWNLOAD_TIME: Duration = Duration::from_secs(15 * 60);

const NOTE: &str = "\
`--device` takes the serial number of one firewall, with 14 or 15 digits. The ID of a version is what `download` \
takes, and not its local version.\n\n\
`list` was tried with a real firewall. Nobody has tried `download` with one yet.";

const EMPTY: &str = "the service has no saved configurations of this firewall, or does not know the serial \
                     number; it answers the same for both";

/// A version that also has the firewall that it is of in `device`, where other items have theirs.
#[derive(Deserialize)]
#[serde(transparent)]
struct Version(LocalConfigVersionModel);

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut version = serde_json::to_value(&self.0).map_err(ser::Error::custom)?;
        version["device"] = self.0.serial.as_str().into();
        version.serialize(serializer)
    }
}

pub(super) fn local_config() -> Resource<Client> {
    Resource::new(
        Names {
            name: "local-config",
            one: "saved configuration",
            about: "Saved configurations of a firewall",
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Strata,
        Ok,
    )
    .help_note(NOTE)
    .containers(&[ContainerKind::Device])
    // `Version` adds it.
    .untyped("/device")
    .fields([
        Field::read_only("local-version").in_list(),
        Field::read_only("timestamp").in_list(),
        Field::read_only("xfmed-version")
            .heading("Transformed version")
            .in_list(),
    ])
    .list_with_total_checked(async |client, query| {
        let device = query.container.as_ref().map(|device| device.name());
        let versions = versions(&client, device.unwrap_or_default()).await?;
        Ok::<_, Failure>((versions, More::No))
    })
    .empty_note(EMPTY)
    // The list has all that the service says of a version.
    .without_get()
    .hand_written(
        Command::new("download")
            .about("Download one saved configuration to a new file")
            .args([
                flags::item(),
                flags::device().required(true),
                flags::to_file().required(true),
            ])
            .after_help(
                "The item is the ID of a version, as `list` shows it. The file is the XML as the service sends it. \
                 It can have password hashes and keys in it, so it never goes to standard output, only you can read \
                 the file, and one that is there already is never overwritten.\n\n\
                 Nobody has tried `download` with a real firewall yet."
            ),
        download,
    )
}

/// Asks without `LocalConfigClient`, which makes an empty list of an answer that has none.
async fn versions(client: &Client, device: &str) -> Result<Vec<Version>, Failure> {
    check_serial(device)?;
    let request = RawRequest::read("/operations/v1/local-config/versions")
        .query([("device".into(), device.into())]);
    let versions = client.send_json(request, None).await;
    let versions: Vec<Version> = versions.map_err(Error::of_strata)?;
    if versions.iter().any(|version| version.0.serial != device) {
        return Err(Error::Operational(
            "the service answered with the saved configurations of another firewall".into(),
        )
        .into());
    }
    Ok(versions)
}

fn download(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let device = text(matches, "device");
    check_serial(device)?;
    // Clap requires it.
    let path = matches.get_one::<PathBuf>("to-file");
    let mut file = NewFile::for_data(
        path.map_or("-".as_ref(), PathBuf::as_path),
        "a configuration can have secrets in it, so it is never written to standard output",
    )?;
    let tenant = Tenant::for_command(program, &globals)?;
    runtime::block_on(|session| async {
        let connection = Connection::new(&tenant, session)?;
        // A local version that was typed by mistake could be the ID of another one.
        let version = local_config()
            .find(program, matches, &connection, None, text(matches, "item"))
            .await?;
        let client = connection.client_for_answers_of(Service::Strata, LARGEST)?;
        let session = client.session();
        let id = version["id"].to_string();
        let client = LocalConfigClient::new(client)?;
        let time = RequestOptions::with_timeout(DOWNLOAD_TIME)?;
        let config = client.download(device, &id, Some(&time)).await?;
        if config.is_empty() {
            return Err(Error::Operational(
                "the service answered with an empty configuration".into(),
            ));
        }
        file.write_unless(&config, || session.is_cancelled())
    })?;
    // Only now, so that a signal before this leaves no file.
    file.keep();
    Output::new(&globals).status(
        "the configuration is in the file, which only you can read; it can have password hashes and keys in it",
    );
    Ok(())
}
