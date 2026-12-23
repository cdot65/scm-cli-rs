//! `scm airs redteam registry-credentials create`: a token for the vendor's container registry.
//!
//! Whoever has it can use the registry in the place of the user until it expires, so it goes to one private file. Of
//! the rest of the answer, only the time is shown: the service could repeat the token in any other field.

use clap::{ArgMatches, Command};
use serde_json::json;

use super::{HOST, connect};
use crate::airs::is_time;
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact;
use crate::resource::{Area, SecretFile, has_mask};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;

const COLUMNS: [Column; 1] = [Column::new("Expires at", "/expiry")];

const IF_LOST: &str = "you can ask for another token with `registry-credentials create`";

/// A shorter text could not be hidden everywhere.
const SHORTEST: usize = 8;

pub(super) fn area() -> Area {
    Area::new(
        "registry-credentials",
        "Token for the container registry of AI Red Teaming",
    )
    .hand_written(create(), run)
}

fn create() -> Command {
    Command::new("create")
        .about("Ask for a token for the vendor's container registry")
        .arg(flags::secret_output().required(true))
        .after_help(
            "The file has only the token. Whoever has it can use the registry in your place until it expires, so \
             keep it off a command line, and delete the file afterwards. The time when it expires is in UTC, \
             unless it says otherwise.\n\n\
             It is not known whether each call makes a new token, whether an earlier one then still works, and \
             which user name belongs to it: the service does not say.",
        )
}

fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let file = SecretFile::new(matches, Some(IF_LOST))?;
    let mut expiry = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let instances = connect(client)?.instances();
        let options = without_response_defaults()?;
        let answer = instances.get_registry_credentials(Some(&options)).await;
        let answer = answer.map_err(|error| file.lost(error.into()))?;
        redact::learn_encoded(&answer.token);
        let token = usable(&answer.token);
        let path = file.save(token, "the service answered with a token")?;
        output.status(&format!(
            "the token for the registry, which scm shows nowhere, is in {}",
            path.display()
        ));
        expiry = Some(answer.expiry).filter(|time| is_time(time));
        Ok(())
    })?;
    if expiry.is_none() {
        output.status("the service did not say when it expires in a way that scm understands");
    }
    output.item(&COLUMNS, &json!({ "expiry": expiry }))
}

/// The token, or an error that does not quote it.
fn usable(token: &str) -> Result<String, Error> {
    let is_usable =
        token.len() >= SHORTEST && token.chars().all(|c| c.is_ascii_graphic()) && !has_mask(token);
    is_usable
        .then(|| token.to_owned())
        .ok_or_else(|| Error::Operational("the service did not send a usable `token`".into()))
}
