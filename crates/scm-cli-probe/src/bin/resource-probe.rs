//! Test-only program, never shipped: `scm` with made-up resources. Between them they have every verb,
//! every way to page and every scope flag. The tests in `tests/resource/` run it.
#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command};
use http::Method;
use scm_cli::output::{Column, Output};
use scm_cli::resource::{
    Area, ContainerKind, Entries, Failure, Field, FirstPage, Found, IdForm, Identity, More, Names,
    Need, Query, Resource, Shows, WhenUnchanged, WorkspaceForm,
};
use scm_cli::tenant::Service;
use scm_cli::{Error, Globals, Program, flags};
use scm_sdk::data::JsonValue;
use scm_sdk::{Client, Error as SdkError, ErrorKind, RawRequest, Result};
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
            .areas([Area::new("deployment", "Deployment")
                .resource(settings())
                .resource(door())
                .resource(gate())]),
        Area::new("airs", "Prisma AIRS")
            .resource(apps())
            .resource(reports())
            .resource(shelves())
            .resource(books())
            .resource(jobs())
            .resource(guards())
            .resource(findings())
            .resource(lines())
            .resource(passes())
            .resource(crews())
            .resource(badges())
            .resource(visits())
            .resource(tours())
            .resource(stamps())
            .resource(lockers())
            .resource(safes())
            .resource(charts())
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
    .done_note("A change waits for the next delivery.")
    .filters([
        Arg::new("team")
            .long("team")
            .value_name("TEAM")
            .help("Show only what this team owns"),
        Arg::new("unused")
            .long("unused")
            .action(ArgAction::SetTrue)
            .help("Show only what no rule uses"),
        Arg::new("kind")
            .long("kind")
            .value_name("KIND")
            .action(ArgAction::Append)
            .help("Show only addresses of this kind; can be repeated"),
    ])
    .list_by_offset(3, async |client, query, offset| {
        let unused = query.filter::<bool>("unused");
        let kinds = query.filter_values::<String>("kind").into_iter();
        let request = scoped(RawRequest::read("/addresses"), &query)
            .query(pair("offset", offset))
            .query(pair("limit", query.size))
            .query(query.filter("team").map(|team| ("team".to_owned(), team)))
            .query(unused.map(|unused| ("unused".to_owned(), unused.to_string())))
            .query(kinds.map(|kind| ("kind".to_owned(), kind)));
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
    .update_note("The users see a change on the next day.")
    .update_from_file()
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

/// Has offsets, where each page says at which one the next page starts or how many items there are, and an
/// optional workspace that the API wants as a slug.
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
            total: Option<u64>,
        }
        let request = RawRequest::read("/reports")
            .query(pair("offset", offset))
            .query(pair("limit", query.size))
            .query(workspace.map(|slug| ("workspace_slug".to_owned(), slug)));
        let page: Reports = client.send_json(request, None).await?;
        let next = More::NextOffset(page.next_offset);
        Ok((page.data, page.total.map_or(next, More::Total)))
    })
}

/// Has an optional workspace, a list that leaves out some items, one that belongs to one item, a deletion that
/// is only requested, and all calls for `export` and `import` but not the commands, because a file would not
/// have the books.
fn shelves() -> Resource<InWorkspace> {
    Resource::new(
        Names {
            name: "shelves",
            one: "shelf",
            about: "Shelves",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Apps,
        |client| Ok(InWorkspace::new(client, "/shelves")),
    )
    .workspace(Need::Optional, WorkspaceForm::Uuid, InWorkspace::choose)
    .finds_only("shelves in use")
    .list_by_offset(2, async |shelves, query, offset| {
        let request = shelves
            .request(Method::GET)?
            .query(pair("offset", offset))
            .query(pair("limit", query.size));
        let page: Listed = shelves.client.send_json(request, None).await?;
        Ok((page.data, page.total))
    })
    .get(async |shelves, id| {
        let request = shelves.request(Method::GET)?.segment(&id)?;
        shelves.client.send_json::<JsonValue>(request, None).await
    })
    .create(async |shelves, body: Value| shelves.send(Method::POST, None, &body).await)
    .replace(async |shelves, found, body: Value| {
        shelves.send(Method::PUT, Some(&found.id), &body).await
    })
    .without_export()
    .delete(async |shelves, found| {
        let request = shelves.request(Method::DELETE)?.segment(&found.id)?;
        shelves.client.send_empty(request, None).await
    })
    .deleted_softly("/gone")
    .item_list_by_offset(
        Command::new("loans")
            .about("List the loans from one shelf")
            .arg(Arg::new("state").long("state").help("Only those like this")),
        |_, _| {
            Ok(Entries {
                key: "/loan",
                told_apart_by: &[],
                columns: LOAN,
            })
        },
        2,
        async |shelves, found, query, offset| {
            let request = shelves.request(Method::GET)?.segment(&found.id)?;
            let state = query
                .filter("state")
                .map(|state| ("state".to_owned(), state));
            let request = request
                .segment("loans")?
                .query(pair("offset", offset))
                .query(pair("limit", query.size))
                .query(state);
            let page: Listed = shelves.client.send_json(request, None).await?;
            Ok((page.data, page.total))
        },
    )
}

const LOAN: &[Column] = &[
    Column::new("Loan", "/loan"),
    Column::new("Reader", "/reader"),
];

/// Belongs to a shelf, which every call takes, in the same workspace. The calls would be enough for `export`
/// and `import`. The types of the bodies insist on the ID of the shelf, as some of the SDK's do, except for
/// the one that replaces a book.
fn books() -> Resource<InWorkspace> {
    #[derive(Serialize, Deserialize)]
    struct New {
        title: String,
        shelf_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pages: Option<u32>,
    }
    #[derive(Serialize, Deserialize)]
    struct Change {
        shelf_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pages: Option<u32>,
    }
    #[derive(Serialize, Deserialize)]
    struct Whole {
        title: String,
        pages: Option<u32>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }
    Resource::new(
        Names {
            name: "books",
            one: "book",
            about: "Books",
        },
        Identity::id(IdForm::Any, "/id").named("/title"),
        Service::Apps,
        |client| Ok(InWorkspace::new(client, "/shelves")),
    )
    .workspace(Need::Optional, WorkspaceForm::Uuid, InWorkspace::choose)
    .parent("shelf", shelves(), |books, shelf| {
        Ok(InWorkspace {
            shelf: Some(shelf),
            ..books
        })
    })
    .parent_id_at("/shelf_id")
    .fields([
        Field::read_only("shelf-id"),
        Field::read_only("by")
            .at("/author/name")
            .or_at("/editor/name")
            .in_list(),
        Field::integer("pages", "How many pages it has"),
    ])
    .list(async |books, _| {
        let request = books.request(Method::GET)?;
        books.client.send_json::<Vec<Value>>(request, None).await
    })
    .create(async |books, body: New| books.send(Method::POST, None, &body).await)
    .update(async |books, found, body: Change| {
        books.send(Method::PATCH, Some(&found.id), &body).await
    })
    .replace(async |books, found, body: Whole| {
        books.send(Method::PUT, Some(&found.id), &body).await
    })
    .delete(async |books, found| {
        let request = books.request(Method::DELETE)?.segment(&found.id)?;
        books.client.send_empty(request, None).await
    })
}

/// The client of what is in a workspace, and on a shelf if one was chosen.
struct InWorkspace {
    client: Client,
    path: &'static str,
    workspace: Option<String>,
    shelf: Option<String>,
}

impl InWorkspace {
    fn new(client: Client, path: &'static str) -> Self {
        Self {
            client,
            path,
            workspace: None,
            shelf: None,
        }
    }

    fn choose(self, workspace: String) -> Result<Self> {
        Ok(Self {
            workspace: Some(workspace),
            ..self
        })
    }

    fn request(&self, method: Method) -> Result<RawRequest> {
        let mut request = if method == Method::GET {
            RawRequest::read(self.path)
        } else {
            RawRequest::new(method, self.path)
        };
        if let Some(shelf) = &self.shelf {
            request = request.segment(shelf)?.segment("books")?;
        }
        match &self.workspace {
            Some(workspace) => request.header("x-workspace", workspace),
            None => Ok(request),
        }
    }

    async fn send(
        &self,
        method: Method,
        id: Option<&str>,
        body: &impl Serialize,
    ) -> Result<JsonValue> {
        let body = serde_json::to_value(body).map_err(|_| SdkError::new(ErrorKind::Validation))?;
        let mut request = self.request(method)?.json_value(&body, LARGEST_BODY)?;
        if let Some(id) = id {
            request = request.segment(id)?;
        }
        self.client.send_json(request, None).await
    }
}

/// Has an ID that changes with every change, what is left to say after a deletion, and a field that every
/// guard needs and no flag can say.
fn guards() -> Resource<Client> {
    Resource::new(
        Names {
            name: "guards",
            one: "guard",
            about: "Guards",
        },
        Identity::id(IdForm::Any, "/id").named("/name").id_changes(),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([
        Field::only_in_file("rules").required(),
        Field::text("note", "A note"),
    ])
    .change_note("Note that a change forgets who was let in.")
    .delete_help("Another guard may take its place.")
    .list(async |client, _| {
        let request = RawRequest::read("/guards");
        client.send_json::<Vec<Value>>(request, None).await
    })
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/guards", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .replace(async |client, found, body: Value| {
        let request = with_body(Method::PUT, "/guards", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |client, found| {
        let request = RawRequest::new(Method::DELETE, "/guards").segment(&found.id)?;
        client.send_empty(request, None).await
    })
    .delete_note(async |client, found| {
        let request = RawRequest::read("/guards");
        let left = client.send_json::<Vec<Value>>(request, None).await?;
        let next = left
            .iter()
            .find(|guard| guard["name"] == found.item["name"]);
        let id = next.and_then(|guard| guard["id"].as_str());
        Ok(id.map(|id| format!("the guard {id} takes its place")))
    })
}

const STEP: &[Column] = &[Column::new("Step", "/number"), Column::new("Tool", "/tool")];

const NOTE: &[Column] = &[Column::new("Note", "/note")];

const TEST: &[Column] = &[
    Column::new("Test", "/test"),
    Column::new("Result", "/result"),
];

/// Has names that are of no use, because many have the same. What its steps are depends on its kind.
fn jobs() -> Resource<Client> {
    Resource::new(
        Names {
            name: "jobs",
            one: "job",
            about: "Jobs",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .list(async |client, _| {
        let request = RawRequest::read("/jobs");
        client.send_json::<Vec<Value>>(request, None).await
    })
    .get(async |client, id| {
        let request = RawRequest::read("/jobs").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .parent_note(|job| {
        let is_running = job["state"] == "running";
        is_running.then_some("the job is still running, so there may be more")
    })
    .item_list_by_offset(
        Command::new("steps").about("List the steps of one job"),
        |job, _| {
            if job["kind"] == "office" {
                return Err(Error::Operational("such a job has no steps".into()));
            }
            let is_lab = job["kind"] == "lab";
            Ok(Entries {
                key: "/number",
                told_apart_by: if is_lab { &["/test"] } else { &[] },
                columns: if is_lab { TEST } else { STEP },
            })
        },
        2,
        async |client, found, query, offset| {
            let request = RawRequest::read("/jobs").segment(&found.id)?;
            let request = request
                .segment("steps")?
                .query(pair("offset", offset))
                .query(pair("limit", query.size));
            let answer = client.send_json::<Listed>(request, None).await;
            let page = answer.map_err(|error| match error.status() {
                Some(403) => Error::Operational("somebody locked the lab".into()),
                _ => error.into(),
            })?;
            Ok((page.data, page.total))
        },
    )
    .action(
        Command::new("stop")
            .about("Ask for the end of one job")
            .args([flags::force(), flags::dry_run()]),
        Shows::Other(NOTE),
        async |client, found, _| {
            let request = RawRequest::new(Method::POST, "/jobs").segment(&found.id)?;
            let request = request.segment("stop")?;
            Ok(client.send_json::<Value>(request, None).await?)
        },
    )
    .only_requested("stop", "`get` shows whether it did")
}

/// Belongs to a job, which only the list call takes, by its ID.
fn findings() -> Resource<(Client, String)> {
    Resource::new(
        Names {
            name: "findings",
            one: "finding",
            about: "Findings",
        },
        Identity::id(IdForm::Uuid, "/id"),
        Service::Apps,
        |client| Ok((client, String::new())),
    )
    .parent_only_to_list("job-id", jobs(), |(client, _), job| Ok((client, job)))
    .fields([Field::read_only("text").in_list()])
    .list(async |(client, job), _| {
        let request = RawRequest::read("/jobs").segment(&job)?;
        let request = request.segment("findings")?;
        client.send_json::<Vec<Value>>(request, None).await
    })
    .get(async |(client, _), id| {
        let request = RawRequest::read("/findings").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
}

/// Belongs to a job too, and nothing but a list is there.
fn lines() -> Resource<(Client, String)> {
    Resource::new(
        Names {
            name: "lines",
            one: "line",
            about: "Lines",
        },
        Identity::name("/path"),
        Service::Apps,
        |client| Ok((client, String::new())),
    )
    .parent("job-id", jobs(), |(client, _), job| Ok((client, job)))
    .list(async |(client, job), _| {
        let request = RawRequest::read("/jobs").segment(&job)?;
        client
            .send_json::<Vec<Value>>(request.segment("lines")?, None)
            .await
    })
    .without_get()
}

/// Has rules of its own for each change, which its calls look after.
fn crews() -> Resource<Client> {
    Resource::new(
        Names {
            name: "crews",
            one: "crew",
            about: "Crews",
        },
        Identity::id(IdForm::Any, "/id").named("/name"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .list(async |client, _| all_crews(&client).await)
    .create_checked(async |client, body: Value| {
        room_for_a_crew(&client).await?;
        let request = with_body(Method::POST, "/crews", &body)?;
        same_name(&body, client.send_json::<JsonValue>(request, None).await?)
    })
    .check_new(async |client, _| room_for_a_crew(&client).await)
    .update_checked(async |client, found, body: Value| {
        let request = with_body(Method::PUT, "/crews", &body)?.segment(&found.id)?;
        same_name(&body, client.send_json::<JsonValue>(request, None).await?)
    })
    .without_export()
    .delete_checked(async |client, found| {
        not_the_last_crew(&client).await?;
        let request = RawRequest::new(Method::DELETE, "/crews").segment(&found.id)?;
        Ok(client.send_empty(request, None).await?)
    })
    .delete_warning_checked(async |client, _| not_the_last_crew(&client).await.map(|()| None))
}

async fn all_crews(client: &Client) -> Result<Vec<Value>> {
    let request = RawRequest::read("/crews");
    client.send_json(request, None).await
}

async fn room_for_a_crew(client: &Client) -> std::result::Result<(), Error> {
    match all_crews(client).await?.len() {
        0 | 1 => Ok(()),
        count => Err(Error::Operational(format!(
            "nothing changed: there are {count} crews"
        ))),
    }
}

async fn not_the_last_crew(client: &Client) -> std::result::Result<(), Error> {
    match all_crews(client).await?.len() {
        1 => Err(Error::Operational(
            "nothing changed: it is the last crew".into(),
        )),
        _ => Ok(()),
    }
}

fn same_name(sent: &Value, answer: JsonValue) -> std::result::Result<Value, Failure> {
    let answer = Value::from(answer);
    if answer["name"] == sent["name"] {
        return Ok(answer);
    }
    Err(Error::Operational("the service answered with another name".into()).into())
}

/// Wants to be told who makes each change, and is deleted by its name.
fn passes() -> Resource<Client> {
    Resource::new(
        Names {
            name: "passes",
            one: "pass",
            about: "Passes",
        },
        Identity::id(IdForm::Any, "/id").named("/label"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([Field::read_only("made-by")])
    .list(async |client, _| {
        let request = RawRequest::read("/passes");
        client.send_json::<Vec<Value>>(request, None).await
    })
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/passes", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .updated_by_at("create", "/made_by")
    .plan("create", |pass, _| {
        let label = pass["label"].as_str().unwrap_or_default();
        Ok(format!("the pass {label}, which opens every door"))
    })
    .delete(async |client, found| {
        let label = found.item["label"].as_str().unwrap_or_default();
        let request = RawRequest::new(Method::DELETE, "/passes")
            .segment(label)?
            .query(pair("updated_by", found.updated_by));
        client.send_json::<JsonValue>(request, None).await
    })
    .updated_by("delete")
    .deleted_by_name()
    .action(
        Command::new("renew")
            .about("Renew one pass")
            .args([flags::force(), flags::dry_run()]),
        Shows::Item,
        async |client, found, _| {
            let body = json!({ "updated_by": found.updated_by });
            let request = with_body(Method::POST, "/passes", &body)?.segment(&found.id)?;
            Ok(client.send_json::<JsonValue>(request, None).await?)
        },
    )
    .updated_by("renew")
}

/// Takes the token of a scope, and the service shows only once what it makes.
fn badges() -> Resource<Client> {
    Resource::new(
        Names {
            name: "badges",
            one: "badge",
            about: "Badges",
        },
        Identity::name("/label"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([
        Field::secret("token", WhenUnchanged::LeaveOut, "the token of a scope")
            .one_of("access")
            .required(),
        Field::text("scope", "Take the token of this scope")
            .one_of("access")
            .required(),
    ])
    .looked_up("/token", "/scope", scopes())
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/badges", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .shown_once("create", "/made")
    .if_lost("create", "the badge is there without it")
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
    .finds_only("scopes in use")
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
/// headers that the API masks and would lose. Whether a variable is a secret is beside it, and a drawer can
/// have anything in it.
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
    .secret_unless(
        "/variables/*/value",
        WhenUnchanged::SendBack,
        |variable, _| variable["kind"] == "PLAIN",
    )
    .secret_unless("/drawer/*", WhenUnchanged::SendBack, |_, name| {
        ["label", "lining"].contains(&name)
    })
    .secret_unless("/drawer/**", WhenUnchanged::SendBack, |_, _| true)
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

/// There is always one, and a wrong change can lock everybody out, so a change asks first. It is answered with
/// nothing.
fn door() -> Resource<Client, ()> {
    Resource::singleton(
        Names {
            name: "door",
            one: "door",
            about: "Door",
        },
        Service::Strata,
        Ok::<Client, _>,
    )
    .fields([
        Field::text("color", "Its color"),
        Field::texts("guest", "Who may enter").at("/guests"),
    ])
    .answers_with_receipt()
    .change_note("The key stays the same.")
    .difference_note(|before, after| {
        (before["guests"] != after["guests"]).then(|| "other guests".into())
    })
    .asks_before_change(
        "can lock everybody out",
        "if nobody can enter now, call the janitor",
    )
    .get(async |client, ()| {
        client
            .send_json::<JsonValue>(RawRequest::read("/door"), None)
            .await
    })
    .update(async |client, (), body: Value| {
        client
            .send_empty(with_body(Method::PUT, "/door", &body)?, None)
            .await
    })
}

/// All that it has comes from a file, and only a change that takes a guest away asks.
fn gate() -> Resource<Client, ()> {
    fn gone(before: &Value, after: &Value) -> Vec<String> {
        let guests = |item: &Value| item["guests"].as_array().cloned().unwrap_or_default();
        let after = guests(after);
        let before = guests(before).into_iter();
        let gone = before.filter(|guest| !after.contains(guest));
        gone.filter_map(|guest| guest.as_str().map(str::to_owned))
            .collect()
    }
    Resource::singleton(
        Names {
            name: "gate",
            one: "gate",
            about: "Gate",
        },
        Service::Strata,
        Ok::<Client, _>,
    )
    .fields([Field::only_in_file("guests")])
    .difference_note(|before, after| {
        let gone = gone(before, after);
        (!gone.is_empty()).then(|| format!("without {}", gone.join(", ")))
    })
    .asks_if(
        |before, after| !gone(before, after).is_empty(),
        "can lock out who is gone",
        "look who can enter",
    )
    .get(async |client, ()| {
        client
            .send_json::<JsonValue>(RawRequest::read("/gate"), None)
            .await
    })
    .replace(async |client, (), body: Value| {
        client
            .send_empty(with_body(Method::PUT, "/gate", &body)?, None)
            .await
    })
}

#[derive(Deserialize)]
struct Listed {
    data: Vec<Value>,
    total: Option<u64>,
}

/// Its writes answer with a receipt, and a change with nothing. The body needs the tenant's ID. Its pages are
/// numbered from zero, and the total can be missing.
fn lockers() -> Resource<Client> {
    #[derive(Serialize, Deserialize)]
    struct Locker {
        name: String,
        tsg_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        depth: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hinges: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        changed_at: Option<String>,
        #[serde(flatten)]
        rest: Map<String, Value>,
    }

    Resource::new(
        Names {
            name: "lockers",
            one: "locker",
            about: "Lockers",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([
        Field::text("note", "A note").in_list(),
        Field::integer("size", "How many shelves"),
        Field::number("depth", "How deep it is"),
        Field::only_in_file("hinges"),
        Field::secret("code", WhenUnchanged::SendBack, "the code"),
        Field::read_only("changed-at"),
        Field::read_only("tsg-id"),
    ])
    .prepare_with(|client, body, _| {
        body["tsg_id"] = client.oauth_context().map(|login| login.tsg_id()).into();
        Ok(())
    })
    .answers_with_receipt()
    .list_by_page(FirstPage::Zero, 2, async |client, query, page| {
        let request = RawRequest::read("/lockers")
            .query(pair("page", page))
            .query(pair("size", query.size));
        let page: Listed = client.send_json(request, None).await?;
        Ok((page.data, page.total))
    })
    .get(async |client, id| {
        let request = RawRequest::read("/lockers").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .create(async |client, body: Locker| {
        let request = with_body(Method::POST, "/lockers", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .replace(async |client, found, body: Locker| {
        let request = with_body(Method::PUT, "/lockers", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
}

/// Are archived when they are deleted, have IDs of 24 hex digits, and can be large.
fn charts() -> Resource<Client> {
    Resource::new(
        Names {
            name: "charts",
            one: "chart",
            about: "Charts",
        },
        Identity::id(IdForm::Hex24, "/id").named("/name"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([Field::read_only("state"), Field::read_only("note")])
    .id_needs_no_list()
    .answers_up_to(16 << 20)
    .list_with_total(async |client, _| {
        let page: Listed = client.send_json(RawRequest::read("/charts"), None).await?;
        Ok((page.data, page.total))
    })
    .get(async |client, id| {
        let request = RawRequest::read("/charts").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/charts", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .update(async |client, found, body: Value| {
        let request = with_body(Method::PATCH, "/charts", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |client, found| {
        let request = RawRequest::new(Method::DELETE, "/charts").segment(&found.id)?;
        client.send_empty(request, None).await
    })
    .deleted_when("/state", "deleted")
}

/// Has a secret in its receipt that is shown only once, and a workspace in the body.
fn safes() -> Resource<InWorkspace> {
    Resource::new(
        Names {
            name: "safes",
            one: "safe",
            about: "Safes",
        },
        Identity::id(IdForm::Uuid, "/id").named("/name"),
        Service::Apps,
        |client| Ok(InWorkspace::new(client, "/safes")),
    )
    .workspace(Need::Required, WorkspaceForm::Uuid, InWorkspace::choose)
    .fields([Field::read_only("workspace-id")])
    .prepare_with(|safes, body, _| {
        body["workspace_id"] = safes.workspace.as_deref().into();
        Ok(())
    })
    .answers_with_receipt()
    .shown_once("create", "/pin")
    .list(async |safes, _| {
        let request = RawRequest::read("/safes");
        safes.client.send_json::<Vec<Value>>(request, None).await
    })
    .get(async |safes, id| {
        let request = RawRequest::read("/safes").segment(&id)?;
        safes.client.send_json::<JsonValue>(request, None).await
    })
    .create(async |safes, body: Value| {
        let request = with_body(Method::POST, "/safes", &body)?;
        safes.client.send_json::<JsonValue>(request, None).await
    })
}

/// Has an address that can have a secret in it, a list between two times whose total can be a cap, and a
/// `create` that must not be done twice.
fn tours() -> Resource<Client> {
    #[derive(Deserialize)]
    struct Tours {
        data: Vec<Value>,
        total: Option<u64>,
        #[serde(default)]
        capped: bool,
    }
    Resource::new(
        Names {
            name: "tours",
            one: "tour",
            about: "Tours",
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([
        Field::text("map", "Address of the map")
            .required()
            .in_list(),
        Field::text("note", "A note").in_list(),
        Field::read_only("source"),
    ])
    .address_or_name_at("/source")
    .address_at("/map")
    .address_at("/stops/*/map")
    .start_and_end()
    .list_by_offset(2, async |client, query, offset| {
        let [start, end] = query.start_and_end();
        let request = RawRequest::read("/tours")
            .query(pair("offset", offset))
            .query(pair("limit", query.size))
            .query(start.map(|start| ("start".to_owned(), start)))
            .query(end.map(|end| ("end".to_owned(), end)));
        let page: Tours = client.send_json(request, None).await?;
        let more = if page.capped {
            More::AtLeast(page.total)
        } else {
            page.total.into()
        };
        Ok((page.data, more))
    })
    .get(async |client, id| {
        let request = RawRequest::read("/tours").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/tours", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .if_lost("create", "look for the tour with `tours list` first")
}

/// Has an `import` of items that have only an ID, and that the service can mark as deleted.
fn stamps() -> Resource<Client> {
    Resource::new(
        Names {
            name: "stamps",
            one: "stamp",
            about: "Stamps",
        },
        Identity::id(IdForm::Any, "/id"),
        Service::Apps,
        Ok::<Client, _>,
    )
    .fields([Field::text("color", "Color of the stamp").in_list()])
    .list(async |client, _| {
        let request = RawRequest::read("/stamps");
        client.send_json::<Vec<Value>>(request, None).await
    })
    .create(async |client, body: Value| {
        let request = with_body(Method::POST, "/stamps", &body)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .update(async |client, found, body: Value| {
        let request = with_body(Method::PATCH, "/stamps", &body)?.segment(&found.id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .get(async |client, id| {
        let request = RawRequest::read("/stamps").segment(&id)?;
        client.send_json::<JsonValue>(request, None).await
    })
    .delete(async |client, found| {
        let request = RawRequest::new(Method::DELETE, "/stamps").segment(&found.id)?;
        client.send_empty(request, None).await
    })
    .deleted_softly("/gone")
}

/// Has a window in days next to a filter of the API, items that only their ID and their name together tell apart, and a command with code
/// of its own on one or all of them.
fn visits() -> Resource<Client> {
    let days = || flags::days(&["1", "7", "30"], "7");
    Resource::new(
        Names {
            name: "visits",
            one: "visit",
            about: "Visits",
        },
        Identity::id(IdForm::Any, "/id")
            .named("/name")
            .told_apart_by(&["/name"]),
        Service::Apps,
        Ok::<Client, _>,
    )
    .days(days())
    .filters([Arg::new("gate")
        .long("gate")
        .value_name("GATE")
        .help("Show only visits at this gate")])
    .list_by_offset(2, async |client, query, offset| {
        let mut request = RawRequest::read("/visits")
            .query(pair("days", query.days().unwrap_or(30)))
            .query(pair("offset", offset))
            .query(pair("limit", query.size));
        if let Some(gate) = query.filter::<String>("gate") {
            request = request.query(pair("gate", gate));
        }
        let page: Listed = client.send_json(request, None).await?;
        Ok((page.data, page.total))
    })
    .hand_written(
        Command::new("tally")
            .about("Name one visit or all")
            .args([flags::item().required(false), days()]),
        |program, matches| {
            let names = visits().on_items(program, matches, async |_, visits| {
                Ok(visits
                    .iter()
                    .map(|visit| visit["name"].clone())
                    .collect::<Value>())
            })?;
            let answer = json!({"days": matches.get_one::<u32>("days"), "names": names});
            Output::new(&Globals::from_matches(matches)).item(&[], &answer)
        },
    )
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
