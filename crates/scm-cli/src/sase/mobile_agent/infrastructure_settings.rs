use scm_sdk::prisma_access::mobile_agent::InfrastructureSettingsClient;
use scm_sdk::prisma_access::mobile_agent::models::infrastructure_settings::{
    InfrastructureSettingsCreateModel, InfrastructureSettingsUpdateModel,
};
use serde_json::Value;

use super::{LAST_FOR_ALL, by_name};
use crate::error::Error;
use crate::resource::{Failure, Field, Identity, Names, Resource};
use crate::sase::{check_named, named};
use crate::shared::calls::{NO_ID, with_cause};
use crate::tenant::Service;

/// The service shows them only by name, so there is no `list`, and no `export` or `import` either: neither could know
/// that it has all of them. They have an ID, but no request takes it.
pub(super) fn infrastructure_settings() -> Resource<InfrastructureSettingsClient> {
    let resource = Resource::new(
        Names {
            name: "infrastructure-settings",
            one: "set of infrastructure settings",
            about: "Infrastructure settings for mobile users",
        },
        Identity::name("/name").name_is_fixed(),
        Service::Strata,
        InfrastructureSettingsClient::new,
    )
    .fields(fields())
    .help_note(
        "The one real tenant that was asked had no set, and nobody has tried to create or change one. The service shows a \
         set only by its exact name, so there is no `list`, and no `export` or `import`. `get --output json` writes \
         one that `create --file` and `replace --file` take.",
    )
    .create_note("The address pools, the DNS servers and the hostname of the portal come from a file.")
    .update_note(
        "The address pools, the DNS servers and WINS come from a file: use `replace`, which takes the whole set.",
    )
    .change_help(
        "They are for all mobile users of the tenant: with a wrong portal, address pool or DNS server they cannot \
         connect.",
    )
    .delete_help("Without them, mobile users cannot connect.")
    .prepare(prepare);
    by_name(with_calls(resource))
        // The SDK's types do not have it. An item from elsewhere would name it.
        .untyped("/folder")
        .done_note(LAST_FOR_ALL)
}

fn fields() -> Vec<Field> {
    let in_file = |name| Field::only_in_file(name).only_if_there();
    vec![
        Field::text(
            "portal-default-domain",
            "The hostname of the portal in the domain of the vendor",
        )
        .at("/portal_hostname/default_domain/hostname"),
        Field::text(
            "portal-custom-domain",
            "The hostname of the portal in a domain of your own",
        )
        .at("/portal_hostname/custom_domain/hostname"),
        in_file("portal-cname")
            .at("/portal_hostname/custom_domain/cname")
            .heading("Portal CNAME"),
        in_file("portal-ssl-tls-service-profile")
            .at("/portal_hostname/custom_domain/ssl_tls_service_profile")
            .heading("Portal SSL/TLS service profile"),
        Field::only_in_file("ip-pools")
            .required()
            .heading("IP pools"),
        in_file("static-ip-pools").heading("Static IP pools"),
        Field::only_in_file("dns-servers")
            .required()
            .heading("DNS servers"),
        in_file("wins")
            .at("/enable_wins/yes")
            .heading("WINS")
            .one_of("WINS setting"),
        in_file("without-wins")
            .at("/enable_wins/no")
            .heading("Without WINS")
            .one_of("WINS setting"),
        Field::boolean("ipv6", "Whether mobile users get IPv6 addresses").heading("IPv6"),
        Field::integer(
            "udp-attempts",
            "How often a DNS query is repeated before the next server is asked, from 1 to 30",
        )
        .at("/udp_queries/retries/attempts")
        .heading("UDP attempts"),
        Field::integer(
            "udp-interval",
            "After how many seconds a DNS query is repeated, from 1 to 30",
        )
        .at("/udp_queries/retries/interval")
        .heading("UDP interval"),
        Field::read_only("id").heading("ID"),
    ]
}

fn with_calls(
    resource: Resource<InfrastructureSettingsClient>,
) -> Resource<InfrastructureSettingsClient> {
    resource
        .get_checked(async |client, name: String| {
            let listed = client.list(&name, None).await;
            let listed = listed.map_err(|error| with_cause(error.into(), NO_ID))?;
            // The service may take a part of a name.
            let mut own = listed.into_iter().filter(|one| one.name == name);
            let why = match (own.next(), own.next()) {
                (Some(one), None) => return Ok(one),
                (None, _) => {
                    "there is no set of infrastructure settings with that name, which has to be exact: capitals count"
                }
                _ => "the service has several sets of infrastructure settings with that name, so scm does nothing",
            };
            Err(Failure::Own(Error::Operational(why.into())))
        })
        .create(async |client, body: InfrastructureSettingsCreateModel| {
            client.create(&body, None).await
        })
        // Not the SDK's type, which needs the name.
        .replace_checked(async |client, found, body: Value| {
            let body: InfrastructureSettingsUpdateModel = named(body, &found.id)?;
            Ok(client.update(&body, None).await?)
        })
        // The vendor documents no body for the answer to either.
        .answers_with_receipt()
        .delete(async |client, found| client.delete(&found.id, None).await)
        .delete_warning(async |_, _| {
            Ok(Some(
                "after which the mobile users of the tenant cannot connect".into(),
            ))
        })
}

fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let portal = body["portal_hostname"].as_object();
    if portal.is_none_or(|portal| portal.values().all(Value::is_null)) {
        return Err(Error::Operational(
            "the definition needs `portal_hostname`, with `default_domain` or `custom_domain`"
                .into(),
        ));
    }
    for name in ["attempts", "interval"] {
        let number = &body["udp_queries"]["retries"][name];
        if number
            .as_i64()
            .is_some_and(|number| !(1..=30).contains(&number))
        {
            return Err(Error::Operational(format!(
                "`udp_queries.retries.{name}` must be from 1 to 30"
            )));
        }
    }
    check_named::<InfrastructureSettingsUpdateModel>(body, current)
}
