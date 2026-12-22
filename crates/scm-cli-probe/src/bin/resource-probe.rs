//! Test-only program, never shipped: `scm` with made-up resources. Between them they have every verb,
//! every way to page and every scope flag. The tests in `tests/resource/` run it.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command};
use http::Method;
use scm_cli::output::{Column, Output};
use scm_cli::resource::{
    Area, ContainerKind, Field, FirstPage, Found, IdForm, Identity, More, Names, Need, Query,
    Resource, Shows, WhenUnchanged, WorkspaceForm,
};
use scm_cli::tenant::Service;
use scm_cli::{Error, Globals, Program, flags};
use scm_sdk::data::JsonValue;
use scm_sdk::{Client, RawRequest, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const LARGEST_BODY: usize = 1 << 20;

fn main() -> ExitCode {
    let mut root = scm_cli::command();
    for domain in domains() {
        // The grammar's name and short form of a domain, with the resources of this program.
        root = root.mut_subcommand(domain.command().get_name(), |_| domain.command());
    }
    let args: Vec<_> = std::env::args_os().collect();
    let program = Program::started_as(args.first());
    scm_cli::run_with(root, args, |matches| dispatch(program, matches))
}

fn dispatch(program: Program, matches: &ArgMatches) -> std::result::Result<(), Error> {
    let (name, matches) = matches
        .subcommand()
        .ok_or_else(|| Error::Usage("a command is required".into()))?;
    for domain in domains() {
        if domain.command().get_name() == name {
            return domain.run(program, matches);
        }
    }
    Err(Error::Usage("not in this program".into()))
}

fn domains() -> [Area; 5] {
    [
        Area::new("firewalls", "Firewalls")
            .short("ngfw")
            .areas(shared()),
        Area::new("sase", "Prisma Access")
            .areas(shared())
            .areas([Area::new("deployment", "Deployment").resource(settings())]),
        Area::new("airs", "Prisma AIRS")
            .resource(apps())
            .resource(reports())
            .hand_written(echo("scan"), say)
            .areas([Area::new("runtime", "Runtime")
                .placeholder("sessions", "Sessions")
                .areas([Area::new("later", "Later").placeholder("things", "Things")])
                .hand_written(echo("scan"), say)]),
        Area::new("browser", "Prisma Access Browser").resource(events()),
        Area::new("iam", "Identity and access management")
            .resource(scopes())
            .resource(accounts()),
    ]
}

/// A command that no resource can make.
fn echo(name: &'static str) -> Command {
    let text = Arg::new("text").long("text").value_name("TEXT");
    Command::new(name).about("Say it again").arg(text)
}

fn say(program: Program, matches: &ArgMatches) -> std::result::Result<(), Error> {
    let text = matches.get_one::<String>("text");
    let answer = json!({ "domain": program.spell("airs"), "text": text });
    Output::new(&Globals::from_matches(matches)).item(&[], &answer)
}

/// Shared configuration, the same under `firewalls` and `sase`.
fn shared() -> [Area; 1] {
    [Area::new("objects", "Objects")
        .short("obj")
        .resource(addresses())]
}

/// Has containers, offsets, filters of the API, a version, a nested field and two fields of which an
/// item has one. The type of its body knows its fields, as those of the SDK do.
fn addresses() -> Resource<Client> {
    #[derive(Serialize, Deserialize)]
    struct Address {
        name: String,
        folder: Option<String>,
        ip_netmask: Option<String>,
        fqdn: Option<String>,
        tag: Option<Vec<String>>,
        owner: Option<Owner>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }
    #[derive(Serialize, Deserialize)]
    struct Owner {
        team: Option<String>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }

    Resource::new(
        Names {
            name: "addresses",
            one: "address",
            about: "Addresses",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Strata,
        Ok::<Client, _>,
    )
    .containers(ContainerKind::ALL)
    .fields([
        Field::text("ip-netmask", "An address with an optional prefix length")
            .one_of("value")
            .required()
            .in_list(),
        Field::text("fqdn", "A domain name")
            .one_of("value")
            .required()
            .in_list(),
        Field::texts("tag", "A tag"),
        Field::text("team", "The team that owns it").at("/owner/team"),
    ])
    .version("/revision")
    .filters([
        Arg::new("team")
            .long("team")
            .value_name("TEAM")
            .help("Show only what this team owns"),
        Arg::new("unused")
            .long("unused")
            .action(ArgAction::SetTrue)
            .help("Show only what no rule uses"),
    ])
    .list_by_offset(3, async |client, query, offset| {
        let unused = query.filter::<bool>("unused");
        let request = scoped(RawRequest::read("/addresses"), &query)
            .query(pair("offset", offset))
            .query(pair("limit", query.size))
            .query(query.filter("team").map(|team| ("team".to_owned(), team)))
            .query(unused.map(|unused| ("unused".to_owned(), unused.to_string())));
        let page: Listed = client.send_json(request, None).await?;
        Ok((page.data, page.total))
    })
    .get(async |client, id| {
        client
            .send_json::<JsonValue>(RawRequest::read("/addresses").segment(&id)?, None)
            .await
    })
    .create(async |client, body: Address| {
        client
            .send_json::<JsonValue>(with_body(Method::POST, "/addresses", &body)?, None)
            .await
    })
    .replace(async |client, found, body: Address| {
        let request = with_body(Method::PUT, "/addresses", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |client, found| {
        client
            .send_empty(
                RawRequest::new(Method::DELETE, "/addresses").segment(&found.id)?,
                None,
            )
            .await
    })
}

/// Has numbered pages, a filter by name, a version, an optional workspace that the API wants as a UUID, an API that takes only changes,
/// a list that leaves fields out, a note in the help of `create`, a warning before it is deleted, an action
/// that says what it will do, and secrets that the API keeps when they are left out.
fn apps() -> Resource<App> {
    Resource::new(
        Names {
            name: "apps",
            one: "app",
            about: "Apps",
        },
        Identity::id(IdForm::Any, "/app_id").named("/title"),
        Service::Apps,
        |client| {
            Ok(App {
                client,
                workspace: None,
            })
        },
    )
    .workspace(Need::Optional, WorkspaceForm::Uuid, |app, workspace| {
        Ok(App {
            workspace: Some(workspace),
            ..app
        })
    })
    .fields([
        Field::choice("mode", &["alert", "block"], "What to do").in_list(),
        Field::secret("api-key", WhenUnchanged::LeaveOut, "the API key"),
        Field::read_only("created-at"),
        Field::read_only("synced-by").only_in_json(),
        Field::text("url", "Where it is").one_of("place"),
        Field::text("queue", "The queue it reads").one_of("place"),
    ])
    .version("/meta/etag")
    .secret_at("/headers/*/value", WhenUnchanged::LeaveOut)
    .list_by_page(FirstPage::One, 2, async |app, query, page| {
        let request = app
            .request(Method::GET)?
            .query(pair("page", page))
            .query(pair("size", query.size))
            .query(query.name.map(|name| ("title".to_owned(), name)));
        let page: Listed = app.client.send_json(request, None).await?;
        Ok((page.data, More::Unknown))
    })
    .list_leaves_out_fields()
    .hand_written(echo("probe"), say)
    .get(async |app, id| {
        app.client
            .send_json::<JsonValue>(app.request(Method::GET)?.segment(&id)?, None)
            .await
    })
    .create(async |app, body: Value| {
        let request = app.request(Method::POST)?.json_value(&body, LARGEST_BODY)?;
        app.client.send_json::<JsonValue>(request, None).await
    })
    .create_note("A new app has no users yet.")
    .update(async |app, found, changes: Value| {
        let request = app
            .request(Method::PATCH)?
            .segment(&found.id)?
            .json_value(&changes, LARGEST_BODY)?;
        app.client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |app, found| {
        app.client
            .send_empty(app.request(Method::DELETE)?.segment(&found.id)?, None)
            .await
    })
    .delete_warning(async |app, found| {
        let request = app.request(Method::GET)?.segment(&found.id)?;
        let users: Vec<String> = app
            .client
            .send_json(request.segment("users")?, None)
            .await?;
        Ok(match users.len() {
            0 => None,
            count => Some(format!("which has {count} users")),
        })
    })
    .action(
        Command::new("rotate-key")
            .about("Give one app a new key")
            .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async |app, found, _| {
            // This call takes the title, not the ID.
            ping(app, found).await
        },
    )
    .action(
        Command::new("detach")
            .about("Detach a queue from one app")
            .args([
                Arg::new("from")
                    .long("from")
                    .required(true)
                    .help("The queue"),
                flags::force(),
                flags::dry_run(),
            ]),
        Shows::Item,
        async |app, found, _| ping(app, found).await,
    )
    .plan("detach", |app, matches| {
        let queue = matches.get_one::<String>("from");
        match (queue, app["queue"].as_str()) {
            (Some(given), Some(own)) if given == own => {
                Ok(format!("the queue {own} from the app {}", app["title"]))
            }
            _ => Err(Error::Operational("the app has no such queue".into())),
        }
    })
    .action(
        Command::new("ping").about("Call one app"),
        Shows::Item,
        async |app, found, _| ping(app, found).await,
    )
}

/// Calls the item by its title.
async fn ping(app: App, found: Found) -> std::result::Result<Value, Error> {
    let title = found.item["title"].as_str().unwrap_or_default();
    let request = app.request(Method::POST)?.segment(title)?;
    Ok(app.client.send_json(request, None).await?)
}

struct App {
    client: Client,
    workspace: Option<String>,
}

impl App {
    fn request(&self, method: Method) -> Result<RawRequest> {
        let request = if method == Method::GET {
            RawRequest::read("/apps")
        } else {
            RawRequest::new(method, "/apps")
        };
        match &self.workspace {
            Some(workspace) => request.header("x-workspace", workspace),
            None => Ok(request),
        }
    }
}

/// Has offsets, where each page says at which one the next page starts, and an optional workspace that the
/// API wants as a slug.
fn reports() -> Resource<(Client, Option<String>)> {
    Resource::new(
        Names {
            name: "reports",
            one: "report",
            about: "Reports",
        },
        Identity::name("/name"),
        Service::Apps,
        |client| Ok((client, None)),
    )
    .workspace(Need::Optional, WorkspaceForm::Slug, |(client, _), slug| {
        Ok((client, Some(slug)))
    })
    .list_by_offset(3, async |(client, workspace), query, offset| {
        #[derive(Deserialize)]
        struct Reports {
            data: Vec<Value>,
            next_offset: Option<u64>,
        }
        let request = RawRequest::read("/reports")
            .query(pair("offset", offset))
            .query(pair("limit", query.size))
            .query(workspace.map(|slug| ("workspace_slug".to_owned(), slug)));
        let page: Reports = client.send_json(request, None).await?;
        Ok((page.data, More::NextOffset(page.next_offset)))
    })
}

/// Has no names, and cursors and a required region.
fn events() -> Resource<Region> {
    Resource::new(
        Names {
            name: "events",
            one: "event",
            about: "Events",
        },
        Identity::id(IdForm::Any, "/key"),
        Service::Sase,
        |client| {
            Ok(Region {
                client,
                region: String::new(),
            })
        },
    )
    .region(Need::Required, |events, region| {
        Ok(Region { region, ..events })
    })
    .fields([Field::text("note", "A note").in_list()])
    .list_by_cursor(2, async |events, query, cursor| {
        #[derive(Deserialize)]
        struct Events {
            data: Vec<Value>,
            next: Option<String>,
        }
        let mut request = RawRequest::read("/events")
            .query(pair("region", &events.region))
            .query(pair("limit", query.size));
        if let Some(cursor) = cursor {
            request = request.query(pair("cursor", cursor));
        }
        let page: Events = events.client.send_json(request, None).await?;
        Ok((page.data, page.next))
    })
    .create(async |events, body: Value| {
        let request =
            with_body(Method::POST, "/events", &body)?.query(pair("region", &events.region));
        events.client.send_json::<JsonValue>(request, None).await
    })
    .replace(async |events, found, body: Value| {
        let request = with_body(Method::PUT, "/events", &body)?
            .segment(&found.id)?
            .query(pair("region", &events.region));
        events.client.send_json::<JsonValue>(request, None).await
    })
}

struct Region {
    client: Client,
    region: String,
}

/// Has a unique name and no ID, no pages, a secret that the API would lose, and actions that answer with
/// something else than the item.
fn scopes() -> Resource<Client> {
    Resource::new(
        Names {
            name: "scopes",
            one: "scope",
            about: "Scopes",
        },
        Identity::name("/name"),
        Service::Sase,
        Ok::<Client, _>,
    )
    .fields([
        Field::text("description", "What it is for").in_list(),
        Field::secret("token", WhenUnchanged::Refuse, "the token").required(),
    ])
    .list(async |client, _| {
        client
            .send_json::<Vec<Value>>(RawRequest::read("/scopes"), None)
            .await
    })
    .get(async |client, name| {
        client
            .send_json::<JsonValue>(RawRequest::read("/scopes").segment(&name)?, None)
            .await
    })
    .create(async |client, body: Value| {
        client
            .send_json::<JsonValue>(with_body(Method::POST, "/scopes", &body)?, None)
            .await
    })
    .replace(async |client, found, body: Value| {
        let request = with_body(Method::PUT, "/scopes", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |client, found| {
        client
            .send_empty(
                RawRequest::new(Method::DELETE, "/scopes").segment(&found.id)?,
                None,
            )
            .await
    })
    .action(
        Command::new("assign").about("Give somebody a role in one scope"),
        Shows::Other(GRANT),
        async |client, found, _| {
            let request = RawRequest::new(Method::POST, "/scopes").segment(&found.id)?;
            Ok(client.send_json::<JsonValue>(request, None).await?)
        },
    )
    .action(
        Command::new("children").about("List the scopes in one scope"),
        Shows::Items,
        async |client, found, _| {
            let request = RawRequest::read("/scopes").segment(&found.id)?;
            let request = request.segment("children")?;
            Ok(client.send_json::<JsonValue>(request, None).await?)
        },
    )
}

const GRANT: &[Column] = &[Column::new("Grant", "/grant"), Column::new("Role", "/role")];

/// Has a secret that the service makes and shows only once: when it creates an account, and in two
/// actions. The API takes a whole item, but its name, its kind, its origin and its seed, a secret, never change, a field that
/// looks like a secret is none, one has no flag, and one cannot be sent.
fn accounts() -> Resource<Client> {
    let reset = async |client: Client, id: &str, how: &str| {
        let request = RawRequest::new(Method::POST, "/accounts").segment(id)?;
        let request = request.segment(how)?;
        client.send_json::<JsonValue>(request, None).await
    };
    Resource::new(
        Names {
            name: "accounts",
            one: "account",
            about: "Accounts",
        },
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .name_is_fixed(),
        Service::Sase,
        Ok::<Client, _>,
    )
    .fields([
        Field::text("note", "A note").in_list(),
        Field::text("sample-token", "What a token looks like"),
        Field::text("kind", "What it is for")
            .required()
            .only_on_create(),
        Field::only_in_file("origin").only_on_create(),
        Field::secret("seed", WhenUnchanged::SendBack, "the seed").only_on_create(),
        Field::only_in_file("keys"),
    ])
    .prepare(|body, _| match body.get("lost") {
        Some(_) => Err(Error::Operational("`lost` would be lost".into())),
        None => Ok(()),
    })
    .public_at("/sample_token")
    .shown_once("create", "/login/client_secret")
    .shown_once("reset", "/made")
    .shown_once("renew", "/made")
    .list(async |client, _| {
        client
            .send_json::<Vec<Value>>(RawRequest::read("/accounts"), None)
            .await
    })
    .get(async |client, id| {
        client
            .send_json::<JsonValue>(RawRequest::read("/accounts").segment(&id)?, None)
            .await
    })
    .create(async |client, body: Value| {
        client
            .send_json::<JsonValue>(with_body(Method::POST, "/accounts", &body)?, None)
            .await
    })
    .replace(async |client, found, body: Value| {
        let request = with_body(Method::PUT, "/accounts", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .action(
        Command::new("reset")
            .about("Give one account a new secret")
            .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async move |client, found, _| Ok(reset(client, &found.id, "reset").await?),
    )
    .action(
        Command::new("renew").about("Renew one account"),
        Shows::Item,
        async move |client, found, _| Ok(reset(client, &found.id, "renew").await?),
    )
}

/// There is always one. It has secrets that the API gives back, also in a list, and one in each of its
/// headers that the API masks and would lose.
fn settings() -> Resource<Client, ()> {
    Resource::singleton(
        Names {
            name: "settings",
            one: "settings",
            about: "Settings",
        },
        Service::Strata,
        Ok::<Client, _>,
    )
    .fields([
        Field::integer("timeout", "Seconds to wait"),
        Field::boolean("logging", "Whether to log"),
        Field::secret("psk", WhenUnchanged::SendBack, "the pre-shared key"),
    ])
    .secret_at("/servers/*/key", WhenUnchanged::SendBack)
    .secret_at("/headers/*/value", WhenUnchanged::Refuse)
    .get(async |client, ()| {
        client
            .send_json::<JsonValue>(RawRequest::read("/settings"), None)
            .await
    })
    .replace(async |client, (), body: Value| {
        client
            .send_empty(with_body(Method::PUT, "/settings", &body)?, None)
            .await
    })
}

#[derive(Deserialize)]
struct Listed {
    data: Vec<Value>,
    total: Option<u64>,
}

fn scoped(request: RawRequest, query: &Query) -> RawRequest {
    match &query.container {
        Some(container) => request.query(pair(container.kind().key(), container.name())),
        None => request,
    }
}

fn pair(name: &str, value: impl ToString) -> [(String, String); 1] {
    [(name.to_owned(), value.to_string())]
}

fn with_body(method: Method, path: &str, body: &impl Serialize) -> Result<RawRequest> {
    RawRequest::new(method, path).json_value(&json!(body), LARGEST_BODY)
}
