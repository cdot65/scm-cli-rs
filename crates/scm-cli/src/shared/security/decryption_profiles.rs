use scm_sdk::strata::security::DecryptionProfileClient;

use super::ONLY_LISTED;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource};
use crate::shared::calls::{changing_calls, reading_calls, with_cause};
use crate::tenant::Service;

/// The SDK takes no null for these (scm-sdk-rs 0.13.0). The vendor's specification says nothing about it.
const CAUSE: &str = "known causes are a profile without an ID, such as one of the vendor's, and one with a setting that \
                     is null, which scm cannot read here yet";

pub(super) fn decryption_profiles() -> Resource<DecryptionProfileClient> {
    // The vendor's documents have a default for each setting, so a `-` could be taken for the wrong one.
    let version = |field: Field| field.file_takes_any().only_if_there();
    let settings = |name, heading| Field::only_in_file(name).heading(heading).only_if_there();
    let resource = Resource::new(
        Names {
            name: "decryption-profiles",
            one: "decryption profile",
            about: "Profiles for decrypted and other TLS connections",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        DecryptionProfileClient::new,
    )
    .fields([
        version(
            Field::choice(
                "min-version",
                &["sslv3", "tls1-0", "tls1-1", "tls1-2", "tls1-3"],
                "The oldest version of TLS that may be used",
            )
            .at("/ssl_protocol_settings/min_version")
            .heading("Minimum version"),
        ),
        version(
            Field::choice(
                "max-version",
                &["sslv3", "tls1-0", "tls1-1", "tls1-2", "tls1-3", "max"],
                "The newest version of TLS that may be used",
            )
            .at("/ssl_protocol_settings/max_version")
            .heading("Maximum version"),
        ),
        // The versions once more, and the algorithms.
        settings("ssl-protocol-settings", "SSL protocol settings"),
        settings("ssl-forward-proxy", "SSL forward proxy"),
        settings("ssl-inbound-proxy", "SSL inbound proxy"),
        settings("ssl-no-proxy", "SSL no proxy"),
    ])
    .help_note(ONLY_LISTED)
    .create_note(
        "The vendor's documents say what the service takes for a setting that is left out: versions from tls1-0 to \
         tls1-2, every algorithm, also old ones such as RC4 and MD5, and none of the checks that block something.",
    )
    .update_note(
        "The algorithms, `ssl_forward_proxy`, `ssl_inbound_proxy` and `ssl_no_proxy` come from a file: use `replace` \
         or `import`.",
    );
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    changing_calls!(resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    }))
}
