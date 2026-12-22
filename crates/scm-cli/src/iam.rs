//! `scm iam`: who may do what in a tenant (DESIGN section 6 says where IAM is).

use std::collections::BTreeSet;

use clap::{Arg, ArgGroup, ArgMatches, Command};
use scm_sdk::data::{FiniteNumber, Patch};
use scm_sdk::shared::iam::{
    IamAccessPolicyListOptions, IamClient, IamPermissionListOptions, IamScopeResourceType,
    OAuthUserInfoClient, validate_scope_name,
};
use scm_sdk::{Client, ErrorKind};
use serde_json::Value;

use crate::cli::Globals;
use crate::connection::{Connection, under};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::resource::{
    Area, Field, IdForm, Identity, More, Names, Resource, Shows, hide_suspects, is_plain,
    keep_texts,
};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant, parse_endpoint};

const WORKSPACE: &str = IamScopeResourceType::AIRS_WORKSPACE;

const POLICY: &[Column] = &[
    Column::new("ID", "/id"),
    Column::new("Principal", "/principal"),
    Column::new("Role", "/role"),
    Column::new("Resource", "/resource"),
];

/// What the SDK sends of a scope, and what the service sets itself. The SDK drops the rest.
const SCOPE_FIELDS: &[&str] = &["name", "description", "resources", "id", "tsg_id"];
const BINDING_FIELDS: &[&str] = &["resource_type", "resource_id", "metadata"];

pub(crate) fn command() -> Command {
    area()
        .command()
        .mut_subcommand("users", |users| users.subcommand(verify_command()))
}

pub(crate) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    if let Some(("users", users)) = matches.subcommand()
        && let Some(("verify", matches)) = users.subcommand()
    {
        return verify(program, matches);
    }
    area().run(program, matches)
}

fn area() -> Area {
    Area::new("iam", "Identity and access management")
        .resource(roles())
        .resource(custom_roles())
        .resource(permissions())
        .resource(permission_sets())
        .resource(users())
        .resource(service_accounts())
        .resource(access_policies())
        .resource(scopes())
        .resource(user_info())
}

fn connect(client: Client) -> scm_sdk::Result<IamClient> {
    IamClient::new(under(&client, "/iam/v1")?)
}

fn resource(names: Names, identity: Identity) -> Resource<IamClient> {
    Resource::new(names, identity, Service::Sase, connect)
}

/// A flag of our own that takes one value. The SDK refuses a blank one, but only when it sends it, so
/// a dry run would not notice.
fn flag(name: &'static str, value: &'static str, help: &'static str) -> Arg {
    let parse = |text: &str| {
        // Clap's text is never shown.
        is_plain(text).then(|| text.to_owned()).ok_or("not a value")
    };
    Arg::new(name)
        .long(name)
        .value_name(value)
        .value_parser(parse)
        .help(help)
}

/// The items of a list and how many IAM says there are. An answer without items is no empty list.
fn whole<T>(items: Patch<Vec<T>>, count: Patch<FiniteNumber>) -> scm_sdk::Result<(Vec<T>, More)> {
    let unknown = || scm_sdk::Error::new(ErrorKind::Decode);
    let Patch::Value(items) = items else {
        return Err(unknown());
    };
    let total = match count {
        Patch::Value(count) => More::Total(count.as_u64().ok_or_else(unknown)?),
        Patch::Unset | Patch::Null => More::Unknown,
    };
    Ok((items, total))
}

fn text<'a>(matches: &'a ArgMatches, flag: &str) -> &'a str {
    matches.get_one::<String>(flag).map_or("", String::as_str)
}

fn roles() -> Resource<IamClient> {
    resource(
        Names {
            name: "roles",
            one: "role",
            about: "Built-in roles",
        },
        Identity::name("/name"),
    )
    .fields([
        Field::read_only("label").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("app-id"),
        Field::read_only("permissions"),
        Field::read_only("permission-sets"),
    ])
    .list_with_total(async |client, _| {
        let list = client.roles().list(None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, name| client.roles().get(&name, None).await)
}

fn custom_roles() -> Resource<IamClient> {
    resource(
        Names {
            name: "custom-roles",
            one: "custom role",
            about: "Custom roles",
        },
        Identity::name("/name").name_is_fixed(),
    )
    .fields([
        Field::text("label", "The name that people see").in_list(),
        Field::text("description", "What it is for")
            .required()
            .in_list(),
        Field::texts("permission", "A permission that it gives")
            .at("/permissions")
            .heading("Permissions"),
        Field::only_in_file("permission-sets"),
        Field::read_only("id").heading("ID"),
        Field::read_only("tsg-id"),
        // With those that come from its permission sets.
        Field::read_only("aggregated-permissions"),
    ])
    .prepare(|body, _| check_new_name(body))
    .list_with_total(async |client, _| {
        let list = client.custom_roles().list(None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, name| client.custom_roles().get(&name, None).await)
    .create(async |client, body| client.custom_roles().create(&body, None).await)
    .replace(async |client, found, body| {
        let roles = client.custom_roles();
        roles.update(&found.id, &body, None).await
    })
    .delete(async |client, found| client.custom_roles().delete(&found.id, None).await)
}

/// Only a new item has its name in the body. The SDK refuses other names of custom roles when it sends
/// them. It would create such a scope, but no other call would take the name.
fn check_new_name(body: &Value) -> Result<(), Error> {
    match body["name"].as_str() {
        Some(name) if validate_scope_name(name).is_err() => Err(Error::Operational(
            "`name` must start with a letter, a digit or `_`, and have only letters, digits, `_`, \
             `.` and `-`"
                .into(),
        )),
        _ => Ok(()),
    }
}

fn permissions() -> Resource<IamClient> {
    resource(
        Names {
            name: "permissions",
            one: "permission",
            about: "Permissions",
        },
        Identity::name("/name"),
    )
    .fields([
        Field::read_only("description").in_list(),
        Field::read_only("access-types").in_list(),
        Field::read_only("allowed-apis").heading("Allowed APIs"),
    ])
    .filters([
        flag("service", "SERVICE", "Show only those of this service"),
        flag(
            "resource",
            "RESOURCE",
            "Show only those for this kind of resource",
        ),
        flag("action", "ACTION", "Show only those for this action"),
    ])
    .list_with_total(async |client, query| {
        let mut options = IamPermissionListOptions::new();
        options.service = query.filter("service");
        options.resource = query.filter("resource");
        options.action = query.filter("action");
        let list = client.permissions().list(&options, None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, name| client.permissions().get(&name, None).await)
}

fn permission_sets() -> Resource<IamClient> {
    resource(
        Names {
            name: "permission-sets",
            one: "permission set",
            about: "Permission sets",
        },
        Identity::name("/name"),
    )
    .fields([
        Field::read_only("display-name").in_list(),
        Field::read_only("description").in_list(),
        Field::read_only("parent"),
        Field::read_only("children"),
        Field::read_only("permissions"),
        Field::read_only("supports-custom-roles"),
    ])
    .list_with_total(async |client, _| {
        let list = client.permission_sets().list(None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, name| client.permission_sets().get(&name, None).await)
}

/// IAM lists no users, so there is only `create`, and [`verify`] for one email address.
fn users() -> Resource<IamClient> {
    let field = |flag, help| Field::text(flag, help).required();
    resource(
        Names {
            name: "users",
            one: "user",
            about: "User accounts for single sign-on",
        },
        Identity::name("/email"),
    )
    .fields([
        field("email", "The email address"),
        field("firstname", "The first name"),
        field("lastname", "The last name"),
    ])
    .create(async |client, body| client.users().create(&body, None).await)
}

fn verify_command() -> Command {
    Command::new("verify")
        .about("Show whether an email address has a user account")
        .arg(flag("email", "EMAIL", "The email address").required(true))
}

fn verify(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut answer = Value::Null;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(Service::Sase)?;
        let users = connect(client)?.users();
        let status = users.verify(text(matches, "email"), None).await?;
        answer =
            serde_json::to_value(status).map_err(|_| scm_sdk::Error::new(ErrorKind::Decode))?;
        Ok(())
    })?;
    if !answer["profile_exists"].is_boolean() {
        return Err(Error::Operational(
            "the service did not say whether the email address has a user account".into(),
        ));
    }
    let columns = [Column::new("Profile exists", "/profile_exists")];
    Output::new(&globals).item(&columns, &hide_suspects(&answer))
}

fn service_accounts() -> Resource<IamClient> {
    resource(
        Names {
            name: "service-accounts",
            one: "service account",
            about: "Service accounts",
        },
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .name_is_fixed(),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::text("contact-email", "Whom to write to about it"),
        Field::read_only("client-id").in_list(),
        Field::read_only("tsg-id"),
        Field::read_only("type"),
        Field::read_only("inherited-from"),
    ])
    .shown_once("create", "/client_secret")
    .shown_once("reset", "/client_secret")
    .list_with_total(async |client, _| {
        let list = client.service_accounts().list(None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, id| client.service_accounts().get(&id, None).await)
    .create(async |client, body| client.service_accounts().create(&body, None).await)
    .prepare(|body, current| {
        // The change is a PUT, and nothing says whether the service keeps what is left out.
        let kept = ["contact_email", "description"];
        keep_texts(body, current, "service account", &kept, &kept[..1])
    })
    .update(async |client, found, changes| {
        let accounts = client.service_accounts();
        accounts.update(&found.id, &changes, None).await
    })
    .delete(async |client, found| client.service_accounts().delete(&found.id, None).await)
    .action(
        Command::new("reset")
            .about("Give one service account a new client secret; the old one stops working")
            .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async |client, found, _| Ok(client.service_accounts().reset(&found.id, None).await?),
    )
}

fn access_policies() -> Resource<IamClient> {
    let field = |flag, help| Field::text(flag, help).required().in_list();
    resource(
        Names {
            name: "access-policies",
            one: "access policy",
            about: "Access policies, each of which gives somebody a role",
        },
        Identity::id(IdForm::Any, "/id"),
    )
    .fields([
        field(
            "principal",
            "The email address of a user or the client ID of a service account",
        ),
        field(
            "role",
            "The name of a role, or <name>:<TSG ID> for a custom role",
        ),
        field(
            "resource",
            "Where it holds: prn:<TSG ID>:::: for a tenant, prn:<TSG ID>::::<scope> for a scope",
        ),
        Field::read_only("principal-type"),
        Field::read_only("principal-display-name"),
        Field::read_only("inherited-from"),
    ])
    .filters([
        flag(
            "principal",
            "PRINCIPAL",
            "Show only those of this user or service account",
        ),
        flag("role", "ROLE", "Show only those that give this role"),
    ])
    .list_with_total(async |client, query| {
        let mut options = IamAccessPolicyListOptions::new();
        options.principal = query.filter("principal");
        options.role = query.filter("role");
        let list = client.access_policies().list(&options, None).await?;
        whole(list.items, list.count)
    })
    .get(async |client, id| client.access_policies().get(&id, None).await)
    .create(async |client, body| client.access_policies().create(&body, None).await)
    .delete(async |client, found| client.access_policies().delete(&found.id, None).await)
}

fn scopes() -> Resource<IamClient> {
    resource(
        Names {
            name: "scopes",
            one: "scope",
            about: "Scopes",
        },
        Identity::name("/name").name_is_fixed(),
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::only_in_file("resources"),
        Field::read_only("id").heading("ID"),
        Field::read_only("tsg-id"),
    ])
    .prepare(|body, _| prepare_scope(body))
    .list_with_total(async |client, _| {
        let list = client.scopes().list(None).await?;
        whole(Patch::Value(list.items), Patch::Value(list.count))
    })
    .get(async |client, name| client.scopes().get(&name, None).await)
    .create(async |client, body| client.scopes().create(&body, None).await)
    .replace(async |client, found, body| client.scopes().update(&found.id, &body, None).await)
    .delete(async |client, found| client.scopes().delete(&found.id, None).await)
    .action(
        Command::new("assign")
            .about("Give a user or service account a role in one scope")
            .args([
                flag(
                    "principal",
                    "PRINCIPAL",
                    "The email address of a user or the client ID of a service account",
                )
                .required(true),
                flag(
                    "role",
                    "ROLE",
                    "The name of a role, or <name>:<TSG ID> for a custom role",
                )
                .required(true),
                flags::dry_run(),
            ]),
        Shows::Other(POLICY),
        async |client, found, matches| {
            let policies = client.access_policies();
            let (principal, role) = (text(&matches, "principal"), text(&matches, "role"));
            Ok(policies
                .assign_scope(principal, role, &found.id, None)
                .await?)
        },
    )
    .plan("assign", |scope, matches| {
        let (principal, role) = (text(matches, "principal"), text(matches, "role"));
        Ok(format!(
            "the role {role} to {principal} on {}",
            label(scope)
        ))
    })
    .action(
        binding_flags(
            Command::new("bind").about("Add a workspace or another resource to one scope"),
        )
        .arg(flags::dry_run()),
        Shows::Item,
        async |client, found, matches| {
            let scopes = client.scopes();
            let Binding { kind, id } = Binding::read(&matches)?.spelled_as_in(&found.item);
            Ok(match kind {
                WORKSPACE => scopes.bind_workspace(&found.id, &id, None).await?,
                _ => scopes.bind_resource(&found.id, kind, &id, None).await?,
            })
        },
    )
    .plan("bind", |scope, matches| {
        let binding = Binding::read(matches)?;
        refuse_lost_fields(scope)?;
        Ok(format!("{} to {}", binding.label(), label(scope)))
    })
    .action(
        binding_flags(
            Command::new("unbind").about("Remove a workspace or another resource from one scope"),
        )
        .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async |client, found, matches| {
            let scopes = client.scopes();
            let Binding { kind, id } = Binding::read(&matches)?.spelled_as_in(&found.item);
            Ok(match kind {
                WORKSPACE => scopes.unbind_workspace(&found.id, &id, None).await?,
                _ => scopes.unbind_resource(&found.id, kind, &id, None).await?,
            })
        },
    )
    .plan("unbind", |scope, matches| {
        let binding = Binding::read(matches)?;
        refuse_lost_fields(scope)?;
        // The SDK would say nothing, and the user would think that access is gone.
        let (binding_label, scope_label) = (binding.label(), label(scope));
        let problem = match binding.ids_in(scope).len() {
            0 => format!("{binding_label} is not bound to {scope_label}"),
            1 => return Ok(format!("{binding_label} from {scope_label}")),
            // The SDK removes one spelling, so the others would stay.
            _ => format!(
                "{scope_label} has {binding_label} more than once, in upper and lower case; use \
                 `replace` with a file that leaves out each of them"
            ),
        };
        Err(Error::Operational(format!("{problem}; nothing changed")))
    })
}

fn label(scope: &Value) -> String {
    format!("the scope {}", scope["name"].as_str().unwrap_or_default())
}

fn prepare_scope(body: &Value) -> Result<(), Error> {
    check_new_name(body)?;
    refuse_lost_fields(body)?;
    let mut bindings = body["resources"].as_array().into_iter().flatten();
    let is_whole = |binding: &Value| {
        let mut texts = ["resource_type", "resource_id"].into_iter();
        texts.all(|key| binding[key].as_str().is_some_and(|text| !text.is_empty()))
    };
    if bindings.all(is_whole) {
        return Ok(());
    }
    Err(Error::Operational(
        "each of the `resources` needs a `resource_type` and a `resource_id`".into(),
    ))
}

/// Fails if a scope, or what is sent of one, has a field that the SDK would leave out.
fn refuse_lost_fields(scope: &Value) -> Result<(), Error> {
    let knows = |value: &Value, known: &[&str]| {
        let mut fields = value.as_object().into_iter().flatten();
        fields.all(|(key, _)| known.contains(&key.as_str()))
    };
    let mut bindings = scope["resources"].as_array().into_iter().flatten();
    if knows(scope, SCOPE_FIELDS) && bindings.all(|binding| knows(binding, BINDING_FIELDS)) {
        return Ok(());
    }
    Err(Error::Operational(
        "the scope has a field that scm cannot send, so it would be lost; nothing changed. Of a scope, \
         scm sends `name`, `description` and `resources`, and of each resource `resource_type`, \
         `resource_id` and `metadata`. To go on without the other fields, use a file that leaves them \
         out, with `replace` if the scope exists"
            .into(),
    ))
}

fn binding_flags(command: Command) -> Command {
    command
        .args([
            flag("workspace-id", "UUID", "The UUID of an AIRS workspace"),
            flag("resource-type", "TYPE", "The type of another resource")
                .requires("resource-id")
                .conflicts_with("workspace-id"),
            flag("resource-id", "ID", "The ID of that resource")
                .requires("resource-type")
                .conflicts_with("workspace-id"),
        ])
        .group(
            ArgGroup::new("binding")
                .args(["workspace-id", "resource-type"])
                .required(true),
        )
}

/// What a scope is bound to.
struct Binding<'a> {
    kind: &'a str,
    id: String,
}

impl<'a> Binding<'a> {
    fn read(matches: &'a ArgMatches) -> Result<Self, Error> {
        let (kind, id) = match matches.get_one::<String>("workspace-id") {
            Some(id) => (WORKSPACE, id.as_str()),
            None => (text(matches, "resource-type"), text(matches, "resource-id")),
        };
        if kind != WORKSPACE {
            let id = id.to_owned();
            return Ok(Self { kind, id });
        }
        if !IdForm::Uuid.fits(id) {
            return Err(Error::Usage(
                "a workspace is bound by its UUID, not by its name or slug".into(),
            ));
        }
        let id = id.to_ascii_lowercase();
        Ok(Self { kind, id })
    }

    fn label(&self) -> String {
        match (self.kind, &self.id) {
            (WORKSPACE, id) => format!("the workspace {id}"),
            (kind, id) => format!("the resource {id} of the type {kind}"),
        }
    }

    /// Each spelling of the ID that the scope has. Only a UUID can have more than one.
    fn ids_in(&self, scope: &Value) -> BTreeSet<String> {
        let form = match self.kind {
            WORKSPACE => IdForm::Uuid,
            _ => IdForm::Any,
        };
        let bindings = scope["resources"].as_array().into_iter().flatten();
        let ids = bindings
            .filter(|binding| binding["resource_type"] == self.kind)
            .filter_map(|binding| binding["resource_id"].as_str());
        ids.filter(|id| form.is_same(id, &self.id))
            .map(str::to_owned)
            .collect()
    }

    /// With the ID as the scope spells it, if it is there, because the SDK compares exactly.
    fn spelled_as_in(self, scope: &Value) -> Self {
        let id = self.ids_in(scope).pop_first().unwrap_or(self.id);
        Self { id, ..self }
    }
}

/// Who the credentials belong to. Only the host that gives access tokens can tell.
fn user_info() -> Resource<OAuthUserInfoClient, ()> {
    Resource::singleton(
        Names {
            name: "user-info",
            one: "user info",
            about: "What the sign-in service knows about the credentials in use",
        },
        Service::Token,
        |client| {
            let host = parse_endpoint(client.endpoint().origin())?;
            OAuthUserInfoClient::new(client.with_endpoint(host)?)
        },
    )
    .fields([
        Field::read_only("name"),
        Field::read_only("email"),
        Field::read_only("sub").heading("Subject"),
        Field::read_only("subname").heading("Subject name"),
        Field::read_only("given-name"),
        Field::read_only("family-name"),
    ])
    .get(async |client, ()| client.get(None).await)
}
