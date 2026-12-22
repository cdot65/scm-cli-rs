//! `scm airs runtime profiles revisions`: every revision of one profile. The API lists those of all profiles.

use std::cmp::Reverse;

use clap::Command;
use scm_sdk::airs::management::ProfilesClient;
use scm_sdk::airs::management::models::SecurityProfile;
use scm_sdk::data::Optional;

use super::profiles::{is_same, namesakes};
use crate::error::Error;
use crate::output::Column;
use crate::resource::{Found, Shows};

pub(super) const SHOWS: Shows = Shows::Other(&[
    Column::new("Name", "/profile_name"),
    Column::new("ID", "/profile_id"),
    Column::new("Revision", "/revision"),
    Column::new("Active", "/active"),
    Column::new("Last modified", "/last_modified_ts"),
    Column::new("Updated by", "/updated_by"),
]);

pub(super) fn command() -> Command {
    Command::new("revisions")
        .about("List every revision of one security profile, the latest first")
        .after_help(
            "Revisions belong together by their name, because nothing else in them says so. If two profiles \
             have the same name, this shows the revisions of both. Those from before a change of the name may \
             still have the old one, and are then not shown.",
        )
}

pub(super) async fn revisions(
    client: ProfilesClient,
    found: Found,
) -> Result<Vec<SecurityProfile>, Error> {
    let mut revisions = namesakes(&client, &found, false).await?;
    if !revisions.iter().any(|revision| is_same(revision, &found)) {
        return Err(Error::Operational(
            "the service left out the latest revision, so others may be missing too; try again"
                .into(),
        ));
    }
    revisions.sort_by_key(|revision| Reverse(number(revision)));
    Ok(revisions)
}

/// The number of a revision, if it has one that is whole.
pub(super) fn number(profile: &SecurityProfile) -> Option<u64> {
    match &profile.revision {
        Optional::Value(revision) => revision.as_u64(),
        Optional::Unset => None,
    }
}
