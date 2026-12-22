//! Test-only program, never shipped: eight real resources of the SDK, described to see whether the
//! shape of a description (ADR 0006) holds for clients that have little in common. The domains ship
//! their own descriptions, which may differ. `tests/sketches.rs` runs it.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{Arg, ArgAction, Command};
use scm_cli::connection::under;
use scm_cli::resource::{
    Area, ContainerKind, Field, IdForm, Identity, More, Names, Need, Query, Resource, Rulebase,
    Shows,
};
use scm_cli::tenant::Service;
use scm_cli::{Error, Program, flags};
use scm_sdk::airs::management::models::CustomerApp;
use scm_sdk::airs::management::{CustomerAppsClient, ManagementClient, PaginationOptions};
use scm_sdk::shared::iam::{
    IamAccessPoliciesClient, IamAccessPolicyListOptions, IamScopesClient, IamServiceAccountsClient,
    IamUsersClient,
};
use scm_sdk::shared::tenancy::{TenantServiceGroupsClient, TsgAncestorsOptions};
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

fn domains() -> [Area; 4] {
    let objects = Area::new("objects", "Objects").short("obj");
    let security = Area::new("security", "Security").short("sec");
    [
        Area::new("firewalls", "Firewalls").short("ngfw").areas([
            objects.resource(addresses()),
            security.resource(security_rules()),
        ]),
        Area::new("iam", "Identity and access management")
            .resource(scopes())
            .resource(access_policies())
            .resource(service_accounts())
            .resource(users()),
        Area::new("tenancy", "Tenants in the cloud").resource(tenants()),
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
    .position(|(client, _), rulebase| {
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

/// Hand-written client, only a name, everything in one page, an update that takes a whole item.
fn scopes() -> Resource<IamScopesClient> {
    Resource::new(
        Names {
            name: "scopes",
            one: "scope",
            about: "Scopes",
        },
        // The update takes the name of the item from the path only.
        Identity::name("/name").name_is_fixed(),
        Service::Sase,
        |client| IamScopesClient::new(under(&client, "/iam/v1")?),
    )
    .fields([Field::text("description", "What it is for").in_list()])
    .list(async |client, _| Ok(client.list(None).await?.items))
    .get(async |client, name| client.get(&name, None).await)
    .create(async |client, body| client.create(&body, None).await)
    .replace(async |client, found, body| client.update(&found.id, &body, None).await)
    .delete(async |client, found| client.delete(&found.id, None).await)
}

/// No name and no update, so there is no `update`, `replace`, `export` or `import` either.
fn access_policies() -> Resource<IamAccessPoliciesClient> {
    let field = |flag, help| Field::text(flag, help).required().in_list();
    Resource::new(
        Names {
            name: "access-policies",
            one: "access policy",
            about: "Access policies",
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Sase,
        |client| IamAccessPoliciesClient::new(under(&client, "/iam/v1")?),
    )
    .fields([
        field("principal", "Who gets the role"),
        field("role", "The role"),
        field("resource", "What the role is for"),
    ])
    .filters([
        Arg::new("principal")
            .long("principal")
            .value_name("PRINCIPAL")
            .help("Show only what this user or service account has"),
        Arg::new("role")
            .long("role")
            .value_name("ROLE")
            .help("Show only where this role is given"),
    ])
    .list(async |client, query| {
        let mut options = IamAccessPolicyListOptions::new();
        options.principal = query.filter("principal");
        options.role = query.filter("role");
        Ok(client.list(&options, None).await?.items().to_vec())
    })
    .get(async |client, id| client.get(&id, None).await)
    .create(async |client, body| client.create(&body, None).await)
    .delete(async |client, found| client.delete(&found.id, None).await)
}

/// The service makes the client secret, and shows it only when it makes the account or a new secret.
fn service_accounts() -> Resource<IamServiceAccountsClient> {
    Resource::new(
        Names {
            name: "service-accounts",
            one: "service account",
            about: "Service accounts",
        },
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .name_is_fixed(),
        Service::Sase,
        |client| IamServiceAccountsClient::new(under(&client, "/iam/v1")?),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::text("contact-email", "Whom to write to"),
        Field::read_only("client-id"),
    ])
    .shown_once("create", "/client_secret")
    .shown_once("reset", "/client_secret")
    .list(async |client, _| Ok(client.list(None).await?.items().to_vec()))
    .get(async |client, id| client.get(&id, None).await)
    .create(async |client, body| client.create(&body, None).await)
    .update(async |client, found, changes| client.update(&found.id, &changes, None).await)
    .delete(async |client, found| client.delete(&found.id, None).await)
    .action(
        Command::new("reset")
            .about("Give one service account a new client secret")
            .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async |client, found, _| Ok(client.reset(&found.id, None).await?),
    )
}

/// Only `create`, and people go by their email address.
fn users() -> Resource<IamUsersClient> {
    let field = |flag, help| Field::text(flag, help).required();
    Resource::new(
        Names {
            name: "users",
            one: "user",
            about: "Users",
        },
        Identity::name("/email"),
        Service::Sase,
        |client| IamUsersClient::new(under(&client, "/iam/v1")?),
    )
    .fields([
        field("email", "The email address"),
        field("firstname", "The first name"),
        field("lastname", "The last name"),
    ])
    .create(async |client, body| client.create(&body, None).await)
}

/// An ID of digits, a name in another field, and an update that takes only the changes.
fn tenants() -> Resource<TenantServiceGroupsClient> {
    Resource::new(
        Names {
            name: "tenants",
            one: "tenant",
            about: "Tenants",
        },
        Identity::id(IdForm::Digits, "/id").named("/display_name"),
        Service::Sase,
        TenantServiceGroupsClient::new,
    )
    .fields([
        Field::text("parent-id", "The TSG ID of the tenant above it")
            .only_on_create()
            .in_list(),
        Field::text("support-contact", "Whom support writes to"),
        Field::text("vertical", "The industry"),
    ])
    .filters([Arg::new("hierarchy")
        .long("hierarchy")
        .action(ArgAction::SetTrue)
        .help("Show the tenants below each tenant inside it")])
    .list(async |client, query| {
        let page = client.list(query.filter("hierarchy"), None).await?;
        Ok(page.items().to_vec())
    })
    .get(async |client, id| client.get(&id, None).await)
    .create(async |client, body| client.create(&body, None).await)
    .update(async |client, found, changes| client.update(&found.id, &changes, None).await)
    .delete(async |client, found| client.delete(&found.id, None).await)
    .action(
        Command::new("ancestors").about("List the tenants above one tenant"),
        Shows::Items,
        async |client, found, _| {
            let all = TsgAncestorsOptions::default();
            let answer = client.list_ancestors(&found.id, &all, None).await?;
            Ok(answer.items().to_vec())
        },
    )
}

/// Read by name, listed with a next offset instead of a total, in a workspace. Its update takes the
/// ID that is in the item, not the name.
fn customer_apps() -> Resource<CustomerAppsClient> {
    Resource::new(
        Names {
            name: "customer-apps",
            one: "customer app",
            about: "Customer apps",
        },
        Identity::name("/app_name"),
        Service::Apps,
        |client| Ok(ManagementClient::new(client)?.customer_apps()),
    )
    .workspace(Need::Optional, |client, id| client.with_workspace(&id))
    .fields([
        Field::text("model-name", "The model that it uses").in_list(),
        Field::text("cloud-provider", "Where it runs").in_list(),
        Field::text("environment", "Such as production").in_list(),
    ])
    .list_by_offset(100, async |client, query, offset| {
        let mut page = PaginationOptions::default();
        (page.offset, page.limit) = (offset, query.size);
        let page = client.list(page, None).await?;
        let more = match page.next_offset.into_option() {
            Some(_) => More::Yes,
            None => More::No,
        };
        let apps = page.customer_apps.into_option();
        Ok((apps.unwrap_or_default(), more))
    })
    .get(async |client, name| client.get(&name, None).await)
    .replace(async |client, _, body: CustomerApp| {
        let id = body.customer_app_id.clone().into_option();
        let id = id.ok_or_else(|| SdkError::new(ErrorKind::Validation))?;
        client.update(&id, &body, None).await
    })
}
