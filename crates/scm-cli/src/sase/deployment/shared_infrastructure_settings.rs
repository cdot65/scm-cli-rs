use scm_sdk::prisma_access::deployment::SharedInfrastructureSettingsClient;
use serde_json::Value;

use super::{NOT_LIVE, refuse_empty};
use crate::error::Error;
use crate::redact;
use crate::resource::{Field, Names, Resource, WhenUnchanged};
use crate::tenant::Service;

const SUBNETS: [&str; 2] = ["infrastructure_subnet", "infrastructure_subnet_ipv6"];
const BLOCKS: [&str; 2] = ["connector-connector-blocks", "connector-application-blocks"];
/// The most blocks in each list, by the vendor's specification.
const MOST_BLOCKS: usize = 100;
/// The most bytes that the SDK takes for a block.
const LONGEST_BLOCK: usize = 256;

pub(super) fn shared_infrastructure_settings() -> Resource<SharedInfrastructureSettingsClient, ()> {
    Resource::singleton(
        Names {
            name: "shared-infrastructure-settings",
            one: "shared infrastructure settings",
            about: "Addresses and BGP number that Prisma Access uses for itself",
        },
        Service::Strata,
        SharedInfrastructureSettingsClient::new,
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
        Field::text(
            "egress-ip-notification-url",
            "The address that is told when egress IP addresses change",
        )
        .heading("Egress IP notification URL"),
        Field::texts(
            "connector-block",
            "An IPv4 block for traffic between connectors",
        )
        .at("/connector-connector-blocks")
        .heading("Connector blocks").without_commas(),
        Field::texts(
            "application-block",
            "An IPv4 block for traffic from connectors to applications",
        )
        .at("/connector-application-blocks")
        .heading("Application blocks").without_commas(),
        Field::read_only("ipv6").heading("IPv6"),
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
    .address_at("/egress_ip_notification_url")
    // It goes back only to where it came from: it is the address.
    .secret_unless(
        "/egress_ip_notification_url",
        WhenUnchanged::SendBack,
        |settings, name| {
            let address = settings[name].as_str();
            !address.is_some_and(redact::has_key_in_path)
        },
    )
    .prepare(check)
    .change_help(
        "Prisma Access needs the infrastructure subnet for itself. Once it is in use, another one can need a request \
         to Palo Alto Networks and a maintenance window.",
    )
    .export_note("The API key is not in the file, because only the service sets it.")
    .difference_note(new_subnet)
    .get(async |client, ()| client.get(None).await)
    .replace(async |client, (), body| client.update(&body, None).await)
    .done_note(NOT_LIVE)
}

/// The SDK refuses all of this only with the request, and does not say why.
fn check(body: &mut Value, _: Option<&Value>) -> Result<(), Error> {
    refuse_empty(body)?;
    for name in BLOCKS {
        let blocks = body[name].as_array().map_or(&[][..], Vec::as_slice);
        if blocks.len() > MOST_BLOCKS {
            return Err(Error::Operational(format!(
                "`{name}` has more than {MOST_BLOCKS} blocks, which the service does not take"
            )));
        }
        let is_wrong = |block: &str| {
            block.trim().is_empty()
                || block.len() > LONGEST_BLOCK
                || block.contains(char::is_control)
        };
        if blocks.iter().filter_map(Value::as_str).any(is_wrong) {
            return Err(Error::Operational(format!(
                "`{name}` has a block that is blank, longer than {LONGEST_BLOCK} bytes, or has a control character"
            )));
        }
    }
    Ok(())
}

fn new_subnet(before: &Value, after: &Value) -> Option<String> {
    let is_new = |name: &&str| !before[*name].is_null() && before[*name] != after[*name];
    SUBNETS.iter().any(is_new).then(|| {
        "this changes the infrastructure subnet, which can cut off sites and users, and can need a request to Palo \
         Alto Networks and a maintenance window to take back"
            .into()
    })
}
