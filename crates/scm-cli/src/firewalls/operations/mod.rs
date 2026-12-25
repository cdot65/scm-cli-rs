//! `firewalls operations`: what firewalls have saved, and questions to live ones. None of it changes a firewall.
//! Nobody has seen a real answer yet: the forms are those of the vendor's specification and of the SDK.

mod device;
mod device_jobs;
mod local_config;

use clap::ArgMatches;

use crate::error::Error;
use crate::resource::Area;

const UNTRIED: &str = "Nobody has tried this with a real firewall yet.";

const NOTE: &str = "\
Nobody has tried this with a real firewall yet. A question of `device` changes nothing on a firewall, but it starts a \
job there. A saved configuration can have password hashes and keys in it.";

pub(super) fn area() -> Area {
    Area::new(
        "operations",
        "Saved configurations of firewalls, and questions to live ones",
    )
    .help_note(NOTE)
    .areas([device::area()])
    .resource(local_config::local_config())
}

/// Refuses what is no serial number. The SDK does too, but its error does not say what is wrong.
fn check_serial(serial: &str) -> Result<(), Error> {
    if is_serial(serial) {
        return Ok(());
    }
    Err(Error::Usage(
        "`--device` needs a serial number, which has 14 or 15 digits; repeat the flag for each if the command takes \
         several"
            .into(),
    ))
}

fn is_serial(text: &str) -> bool {
    (14..=15).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn text<'a>(matches: &'a ArgMatches, name: &str) -> &'a str {
    let text = matches.get_one::<String>(name);
    text.map(String::as_str).unwrap_or_default()
}
