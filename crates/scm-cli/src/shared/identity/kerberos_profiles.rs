use scm_sdk::strata::identity::KerberosServerProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn kerberos_profiles() -> Resource<KerberosServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "kerberos-profiles",
            one: "Kerberos server profile",
            about: "Server profiles for Kerberos",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        KerberosServerProfileClient::new,
    )
    .fields([Field::only_in_file("server").required().heading("Servers")])
    .help_note(ONLY_LISTED)
    .update_note(
        "The servers come from a file, which has the whole list: use `replace` or `import`.",
    );
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
