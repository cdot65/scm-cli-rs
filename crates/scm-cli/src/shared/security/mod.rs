//! The area `security`: the rules, and what they check in the traffic that they let pass. Most of its paths have other names than
//! the commands, such as `url-access-profiles`, because the commands keep those of prisma-airs-cli (ADR 0002).

mod dns_security;
mod file_blocking;
mod rules;
mod url_access;
mod url_categories;

use super::calls::NOT_TRIED;
use crate::resource::Area;

pub(crate) fn area() -> Area {
    Area::new(
        "security",
        "Security rules, their profiles and URL categories",
    )
    .short("sec")
    .help_note(NOT_TRIED)
    .resource(dns_security::dns_security())
    .resource(file_blocking::file_blocking())
    .resource(rules::rules())
    .resource(url_access::url_access())
    .resource(url_categories::url_categories())
}
