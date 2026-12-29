use scm_sdk::Client;
use scm_sdk::prisma_access::mobile_agent::AgentProfilesClient;
use scm_sdk::prisma_access::mobile_agent::models::agent_profiles::{
    AgentProfilesCreateModel, AgentProfilesUpdateModel,
};
use serde::Serialize;
use serde_json::Value;

use super::{
    LAST_OF_SIGN_IN, by_name, only_one, refuse_from_elsewhere, refuse_unknown_system, send_or_say,
};
use crate::error::Error;
use crate::resource::{Failure, Field, Identity, Names, Resource, WhenUnchanged, is_same};
use crate::sase::{check_named, named};
use crate::shared::calls::{PAGE, page};
use crate::shared::settle::{is_untold, kept_secret, refuse_untold};
use crate::tenant::Service;

const PATH: &str = "/config/mobile-agent/v1/agent-profiles";
const ONE: &str = "agent profile";

/// The client of the SDK, and one for what it cannot read.
type Clients = (AgentProfilesClient, Client);

/// A list of options, each with a `name` and a `value`. The service completes it with some 68 of its own.
const OPTIONS: &str = "/gp_app_config/config";

/// How many of them a real service took in one request on 2026-12-26. It refused three, also those that it had sent.
const MOST_OPTIONS: usize = 2;

const TOO_MANY: &str = "with one real tenant, the service took at most two options in `gp_app_config`, though it adds \
                        many of its own; a file with one or two of them works with `create`, `replace` and \
                        `import`, and sets every other option to the default of the service";

/// What the service fills in if it is left out, also in a change, whatever was there before.
const FILLED_IN: [&str; 4] = [
    "authentication_override",
    "gateways",
    "hip_collection",
    "save_user_credentials",
];

/// Both are in `agent_ui`. The service gives back each that a profile has, encrypted.
const SECRETS: [&str; 2] = ["passcode", "uninstall_password"];

/// They have no ID, and the request for a change has the name only in its body.
pub(super) fn agent_profiles() -> Resource<Clients> {
    let resource = Resource::new(
        Names {
            name: "agent-profiles",
            one: ONE,
            about: "Agent profiles for mobile users",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        |client| Ok((AgentProfilesClient::new(client.clone())?, client)),
    )
    .fields(fields())
    // The service can have a secret there under a name that nobody has seen.
    .secret_unless("/agent_ui/**", WhenUnchanged::Refuse, |_, name| {
        name == "page"
    })
    .shows_which_secrets()
    .create_note(
        "A new profile with `agent_ui` needs a word on both secrets in it, the passcode and the uninstall password: \
         the secret, or null in a file where there is none. One without `agent_ui` has neither, and scm does not \
         ask about them. The rest of a profile comes from a file.",
    )
    .update_note(
        "What has no flag comes from a file: use `replace` or `import`.",
    )
    .change_help(concat!(
        kept_secret!(),
        " That is so for the passcode and the uninstall password in `agent_ui`, and null in a file removes one. If the \
         profile has one, `replace` refuses a file without `agent_ui`: null for it takes out all of them.\n\n\
         An option in `gp_app_config` that a file leaves out is no difference, because the service adds many of its own: \
         `import` can say `unchanged` although the profile has an option that somebody set and the file does not name.\n\n\
         With one real tenant on 2026-12-26, a request with more than two options was refused with HTTP 400, although \
         a profile there has 68 of them. So `update` was refused. `replace` with a file that has at \
         most two options worked. It sets every other option to the default of the service, also one that somebody \
         set, and so it does with `authentication_override`, `gateways`, `hip_collection` and \
         `save_user_credentials` if the file leaves them out. An `import` that changes a profile keeps these four. \
         It sends only the options of the file too, so every other one gets its default. Without `gp_app_config` in \
         the file it sends all of them, and was refused like `update`. The service \
         refused a profile with timeouts for the override in `agent_ui`.\n\n\
         It decides how the agent of its mobile users signs in and connects. Nobody knows whether the order of the \
         profiles counts, and no command can change it.",
    ))
    .delete_help("It decides how the agent of its mobile users signs in and connects.")
    .prepare(check_named::<AgentProfilesUpdateModel>);
    by_name(with_calls(resource))
        .settle(settle)
        .settle_after(|before, asked, now| {
            expect_welcome_page(before, asked, now);
            expect_more_options(asked, now);
            expect_defaults(asked, now);
        })
        .done_note(LAST_OF_SIGN_IN)
}

fn fields() -> Vec<Field> {
    let in_file = |name, at| Field::only_in_file(name).at(at).only_if_there();
    let lifetime = |name, at| in_file(name, at).one_of("lifetime");
    let secret = |flag, at, help| {
        Field::secret(flag, WhenUnchanged::SendBackEncrypted(&[]), help)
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

fn with_calls(resource: Resource<Clients>) -> Resource<Clients> {
    resource
        .list_by_offset_checked(PAGE, async |(client, _), query, offset| {
            let list = async |options| client.list(&options, None).await;
            page(&query, offset, list).await
        })
        .create_checked(async |(_, client), body: AgentProfilesCreateModel| {
            only_one(send_profile(&client, "POST", &body).await?, ONE)
        })
        // Not the SDK's type, which needs the name.
        .replace_checked(async |(_, client), found, body: Value| {
            let body: AgentProfilesUpdateModel = named(body, &found.id)?;
            match send_profile(&client, "PUT", &body).await? {
                Value::Null => Ok(Value::Null),
                answer => only_one(answer, ONE),
            }
        })
        // The vendor documents no body for the answer to a change, though a real tenant sent one.
        .answers_with_receipt()
        .delete(async |(client, _), found| client.delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which its users may not be able to connect, or do it as another profile says"
                    .into(),
            ))
        })
}

async fn send_profile(
    client: &Client,
    method: &str,
    body: &impl Serialize,
) -> Result<Value, Failure> {
    let body = serde_json::to_value(body).map_err(|_| Failure::Body)?;
    let options = body.pointer(OPTIONS).and_then(Value::as_array);
    let cause = options
        .filter(|options| options.len() > MOST_OPTIONS)
        .map(|_| TOO_MANY);
    send_or_say(client, method, PATH, &body, cause).await
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_from_elsewhere(before, after, given)?;
    refuse_unknown_system(before, given)?;
    refuse_two_addresses(given)?;
    ignore_other_options(before, after);
    let is_new = !before["agent_ui"].is_object();
    // The shared check lets go what holds a secret. Here each change needs a word on each that is there.
    let there = SECRETS.iter().filter(|name| has(before, name));
    let there: Vec<String> = there.map(|name| format!("`agent_ui.{name}`")).collect();
    if !there.is_empty() && after.get("agent_ui").is_none() && given.get("agent_ui").is_none() {
        return Err(Error::Operational(format!(
            "the definition has no `agent_ui`, so the profile would lose {}; put it in with what it would lose, or set \
             `agent_ui` to null to remove it",
            there.join(" and ")
        )));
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

/// Whether the service shows something for a secret of `agent_ui`.
fn has(profile: &Value, secret: &str) -> bool {
    let ui = profile.get("agent_ui");
    ui.and_then(|ui| ui.get(secret))
        .is_some_and(|secret| !secret.is_null())
}

/// The service puts a welcome page into every profile that is sent without one. A page of the user that is still there
/// is none of those: the service did not take it out.
fn expect_welcome_page(before: &mut Value, asked: &mut Value, now: &mut Value) {
    const PAGE: &str = "/agent_ui/welcome_page";
    let is_missing = |profile: &Value, at: &str| profile.pointer(at).is_none_or(Value::is_null);
    let has_stayed = !is_missing(before, PAGE)
        && before.pointer(PAGE) == now.pointer(PAGE)
        && now["agent_ui"]["welcome_page"]["page"] != "factory-default";
    if !is_missing(asked, PAGE) || has_stayed {
        return;
    }
    if let Some(ui) = now.get_mut("agent_ui").and_then(Value::as_object_mut) {
        ui.remove("welcome_page");
        if ui.is_empty() && is_missing(asked, "/agent_ui") {
            now["agent_ui"] = Value::Null;
        }
    }
}

/// The service takes `tunnel-mtu` only as a number and answers with a text.
fn is_same_option(one: &Value, other: &Value) -> bool {
    let with_texts = |option: &Value| {
        let mut option = option.clone();
        let values = option.get_mut("value").and_then(Value::as_array_mut);
        for value in values.into_iter().flatten() {
            if value.is_number() {
                *value = value.to_string().into();
            }
        }
        option
    };
    is_same(Some(&with_texts(one)), Some(&with_texts(other)))
}

/// If the profile has every option that it should have, the others that it has are no difference. A request still has
/// only those that it should have.
fn ignore_other_options(before: &mut Value, after: &Value) {
    if let (Some(Value::Array(there)), Some(Value::Array(asked))) =
        (before.pointer_mut(OPTIONS), after.pointer(OPTIONS))
        && asked
            .iter()
            .all(|option| there.iter().any(|one| is_same_option(option, one)))
        && there.iter().all(|one| {
            let mut named = asked.iter().filter(|option| option["name"] == one["name"]);
            named.clone().next().is_none() || named.any(|option| is_same_option(option, one))
        })
    {
        there.clone_from(asked);
    }
}

/// Leaves only the options that were asked for in `now`, in the same order, because nobody knows whether the service
/// keeps that. One that is missing or has another value stays a difference.
fn expect_more_options(asked: &Value, now: &mut Value) {
    let Some(Value::Array(there)) = now.pointer_mut(OPTIONS) else {
        return;
    };
    if let Some(Value::Array(asked)) = asked.pointer(OPTIONS) {
        let mut found = Vec::new();
        for option in asked {
            let mut all = there.iter();
            let same = all.position(|one| is_same_option(option, one));
            let named = || there.iter().position(|one| one["name"] == option["name"]);
            if let Some(at) = same.or_else(named) {
                let one = there.remove(at);
                found.push(if same.is_some() { option.clone() } else { one });
            }
        }
        // A second value for an option that was asked for.
        there.retain(|one| asked.iter().any(|option| option["name"] == one["name"]));
        found.append(there);
        *there = found;
        return;
    }
    if let Some(config) = now["gp_app_config"].as_object_mut() {
        config.remove("config");
        if config.is_empty() && asked["gp_app_config"].is_null() {
            now["gp_app_config"] = Value::Null;
        }
    }
}

/// What the service filled in is no difference.
fn expect_defaults(asked: &Value, now: &mut Value) {
    let Some(now) = now.as_object_mut() else {
        return;
    };
    for field in FILLED_IN {
        if asked.get(field).is_none_or(Value::is_null) {
            now.remove(field);
        }
    }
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
