use scm_sdk::Client;
use scm_sdk::prisma_access::mobile_agent::TunnelProfilesClient;
use scm_sdk::prisma_access::mobile_agent::models::tunnel_profiles::{
    TunnelProfileCreateModel, TunnelProfileUpdateModel,
};
use serde_json::Value;

use super::{by_name, only_one, refuse_from_elsewhere, refuse_unknown_system, send};
use crate::error::Error;
use crate::resource::{Field, Identity, Names, Resource};
use crate::sase::{check_named, named};
use crate::shared::calls::{PAGE, page};
use crate::tenant::Service;

const PATH: &str = "/config/mobile-agent/v1/tunnel-profiles";
const ONE: &str = "tunnel profile";

/// The client of the SDK, and one for what it cannot read.
type Clients = (TunnelProfilesClient, Client);

/// They have no ID, and the request for a change has the name only in its body.
pub(super) fn tunnel_profiles() -> Resource<Clients> {
    let resource = Resource::new(
        Names {
            name: "tunnel-profiles",
            one: ONE,
            about: "Tunnel profiles for mobile users",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        |client| Ok((TunnelProfilesClient::new(client.clone())?, client)),
    )
    .fields(fields())
    .update_note(
        "The domains to include and exclude and the settings for cookies come from a file: use `replace` or `import`.",
    )
    .change_help(
        "It decides which traffic of its mobile users goes through the tunnel. Nobody knows whether the order of the \
         profiles counts, and no command can change it.",
    )
    .delete_help("It decides which traffic of its mobile users goes through the tunnel.")
    .prepare(check_named::<TunnelProfileUpdateModel>);
    by_name(with_calls(resource)).settle(settle)
}

fn fields() -> Vec<Field> {
    let lifetime = |name| Field::only_in_file(name).one_of("lifetime").only_if_there();
    let split = |flag, help| Field::texts(flag, help).without_commas();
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
        Field::texts("source-ip", "An address that its users come from")
            .at("/source_address/ip_address")
            .heading("Source IP addresses")
            .without_commas(),
        Field::texts("source-region", "A region that its users come from")
            .at("/source_address/region")
            .heading("Source regions")
            .without_commas(),
        Field::boolean(
            "no-direct-access-to-local-network",
            "Whether to keep users from their local network",
        ),
        Field::boolean(
            "retrieve-framed-ip-address",
            "Whether to take the address of a user from the authentication server",
        )
        .heading("Retrieve framed IP address"),
        split("access-route", "A network that goes through the tunnel")
            .at("/split_tunneling/access_route")
            .heading("Access routes"),
        split(
            "exclude-access-route",
            "A network that does not go through the tunnel",
        )
        .at("/split_tunneling/exclude_access_route")
        .heading("Excluded access routes"),
        split(
            "include-application",
            "An application that goes through the tunnel",
        )
        .at("/split_tunneling/include_applications")
        .heading("Included applications"),
        split(
            "exclude-application",
            "An application that does not go through the tunnel",
        )
        .at("/split_tunneling/exclude_applications")
        .heading("Excluded applications"),
        Field::only_in_file("include-domains")
            .at("/split_tunneling/include_domains")
            .heading("Included domains"),
        Field::only_in_file("exclude-domains")
            .at("/split_tunneling/exclude_domains")
            .heading("Excluded domains"),
        Field::only_in_file("cookie-certificate")
            .at("/authentication_override/accept_cookie/cookie_encrypt_decrypt_cert")
            .only_if_there(),
        Field::only_in_file("generate-cookie")
            .at("/authentication_override/accept_cookie/generate_cookie")
            .only_if_there(),
        lifetime("cookie-lifetime-in-days")
            .at("/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_days"),
        lifetime("cookie-lifetime-in-hours")
            .at("/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_hours"),
        lifetime("cookie-lifetime-in-minutes")
            .at("/authentication_override/accept_cookie/cookie_lifetime/lifetime_in_minutes"),
    ]
}

fn with_calls(resource: Resource<Clients>) -> Resource<Clients> {
    resource
        .list_by_offset_checked(PAGE, async |(client, _), query, offset| {
            let list = async |options| client.list(&options, None).await;
            page(&query, offset, list).await
        })
        .create_checked(async |(_, client), body: TunnelProfileCreateModel| {
            only_one(send(&client, "POST", PATH, &body).await?, ONE)
        })
        // Not the SDK's type, which needs the name.
        .replace_checked(async |(_, client), found, body: Value| {
            let body: TunnelProfileUpdateModel = named(body, &found.id)?;
            only_one(send(&client, "PUT", PATH, &body).await?, ONE)
        })
        .delete(async |(client, _), found| client.delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which its users may get no tunnel, or one of another profile".into(),
            ))
        })
}

fn settle(before: &mut Value, after: &mut Value, given: &Value) -> Result<(), Error> {
    refuse_from_elsewhere(before, after, given)?;
    refuse_unknown_system(before, given)
}
