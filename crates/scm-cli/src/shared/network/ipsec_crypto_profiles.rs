use scm_sdk::strata::network::IpsecCryptoProfileClient;

use super::lifetime;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{NO_ID, ONLY_LISTED, changing_calls, reading_calls};
use crate::tenant::Service;

const DH_GROUPS: &[&str] = &[
    "no-pfs", "group1", "group2", "group5", "group14", "group19", "group20",
];

pub(super) fn ipsec_crypto_profiles() -> Resource<IpsecCryptoProfileClient> {
    let size = |flag, pointer, help| {
        let field = Field::integer(flag, help).at(pointer).one_of("lifesize");
        field.only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "ipsec-crypto-profiles",
            one: "IPsec crypto profile",
            about: "IPsec crypto profiles for the second phase of a VPN tunnel",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        IpsecCryptoProfileClient::new,
    )
    .fields([
        Field::texts(
            "esp-encryption",
            "An encryption algorithm for ESP: des, 3des, aes-128-cbc, aes-192-cbc, aes-256-cbc, aes-128-gcm, \
             aes-256-gcm or null",
        )
        .at("/esp/encryption")
        .in_object("/esp")
        .one_of("protocol")
        .required()
        .heading("ESP encryption")
        .without_commas()
        .in_list(),
        Field::only_in_file("ah-authentication")
            .at("/ah/authentication")
            .in_object("/ah")
            .one_of("protocol")
            .required()
            .heading("AH authentication")
            .only_if_there(),
        Field::texts(
            "esp-authentication",
            "An authentication algorithm for ESP, such as sha256; needed with `--esp-encryption`",
        )
        .at("/esp/authentication")
        .in_object("/esp")
        .required()
        .heading("ESP authentication")
        .without_commas()
        .in_list(),
        Field::choice(
            "dh-group",
            DH_GROUPS,
            "The Diffie-Hellman group for perfect forward secrecy",
        )
        .heading("DH group")
        .file_takes_any()
        .in_list(),
    ])
    .fields(lifetime().map(Field::required))
    .fields([
        size(
            "lifesize-kb",
            "/lifesize/kb",
            "After how many kilobytes a key is replaced, from 1 to 65535",
        )
        .heading("Lifesize KB"),
        size(
            "lifesize-mb",
            "/lifesize/mb",
            "After how many megabytes a key is replaced, from 1 to 65535",
        )
        .heading("Lifesize MB"),
        size(
            "lifesize-gb",
            "/lifesize/gb",
            "After how many gigabytes a key is replaced, from 1 to 65535",
        )
        .heading("Lifesize GB"),
        size(
            "lifesize-tb",
            "/lifesize/tb",
            "After how many terabytes a key is replaced, from 1 to 65535",
        )
        .heading("Lifesize TB"),
        Field::only_in_file("ake")
            .heading("Additional key exchange")
            .only_if_there(),
    ])
    // The vendor's specification has it, and the SDK sends it as it is.
    .untyped("/ake")
    // For the SDK, both are objects with anything in them.
    .untyped("/lifetime/seconds")
    .untyped("/lifetime/minutes")
    .untyped("/lifetime/hours")
    .untyped("/lifetime/days")
    .untyped("/lifesize/kb")
    .untyped("/lifesize/mb")
    .untyped("/lifesize/gb")
    .untyped("/lifesize/tb")
    .create_note(
        "It needs ESP, with `--esp-encryption` and `--esp-authentication`, or AH, which only a file gives.",
    )
    .update_note(
        "AH comes from a file: use `replace` or `import`. ESP takes the place of AH, and then needs \
         `--esp-encryption` and `--esp-authentication`.",
    )
    .help_note(ONLY_LISTED);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}
