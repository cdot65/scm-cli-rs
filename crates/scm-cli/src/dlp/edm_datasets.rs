//! `scm dlp edm-datasets`. A tool of the vendor uploads them, so there is only `list`, `get` and `delete`.

use scm_sdk::dlp::DlpClient;

use super::{page, raw};
use crate::resource::{Field, FirstPage, IdForm, Identity, Names, Resource};
use crate::tenant::Service;

const PATH: &str = "/v2/api/edm-datasets";

pub(super) fn edm_datasets() -> Resource<DlpClient> {
    Resource::new(
        Names {
            name: "edm-datasets",
            one: "EDM dataset",
            about: "EDM datasets",
        },
        // No tenant had one, so the form of the ID is not known. A word of another form is looked for in the list.
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Dlp,
        DlpClient::new,
    )
    .fields([
        Field::read_only("index-status").in_list(),
        Field::read_only("region-name").heading("Region").in_list(),
        Field::read_only("active-fields"),
        Field::read_only("all-fields"),
        Field::read_only("tenant-id").heading("Tenant ID").only_in_json(),
        Field::read_only("audit-metadata").only_in_json(),
    ])
    .help_note(
        "They are for exact data matching (EDM). A tool of Palo Alto Networks uploads the data; `scm` cannot. `get` shows the names of its columns and \
         no data. No real tenant with a dataset was seen yet.",
    )
    .id_needs_no_list()
    .list_by_page_checked(FirstPage::Zero, page::SIZE, async |dlp, query, number| {
        raw::list(&dlp, PATH, &query, number, Vec::new()).await
    })
    .get_checked(async |dlp, id| raw::get(&dlp, PATH, &id).await)
    .delete(async |dlp, found| dlp.edm_datasets().delete(&found.id, None).await)
    .delete_help(
        "`scm` cannot make a dataset again, and cannot tell whether a data profile still uses it, so check that first.",
    )
    .delete_warning(async |_, _| {
        Ok(Some(
            "which a data profile may still use; scm cannot tell, and cannot make it again".into(),
        ))
    })
}
