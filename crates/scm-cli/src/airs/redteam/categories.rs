//! `scm airs redteam categories`: the kinds of attacks that a scan can try. They belong to no workspace.

use scm_sdk::airs::red_team::RedTeamScansClient;

use super::{HOST, connect};
use crate::connection::without_response_defaults;
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn categories() -> Resource<RedTeamScansClient> {
    Resource::new(
        Names {
            name: "categories",
            one: "attack category",
            about: "Attack categories",
        },
        Identity::id(IdForm::Any, "/id").named("/display_name"),
        HOST,
        |client| Ok(connect(client)?.scans()),
    )
    // The sub-categories are a tree, so only JSON has them.
    .fields([Field::read_only("description").in_list()])
    .list(async |client, _| {
        client
            .get_categories(Some(&without_response_defaults()?))
            .await
    })
    .without_get()
}
