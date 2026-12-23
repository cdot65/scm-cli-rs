//! `scm airs gateway ai-providers`: the catalog of what an integration can be made for. Nothing changes it.

use super::{Gateway, HOST};
use crate::resource::{Field, IdForm, Identity, Names, Resource};

pub(super) fn ai_providers() -> Resource<Gateway> {
    Resource::new(
        Names {
            name: "ai-providers",
            one: "AI provider",
            about: "AI providers",
        },
        Identity::id(IdForm::Uuid, "/id")
            .named("/name")
            .with_slug("/slug"),
        HOST,
        Gateway::connect,
    )
    .fields([
        Field::read_only("slug").in_list(),
        Field::read_only("status").in_list(),
        Field::read_only("description"),
        Field::read_only("created-at"),
        Field::read_only("last-updated-at"),
    ])
    // It comes in one answer, which has no total to check.
    .list(async |gateway, _| {
        let catalog = gateway.client.integrations().catalog(None).await?;
        Ok(catalog.data)
    })
}
