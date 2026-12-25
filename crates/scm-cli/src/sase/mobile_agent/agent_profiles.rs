use scm_sdk::prisma_access::mobile_agent::AgentProfilesClient;
use scm_sdk::prisma_access::mobile_agent::models::agent_profiles::{
    AgentProfilesCreateModel, AgentProfilesUpdateModel,
};
use serde_json::Value;

use super::{LAST_OF_SIGN_IN, by_name, refuse_from_elsewhere, refuse_unknown_system};
use crate::error::Error;
use crate::resource::{Field, Identity, Names, Resource, WhenUnchanged};
use crate::sase::{check_named, named};
use crate::shared::calls::{PAGE, page};
use crate::shared::settle::{is_untold, refuse_untold};
use crate::tenant::Service;

/// Both are in `agent_ui`.
const SECRETS: [&str; 2] = ["passcode", "uninstall_password"];

/// They have no ID, and the request for a change has the name only in its body.
pub(super) fn agent_profiles() -> Resource<AgentProfilesClient> {
    let resource = Resource::new(
        Names {
            name: "agent-profiles",
            one: "agent profile",
            about: "Agent profiles for mobile users",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        AgentProfilesClient::new,
    )
    .fields(fields())
    // The service can have a secret there under a name that nobody has seen.
    .secret_unless("/agent_ui/**", WhenUnchanged::Refuse, |_, name| {
        name == "page"
    })
    .create_note(
        "A new profile with `agent_ui` needs a word on both secrets in it, the passcode and the uninstall password: \
         the secret, or null in a file where there is none. One without `agent_ui` has neither, and scm does not \
         ask about them. The rest of a profile comes from a file.",
    )
    .update_note(
        "What has no flag comes from a file: use `replace` or `import`.",
    )
    .change_help(
        "If the profile has `agent_ui`, each change needs both secrets in it again, the passcode and the uninstall \
         password, or null in a file where there is none. So `replace` refuses a file without `agent_ui`: null for \
         it takes it out with both secrets.\n\n\
         It decides how the agent of its mobile users signs in and connects. Nobody knows whether the order of the \
         profiles counts, and no command can change it.",
    )
    .delete_help("It decides how the agent of its mobile users signs in and connects.")
    .prepare(check_named::<AgentProfilesUpdateModel>);
    by_name(with_calls(resource))
        .settle(settle)
        .done_note(LAST_OF_SIGN_IN)
}

fn fields() -> Vec<Field> {
    let in_file = |name, at| Field::only_in_file(name).at(at).only_if_there();
    let lifetime = |name, at| in_file(name, at).one_of("lifetime");
    let secret = |flag, at, help| {
        Field::secret(flag, WhenUnchanged::Refuse, help)
            .at(at)
            .only_if_there()
    };
    vec![
        Field::texts(
            "os",
            "A system that it is for: Android, Chrome, IoT, Linux, Mac, Windows, WindowsUWP or iOS",
        )
        .heading("OS")
        .without_commas()
        .in_list(),
        Field::texts("source-user", "A user or group that it is for")
            .heading("Source users")
            .without_commas()
            .in_list(),
        Field::choice(
            "save-user-credentials",
            &["0", "1", "2", "3"],
            "Whether the agent keeps the credentials of a user. The vendor does not say what the numbers mean",
        )
        .file_takes_any(),
        Field::texts(
            "third-party-vpn-client",
            "The adapter of another VPN client, such as `PAN Virtual Ethernet Adapter`",
        )
        .at("/third_party_vpn_clients")
        .heading("Third-party VPN clients")
        .without_commas(),
        Field::text(
            "certificate",
            "The certificate profile that a certificate of the user has to match",
        )
        .at("/certificate/criteria/certificate_profile")
        .heading("Certificate profile"),
        Field::text(
            "client-certificate",
            "The name of the certificate that the agent shows",
        )
        .at("/client_certificate/local"),
        in_file("client-certificate-scep", "/client_certificate/scep")
            .heading("Client certificate from SCEP"),
        secret(
            "passcode",
            "/agent_ui/passcode",
            "the passcode with which a user can turn the agent off",
        ),
        secret(
            "uninstall-password",
            "/agent_ui/uninstall_password",
            "the password with which a user can remove the agent",
        ),
        in_file("override-timeout", "/agent_ui/agent_user_override_timeout"),
        in_file("max-overrides", "/agent_ui/max_agent_user_overrides"),
        in_file("welcome-page", "/agent_ui/welcome_page"),
        in_file(
            "cookie-certificate",
            "/authentication_override/cookie_encrypt_decrypt_cert",
        ),
        in_file("generate-cookie", "/authentication_override/generate_cookie"),
        lifetime(
            "cookie-lifetime-in-days",
            "/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_days",
        ),
        lifetime(
            "cookie-lifetime-in-hours",
            "/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_hours",
        ),
        lifetime(
            "cookie-lifetime-in-minutes",
            "/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_minutes",
        ),
        Field::only_in_file("gateways"),
        Field::only_in_file("gp-app-config").heading("Agent options"),
        in_file("custom-checks", "/custom_checks"),
        in_file("hip-collection", "/hip_collection").heading("HIP collection"),
        in_file("internal-host-detection", "/internal_host_detection"),
        in_file("internal-host-detection-v6", "/internal_host_detection_v6")
            .heading("Internal host detection IPv6"),
        in_file(
            "machine-account-exists",
            "/machine_account_exists_with_serialno/yes",
        )
        .one_of("machine account"),
        in_file(
            "no-machine-account",
            "/machine_account_exists_with_serialno/no",
        )
        .one_of("machine account"),
    ]
}

fn with_calls(resource: Resource<AgentProfilesClient>) -> Resource<AgentProfilesClient> {
    resource
        .list_by_offset_checked(PAGE, async |client, query, offset| {
            let list = async |options| client.list(&options, None).await;
            page(&query, offset, list).await
        })
        .create(async |client, body: AgentProfilesCreateModel| client.create(&body, None).await)
        // Not the SDK's type, which needs the name.
        .replace_checked(async |client, found, body: Value| {
            let body: AgentProfilesUpdateModel = named(body, &found.id)?;
            Ok(client.update(&body, None).await?)
        })
        // The vendor documents no body for the answer to a change.
        .answers_with_receipt()
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which its users may not be able to connect, or do it as another profile says"
                    .into(),
            ))
        })
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_from_elsewhere(before, after, given)?;
    refuse_unknown_system(before, given)?;
    refuse_two_addresses(given)?;
    let is_new = !before["agent_ui"].is_object();
    // The shared check lets go what holds a secret. Here each change needs a word on both.
    if !is_new && after.get("agent_ui").is_none() && given.get("agent_ui").is_none() {
        return Err(Error::Operational(
            "the definition has no `agent_ui`, so the profile would lose `agent_ui.passcode` and \
             `agent_ui.uninstall_password`; put it in with both, or set `agent_ui` to null to remove it"
                .into(),
        ));
    }
    let ui = &given["agent_ui"];
    if is_new && ui.is_object() {
        for secret in SECRETS {
            if is_untold(ui, secret) {
                return Err(refuse_untold(&format!("agent_ui.{secret}")));
            }
        }
    }
    Ok(())
}

/// A gateway has a name or an address. The SDK would send both.
fn refuse_two_addresses(given: &Value) -> Result<(), Error> {
    for kind in ["external", "internal"] {
        let gateways = given["gateways"][kind]["list"].as_array();
        let has_both = |gateway: &Value| {
            let choice = &gateway["choice"];
            !choice["fqdn"].is_null() && !choice["ip"].is_null()
        };
        if gateways.is_some_and(|gateways| gateways.iter().any(has_both)) {
            return Err(Error::Operational(format!(
                "a gateway in `gateways.{kind}.list` has both `choice.fqdn` and `choice.ip`; it takes one of them"
            )));
        }
    }
    Ok(())
}
