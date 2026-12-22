//! `scm tenancy`: tenants in the cloud. The registered tenants on this machine are in [`crate::tenant`].

use std::collections::HashSet;

use clap::{Arg, ArgAction, Command};
use scm_sdk::data::{Optional, Patch};
use scm_sdk::shared::tenancy::TenantServiceGroupsClient;
use scm_sdk::shared::tenancy::models::{
    TenantServiceGroup, TenantServiceGroupListResponse, TsgAncestorsOptions, TsgChildrenOptions,
    TsgSortOrder,
};
use scm_sdk::{Error as SdkError, ErrorKind, Result as SdkResult};
use serde_json::Value;

use crate::error::Error;
use crate::resource::{Field, IdForm, Identity, Names, Resource, Shows, keep_texts};
use crate::tenant::Service;

const HIERARCHY: &str = "hierarchy";
const INCLUDE_SELF: &str = "include-self";
const SORT: &str = "sort";

const ABOUT: &str = "These are the tenants in Strata Cloud Manager. Each is a tenant service group \
                     (TSG), and its ID is its TSG ID. `scm tenant` manages registered tenants, which \
                     are credentials saved on this machine. The global flag `--tenant` names one of \
                     those: the one to sign in with.";

/// The API's documentation says so of each of these calls.
const OWN_TENANT: &str = "The service may refuse this unless you sign in to that very tenant, with a \
                          registered tenant that has its TSG ID.";

pub(crate) fn command() -> Command {
    tenants()
        .command()
        .visible_aliases(["tsg", "tsgs"])
        .after_help(ABOUT)
        .mut_subcommands(|command| match command.get_name() {
            "update" | "delete" | "ancestors" | "children" => command.after_help(OWN_TENANT),
            _ => command,
        })
}

pub(crate) fn tenants() -> Resource<TenantServiceGroupsClient> {
    Resource::new(
        Names {
            name: "tenancy",
            one: "tenant",
            about: "Tenants in the cloud",
        },
        Identity::id(IdForm::Digits, "/id").named("/display_name"),
        Service::Sase,
        TenantServiceGroupsClient::new,
    )
    .fields([
        Field::text("parent-id", "The TSG ID of the tenant directly above it")
            .only_on_create()
            .in_list(),
        Field::text(
            "support-contact",
            "The email address to contact for support",
        ),
        Field::text("vertical", "The industry, such as `High Tech` or `Finance`"),
    ])
    .fields(
        [
            "name",
            "children",
            "idp-enabled",
            "inactivity-timeout",
            "local-enabled",
            "role-optimized-nav-experience",
            "scim-enabled",
        ]
        .map(|name| Field::read_only(name).only_in_json()),
    )
    .filters([hierarchy()])
    .list(async |client, query| items(client.list(query.filter(HIERARCHY), None).await?))
    .get(async |client, id| Ok(named(client.get(&id, None).await?)))
    .prepare(prepare)
    .create(async |client, body| Ok(named(client.create(&body, None).await?)))
    .update(async |client, found, changes| {
        Ok(named(client.update(&found.id, &changes, None).await?))
    })
    .delete(async |client, found| client.delete(&found.id, None).await)
    .delete_warning(async |client, found| {
        // Without options, only those directly below.
        let options = TsgChildrenOptions::new();
        let below = items(client.list_children(&found.id, &options, None).await?)?;
        Ok(match below.len() {
            0 => None,
            1 => Some("which has 1 tenant directly below it".into()),
            count => Some(format!("which has {count} tenants directly below it")),
        })
    })
    .action(
        Command::new("ancestors")
            .about("List the tenants above one tenant")
            .args([
                Arg::new(SORT)
                    .long(SORT)
                    .value_name("ORDER")
                    .value_parser(["asc", "desc"])
                    .help("`asc` starts at the top, `desc` at the tenant"),
                include_self(),
            ]),
        Shows::Items,
        async |client, found, matches| {
            let mut options = TsgAncestorsOptions::new();
            options.sort = matches.get_one::<String>(SORT).map(|sort| {
                if sort == "desc" {
                    TsgSortOrder::Desc
                } else {
                    TsgSortOrder::Asc
                }
            });
            options.include_self = matches.get_flag(INCLUDE_SELF).then_some(true);
            let above = client.list_ancestors(&found.id, &options, None).await?;
            Ok(items(above)?)
        },
    )
    .action(
        Command::new("children")
            .about("List the tenants directly below one tenant")
            .args([hierarchy(), include_self()]),
        Shows::Items,
        async |client, found, matches| {
            let mut options = TsgChildrenOptions::new();
            options.hierarchy = matches.get_flag(HIERARCHY).then_some(true);
            options.include_self = matches.get_flag(INCLUDE_SELF).then_some(true);
            let below = client.list_children(&found.id, &options, None).await?;
            Ok(items(below)?)
        },
    )
}

fn hierarchy() -> Arg {
    Arg::new(HIERARCHY)
        .long(HIERARCHY)
        .action(ArgAction::SetTrue)
        .help(
            "Put all tenants below each tenant inside it, as `children`; only JSON output shows them",
        )
}

fn include_self() -> Arg {
    Arg::new(INCLUDE_SELF)
        .long(INCLUDE_SELF)
        .action(ArgAction::SetTrue)
        .help("List the tenant itself too")
}

/// The SDK takes any JSON object, or no body at all, for a list. That does not mean that there are no
/// tenants. Nor does it look at the number of tenants that the service announces, and a part of a list
/// must not be taken for the whole.
///
/// `Resource::list_with_total` does not fit: it compares with the items of the list itself, while this
/// number may count the tenants inside them too. The lists of the actions need the check as well.
fn items(answer: TenantServiceGroupListResponse) -> SdkResult<Vec<TenantServiceGroup>> {
    let Patch::Value(items) = answer.items else {
        return Err(SdkError::new(ErrorKind::Decode));
    };
    if let Patch::Value(announced) = answer.count
        && usize::try_from(announced)
            .is_ok_and(|count| count > different(&items, &mut HashSet::new()))
    {
        return Err(SdkError::new(ErrorKind::Pagination));
    }
    Ok(items.into_iter().map(named).collect())
}

/// How many different tenants there are, with those inside others: in the API's documentation, the
/// number that the service announces has them too.
fn different<'a>(tenants: &'a [TenantServiceGroup], seen: &mut HashSet<&'a str>) -> usize {
    let mut count = 0;
    for tenant in tenants {
        let is_new = match &tenant.id {
            Optional::Value(id) => seen.insert(id),
            Optional::Unset => true,
        };
        count += usize::from(is_new);
        if let Patch::Value(children) = &tenant.children {
            count += different(children, seen);
        }
    }
    count
}

/// The API's documentation has examples of tenants with a `name` and no `display_name`.
fn named(mut tenant: TenantServiceGroup) -> TenantServiceGroup {
    if !matches!(tenant.display_name, Patch::Value(_)) && matches!(tenant.name, Patch::Value(_)) {
        tenant.display_name = tenant.name.clone();
    }
    if let Patch::Value(children) = tenant.children {
        tenant.children = Patch::Value(children.into_iter().map(named).collect());
    }
    tenant
}

/// The API's documentation does not say whether a change keeps a field that is left out. The SDK takes
/// any industry.
fn prepare(body: &mut Value, current: Option<&Value>) -> Result<(), Error> {
    let checked = ["display_name", "support_contact"];
    let kept = ["display_name", "support_contact", "vertical"];
    keep_texts(body, current, "tenant", &kept, &checked)?;
    let parent = body["parent_id"].as_str();
    if parent.is_some_and(|id| !(1..=32).contains(&id.len()) || !is_digits(id)) {
        return Err(Error::Operational(
            "`parent_id` must be a TSG ID, which has 1 to 32 digits".into(),
        ));
    }
    Ok(())
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}
