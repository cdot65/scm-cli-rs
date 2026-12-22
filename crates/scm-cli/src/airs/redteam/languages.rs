//! `scm airs redteam languages`. They belong to no workspace.

use clap::Arg;
use scm_sdk::airs::red_team::RedTeamClient;

use super::{HOST, connect};
use crate::connection::without_response_defaults;
use crate::resource::{IdForm, Identity, Names, Resource};

const PLANE: &str = "plane";

pub(super) fn languages() -> Resource<RedTeamClient> {
    Resource::new(
        Names {
            name: "languages",
            one: "language",
            about: "Languages that the tenant may use",
        },
        Identity::id(IdForm::Any, "/code").named("/name"),
        HOST,
        connect,
    )
    .filters([Arg::new(PLANE)
        .long(PLANE)
        .value_name("PLANE")
        .value_parser(["data", "management"])
        .help(
            "Show the languages of this part of the service; without it, those for scans (data)",
        )])
    .list(async |client, query| {
        let options = without_response_defaults()?;
        // Clap accepts only the two.
        let is_management = query.filter::<String>(PLANE).as_deref() == Some("management");
        let answer = if is_management {
            client.get_management_languages(Some(&options)).await?
        } else {
            client.get_languages(Some(&options)).await?
        };
        Ok(answer.languages)
    })
    .without_get()
}
