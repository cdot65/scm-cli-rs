use scm_sdk::strata::identity::SamlServerProfileClient;

use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, changing_calls, reading_calls, tried};
use crate::tenant::Service;

const BINDINGS: &[&str] = &["post", "redirect"];

pub(super) fn saml_profiles() -> Resource<SamlServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "saml-profiles",
            one: "SAML server profile",
            about: "Server profiles for SAML",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        SamlServerProfileClient::new,
    )
    .fields([
        Field::text("entity-id", "The entity ID of the identity provider")
            .heading("Entity ID")
            .required()
            .in_list(),
        Field::text(
            "certificate",
            "The name of the certificate of the identity provider",
        )
        .required(),
        Field::text("sso-url", "The address for signing in")
            .heading("SSO URL")
            .required()
            .in_list(),
        Field::choice("sso-bindings", BINDINGS, "How a request to sign in is sent")
            .heading("SSO bindings")
            .required(),
        // The vendor's specification has it, and the SDK sends it as it is.
        Field::only_in_file("slo-url")
            .heading("SLO URL")
            .only_if_there(),
        Field::choice(
            "slo-bindings",
            BINDINGS,
            "How a request to sign out is sent",
        )
        .heading("SLO bindings"),
        Field::integer(
            "max-clock-skew",
            "By how many seconds the clocks may differ, from 1 to 900",
        ),
        Field::boolean(
            "validate-idp-certificate",
            "Whether the certificate of the identity provider is checked",
        )
        .heading("Validate IdP certificate"),
        Field::boolean(
            "want-auth-requests-signed",
            "Whether requests to the identity provider are signed",
        ),
    ])
    .untyped("/slo_url")
    // The entity ID is often an address with the same query as the others, but any text can be one, such as
    // `staff@example.com`. A mark there must not be sent either.
    .address_or_name_at("/entity_id")
    .address_at("/sso_url")
    .address_at("/slo_url")
    .help_note(concat!(
        tried!(),
        " The service refuses a profile with a certificate that is not there."
    ));
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
