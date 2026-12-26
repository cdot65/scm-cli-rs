use scm_sdk::strata::network::IkeCryptoProfileClient;

use super::lifetime;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::tenant::Service;

pub(super) fn ike_crypto_profiles() -> Resource<IkeCryptoProfileClient> {
    let resource = Resource::new(
        Names {
            name: "ike-crypto-profiles",
            one: "IKE crypto profile",
            about: "IKE crypto profiles for the first phase of a VPN tunnel",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        IkeCryptoProfileClient::new,
    )
    .fields([
        Field::texts(
            "hash",
            "A hash algorithm: md5, sha1, sha256, sha384, sha512 or non-auth",
        )
        .required()
        .without_commas()
        .in_list(),
        Field::texts(
            "encryption",
            "An encryption algorithm: des, 3des, aes-128-cbc, aes-192-cbc, aes-256-cbc, aes-128-gcm or aes-256-gcm",
        )
        .required()
        .without_commas()
        .in_list(),
        Field::texts(
            "dh-group",
            "A Diffie-Hellman group: group1, group2, group5, group14, group19 or group20",
        )
        .heading("DH groups")
        .required()
        .without_commas()
        .in_list(),
    ])
    .fields(lifetime())
    .fields([
        Field::integer(
            "authentication-multiple",
            "After how many lifetimes the two sides sign in again with IKEv2, up to 50; 0 is never",
        ),
        Field::only_in_file("ake")
            .heading("Additional key exchange")
            .only_if_there(),
    ])
    // The vendor's specification has it, and the SDK sends it as it is.
    .untyped("/ake")
    .help_note(ONLY_LISTED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
