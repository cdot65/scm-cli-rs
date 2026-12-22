//! Everyday commands, made from a description of each resource (ADR 0005, ADR 0006).
//!
//! A [`Resource`] says what a resource is called, how its items are identified, which fields have a
//! flag, and which SDK call lists, reads, creates, changes and deletes them. The calls decide the
//! verbs, so a command without something behind it cannot be described:
//!
//! | Calls | Verbs |
//! |---|---|
//! | a `list` call | `list`, `get` |
//! | [`get`](Resource::get) | `get` |
//! | [`create`](Resource::create) | `create` |
//! | [`replace`](Resource::replace), which takes a whole item | `update`, `replace` |
//! | [`update`](Resource::update), which takes only the changes | `update` |
//! | [`delete`](Resource::delete) | `delete` |
//! | [`action`](Resource::action) | a verb of its own |
//! | [`hand_written`](Resource::hand_written) | a command that runs its own code |
//! | a `list` call, `create`, and `replace` or `update` | `export`, `import` |
//!
//! ```
//! use scm_cli::resource::{Area, Field, IdForm, Identity, Names, Resource};
//! use scm_cli::tenant::Service;
//! use scm_sdk::{Client, RawRequest, data::JsonValue};
//!
//! let labels = Resource::new(
//!     Names { name: "labels", one: "label", about: "Labels" },
//!     Identity::id(IdForm::Uuid, "/id").named("/name"),
//!     Service::Strata,
//!     Ok::<Client, _>,
//! )
//! .fields([Field::text("description", "What the label is for").in_list()])
//! .list(async |client, _| {
//!     client.send_json::<Vec<JsonValue>>(RawRequest::read("/labels"), None).await
//! });
//! let setup = Area::new("setup", "Setup").resource(labels);
//! assert!(setup.command().find_subcommand("labels").is_some());
//! ```

mod api;
mod check;
mod command;
mod describe;
mod file;
mod guess;
mod import;
mod item;
mod page;
mod run;
mod workspace;

use clap::{Arg, ArgMatches, Command};
use scm_sdk::{Client, Result as SdkResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use api::{Api, Calls, Paging, Shape};

pub use api::{FirstPage, Found, Key, More, Query, Rulebase};
pub use describe::{
    Container, ContainerKind, Field, IdForm, Identity, Names, Need, Shows, WhenUnchanged,
    WorkspaceForm,
};

pub(crate) use item::{is_plain, keep_texts};
pub(crate) use run::hide_suspects;

use crate::cli::{is_available, not_available, not_available_yet, placeholder};
use crate::error::Error;
use crate::flags;
use crate::shortcut::Program;
use crate::tenant::Service;

/// What a description says besides its calls.
struct Spec {
    names: Names,
    /// None for a singleton.
    identity: Option<Identity>,
    service: Service,
    fields: Vec<Field>,
    /// Secrets that no flag sets. The pointer may have `*` in it.
    secrets: Vec<(&'static str, WhenUnchanged)>,
    /// What looks like a secret by its name and is none. The pointer may have `*` in it.
    public: Vec<&'static str>,
    /// The commands whose answer has a secret that is not shown again, and where it is there.
    shown_once: Vec<(&'static str, &'static str)>,
    containers: &'static [ContainerKind],
    /// The flags besides the containers that say where a command acts.
    scopes: Vec<Arg>,
    /// What the calls take for `--workspace`, if it is one of them.
    workspace: Option<WorkspaceForm>,
    version: Option<&'static str>,
    /// What the help of `create` says at its end.
    create_note: Option<&'static str>,
    /// Which items a name or a slug finds, if not all of them.
    finds_only: Option<&'static str>,
    actions: Vec<(Command, Shows)>,
    /// The flags of `list` that the API filters by.
    filters: Vec<Arg>,
    /// `list` returns less of each item than `get`.
    short_list: bool,
    /// Fields that the SDK's types do not know.
    untyped: Vec<&'static str>,
    prepare: Option<Prepare>,
    /// What an action will do, by its name.
    plans: Vec<(&'static str, Plan)>,
}

impl Spec {
    /// The limit of [`Resource::finds_only`] in a sentence.
    fn finding_limit(&self) -> Option<String> {
        let by = match self.identity?.slug {
            Some(_) => "a name or a slug",
            None => "a name",
        };
        Some(format!("{by} finds only {}", self.finds_only?))
    }
}

/// Finishes the body of a request, or refuses it.
type Prepare = fn(&mut Value, Option<&Value>) -> Result<(), Error>;
type Plan = Box<dyn Fn(&Value, &ArgMatches) -> Result<String, Error>>;

impl Spec {
    /// Whether the name has a field of its own, with another flag than `--name`.
    fn has_name_field(&self) -> bool {
        let name = self.identity.and_then(|identity| identity.name_pointer());
        let mut fields = self.fields.iter();
        fields.any(|field| Some(&*field.pointer) == name)
    }

    /// Where the answer to `command` has a secret that the service shows only once.
    fn shown_once(&self, command: &str) -> Option<&'static str> {
        let mut commands = self.shown_once.iter();
        commands
            .find(|(name, _)| *name == command)
            .map(|(_, pointer)| *pointer)
    }
}

/// The description of one resource. `C` is its SDK client, and `K` what the client's calls take to
/// say which item they mean.
pub struct Resource<C, K: Key = String> {
    spec: Spec,
    calls: Calls<C, K>,
    hand_written: Vec<HandWritten>,
}

impl<C: 'static> Resource<C> {
    /// `connect` makes the SDK client, such as `AddressClient::new`.
    pub fn new(
        names: Names,
        identity: Identity,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self::describe(names, Some(identity), service, connect)
    }

    /// The API returns every item in one response.
    #[must_use]
    pub fn list<T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, Query) -> SdkResult<Vec<T>> + 'static,
    ) -> Self {
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((Paging::Whole, api::whole_call(call)));
        self
    }

    /// The same for an API that also says how many items there are. The call returns that beside the
    /// items, as a [`More`] or an `Option<u64>`, and a list with fewer items is an error. So is
    /// [`More::Yes`], whatever the limit is, for an API that says that there are more but not how to get
    /// them.
    #[must_use]
    pub fn list_with_total<T: Serialize + DeserializeOwned, M: Into<More>>(
        mut self,
        call: impl AsyncFn(C, Query) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        let call = api::counted_call(async move |client, query, _| call(client, query).await);
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((Paging::Whole, call));
        self
    }

    /// The API skips as many items as the call is told to. The call returns the items and whether
    /// there are [`More`]; an `Option<u64>` with the total will do. If the API says where the next page
    /// starts, return that as [`More::NextOffset`]. `most` is how many items one page can hold. This
    /// also gives `list` the flag `--offset`.
    #[must_use]
    pub fn list_by_offset<T: Serialize + DeserializeOwned, M: Into<More>>(
        mut self,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        let paging = Paging::Offset { size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::counted_call(call)));
        self
    }

    /// The API numbers its pages. Otherwise the same as [`list_by_offset`](Self::list_by_offset), but
    /// without a flag, because the number of a page means nothing without its size.
    #[must_use]
    pub fn list_by_page<T: Serialize + DeserializeOwned, M: Into<More>>(
        mut self,
        first: FirstPage,
        most: u32,
        call: impl AsyncFn(C, Query, u64) -> SdkResult<(Vec<T>, M)> + 'static,
    ) -> Self {
        let paging = Paging::Number { first, size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::counted_call(call)));
        self
    }

    /// Each page says how to get the next one, if there is one. This also gives `list` the flag
    /// `--cursor`.
    #[must_use]
    pub fn list_by_cursor<T: Serialize + DeserializeOwned>(
        mut self,
        most: u32,
        call: impl AsyncFn(C, Query, Option<String>) -> SdkResult<(Vec<T>, Option<String>)> + 'static,
    ) -> Self {
        let paging = Paging::Cursor { size: most };
        self.calls.learn::<T>(Shape::Answer);
        self.calls.list = Some((paging, api::cursor_call(call)));
        self
    }

    /// Flags that only `list` has, for the API's own filters, such as `--role`. The call that lists
    /// reads each with [`Query::filter`] and passes it on. Each takes one value or is a switch.
    #[must_use]
    pub fn filters(mut self, flags: impl IntoIterator<Item = Arg>) -> Self {
        self.spec.filters.extend(flags);
        self
    }

    /// The type of `B` is the SDK's own type for the request.
    #[must_use]
    pub fn create<B: DeserializeOwned, T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, B) -> SdkResult<T> + 'static,
    ) -> Self {
        let call = api::write_call(async move |client, (), body| call(client, body).await);
        self.calls.learn::<B>(Shape::Create);
        self.calls.learn::<T>(Shape::Answer);
        self.calls.create = Some(call);
        self
    }

    /// What the user should know before creating an item, such as that nothing can delete it. The help of
    /// `create` ends with it.
    #[must_use]
    pub fn create_note(mut self, note: &'static str) -> Self {
        self.spec.create_note = Some(note);
        self
    }

    /// Which items the list call returns when it leaves some out, such as `active ones`. A name or a slug
    /// finds no others, so help and the error for an unknown item say it.
    #[must_use]
    pub fn finds_only(mut self, which: &'static str) -> Self {
        self.spec.finds_only = Some(which);
        self
    }

    /// `list` returns less of each item than `get`, so `export` reads every item by itself.
    #[must_use]
    pub fn list_leaves_out_fields(mut self) -> Self {
        self.spec.short_list = true;
        self
    }

    #[must_use]
    pub fn delete<T: Serialize>(
        mut self,
        call: impl AsyncFn(C, Found) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.delete = Some(api::item_call(call));
        self
    }

    /// What the user should know before an item is deleted, such as `which has 2 users`, or nothing.
    /// The question of `delete` and its dry run say it after the item. If the call fails, nothing is
    /// deleted. With `--force` there is no question, and no call.
    #[must_use]
    pub fn delete_warning(
        mut self,
        call: impl AsyncFn(C, Found) -> SdkResult<Option<String>> + 'static,
    ) -> Self {
        self.calls.delete_warning = Some(api::item_call(call));
        self
    }

    /// Items live in a folder, snippet or device. A command that has no ID to go by needs one of these
    /// flags. The item itself names its container in the field of the same name.
    #[must_use]
    pub fn containers(mut self, kinds: &'static [ContainerKind]) -> Self {
        self.spec.containers = kinds;
        self
    }
}

impl<C: 'static> Resource<C, ()> {
    /// A resource that always has exactly one item. Its calls take no ID, but `()` in its place.
    pub fn singleton(
        names: Names,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self::describe(names, None, service, connect)
    }
}

impl<C: 'static, K: Key> Resource<C, K> {
    fn describe(
        names: Names,
        identity: Option<Identity>,
        service: Service,
        connect: impl Fn(Client) -> SdkResult<C> + 'static,
    ) -> Self {
        Self {
            spec: Spec {
                names,
                identity,
                service,
                fields: Vec::new(),
                secrets: Vec::new(),
                public: Vec::new(),
                shown_once: Vec::new(),
                containers: &[],
                scopes: Vec::new(),
                workspace: None,
                version: None,
                create_note: None,
                finds_only: None,
                actions: Vec::new(),
                filters: Vec::new(),
                short_list: false,
                untyped: Vec::new(),
                prepare: None,
                plans: Vec::new(),
            },
            calls: Calls::new(connect),
            hand_written: Vec::new(),
        }
    }

    /// The fields that have a flag or a place in `pretty` and `table` output, in the order that help
    /// and output show them. Leave out the ID, the name and the container: they come by themselves.
    /// Only where `create` is the one call can the name be a field, for a flag such as `--email`.
    #[must_use]
    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.spec.fields.extend(fields);
        self
    }

    /// A secret that no flag sets, such as `/servers/*/secret`, where `*` is every item of a list or
    /// every field of an object. Name every secret in the item here or as a [`Field::secret`]. One that
    /// is not named is hidden only if its name looks like that of a secret.
    #[must_use]
    pub fn secret_at(mut self, pointer: &'static str, when_unchanged: WhenUnchanged) -> Self {
        self.spec.secrets.push((pointer, when_unchanged));
        self
    }

    /// The answer to `command`, which is `create` or an [`action`](Self::action), has a secret at
    /// `pointer` that the service makes and never shows again. The command then needs
    /// `--secret-output`, and the secret goes to that file only. `import` does not create such items.
    #[must_use]
    pub fn shown_once(mut self, command: &'static str, pointer: &'static str) -> Self {
        self.spec.shown_once.push((command, pointer));
        self
    }

    /// A text that is no secret although its name looks like one, so it is shown. The pointer may have
    /// `*` in it.
    #[must_use]
    pub fn public_at(mut self, pointer: &'static str) -> Self {
        self.spec.public.push(pointer);
        self
    }

    /// The service has this field, but the SDK's types do not know it. Without this, a debug build takes
    /// a pointer that no type knows for a typo.
    #[must_use]
    pub fn untyped(mut self, pointer: &'static str) -> Self {
        self.spec.untyped.push(pointer);
        self
    }

    /// A field that is different after every change, such as `/etag`. With it, a change that somebody
    /// else made in the meantime is an error. Without it, the last change wins.
    #[must_use]
    pub fn version(mut self, pointer: &'static str) -> Self {
        self.spec.version = Some(pointer);
        self
    }

    /// Adds `--workspace` to every command. The user types a name, a UUID or a slug, and `scm` looks up
    /// the `form` that the calls take, once and before any other request. `select` gets it, and makes the
    /// client act in that workspace.
    #[must_use]
    pub fn workspace(
        mut self,
        need: Need,
        form: WorkspaceForm,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.workspace = Some(form);
        self.scope("workspace", flags::workspace(), need, select)
    }

    /// Adds the switch `--all-in-tenant` to every command. `select` makes the client see what is in the
    /// whole tenant, and not only what the service account may use.
    #[must_use]
    pub fn all_in_tenant(self, select: impl Fn(C) -> SdkResult<C> + 'static) -> Self {
        let select = move |client, _| select(client);
        let flag = flags::all_in_tenant();
        self.scope("all-in-tenant", flag, Need::Optional, select)
    }

    /// Adds `--region` to every command. `select` makes the client act in that region.
    #[must_use]
    pub fn region(self, need: Need, select: impl Fn(C, String) -> SdkResult<C> + 'static) -> Self {
        self.scope("region", flags::region(), need, select)
    }

    /// Adds a required `--rulebase pre|post` to every command, for rules. `select` makes the client
    /// act on that rulebase, and `C` can be the SDK client together with its [`Rulebase`].
    #[must_use]
    pub fn rulebase(self, select: impl Fn(C, Rulebase) -> SdkResult<C> + 'static) -> Self {
        let select = move |client, rulebase: String| {
            // Clap accepts only the two.
            let is_post = rulebase == "post";
            select(
                client,
                if is_post {
                    Rulebase::Post
                } else {
                    Rulebase::Pre
                },
            )
        };
        self.scope("rulebase", flags::rulebase(), Need::Required, select)
    }

    /// Another flag that the calls need belongs in `flags.rs`, with a method like those above.
    fn scope(
        mut self,
        name: &'static str,
        flag: Arg,
        need: Need,
        select: impl Fn(C, String) -> SdkResult<C> + 'static,
    ) -> Self {
        self.spec.scopes.push(flag.required(need == Need::Required));
        self.calls.scopes.push((name, Box::new(select)));
        self
    }

    /// Reads one item by its ID or unique name.
    #[must_use]
    pub fn get<T: Serialize + DeserializeOwned>(
        mut self,
        call: impl AsyncFn(C, K) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<T>(Shape::Answer);
        self.calls.get = Some(api::item_call(call));
        self
    }

    /// For an API that takes a whole item and forgets what is left out.
    #[must_use]
    pub fn replace<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Replace);
        self.calls.replace = Some(api::write_call(call));
        self
    }

    /// For an API that takes only the fields to change and keeps the rest.
    #[must_use]
    pub fn update<B: DeserializeOwned, T: Serialize>(
        mut self,
        call: impl AsyncFn(C, K::Found, B) -> SdkResult<T> + 'static,
    ) -> Self {
        self.calls.learn::<B>(Shape::Update);
        self.calls.update = Some(api::write_call(call));
        self
    }

    /// Finishes a body, or refuses one that the SDK would not send as it is. It runs for each call that
    /// sends one: `create`, `replace` and `update`, also from `import` and for a dry run. So this is the
    /// place to check what the SDK would only refuse with the request, or drop. For
    /// [`update`](Self::update), whose body has only the changes, it also gets the item as it is now.
    /// The error names the field and never its value.
    #[must_use]
    pub fn prepare(mut self, prepare: fn(&mut Value, Option<&Value>) -> Result<(), Error>) -> Self {
        self.spec.prepare = Some(prepare);
        self
    }

    /// A verb of its own on one existing item, such as `move`. `command` has its name, its help and its
    /// flags. The item and the scope flags are added, and the item is found as for `delete`.
    ///
    /// With [`flags::force`] among its flags, the command asks before it calls. With
    /// [`flags::dry_run`], it can stop before that. `shows` says what the call returns, and any other
    /// answer is an error: to show nothing, return `()` and say [`Shows::Item`].
    #[must_use]
    pub fn action<T: Serialize>(
        mut self,
        command: Command,
        shows: Shows,
        call: impl AsyncFn(C, K::Found, ArgMatches) -> Result<T, Error> + 'static,
    ) -> Self {
        let name = command.get_name().to_owned();
        self.calls.actions.push((name, api::action_call(call)));
        self.spec.actions.push((command, shows));
        self
    }

    /// Says what an [`action`](Self::action) will do to the item, or why it cannot, before it asks, stops for
    /// `--dry-run` or calls. The text follows the name of the action, as in `unbind the workspace 7 from
    /// the scope lab`. Without a plan it is only the item.
    #[must_use]
    pub fn plan(
        mut self,
        action: &'static str,
        plan: impl Fn(&Value, &ArgMatches) -> Result<String, Error> + 'static,
    ) -> Self {
        self.spec.plans.push((action, Box::new(plan)));
        self
    }

    /// A command beside the verbs, with code of its own, for what no verb and no action can do.
    #[must_use]
    pub fn hand_written(
        mut self,
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        self.hand_written.push(HandWritten::new(command, run));
        self
    }

    /// The resource with its verbs, as [`Area::resource`] adds it.
    #[must_use]
    pub fn command(&self) -> Command {
        self.build()
    }
}

/// What can be in an [`Area`].
trait Node {
    fn name(&self) -> &str;
    fn build(&self) -> Command;
    /// `path` is the words of this node after `scm`.
    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error>;
}

type Run = Box<dyn Fn(Program, &ArgMatches) -> Result<(), Error>>;

struct HandWritten {
    command: Command,
    run: Run,
}

impl HandWritten {
    fn new(
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        let run = Box::new(run);
        Self { command, run }
    }
}

impl Node for HandWritten {
    fn name(&self) -> &str {
        self.command.get_name()
    }

    fn build(&self) -> Command {
        self.command.clone()
    }

    fn start(&self, program: Program, _: &str, matches: &ArgMatches) -> Result<(), Error> {
        (self.run)(program, matches)
    }
}

struct Placeholder {
    name: &'static str,
    about: &'static str,
}

impl Node for Placeholder {
    fn name(&self) -> &str {
        self.name
    }

    fn build(&self) -> Command {
        placeholder(self.name, self.about)
    }

    fn start(&self, program: Program, path: &str, _: &ArgMatches) -> Result<(), Error> {
        Err(not_available(program, path))
    }
}

impl<C: 'static, K: Key> Node for Resource<C, K> {
    fn name(&self) -> &str {
        self.spec.names.name
    }

    fn build(&self) -> Command {
        // Like clap's own check of a command: a mistake in a description fails every test that
        // builds the tree, and costs a release nothing.
        if cfg!(debug_assertions) {
            let problems = check::problems(&self.spec, &self.calls);
            assert!(
                problems.is_empty(),
                "the description of `{}` is wrong: {}",
                self.spec.names.name,
                problems.join("; ")
            );
        }
        command::build(&self.spec, self.calls.offers())
            .subcommands(self.hand_written.iter().map(Node::build))
    }

    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error> {
        if let Some((name, inner)) = matches.subcommand()
            && let Some(command) = self.hand_written.iter().find(|node| node.name() == name)
        {
            return command.start(program, path, inner);
        }
        run::run(program, &self.spec, &self.calls, matches)
    }
}

/// A domain or an area: a name with resources, other areas and hand-written commands under it.
///
/// Shared configuration is one function that returns areas, called for `firewalls` and for `sase`.
pub struct Area {
    name: &'static str,
    about: &'static str,
    short: Option<&'static str>,
    nodes: Vec<Box<dyn Node>>,
}

impl Area {
    #[must_use]
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            name,
            about,
            short: None,
            nodes: Vec::new(),
        }
    }

    /// A short name, which the grammar test has to know.
    #[must_use]
    pub fn short(mut self, short: &'static str) -> Self {
        self.short = Some(short);
        self
    }

    #[must_use]
    pub fn resource<C: 'static, K: Key>(mut self, resource: Resource<C, K>) -> Self {
        self.nodes.push(Box::new(resource));
        self
    }

    #[must_use]
    pub fn areas(mut self, areas: impl IntoIterator<Item = Self>) -> Self {
        for area in areas {
            self.nodes.push(Box::new(area));
        }
        self
    }

    /// A command with code of its own. `run` gets what was typed after its name.
    #[must_use]
    pub fn hand_written(
        mut self,
        command: Command,
        run: impl Fn(Program, &ArgMatches) -> Result<(), Error> + 'static,
    ) -> Self {
        self.nodes.push(Box::new(HandWritten::new(command, run)));
        self
    }

    /// A resource, an area or a command that is still to come. Whatever is typed after its name, it
    /// says that it is not available yet.
    #[must_use]
    pub fn placeholder(mut self, name: &'static str, about: &'static str) -> Self {
        self.nodes.push(Box::new(Placeholder { name, about }));
        self
    }

    /// The area with everything in it. Its help says so while all of that is still to come.
    #[must_use]
    pub fn command(&self) -> Command {
        let command = Command::new(self.name)
            .about(self.about)
            .visible_aliases(self.short)
            .subcommand_required(true)
            .subcommands(self.nodes.iter().map(|node| node.build()));
        if is_available(&command) {
            return command;
        }
        command.about(not_available_yet(self.about))
    }

    /// Runs what was typed after the name of the area, which is directly under `scm`.
    pub fn run(&self, program: Program, matches: &ArgMatches) -> Result<(), Error> {
        self.start(program, self.name, matches)
    }
}

impl Node for Area {
    fn name(&self) -> &str {
        self.name
    }

    fn build(&self) -> Command {
        self.command()
    }

    fn start(&self, program: Program, path: &str, matches: &ArgMatches) -> Result<(), Error> {
        let Some((name, matches)) = matches.subcommand() else {
            return Err(Error::Usage("a command is required".into()));
        };
        match self.nodes.iter().find(|node| node.name() == name) {
            Some(node) => node.start(program, &format!("{path} {name}"), matches),
            None => Err(Error::Operational("this command cannot be run".into())),
        }
    }
}
