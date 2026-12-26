//! The area `security`: the rules, and what they check in the traffic that they let pass. Most of its paths have other names than
//! the commands, such as `url-access-profiles`, because the commands keep those of prisma-airs-cli (ADR 0002).

mod anti_spyware;
mod app_override_rules;
mod auth_rules;
mod decryption_profiles;
mod decryption_rules;
mod dns_security;
mod file_blocking;
mod rules;
mod threats;
mod url_access;
mod url_categories;
mod vulnerability_protection;
mod wildfire_antivirus;

use super::calls::ONLY_LISTED;
use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new(
        "security",
        "Security and other rules, security profiles and URL categories",
    )
    .short("sec")
    .help_note(
        "With a real tenant, only the four kinds of rules were changed so far. Of the rest, only lists were read, and \
         many of them were empty.",
    )
    .resource(anti_spyware::anti_spyware())
    .resource(decryption_profiles::decryption_profiles())
    .resource(app_override_rules::app_override_rules())
    .resource(auth_rules::auth_rules())
    .resource(decryption_rules::decryption_rules())
    .resource(dns_security::dns_security())
    .resource(file_blocking::file_blocking())
    .resource(rules::rules())
    .resource(url_access::url_access())
    .resource(url_categories::url_categories())
    .resource(vulnerability_protection::vulnerability_protection())
    .resource(wildfire_antivirus::wildfire_antivirus())
}
