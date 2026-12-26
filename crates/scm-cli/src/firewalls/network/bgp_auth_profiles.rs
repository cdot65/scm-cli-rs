use scm_sdk::strata::network::BgpAuthProfileClient;

use super::is_no_secret;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::shared::settle::{is_untold, refuse_untold};
use crate::tenant::Service;

pub(in crate::firewalls) fn bgp_auth_profiles() -> Resource<BgpAuthProfileClient> {
    let resource = Resource::new(
        Names {
            name: "bgp-auth-profiles",
            one: "BGP authentication profile",
            about: "BGP authentication profiles",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        BgpAuthProfileClient::new,
    )
    // Nobody knows in which form the service sends it, so it is never sent back.
    .fields([Field::secret(
        "secret",
        WhenUnchanged::Refuse,
        "the secret that both sides have",
    )])
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(|before, _, given| {
        if before.is_null() && is_untold(given, "secret") {
            return Err(refuse_untold("secret"));
        }
        Ok(())
    })
    .create_note(
        "It needs `--secret-stdin` or `--secret-file`. A profile without a secret comes from a file with null for it.",
    )
    .update_note(
        "Each change needs the secret again. If there is none, use `import` with a file that has null for it.",
    )
    .help_note(ONLY_LISTED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
