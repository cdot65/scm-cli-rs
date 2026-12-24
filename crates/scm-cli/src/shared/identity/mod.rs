//! The area `identity`: how users sign in. Its paths have other names than the commands, such as
//! `authentication-profiles`, because the commands keep those of prisma-airs-cli (ADR 0002).

mod auth_profiles;
mod kerberos_profiles;
mod saml_profiles;

use crate::resource::Area;

const NOT_TRIED: &str =
    "Nobody has tried this with a real tenant yet, neither to read nor to change something.";

pub(crate) fn area() -> Area {
    Area::new("identity", "Profiles for how users sign in")
        .help_note(NOT_TRIED)
        .resource(auth_profiles::auth_profiles())
        .resource(kerberos_profiles::kerberos_profiles())
        .resource(saml_profiles::saml_profiles())
}
