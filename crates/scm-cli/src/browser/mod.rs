//! `scm browser`: Prisma Access Browser. The plan is `docs/dlp-and-browser/browser.md`, and `live.md` next to it has
//! what a real tenant answered.

mod application_changes;
mod application_groups;
mod application_plugins;
mod application_tags;
mod application_urls;
mod applications;
mod assets;
mod change;
mod cloud_storage;
mod device_groups;
mod devices;
mod evidences;
mod integrations;
mod pending_changes;
mod policy;
mod policy_order;
mod policy_rules;
mod publish;
mod raw;
mod terraform;
mod user_groups;
mod user_requests;
mod users;
mod version;
mod written;

use clap::builder::NonEmptyStringValueParser;
use clap::{Arg, ArgAction};

use crate::resource::{Area, Query};

/// What each change of the draft ends with.
const DRAFT: &str = "this is in the draft of the browser configuration; users get it with `scm browser publish`, which \
                     publishes the whole draft";

pub(crate) fn area() -> Area {
    Area::new("browser", "Prisma Access Browser")
        .short("seb")
        .help_note(
            "`scm browser` shows and changes the configuration as it is in the draft of the tenant, which can be more than \
             what is published to the users. `--published` of `list` and `get` shows what is published. The whole tenant \
             shares one draft, and `publish` makes it live. Actions on users, devices and requests, and changes of \
             application plugins and cloud storage, are no part of it: they happen at once.",
        )
        .resource(users::users())
        .resource(user_groups::user_groups())
        .resource(devices::devices())
        .resource(device_groups::device_groups())
        .resource(applications::applications())
        .resource(applications::categories())
        .resource(application_groups::application_groups())
        .resource(application_tags::application_tags())
        .areas([policy::area(), assets::area()])
        .resource(application_plugins::application_plugins())
        .resource(user_requests::user_requests())
        .resource(evidences::screenshots())
        .resource(evidences::recordings())
        .resource(cloud_storage::cloud_storage())
        .resource(integrations::idp_application_sync())
        .resource(pending_changes::pending_changes())
        .hand_written(publish::publish_command(), publish::publish)
        .hand_written(publish::discard_command(), publish::discard)
        .hand_written(terraform::command(), terraform::run)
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
