use scm_sdk::strata::network::IkeGatewayClient;
use serde_json::Value;

use crate::error::Error;
use crate::resource::{ContainerKind, Field, IdForm, Identity, Names, Resource, WhenUnchanged};
use crate::shared::calls::{TRIED, changing_calls, reading_calls, with_cause};
use crate::shared::settle::{is_untold, kept_secret, refuse_untold, settle_choice};
use crate::tenant::Service;

macro_rules! not_checked {
    () => {
        "A gateway names IKE crypto profiles and certificates. scm does not check whether they are there."
    };
}

/// What the SDK insists on (scm-sdk-rs 0.13.0), and the service may leave out.
const CAUSE: &str = "known causes are a gateway without an ID, such as one of the vendor's, and one without its \
                     pre-shared key, which scm cannot read here yet";

/// The same for the answer to a change.
const SAVED: &str = "the gateway may be saved all the same, because one known cause is an answer without the \
                     pre-shared key, which scm cannot read here yet; look in the web interface before you try again";

const VERSIONS: &[&str] = &["ikev2-preferred", "ikev1", "ikev2"];
const ID_TYPES: &[&str] = &["ipaddr", "keyid", "fqdn", "ufqdn"];

/// A key for quantum computers that both sides know. The SDK does not name it.
const QUANTUM_KEY: &str = "/protocol/ikev2/pq_ppk/keys/*/key";

pub(super) fn ike_gateways() -> Resource<IkeGatewayClient> {
    let peer = |field: Field| field.one_of("peer").required().only_if_there();
    let profile = |flag, pointer, help| Field::text(flag, help).at(pointer).only_if_there();
    let in_file = |name, pointer, heading| {
        let field = Field::only_in_file(name).at(pointer).heading(heading);
        field.only_if_there()
    };
    let resource = Resource::new(
        Names {
            name: "ike-gateways",
            one: "IKE gateway",
            about: "IKE gateways for VPN tunnels",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        IkeGatewayClient::new,
    )
    .fields([
        Field::secret(
            "pre-shared-key",
            WhenUnchanged::SendBackEncrypted(&["/peer_address"]),
            "the pre-shared key",
        )
        .at("/authentication/pre_shared_key/key")
        .in_object("/authentication/pre_shared_key")
        .one_of("authentication")
        .required()
        .only_if_there(),
        Field::only_in_file("certificate")
            .at("/authentication/certificate")
            .one_of("authentication")
            .required()
            .only_if_there(),
        peer(Field::text("peer-ip", "The IP address of the other side"))
            .at("/peer_address/ip")
            .heading("Peer IP")
            .in_list(),
        peer(Field::text("peer-fqdn", "The host name of the other side"))
            .at("/peer_address/fqdn")
            .heading("Peer FQDN")
            .in_list(),
        peer(Field::only_in_file("peer-dynamic")).at("/peer_address/dynamic"),
        Field::choice(
            "peer-id-type",
            ID_TYPES,
            "What the ID of the other side is; needed with `--peer-id`",
        )
        .at("/peer_id/type")
        .heading("Peer ID type")
        // `settle` looks at that of a file.
        .file_takes_any()
        .only_if_there(),
        Field::text("peer-id", "The ID of the other side")
            .at("/peer_id/id")
            .heading("Peer ID")
            .only_if_there(),
        Field::choice(
            "local-id-type",
            ID_TYPES,
            "What the ID of this side is; needed with `--local-id`",
        )
        .at("/local_id/type")
        .heading("Local ID type")
        // The vendor's specification takes any text there.
        .file_takes_any()
        .only_if_there(),
        Field::text("local-id", "The ID of this side")
            .at("/local_id/id")
            .heading("Local ID")
            .only_if_there(),
        in_file("local-address", "/local_address", "Local address"),
        in_file("ipv6", "/ipv6", "IPv6"),
        Field::choice("ike-version", VERSIONS, "The version of IKE")
            .at("/protocol/version")
            .heading("IKE version")
            // `settle` looks at that of a file.
            .file_takes_any()
            .in_list(),
        profile(
            "ikev1-crypto-profile",
            "/protocol/ikev1/ike_crypto_profile",
            "The name of the IKE crypto profile for IKEv1",
        )
        .heading("IKEv1 crypto profile"),
        in_file(
            "ikev1-dpd",
            "/protocol/ikev1/dpd",
            "IKEv1 dead peer detection",
        ),
        profile(
            "ikev2-crypto-profile",
            "/protocol/ikev2/ike_crypto_profile",
            "The name of the IKE crypto profile for IKEv2",
        )
        .heading("IKEv2 crypto profile"),
        in_file(
            "ikev2-dpd",
            "/protocol/ikev2/dpd",
            "IKEv2 dead peer detection",
        ),
        in_file(
            "pq-ppk",
            "/protocol/ikev2/pq_ppk",
            "Post-quantum pre-shared keys",
        ),
        in_file(
            "pq-kem",
            "/protocol/ikev2/pq_kem",
            "Post-quantum key encapsulation",
        ),
        in_file(
            "ikev2-fragment",
            "/protocol/ikev2/ikev2_fragment",
            "IKEv2 fragmentation",
        ),
        Field::boolean("nat-traversal", "Whether the tunnel can go through NAT")
            .at("/protocol_common/nat_traversal/enable")
            .heading("NAT traversal")
            .only_if_there(),
        Field::boolean(
            "passive-mode",
            "Whether this side only answers and never begins",
        )
        .at("/protocol_common/passive_mode")
        .only_if_there(),
        Field::boolean("fragmentation", "Whether large IKE messages are divided")
            .at("/protocol_common/fragmentation/enable")
            .only_if_there(),
    ])
    // The vendor's specification has them, and the SDK sends them as they are.
    .untyped("/ipv6")
    .untyped("/local_address")
    .untyped("/protocol/ikev2/pq_ppk")
    .untyped("/protocol/ikev2/pq_kem")
    .untyped("/protocol/ikev2/ikev2_fragment")
    // Nobody knows in which form the service sends one, so none is ever sent back.
    .secret_at(QUANTUM_KEY, WhenUnchanged::Refuse)
    .untyped(QUANTUM_KEY)
    .secret_unless("/**", WhenUnchanged::Refuse, is_no_secret)
    .settle(settle)
    .prepare(refuse_incomplete)
    .create_note(concat!(
        "It signs in with the pre-shared key, or with a certificate, which only a file gives. An ID needs its type \
         too. ",
        not_checked!()
    ))
    .change_help(concat!(
        kept_secret!(),
        " That is only so for the pre-shared key, and with another address of the other side a change needs it again \
         too. ",
        not_checked!()
    ))
    .update_note(
        "Each change of a gateway with post-quantum keys needs all of these again, so `update` refuses \
         it: use `replace` or `import` with a file that has them. The certificate, a dynamic peer and dead peer \
         detection also come from a file. A key takes the place of the certificate and of everything about it.",
    )
    .help_note(TRIED);
    let resource = reading_calls!(resource, ContainerKind::ALL, cause: CAUSE);
    let resource = resource.get_checked(async |client, id| {
        let read = client.get(&id, None).await;
        read.map_err(|error| with_cause(error.into(), CAUSE))
    });
    changing_calls!(resource)
        .create_checked(async |client, body| {
            let made = client.create(&body, None).await;
            made.map_err(|error| with_cause(error.into(), SAVED))
        })
        .replace_checked(async |client, found, body| {
            let changed = client.update(&found.id, &body, None).await;
            changed.map_err(|error| with_cause(error.into(), SAVED))
        })
}

/// The texts of a gateway that are no secret. Every other one is hidden and never sent back, because the service can
/// have a key under a name that nobody has seen.
fn is_no_secret(_: &Value, name: &str) -> bool {
    matches!(
        name,
        "id" | "name"
            | "folder"
            | "snippet"
            | "device"
            | "type"
            | "ip"
            | "fqdn"
            | "interface"
            | "version"
            | "ike_crypto_profile"
            | "negotiation_mode"
            | "certificate_profile"
            | "local_certificate_name"
    )
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let shared = |item: &Value| item["authentication"]["pre_shared_key"].clone();
    // Unlike other secrets, it cannot be null: the gateway signs in with it. What it has can be in `after` alone.
    if shared(given).is_object() && shared(after)["key"].is_null() {
        return Err(Error::Operational(
            "`authentication.pre_shared_key.key` is required".into(),
        ));
    }
    let keys = given["protocol"]["ikev2"]["pq_ppk"]["keys"].as_array();
    let mut keys = keys.into_iter().flatten();
    // YAML reads some keys without quotes as a number, and the SDK, which does not name them, would send that.
    let is_no_text = |key: &Value| !(key["key"].is_null() || key["key"].is_string());
    if keys.clone().any(is_no_text) {
        return Err(Error::Operational(
            "`protocol.ikev2.pq_ppk.keys.*.key` must be text; put it in quotes".into(),
        ));
    }
    // With the gateway there already, the rule for its secrets asks for them.
    if before.is_null() && keys.any(|key| is_untold(key, "key")) {
        return Err(refuse_untold("protocol.ikev2.pq_ppk.keys.*.key"));
    }
    settle_choice("/protocol/version", VERSIONS, before, given)?;
    settle_choice("/peer_id/type", ID_TYPES, before, given)
}

fn refuse_incomplete(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    // The SDK takes this. What a file has was checked before, so it is the service that left something out.
    let ways = body["authentication"].as_object();
    if ways.is_none_or(|ways| ways.values().all(Value::is_null)) {
        return Err(Error::Operational(
            "the service does not show how the gateway signs in, and this change could lose that; give the pre-shared \
             key with `--pre-shared-key-stdin` or `--pre-shared-key-file`, or use `import` or `replace` with a file \
             that has the key or the certificate"
                .into(),
        ));
    }
    // The SDK refuses the rest too, but does not say why.
    if !body["protocol"].is_object() {
        return Err(Error::Operational(
            "`protocol` is required, at least the version, such as `--ike-version ikev2-preferred`"
                .into(),
        ));
    }
    for name in ["peer_id", "local_id"] {
        let id = body.get(name).filter(|id| !id.is_null());
        if id.is_some_and(|id| !(id["type"].is_string() && id["id"].is_string())) {
            return Err(Error::Operational(format!(
                "`{name}` needs both `type` and `id`"
            )));
        }
    }
    Ok(())
}
