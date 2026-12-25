use std::collections::BTreeSet;

use clap::{ArgMatches, Command};
use serde_json::Value;

use super::NOT_TRIED;
use super::diagnostic_files::{
    Connector, Kind, connector_flag, download, download_command, files, list, look, note,
    on_connector, stop_command, stop_path, unsure,
};
use crate::cli::Globals;
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::resource::{Failure, More, Resource, Shows};
use crate::shortcut::Program;

const KIND: Kind = Kind {
    name: "tech-support-files",
    one: "tech support file",
    about: "Tech support files of a connector",
    path: "tech-support-files",
    help: concat!(
        note!(),
        "\n\nA tech support file has the state of the connector in it, for the support of the vendor. It can have \
         private data and perhaps secrets."
    ),
    has: "the state of the connector in it, perhaps with private data and secrets",
};

pub(super) fn tech_support_files() -> Resource<Connector> {
    files(KIND)
        .hand_written(
            Command::new("start")
                .about("Start to make a tech support file at a connector")
                .args([connector_flag(), flags::region()])
                .after_help(format!(
                    "The service does not say which file is the new one. So scm reads the list before and after, and \
                     fails if it cannot tell. The request is not sent a second time.\n\n{NOT_TRIED}"
                )),
            start,
        )
        .action(
            stop_command("Stop making a tech support file"),
            Shows::Item,
            async |connector, found, _| {
                // The SDK's own check of the ID gives an error that says no more.
                stop_path(&connector.id, KIND, &found.id)?;
                let connectors = connector.client.connectors();
                let stopped = connectors.stop_tech_support_file(&connector.id, &found.id, None);
                stopped.await.map_err(|error| unsure(KIND, error))
            },
        )
        .only_requested("stop", "`tech-support-files list` shows its state")
        .hand_written(
            download_command("Download a tech support file to a new file", KIND),
            |program, matches| download(program, matches, KIND),
        )
}

fn start(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let file = on_connector(program, matches, async |Connector { client, id }| {
        let files = async || -> Result<Vec<Value>, Failure> {
            let (files, more) = list(client.client(), KIND, &id).await?;
            let ids: BTreeSet<&str> = files.iter().filter_map(id_of).collect();
            // An old file that is missing in the first list would look like the new one.
            if matches!(more, More::Total(total) if total > ids.len() as u64) {
                let short =
                    "the service has more files than it sent, so scm cannot tell which one is new";
                return Err(Error::Operational(short.into()).into());
            }
            Ok(files)
        };
        let before = files().await;
        let before =
            before.map_err(|why| Error::from(why).before_the_change("nothing was started"))?;
        let before: BTreeSet<&str> = before.iter().filter_map(id_of).collect();
        let connectors = client.connectors();
        let started = connectors.create_tech_support_file(&id, None);
        started.await.map_err(|error| unsure(KIND, error))?;
        let took = |but: &str| {
            Error::Operational(format!(
                "the service took the request, but {but}; look with {} before you try again",
                look(KIND)
            ))
        };
        let after = files().await;
        let after = after.map_err(|why| {
            let why: Error = why.into();
            took(&format!("the list cannot be read: {why}"))
        })?;
        let is_new = |file: &Value| id_of(file).is_some_and(|id| !before.contains(id));
        let mut new = after.into_iter().filter(is_new);
        match (new.next(), new.next()) {
            (Some(file), None) => Ok(file),
            (None, _) => Err(took("the list has no new file")),
            _ => Err(took(
                "the list has several new files, and nothing says which one it is",
            )),
        }
    })?;
    files(KIND).show(program, matches, &file)?;
    Output::new(&Globals::from_matches(matches)).status(
        "started to make the file; `tech-support-files list` shows when it is complete, and \
         `tech-support-files stop <ID> --connector <CONNECTOR>` stops it",
    );
    Ok(())
}

fn id_of(file: &Value) -> Option<&str> {
    file["id"].as_str()
}
