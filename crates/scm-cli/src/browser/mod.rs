//! `scm browser`: Prisma Access Browser. The plan is `docs/dlp-and-browser/browser.md`, and `live.md` next to it has
//! what a real tenant answered. So far there is only what reads.

mod application_groups;
mod application_tags;
mod applications;
mod device_groups;
mod devices;
mod evidences;
mod integrations;
mod pending_changes;
mod policy;
mod raw;
mod user_groups;
mod user_requests;
mod users;
mod written;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction};

use crate::resource::{Area, Query};

/// Adds to the help of a resource what holds for all of them.
macro_rules! note {
    ($text:literal) => {
        concat!(
            $text,
            "\n\n`scm` was not yet tried with a real tenant for this."
        )
    };
}
use note;

pub(crate) fn area() -> Area {
    Area::new("browser", "Prisma Access Browser")
        .short("seb")
        .help_note(
            "So far, `scm browser` only reads. It shows the configuration as it is in the draft of the tenant, which can \
             be more than what is published to the users.",
        )
        .resource(users::users())
        .resource(user_groups::user_groups())
        .resource(devices::devices())
        .resource(device_groups::device_groups())
        .resource(applications::applications())
        .resource(applications::categories())
        .resource(application_groups::application_groups())
        .resource(application_tags::application_tags())
        .areas([policy::area()])
        .resource(user_requests::user_requests())
        .resource(evidences::screenshots())
        .resource(evidences::recordings())
        .resource(integrations::cloud_storage())
        .resource(integrations::idp_application_sync())
        .resource(pending_changes::pending_changes())
}

/// A filter of `list` that takes one text.
fn filter(name: &'static str, value: &'static str, help: &'static str) -> Arg {
    let flag = Arg::new(name).long(name).value_name(value).help(help);
    flag.value_parser(NonEmptyStringValueParser::new())
}

/// The same for one of a few words of the vendor.
fn choice(name: &'static str, values: &'static [&'static str], help: &'static str) -> Arg {
    let flag = Arg::new(name).long(name).value_name("VALUE").help(help);
    flag.value_parser(values.to_vec())
}

/// The same for several of them. The help has to say that it can be repeated.
fn choices(name: &'static str, values: &'static [&'static str], help: &'static str) -> Arg {
    choice(name, values, help).action(ArgAction::Append)
}

/// What was typed for these flags, each with the name that the service has for it. A flag that was repeated is sent as
/// often.
fn typed(query: &Query, flags: &[(&str, &str)]) -> Vec<(String, String)> {
    let values = flags.iter().flat_map(|(flag, name)| {
        let values = query.filter_values::<String>(flag).into_iter();
        values.map(|value| ((*name).to_owned(), value))
    });
    values.collect()
}
