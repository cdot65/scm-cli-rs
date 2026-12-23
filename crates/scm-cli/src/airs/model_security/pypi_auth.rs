//! `scm airs model-security pypi-auth`: the address of the vendor's package index, with a credential in it.
//!
//! Whoever has the address can use the index in the place of the user until it expires, so it goes to one private
//! file. Of the rest of the answer, only the time is shown: the service could repeat the credential in any other
//! field.

use clap::{ArgMatches, Command};
use scm_sdk::airs::model_security::ModelSecurityClient;
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{HOST, connect};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact;
use crate::resource::{SecretFile, has_mask};
use crate::runtime;
use crate::secret::Secret;
use crate::shortcut::Program;
use crate::tenant::Tenant;

const COLUMNS: [Column; 1] = [Column::new("Expires at", "/expires_at")];

const IF_LOST: &str = "you can ask for another address with `pypi-auth`";

/// A user name with this many characters may be a token too. Shorter ones, such as the one that Google has for
/// everybody, are ordinary words.
const LONG_USER_NAME: usize = 20;

pub(super) fn command() -> Command {
    Command::new("pypi-auth")
        .about("Ask for the address of the vendor's Python package index, with a credential in it")
        .arg(flags::secret_output().required(true))
        .after_help(
            "The file has only the address, with a user name and a token in it. Whoever has it can use the \
             index in your place until it expires, so keep it off a command line, and delete the file \
             afterwards. The time when it expires is in UTC, unless it says otherwise.\n\n\
             uv and pip take the address from the environment:\n\n  \
             UV_INDEX=\"$(cat <file>)\" uv pip install <package>\n  \
             PIP_INDEX_URL=\"$(cat <file>)\" pip install --only-binary :all: <package>\n\n\
             Keep `--only-binary :all:`: to build a package, pip can start another pip with the address on its \
             command line.",
        )
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    let file = SecretFile::new(matches, Some(IF_LOST))?;
    let mut expires_at = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(HOST)?;
        let index = package_index(&connect(client)?).await;
        let index = index.map_err(|error| file.lost(error))?;
        let address = Ok(index.address.expose().to_owned());
        let path = file.save(address, "the service made an address")?;
        output.status(&format!(
            "the address of the package index, with its credential, is in {}",
            path.display()
        ));
        expires_at = index.expires_at;
        Ok(())
    })?;
    if expires_at.is_none() {
        output.status("the service did not say when it expires in a way that scm understands");
    }
    output.item(&COLUMNS, &json!({ "expires_at": expires_at }))
}

/// The vendor's package index.
pub(super) struct PackageIndex {
    /// With the user name and the token. pip and uv take it as it is.
    pub(super) address: Secret,
    /// As the service sent it. None if that is not a time.
    expires_at: Option<String>,
}

/// Asks for the address of the package index, and hides it from here on. Each call gets another one.
pub(super) async fn package_index(client: &ModelSecurityClient) -> Result<PackageIndex, Error> {
    let options = without_response_defaults()?;
    let answer = client.get_pypi_auth(Some(&options)).await?;
    // An error never quotes it.
    let unusable = || {
        Error::Operational("the service did not send a usable `url` for its package index".into())
    };
    let Some((user_name, token)) = credential(&answer.url) else {
        redact::learn_address(&answer.url, |_| true);
        return Err(unusable());
    };
    redact::learn_encoded(&answer.url);
    redact::learn_encoded(token);
    if user_name.len() >= LONG_USER_NAME {
        redact::learn_encoded(user_name);
    }
    Ok(PackageIndex {
        address: Secret::new(answer.url.as_str()).map_err(|_| unusable())?,
        expires_at: Some(answer.expires_at).filter(|time| is_time(time)),
    })
}

/// The user name and the token in the address of a package index, as they are in it. None if the address is not
/// what the service promises, which is `https` with both of them, or has a query or a fragment, because pip and uv
/// add the name of a package at its end.
fn credential(address: &str) -> Option<(&str, &str)> {
    let rest = address.strip_prefix("https://")?;
    let (authority, _) = rest.split_once('/').unwrap_or((rest, ""));
    let (user_info, host) = authority.split_once('@')?;
    let (user_name, token) = user_info.split_once(':')?;
    let is_host = |c: char| c.is_ascii_alphanumeric() || ".-:[]".contains(c);
    let is_usable = address.chars().all(|c| c.is_ascii_graphic())
        && !address.contains(['?', '#'])
        && !(user_name.is_empty() || token.is_empty() || host.is_empty())
        && host.chars().all(is_host)
        && !has_mask(address)
        && !redact::is_hidden_address(address, has_mask);
    is_usable.then_some((user_name, token))
}

/// The vendor's documents promise a time in UTC, which can come without its zone.
fn is_time(text: &str) -> bool {
    let is_whole = |text: &str| OffsetDateTime::parse(text, &Rfc3339).is_ok();
    is_whole(text) || is_whole(&format!("{text}Z"))
}
