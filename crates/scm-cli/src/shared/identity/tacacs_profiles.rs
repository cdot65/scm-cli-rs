use scm_sdk::strata::identity::TacacsServerProfileClient;
use serde_json::Value;

use super::{SECRETS_OF_SERVERS, SERVERS_FROM_FILE, is_no_secret, refuse_new_without_secrets};
use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{NO_ID, TRIED, changing_calls, reading_calls};
use crate::shared::settle::settle_choice;
use crate::tenant::Service;

const PROTOCOLS: &[&str] = &["CHAP", "PAP"];

pub(super) fn tacacs_profiles() -> Resource<TacacsServerProfileClient> {
    let resource = Resource::new(
        Names {
            name: "tacacs-profiles",
            one: "TACACS+ server profile",
            about: "Server profiles for TACACS+",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        TacacsServerProfileClient::new,
    )
    .fields([
        Field::only_in_file("server").required().heading("Servers"),
        Field::choice("protocol", PROTOCOLS, "How the password of a user is sent")
            .required()
            // `settle` looks at that of a file.
            .file_takes_any()
            .in_list(),
        Field::integer(
            "server-timeout",
            "For how many seconds a server may take to answer, from 1 to 30",
        )
        .at("/timeout"),
        Field::boolean(
            "use-single-connection",
            "Whether one connection is used for everything",
        ),
    ])
    .secret_at(
        "/server/*/secret",
        WhenUnchanged::SendBackEncrypted(&["/address", "/port"]),
    )
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(settle)
    .help_note(TRIED)
    .update_note(SERVERS_FROM_FILE)
    .change_help(SECRETS_OF_SERVERS);
    changing_calls!(reading_calls!(resource, ContainerKind::ALL, cause: NO_ID))
}

fn settle(before: &mut Value, _: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_new_without_secrets(before, given)?;
    settle_choice("/protocol", PROTOCOLS, before, given)
}
