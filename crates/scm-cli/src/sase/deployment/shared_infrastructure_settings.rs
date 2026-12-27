use scm_sdk::prisma_access::deployment::models::shared_infrastructure_settings::SharedInfrastructureSettingsUpdateModel;
use scm_sdk::{Client, RawRequest, Result as SdkResult};
use serde_json::{Map, Value};

use super::{NOT_LIVE, refuse_empty};
use crate::error::Error;
use crate::redact;
use crate::resource::{Failure, Field, Names, Resource, WhenUnchanged, spell_all};
use crate::sase::request;
use crate::tenant::Service;

const PATH: &str = "/config/deployment/v1/shared-infrastructure-settings";
const SUBNETS: [&str; 2] = ["infrastructure_subnet", "infrastructure_subnet_ipv6"];

/// What the service shows in another form or under another name than the vendor's document, and so the SDK, has for a
/// change. Both names are here.
const DISPUTED: [&str; 7] = [
    "egress_ip_notification_url",
    "connector_connector_blocks",
    "connector_connector_blocks_v6",
    "connector_application_blocks",
    "connector_application_blocks_v6",
    "connector-connector-blocks",
    "connector-application-blocks",
];

/// Where `settle` leaves word for `prepare`, which runs only if something is sent. It is in no request.
const LOST: &str = "(could be lost)";

/// The SDK cannot read what the service sends (scm-sdk-rs issue 54), so this goes without its types for an answer.
pub(super) fn shared_infrastructure_settings() -> Resource<Client, ()> {
    Resource::singleton(
        Names {
            name: "shared-infrastructure-settings",
            one: "shared infrastructure settings",
            about: "Addresses and BGP number that Prisma Access uses for itself",
        },
        Service::Strata,
        Ok,
    )
    .fields([
        Field::text(
            "infrastructure-subnet",
            "The IPv4 subnet for Prisma Access itself",
        ),
        Field::text(
            "infrastructure-subnet-ipv6",
            "The IPv6 subnet for Prisma Access itself",
        )
        .heading("Infrastructure subnet IPv6"),
        Field::text("infra-bgp-as", "The BGP AS number of Prisma Access")
            .heading("Infrastructure BGP AS"),
        Field::read_only("egress-ip-notification-url")
            .at("/egress_ip_notification_url/result/url")
            .or_at("/egress_ip_notification_url")
            .heading("Egress IP notification URL"),
        Field::read_only("connector-connector-blocks").heading("Connector blocks"),
        Field::read_only("connector-connector-blocks-v6").heading("Connector blocks IPv6"),
        Field::read_only("connector-application-blocks").heading("Application blocks"),
        Field::read_only("connector-application-blocks-v6").heading("Application blocks IPv6"),
        Field::read_only("ipv6").heading("IPv6").only_if_there(),
        Field::read_only("tunnel-monitor-ip-address").heading("Tunnel monitor IP address"),
        Field::read_only("captive-portal-redirect-ip-address")
            .heading("Captive portal redirect IP address"),
        Field::read_only("loopback-ips").heading("Loopback IPs"),
        Field::read_only("api-key").heading("API key"),
        Field::read_only("in_folder").at("/folder").heading("Folder"),
    ])
    // No request takes it.
    .secret_at("/api_key", WhenUnchanged::LeaveOut)
    .settle_export(|settings| {
        if let Some(fields) = settings.as_object_mut() {
            fields.remove("api_key");
        }
    })
    .address_at("/egress_ip_notification_url/result/url")
    // The vendor documents the address itself here. `address_at` would hide the object that the service sends, so an
    // address with a secret in it is hidden as a whole.
    .secret_unless(
        "/egress_ip_notification_url",
        WhenUnchanged::LeaveOut,
        |settings, name| {
            settings[name].as_str().is_none_or(|address| {
                redact::address(address) == address && !redact::has_key_in_path(address)
            })
        },
    )
    // Nobody knows what the others can say, such as the name of an account.
    .secret_text_unless(
        "/egress_ip_notification_url/**",
        WhenUnchanged::LeaveOut,
        |_, place, text| match place {
            "/egress_ip_notification_url/result/url" => !redact::has_key_in_path(text),
            "/egress_ip_notification_url/@status" => true,
            _ => ["", "ok", "success"].contains(&text.to_ascii_lowercase().as_str()),
        },
    )
    .settle(settle)
    .prepare(|body, _| {
        if let Some(there) = body.get(LOST).and_then(Value::as_str) {
            return Err(could_lose(there));
        }
        // `settle` has seen that there is nothing in them.
        if let Some(fields) = body.as_object_mut() {
            fields.retain(|name, _| !DISPUTED.contains(&name.as_str()));
        }
        refuse_empty(body)
    })
    .change_help(
        "Prisma Access needs the infrastructure subnet for itself. Once it is in use, another one can need a request \
         to Palo Alto Networks and a maintenance window.\n\n\
         scm changes only the subnets and the BGP AS number. The service shows the address for egress IP \
         notifications and the blocks of connectors in another form than the vendor documents for a change, and \
         nobody knows which one it takes. So if there are any, scm changes nothing: use the web interface.",
    )
    .export_note("The API key is not in the file, because only the service sets it.")
    .difference_note(new_subnet)
    .get_checked(async |client, ()| {
        let settings = client.send_json(RawRequest::read(PATH), None).await;
        answered(settings)
    })
    .replace_checked(
        async |client, (), body: SharedInfrastructureSettingsUpdateModel| {
            let request = request(&client, "PUT", PATH, &body)?;
            answered(client.send_json(request, None).await)
        },
    )
    .done_note(NOT_LIVE)
}

fn answered(settings: SdkResult<Map<String, Value>>) -> Result<Map<String, Value>, Failure> {
    settings.map_err(Failure::of_strata)
}

/// Whether the service has something there. It always shows the object around the address.
fn is_used(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(answer) => answer
            .get("result")
            .is_none_or(|result| is_used(&result["url"])),
        _ => true,
    }
}

/// Refuses to send what the service may take in another form, and to lose it without a word.
fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    let is_other = |name: &&str| !given[*name].is_null() && given[*name] != before[*name];
    let others: Vec<&str> = DISPUTED.into_iter().filter(is_other).collect();
    if !others.is_empty() {
        return Err(Error::Operational(format!(
            "scm does not change {}, because nobody knows in which form the service takes it; use the web interface \
             of Strata Cloud Manager",
            spell_all(others, "and")
        )));
    }
    let there: Vec<&str> = DISPUTED
        .into_iter()
        .filter(|name| is_used(&before[*name]))
        .collect();
    if there.is_empty() {
        return Ok(());
    }
    let there = spell_all(there, "and");
    if before != after {
        return Err(could_lose(&there));
    }
    // Only `replace` sends what does not change. In both, it is no change for the others.
    for settings in [before, after] {
        settings[LOST] = there.as_str().into();
    }
    Ok(())
}

fn could_lose(there: &str) -> Error {
    Error::Operational(format!(
        "nothing was changed: the settings have {there}, which a change could lose, because nobody knows in which form \
         the service takes it; use the web interface of Strata Cloud Manager"
    ))
}

fn new_subnet(before: &Value, after: &Value) -> Option<String> {
    let is_new = |name: &&str| !before[*name].is_null() && before[*name] != after[*name];
    SUBNETS.iter().any(is_new).then(|| {
        "this changes the infrastructure subnet, which can cut off sites and users, and can need a request to Palo \
         Alto Networks and a maintenance window to take back"
            .into()
    })
}
