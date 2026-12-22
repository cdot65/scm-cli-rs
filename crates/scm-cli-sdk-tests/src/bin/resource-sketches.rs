//! Test-only program, never shipped: three real resources of the SDK, described to see whether the
//! shape of a description (ADR 0006) holds for clients that have little in common. The domains ship
//! their own descriptions, and a sketch goes when its resource ships and it proves nothing else. `tests/sketches.rs` runs it.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{Arg, Command};
use scm_cli::connection::under;
use scm_cli::resource::{
    Area, ContainerKind, Field, IdForm, Identity, More, Names, Need, Query, Resource, Rulebase,
    Shows, WorkspaceForm,
};
use scm_cli::tenant::Service;
use scm_cli::{Error, Program};
use scm_sdk::airs::management::models::CustomerApp;
use scm_sdk::airs::management::{CustomerAppsClient, ManagementClient, PaginationOptions};
use scm_sdk::strata::objects::AddressClient;
use scm_sdk::strata::security::SecurityRuleClient;
use scm_sdk::strata::{Container, ListOptions, RuleMoveRequest, Rulebase as SdkRulebase};
use scm_sdk::{Error as SdkError, ErrorKind};

fn main() -> ExitCode {
    let mut root = scm_cli::command();
    for domain in domains() {
        let command = domain.command();
        root = root.mut_subcommand(command.get_name(), |_| command.clone());
    }
    let args: Vec<_> = std::env::args_os().collect();
    let program = Program::started_as(args.first());
    scm_cli::run_with(root, args, |matches| {
        let (name, matches) = matches
            .subcommand()
            .ok_or_else(|| Error::Usage("a command is required".into()))?;
        let domains = domains();
        let mut domains = domains.iter();
        match domains.find(|domain| domain.command().get_name() == name) {
            Some(domain) => domain.run(program, matches),
            None => Err(Error::Usage("not in this program".into())),
        }
    })
}

fn domains() -> [Area; 2] {
    let objects = Area::new("objects", "Objects").short("obj");
    let security = Area::new("security", "Security").short("sec");
    [
        Area::new("firewalls", "Firewalls").short("ngfw").areas([
            objects.resource(addresses()),
            security.resource(security_rules()),
        ]),
        Area::new("airs", "Prisma AIRS").resource(customer_apps()),
    ]
}

/// About a hundred Strata clients differ only in their types, so their calls are written once. The
/// compiler still checks the types of each.
macro_rules! strata_calls {
    ($resource:expr) => {
        $resource
            .containers(ContainerKind::ALL)
            .list_by_offset(200, async |client, query, offset| {
                let page = client.list(&strata_options(&query, offset)?, None).await?;
                Ok((page.data, page.total))
            })
            .get(async |client, id| client.get(&id, None).await)
            .create(async |client, body| client.create(&body, None).await)
            .replace(async |client, found, body| client.update(&found.id, &body, None).await)
            .delete(async |client, found| client.delete(&found.id, None).await)
    };
}

fn strata_options(query: &Query, offset: u64) -> scm_sdk::Result<ListOptions> {
    let offset = u32::try_from(offset).map_err(|_| SdkError::new(ErrorKind::Validation))?;
    let mut options = ListOptions::new().limit(query.size).offset(offset);
    if let Some(container) = &query.container {
        let name = container.name().to_owned();
        options = options.container(match container.kind() {
            ContainerKind::Folder => Container::Folder(name),
            ContainerKind::Snippet => Container::Snippet(name),
            ContainerKind::Device => Container::Device(name),
        });
    }
    Ok(match &query.name {
        Some(name) => options.name(name),
        None => options,
    })
}

/// Generated client, containers, offsets, four fields of which an item has one.
fn addresses() -> Resource<AddressClient> {
    let value = |flag, help| Field::text(flag, help).one_of("value").required().in_list();
    strata_calls!(Resource::new(
        Names {
            name: "addresses",
            one: "address",
            about: "Addresses",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        AddressClient::new,
    ))
    .fields([
        value("ip-netmask", "An address with an optional prefix length"),
        value("ip-range", "A first and a last address with - between them"),
        value("ip-wildcard", "An address with a wildcard mask"),
        value("fqdn", "A domain name"),
        Field::text("description", "What it is for"),
        Field::texts("tag", "A tag"),
    ])
}

/// Every call that writes takes the rulebase, and a list without it has only the rules before.
fn security_rules() -> Resource<(SecurityRuleClient, SdkRulebase)> {
    Resource::new(
        Names {
            name: "rules",
            one: "security rule",
            about: "Security rules",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        |client| Ok((SecurityRuleClient::new(client)?, SdkRulebase::Pre)),
    )
    .containers(ContainerKind::ALL)
    .rulebase(|(client, _), rulebase| {
        let rulebase = match rulebase {
            Rulebase::Pre => SdkRulebase::Pre,
            Rulebase::Post => SdkRulebase::Post,
        };
        Ok((client, rulebase))
    })
    .fields([
        Field::choice("action", &["allow", "deny"], "What to do").in_list(),
        Field::texts("from", "A zone that traffic comes from"),
        Field::texts("to", "A zone that traffic goes to"),
    ])
    .list_by_offset(200, async |(client, rulebase), query, offset| {
        let options = strata_options(&query, offset)?.position(rulebase);
        let page = client.list(&options, None).await?;
        Ok((page.data, page.total))
    })
    .get(async |(client, _), id| client.get(&id, None).await)
    .create(async |(client, rulebase), body| client.create(&body, rulebase, None).await)
    .replace(async |(client, rulebase), found, body| {
        client.update(&found.id, &body, rulebase, None).await
    })
    .delete(async |(client, rulebase), found| client.delete(&found.id, rulebase, None).await)
    .action(
        Command::new("move")
            .about("Move one security rule to an end of its rulebase")
            .arg(
                Arg::new("end")
                    .long("end")
                    .value_parser(["top", "bottom"])
                    .required(true)
                    .help("The end to move it to"),
            ),
        Shows::Item,
        async |(client, rulebase), found, matches| {
            let is_top = matches
                .get_one::<String>("end")
                .is_some_and(|end| end == "top");
            let place = if is_top {
                RuleMoveRequest::top()
            } else {
                RuleMoveRequest::bottom()
            };
            let place = place.with_rulebase(rulebase);
            Ok(client.move_rule(&found.id, &place, None).await?)
        },
    )
}

/// Read by name, listed with a next offset instead of a total, in a workspace. Its update takes the
/// ID that is in the item, not the name. Whether the service takes the UUID of a workspace is not known.
fn customer_apps() -> Resource<CustomerAppsClient> {
    Resource::new(
        Names {
            name: "customer-apps",
            one: "customer app",
            about: "Customer apps",
        },
        Identity::name("/app_name"),
        Service::Apps,
        |client| Ok(ManagementClient::new(under(&client, "/aisec")?)?.customer_apps()),
    )
    .workspace(Need::Optional, WorkspaceForm::Uuid, |client, id| {
        client.with_workspace(&id)
    })
    .fields([
        Field::text("model-name", "The model that it uses").in_list(),
        Field::text("cloud-provider", "Where it runs").in_list(),
        Field::text("environment", "Such as production").in_list(),
    ])
    .list_by_offset(100, async |client, query, offset| {
        let mut page = PaginationOptions::default();
        (page.offset, page.limit) = (offset, query.size);
        let page = client.list(page, None).await?;
        // An answer without the list is no empty list.
        let unknown = || SdkError::new(ErrorKind::Decode);
        let apps = page.customer_apps.into_option().ok_or_else(unknown)?;
        let next = page.next_offset.into_option();
        let next = next.map(|next| next.as_u64().ok_or_else(unknown));
        Ok((apps, More::NextOffset(next.transpose()?)))
    })
    .get(async |client, name| client.get(&name, None).await)
    .replace(async |client, _, body: CustomerApp| {
        let id = body.customer_app_id.clone().into_option();
        let id = id.ok_or_else(|| SdkError::new(ErrorKind::Validation))?;
        client.update(&id, &body, None).await
    })
}
