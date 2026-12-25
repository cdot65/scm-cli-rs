use clap::Command;
use scm_sdk::prisma_access::deployment::BgpRoutingClient;

use super::{NOT_LIVE, quoted, refuse_empty};
use crate::error::{Error, explain};
use crate::flags;
use crate::resource::{Field, Names, Resource, Shows};
use crate::tenant::Service;

pub(super) fn bgp_routing() -> Resource<BgpRoutingClient, ()> {
    let preference = |name, heading| {
        let field = Field::only_in_file(name).heading(heading).only_if_there();
        field.one_of("routing preference")
    };
    Resource::singleton(
        Names {
            name: "bgp-routing",
            one: "BGP routing settings",
            about: "BGP routing of Prisma Access, for the whole tenant",
        },
        Service::Strata,
        BgpRoutingClient::new,
    )
    .fields([
        preference("default", "Default routing").at("/routing_preference/default"),
        preference("hot-potato-routing", "Hot potato routing")
            .at("/routing_preference/hot_potato_routing"),
        Field::choice(
            "backbone-routing",
            &[
                "no-asymmetric-routing",
                "asymmetric-routing-only",
                "asymmetric-routing-with-load-share",
            ],
            "Whether the two directions may take different ways",
        ),
        Field::texts("outbound-route", "An outbound route for services")
            .at("/outbound_routes_for_services")
            .heading("Outbound routes").without_commas(),
        Field::boolean(
            "accept-route-over-sc",
            "Whether to accept routes over service connections",
        )
        .at("/accept_route_over_SC")
        .heading("Accept routes over SC"),
        Field::boolean(
            "add-host-route-to-ike-peer",
            "Whether to add a host route to the IKE peer",
        )
        .heading("Add host route to IKE peer"),
        Field::boolean("withdraw-static-route", "Whether to withdraw static routes"),
    ])
    .update_note("The routing preference comes from a file: use `replace` or `import`.")
    .change_help("They are for the whole tenant: a wrong value can cut off sites and users.")
    .prepare(|body, _| refuse_empty(body))
    .get(async |client, ()| client.get(None).await)
    .replace(async |client, (), body| client.update(&body, None).await)
    .action(
        Command::new("reset")
            .about("Give all BGP routing settings the values that scm knows as defaults")
            .args([flags::force(), flags::dry_run()])
            .after_help(
                "The values are default routing, `no-asymmetric-routing`, no outbound routes, and false for the rest. \
                 They come from the SDK of the vendor's API. Nobody knows whether a new tenant has the same. This can \
                 cut off sites and users: `export` first keeps what is there.",
            ),
        Shows::Item,
        async |client, (), _| {
            client.delete(None).await?;
            // The SDK gives no answer to this.
            client.get(None).await.map_err(|error| {
                Error::Operational(format!(
                    "the service took the reset, but the settings cannot be read again: {}",
                    explain(&error)
                ))
            })
        },
    )
    .plan("reset", |settings, _| {
        let routes = quoted(&settings["outbound_routes_for_services"]);
        let routes = routes.map_or(String::new(), |routes| {
            format!(", without the outbound routes {routes}")
        });
        Ok(format!(
            "the BGP routing settings to default routing, `no-asymmetric-routing` and false for the rest{routes}, so \
             that sites and users can lose their connection"
        ))
    })
    .done_note(NOT_LIVE)
}
