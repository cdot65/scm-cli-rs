use scm_sdk::strata::setup::LabelClient;

use crate::resource::{Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{PAGE, changing_calls, page};
use crate::tenant::Service;

pub(super) fn labels() -> Resource<LabelClient> {
    let resource = Resource::new(
        Names {
            name: "labels",
            one: "label",
            about: "Labels for folders, snippets and devices",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        LabelClient::new,
    )
    .fields([Field::text("description", "What it is for").in_list()])
    .list_by_offset_checked(PAGE, async |client, mut query, offset| {
        // Asked for a name, this service answers HTTP 200 with something that is no list, whether a label has the
        // name or not. Without one, `scm` reads all labels and compares the names itself.
        query.name = None;
        page(&query, offset, async |options| {
            client.list(&options, None).await
        })
        .await
    })
    .get(async |client, id| client.get(&id, None).await);
    changing_calls!(resource)
}
