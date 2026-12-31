//! `scm workflows gateway-provider-onboard`: the host on the egress allowlist, an integration with its key, its models,
//! the workspaces that may use it, and a look at the providers there.
//!
//! What was made stays, also if a later step fails. So there is one way to go on: the same workflow with
//! `--existing-integration`, which leaves alone what is done already.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::Endpoint;
use serde_json::{Value, json};

use super::commands::{Commands, text};
use super::steps::{self, Outcome, Step};
use crate::airs::gateway::{Chosen, Onboarding, Settled, Use, check_new, question};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, Undone};
use crate::output::Output;
use crate::prompt::confirm;
use crate::redact::has_key_in_path;
use crate::resource::{Workspace, refuse_secret_address};
use crate::secret::Secret;
use crate::shell::{flag, quoted};
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime, terminal};

pub(super) const NAME: &str = "gateway-provider-onboard";

const NOTHING: &str = "nothing changed";
const NOT_LOOKED: &str = "the egress allowlist was not looked at";

/// What only a new integration takes. With one that is there, each of them would be ignored.
const ONLY_NEW: [&str; 8] = [
    "ai-provider",
    "integration-name",
    "slug",
    "description",
    "base-url",
    "key-file",
    "key-stdin",
    "skip-egress-allowlist",
];

pub(super) fn command() -> Command {
    let switch = |name: &'static str, help: &'static str| {
        let flag = Arg::new(name).long(name).action(ArgAction::SetTrue);
        flag.help(help)
    };
    let of_new = |flag: Arg| flag.required_unless_present("existing-integration");
    Command::new(NAME)
        .about("Let workspaces use models of an AI provider through the AI Gateway")
        .args([
            text("bind-workspace", "WORKSPACE", "Let this workspace use the models: its name, UUID or slug; repeat it for more")
                .required(true)
                .action(ArgAction::Append),
            of_new(text("ai-provider", "AI_PROVIDER", "Name, ID or slug of the AI provider, as `airs gateway ai-providers list` shows it")),
            of_new(text("integration-name", "NAME", "The name of the new integration")),
            of_new(text("slug", "SLUG", "A short word for the new integration and its providers, which cannot change later")),
            text("description", "TEXT", "What the new integration is for"),
            text("base-url", "URL", "The address of the models, if they are not at the AI provider itself; its host goes on the egress allowlist"),
            Arg::new("key-file")
                .long("key-file")
                .value_name("PATH")
                .value_parser(value_parser!(PathBuf))
                .conflicts_with("key-stdin")
                .help("Read the key of the account at the AI provider from this file"),
            switch("key-stdin", "Read the key of the account at the AI provider from standard input"),
            text("existing-integration", "INTEGRATION", "Use this integration, which is there already: its name, ID or slug")
                .conflicts_with_all(ONLY_NEW),
            switch("skip-egress-allowlist", "Do not look at the egress allowlist, and add nothing to it")
                .requires("base-url"),
            text("model", "SLUG", "Enable this model of the integration; repeat it for more")
                .action(ArgAction::Append)
                .required_unless_present("keep-catalog-models"),
            switch("keep-catalog-models", "Leave the other models of the integration as they are, and those that the AI provider adds later"),
            Arg::new("global-access")
                .long("global-access")
                .value_name("BOOLEAN")
                .value_parser(["true", "false"])
                .help("Whether every workspace that is created later may use the integration [default: false for a new integration, and as it is for an existing one]"),
            flags::force(),
            flags::dry_run(),
        ])
        .after_help(
            "It allows the host of `--base-url`, makes the integration, chooses its models, lets the workspaces use it, \
             and looks whether each has a provider for it. Before the first change it looks up all that can be looked \
             up. Then it asks for the key, unless `--key-file` or `--key-stdin` gives it. With `--dry-run` it only \
             looks, and needs no key.\n\n\
             By default, every other model of the catalog of the AI provider is switched off, and so are those that \
             the AI provider adds later. Custom models stay as they are. An existing integration may be in use \
             elsewhere: this asks first if a model or global access is switched off. Its other workspaces stay. A \
             model that the integration does not have is never added, because the word could be wrong; the error has \
             the command for that.\n\n\
             The egress allowlist gets the name of the host, without the port and the path. An entry with a wildcard \
             does not count: this looks only for the name itself. Put an \
             IPv4 address there yourself with `airs gateway egress-allowlist create`, a private one with its port, and \
             give `--skip-egress-allowlist`.\n\n\
             The report has a row for each step. If not all are done, the error says what is there, with the commands \
             that finish it. What was made stays: nothing is deleted.\n\n\
             No request goes to a model. The command for that comes at the end; it needs an API key of the workspace, \
             and each request can be billed.",
        )
}

/// What was typed.
struct Plan {
    target: Target,
    workspaces: Vec<String>,
    models: Vec<String>,
    keeps_others: bool,
    global: Option<bool>,
    has_force: bool,
}

enum Target {
    Existing(String),
    New(Rc<New>),
}

struct New {
    ai_provider: String,
    name: String,
    slug: String,
    description: Option<String>,
    address: Option<Address>,
    skips_allowlist: bool,
    key: KeyFrom,
}

/// Where the models are.
struct Address {
    whole: String,
    host: String,
}

enum KeyFrom {
    File(PathBuf),
    Stdin,
    Prompt,
}

impl Plan {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let get = |name: &str| matches.get_one::<String>(name).cloned();
        let all = |name: &str| -> Vec<String> {
            let typed = matches.get_many::<String>(name).into_iter().flatten();
            typed.cloned().collect()
        };
        let models = all("model");
        if (1..models.len()).any(|index| models[..index].contains(&models[index])) {
            return Err(Error::Usage(
                "`--model` names a model more than once".into(),
            ));
        }
        let target = match get("existing-integration") {
            Some(typed) => Target::Existing(typed),
            None => Target::New(Rc::new(New::read(matches)?)),
        };
        Ok(Self {
            target,
            workspaces: all("bind-workspace"),
            models,
            keeps_others: matches.get_flag("keep-catalog-models"),
            global: get("global-access").map(|value| value == "true"),
            has_force: matches.get_flag("force"),
        })
    }

    /// The step for models has something to do.
    fn has_models(&self) -> bool {
        !self.models.is_empty()
    }

    fn chosen(&self) -> Chosen<'_> {
        Chosen {
            slugs: &self.models,
            keeps_others: self.keeps_others,
        }
    }

    /// What the change of global access is to be. The service must not choose it for a new integration.
    fn global_access(&self) -> Option<bool> {
        match self.target {
            Target::New(_) => Some(self.global.unwrap_or(false)),
            Target::Existing(_) => self.global,
        }
    }
}

impl New {
    fn read(matches: &ArgMatches) -> Result<Self, Error> {
        let get = |name: &str| matches.get_one::<String>(name).cloned();
        let slug = get("slug").unwrap_or_default();
        let is_slug = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        if !slug.chars().all(is_slug) {
            return Err(Error::Usage(
                "`--slug` must have only letters, digits, `-` and `_`".into(),
            ));
        }
        let skips_allowlist = matches.get_flag("skip-egress-allowlist");
        let address = get("base-url").map(|url| Address::read(&url, skips_allowlist));
        Ok(Self {
            ai_provider: get("ai-provider").unwrap_or_default(),
            name: get("integration-name").unwrap_or_default(),
            slug,
            description: get("description"),
            address: address.transpose()?,
            skips_allowlist,
            key: match matches.get_one::<PathBuf>("key-file") {
                Some(path) => KeyFrom::File(path.clone()),
                None if matches.get_flag("key-stdin") => KeyFrom::Stdin,
                None => KeyFrom::Prompt,
            },
        })
    }

    fn item(&self) -> Value {
        let mut item = json!({
            "name": self.name, "slug": self.slug, "ai_provider_id": self.ai_provider,
        });
        if let Some(description) = &self.description {
            item["description"] = description.as_str().into();
        }
        if let Some(address) = &self.address {
            item["configurations"] = json!({"custom_host": address.whole});
        }
        item
    }

    /// The domain that the egress allowlist has to have.
    fn domain(&self) -> Option<&str> {
        let address = self.address.as_ref().filter(|_| !self.skips_allowlist);
        address.map(|address| &*address.host)
    }
}

impl Address {
    /// Takes only what the egress allowlist and the AI Gateway surely read in the same way.
    fn read(typed: &str, skips_allowlist: bool) -> Result<Self, Error> {
        let advice = "put its host on the egress allowlist with `airs gateway egress-allowlist create --name <host>`, \
                      make the integration with `airs gateway integrations create --file`, and give it with \
                      `--existing-integration`";
        let wrong = |why: &str| Err(Error::Usage(format!("`--base-url` {why}")));
        // Some read it as `/`, and what looks for a key in the path does not.
        if typed.contains('\\') {
            return wrong("takes no `\\`; write `/` in its place");
        }
        refuse_secret_address("base-url", typed, || has_key_in_path(typed), advice)?;
        // The schemes are of the same length as in the address, in capitals too.
        let scheme = ["https://", "http://"].into_iter().find(|scheme| {
            let start = typed.get(..scheme.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        });
        let Some(scheme) = scheme else {
            return wrong("needs an address that starts with `https://` or `http://`");
        };
        let rest = &typed[scheme.len()..];
        let end = if rest.starts_with('[') {
            rest.find(']').map(|end| end + 1)
        } else {
            rest.find([':', '/'])
        };
        let (host, after) = rest.split_at(end.unwrap_or(rest.len()));
        let host = host.to_ascii_lowercase();
        // The SDK takes an address only with `https`, and that says nothing about the host.
        let read = Endpoint::parse(&format!("https://{rest}"));
        let Ok(read) = read else {
            return wrong("needs an address with a host, such as `https://models.example/v1`");
        };
        let name = read.url().host_str().unwrap_or_default();
        if !host.is_ascii() {
            return Err(Error::Usage(format!(
                "`--base-url` needs the name of the host as `{name}`, because nobody says whether the AI Gateway takes \
                 other letters"
            )));
        }
        let is_ip = host.starts_with('[') || host.parse::<Ipv4Addr>().is_ok();
        let is_name = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if name != host || !(is_ip || host.chars().all(is_name)) || host.ends_with('.') {
            return wrong("needs the plain name of a host, such as `models.example`");
        }
        if host.starts_with('[') && !skips_allowlist {
            return wrong(
                "has an IPv6 address, and nobody knows in which form the egress allowlist takes one; use the name of \
                 the host, or see to the allowlist yourself and add `--skip-egress-allowlist`",
            );
        }
        if is_ip && !skips_allowlist {
            return wrong(
                "has an IP address, which this does not put on the egress allowlist; do that yourself with `airs \
                 gateway egress-allowlist create --name <address>`, for a private address with its port, such as \
                 `10.0.0.5:8080`, and add `--skip-egress-allowlist`",
            );
        }
        Ok(Self {
            whole: format!("{scheme}{host}{after}"),
            host,
        })
    }
}

/// What the look-ups found.
struct Found {
    workspaces: Vec<Workspace>,
    /// For each workspace, what it has of the integration, or why that is not known.
    uses: Vec<Result<Use, Error>>,
    start: Start,
}

enum Start {
    New {
        new: Rc<New>,
        /// Without the key, until that was read.
        body: Value,
        /// Whether the domain is allowed already, and which wildcards may be about it. Nothing if there is none to
        /// look for.
        allowed: Option<(bool, Vec<String>)>,
    },
    Existing {
        integration: Integration,
        models: Option<Box<Settled>>,
        /// For each workspace.
        access: Vec<Settled>,
    },
}

#[derive(Clone)]
struct Integration {
    id: String,
    name: String,
    slug: String,
}

impl Integration {
    fn of(item: &Value) -> Self {
        let text = |field: &str| item[field].as_str().unwrap_or_default().to_owned();
        Self {
            id: text("id"),
            name: text("name"),
            slug: text("slug"),
        }
    }

    fn label(&self) -> String {
        format!("the integration {} (ID {})", self.name, self.id)
    }
}

impl Start {
    fn slug(&self) -> &str {
        match self {
            Self::New { new, .. } => &new.slug,
            Self::Existing { integration, .. } => &integration.slug,
        }
    }
}

impl Found {
    /// The slug of the provider that the service is asked for in this workspace. Not if there is one, or if that is
    /// not known.
    fn asks_for<'a>(&self, workspace: usize, slug: &'a str) -> Option<&'a str> {
        matches!(self.uses[workspace], Ok(Use::Missing)).then_some(slug)
    }
}

/// The integration that the report is about.
enum Subject {
    /// Not made, as far as anybody knows.
    New(Rc<New>),
    There(Integration),
}

/// Where each step is in the report.
struct Rows {
    allowlist: Option<usize>,
    integration: usize,
    models: Option<usize>,
    /// The first of the workspaces, and then the first of their providers.
    access: usize,
    providers: usize,
}

struct Report {
    rows: Rows,
    steps: Vec<Step>,
    integration: Subject,
    /// Models that the integration does not have.
    missing: Vec<String>,
    /// The workspaces in which the service made no provider.
    without_provider: Vec<usize>,
    /// The slug of the first provider that works.
    provider: Option<String>,
}

pub(super) fn run(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let mut plan = Plan::read(matches)?;
    let tenant = Tenant::for_command(program, &globals)?;
    let commands = Commands::new(program, &tenant);
    let mut found = None;
    runtime::block_on(|session| async {
        let connection = &Connection::new(&tenant, session)?;
        let onboarding = Onboarding {
            program,
            matches,
            connection,
        };
        found = Some(
            look(&onboarding, &plan, &commands)
                .await
                .map_err(unchanged)?,
        );
        Ok(())
    })?;
    let Some(mut found) = found else {
        return Err(Error::Operational("the command did not finish".into()));
    };
    // From here on, so that the commands that are printed look nothing up by name.
    let ids = found.workspaces.iter();
    plan.workspaces = ids.map(|workspace| workspace.value.clone()).collect();
    let is_dry = matches.get_flag("dry-run");
    if plan.global == Some(true) {
        output.status(
            "with global access, every workspace that is created later may use the integration; the vendor does not \
             say whether those that are there already may too",
        );
    }
    let mut agreed = None;
    if let Start::Existing {
        integration,
        models,
        access,
    } = &found.start
    {
        let notes = models
            .as_deref()
            .into_iter()
            .chain(access)
            .flat_map(Settled::notes);
        // The report of a dry run has them.
        for note in notes.filter(|_| !is_dry) {
            output.status(note);
        }
        agreed = question(
            &integration.label(),
            models.as_deref().into_iter().chain(access),
        );
    }
    if is_dry {
        output.status("dry run: would do these steps; nothing changed");
        return steps::show(&output, &report(&plan, &found, Outcome::WouldDo).steps);
    }
    if let Some(question) = agreed {
        confirm(&question, plan.has_force)?;
    }
    // Only a new integration needs a key, and there is no question about one, so nothing else reads standard input.
    if let Start::New { new, body, .. } = &mut found.start {
        let key = new.key.read().map_err(unchanged)?;
        let mut item = new.item();
        item["key"] = key.expose().into();
        check_new(program, matches, &item).map_err(unchanged)?;
        body["key"] = item["key"].take();
    }
    let mut report = report(&plan, &found, Outcome::NotTried);
    let (done, plan, tenant) = (&mut report, &plan, &tenant);
    let result = runtime::block_on(|session| async move {
        let connection = &Connection::new(tenant, session.clone())?;
        let onboarding = Onboarding {
            program,
            matches,
            connection,
        };
        let is_stopped = || session.is_cancelled();
        carry_out(&onboarding, plan, found, done, &is_stopped).await;
        Ok(())
    });
    conclude(&output, plan, &commands, &report, result)
}

fn unchanged(error: Error) -> Error {
    error.before_the_change(NOTHING)
}

/// The same error with the flag that it is about.
fn of_flag(flag: &str, error: Error) -> Error {
    match error {
        Error::Operational(why) => Error::Operational(format!("`{flag}`: {why}")),
        other => other,
    }
}

impl KeyFrom {
    fn read(&self) -> Result<Secret, Error> {
        match self {
            Self::File(path) => Secret::from_file(path),
            Self::Stdin => Secret::from_stdin(),
            Self::Prompt => Secret::from_prompt("Key"),
        }
    }
}

/// Looks up everything that could stop the workflow.
async fn look(
    onboarding: &Onboarding<'_>,
    plan: &Plan,
    commands: &Commands,
) -> Result<Found, Error> {
    let next = Next { commands, plan };
    match &plan.target {
        Target::New(new) => {
            let body = onboarding.new_integration(&new.item()).await?;
            if let Some(id) = onboarding.holder_of(&new.slug).await? {
                // Without `--force`: nobody has seen yet what would change there.
                let go_on = next.go_on(&id, plan.global, false);
                return Err(Error::Operational(format!(
                    "`--slug`: an integration with that slug is there already. Take another slug, or use that one \
                     with `{go_on}`. It may be in use elsewhere"
                )));
            }
            let workspaces = workspaces(onboarding, plan).await?;
            let mut uses = Vec::new();
            for workspace in &workspaces {
                let found = onboarding.provider(workspace, &new.slug, None).await;
                let found = found.map_err(|error| match error {
                    Error::Operational(why) => Error::Operational(format!(
                        "`--slug`: it is not known whether {} has a provider with the slug {} already: {why}",
                        workspace.label, new.slug
                    )),
                    other => other,
                })?;
                if matches!(found, Use::Taken) {
                    return Err(Error::Operational(format!(
                        "`--slug`: {} has a provider with the slug {} already, so take another one",
                        workspace.label, new.slug
                    )));
                }
                uses.push(Ok(found));
            }
            let allowed = match new.domain() {
                Some(domain) => Some(onboarding.is_allowed(domain).await?),
                None => None,
            };
            let start = Start::New {
                new: Rc::clone(new),
                body,
                allowed,
            };
            Ok(Found {
                workspaces,
                uses,
                start,
            })
        }
        Target::Existing(typed) => {
            let found = onboarding.integration(typed).await;
            let found = found.map_err(|error| of_flag("--existing-integration", error))?;
            let integration = Integration::of(&found);
            let id = &integration.id;
            let workspaces = workspaces(onboarding, plan).await?;
            let models = if plan.has_models() {
                match onboarding.settle_models(id, &plan.chosen()).await? {
                    Ok(settled) => Some(Box::new(settled)),
                    Err(missing) => {
                        let advice = next.add_models(id, &missing);
                        return Err(Error::Operational(format!(
                            "{} {advice}. Then try again; {NOTHING}",
                            lacks(&integration.label(), &missing)
                        )));
                    }
                }
            } else {
                None
            };
            let mut uses = Vec::new();
            for workspace in &workspaces {
                let found = onboarding.provider(workspace, &integration.slug, Some(id));
                let found = found.await;
                if matches!(found, Ok(Use::Taken)) {
                    let enable = [quoted(id), flag("--enable", &workspace.value)];
                    return Err(Error::Operational(format!(
                        "{} has a provider with the slug {} for another integration, so this one can only have a \
                         provider with another slug there. Let the workspace use the integration with `{}`, and make \
                         the provider yourself: `{}` says how; {NOTHING}",
                        workspace.label,
                        integration.slug,
                        commands.line("airs gateway integrations set-workspaces", &enable),
                        commands.help("airs gateway providers create")
                    )));
                }
                uses.push(found);
            }
            let mut found = Found {
                workspaces,
                uses,
                start: Start::Existing {
                    integration: integration.clone(),
                    models,
                    access: Vec::new(),
                },
            };
            let wanted = found.workspaces.iter().enumerate();
            let wanted: Vec<_> = wanted
                .map(|(index, workspace)| (workspace, found.asks_for(index, &integration.slug)))
                .collect();
            let global = plan.global_access();
            let settled = onboarding.settle_access(id, &wanted, global).await?;
            if let Start::Existing { access, .. } = &mut found.start {
                *access = settled;
            }
            Ok(found)
        }
    }
}

async fn workspaces(onboarding: &Onboarding<'_>, plan: &Plan) -> Result<Vec<Workspace>, Error> {
    let mut found: Vec<Workspace> = Vec::new();
    for typed in &plan.workspaces {
        let workspace = onboarding.workspace(typed).await;
        let workspace = workspace.map_err(|error| of_flag("--bind-workspace", error))?;
        if found.iter().any(|known| known.value == workspace.value) {
            return Err(Error::Usage(format!(
                "`--bind-workspace` names {} more than once",
                workspace.label
            )));
        }
        found.push(workspace);
    }
    Ok(found)
}

fn lacks(integration: &str, missing: &[String]) -> String {
    let models = if missing.len() == 1 {
        "model"
    } else {
        "models"
    };
    format!(
        "{integration} does not have the {models} {}.",
        missing.join(", ")
    )
}

/// Every step, before one is done.
fn report(plan: &Plan, found: &Found, outcome: Outcome) -> Report {
    let is_dry = outcome == Outcome::WouldDo;
    let mut steps = Vec::new();
    let mut allowlist = None;
    let (step, subject) = match &found.start {
        Start::Existing { integration, .. } => {
            let step = Step::new(
                format!("the integration {}", integration.name),
                Outcome::AlreadyThere,
            );
            let step = step.with(format!(
                "ID {}, slug {}; {NOT_LOOKED}",
                integration.id, integration.slug
            ));
            (step, Subject::There(integration.clone()))
        }
        Start::New { new, allowed, .. } => {
            if let (Some(domain), Some((is_there, wildcards))) = (new.domain(), allowed) {
                allowlist = Some(steps.len());
                let mut step = Step::new(format!("{domain} on the egress allowlist"), outcome);
                if *is_there {
                    step.outcome = Outcome::AlreadyThere;
                } else if !wildcards.is_empty() {
                    step = step.with(format!(
                        "only the name itself counts, and not the wildcard {}",
                        wildcards.join(", ")
                    ));
                }
                steps.push(step);
            }
            let mut step = Step::new(format!("the integration {}", new.name), outcome);
            step.detail = new.detail();
            (step, Subject::New(Rc::clone(new)))
        }
    };
    let integration = steps.len();
    steps.push(step);
    let settled = |step: Step, settled: Option<&Settled>, otherwise: String| match settled {
        Some(settled) => match settled.changes() {
            Some(changes) if is_dry => {
                let notes = settled.notes().iter().map(|note| format!("; {note}"));
                step.with(format!("{changes}{}", notes.collect::<String>()))
            }
            Some(_) => step,
            None if is_dry => Step::new(step.what, Outcome::AlreadyThere),
            None => step,
        },
        None if is_dry => step.with(otherwise),
        None => step,
    };
    let (of_models, of_access) = match &found.start {
        Start::Existing { models, access, .. } => (models.as_deref(), Some(access)),
        Start::New { .. } => (None, None),
    };
    let models = plan.has_models().then_some(steps.len());
    if plan.has_models() {
        let enable = format!("enable {}", plan.models.join(", "));
        let otherwise = if plan.keeps_others {
            format!("{enable}, and leave the others as they are")
        } else {
            format!(
                "{enable}, and switch off every other one of the catalog and those that the AI provider adds later; \
                 which ones a new integration has is not known before it is there"
            )
        };
        let step = Step::new("the models of the integration", outcome);
        steps.push(settled(step, of_models, otherwise));
    }
    let access = steps.len();
    for (index, workspace) in found.workspaces.iter().enumerate() {
        let step = Step::new(format!("access for {}", workspace.label), outcome);
        let global = match plan.global {
            Some(true) => "turn on global access",
            _ => "set global access to off",
        };
        let otherwise = format!("let the workspace use the integration, and {global}");
        let settled_access = of_access.and_then(|access| access.get(index));
        steps.push(settled(step, settled_access, otherwise));
    }
    let providers = steps.len();
    let slug = found.start.slug();
    for (index, workspace) in found.workspaces.iter().enumerate() {
        let mut step = Step::new(format!("the provider in {}", workspace.label), outcome);
        if is_dry {
            step = match &found.uses[index] {
                Ok(Use::Works(own)) => {
                    Step::new(step.what, Outcome::AlreadyThere).with(format!("slug {own}"))
                }
                Ok(Use::Missing) => step.with(format!(
                    "ask the service for one with the slug {slug}, and look whether it makes it"
                )),
                Ok(other) => step.with(format!(
                    "look at it; as it is now, this step will not be done: {}",
                    about(other, slug)
                )),
                Err(error) => step.with(format!(
                    "look at it; whether there is one is not known now: {error}"
                )),
            };
        }
        steps.push(step);
    }
    Report {
        rows: Rows {
            allowlist,
            integration,
            models,
            access,
            providers,
        },
        steps,
        integration: subject,
        missing: Vec::new(),
        without_provider: Vec::new(),
        provider: None,
    }
}

impl New {
    /// Why nothing is done for the egress allowlist, if that is so.
    fn detail(&self) -> Option<String> {
        if self.address.is_none() {
            Some("no `--base-url`, so there is no host for the egress allowlist".into())
        } else if self.skips_allowlist {
            Some(NOT_LOOKED.into())
        } else {
            None
        }
    }
}

/// What to say of the provider that was found. `slug` is that of the integration.
fn about(found: &Use, slug: &str) -> String {
    match found {
        Use::Works(own) => format!("slug {own}"),
        Use::Idle(own, status) => format!("the provider {own} has the status `{status}`"),
        Use::Taken => format!("the provider {slug} there is for another integration"),
        Use::Missing => "the service shows no provider for the integration there".into(),
        Use::Unclear => {
            format!("the service does not say for which integration the provider {slug} is")
        }
    }
}

/// Makes one change after the other. A workspace that fails does not keep the others back.
async fn carry_out(
    onboarding: &Onboarding<'_>,
    plan: &Plan,
    found: Found,
    report: &mut Report,
    is_stopped: &impl Fn() -> bool,
) {
    let slug = found.start.slug().to_owned();
    let asks: Vec<Option<&str>> = (0..found.workspaces.len())
        .map(|index| found.asks_for(index, &slug))
        .collect();
    // What a new integration loses belongs to nobody yet, so there is nothing to agree to.
    let (mut agreed, mut losses) = (None, None);
    match found.start {
        Start::Existing { models, access, .. } => {
            agreed = models;
            losses = Some(access.iter().flat_map(Settled::losses).collect::<Vec<_>>());
        }
        Start::New { new, body, allowed } => {
            if let (Some(row), Some((false, _))) = (report.rows.allowlist, &allowed) {
                let made = onboarding.allow(new.domain().unwrap_or_default()).await;
                if !report.steps[row].end(made, is_stopped) {
                    return;
                }
            }
            let step = &mut report.steps[report.rows.integration];
            match onboarding.make_integration(body).await {
                Ok(item) => {
                    let integration = Integration::of(&item);
                    step.outcome = Outcome::Done;
                    let more = step.detail.take().map(|more| format!("; {more}"));
                    let more = more.unwrap_or_default();
                    step.detail = Some(format!("ID {}, slug {slug}{more}", integration.id));
                    report.integration = Subject::There(integration);
                }
                Err((undone, id)) => {
                    step.undone(&undone, is_stopped());
                    if let Some(id) = id {
                        let name = new.name.clone();
                        report.integration = Subject::There(Integration { id, name, slug });
                    }
                    return;
                }
            }
        }
    }
    let Subject::There(Integration { id, .. }) = &report.integration else {
        return;
    };
    let id = id.clone();
    if let Some(row) = report.rows.models {
        let settled = match agreed {
            Some(settled) => Ok(Ok(*settled)),
            None => onboarding.settle_models(&id, &plan.chosen()).await,
        };
        let step = &mut report.steps[row];
        let is_done = match settled {
            Ok(Ok(settled)) => step.change(onboarding, &id, settled, is_stopped).await,
            Ok(Err(missing)) => {
                step.outcome = Outcome::Failed;
                step.detail = Some(lacks("the integration", &missing));
                report.missing = missing;
                false
            }
            Err(error) => step.end(Err(Undone::surely(error)), is_stopped),
        };
        // Without the choice, a workspace could use models that nobody wants there.
        if !is_done {
            return;
        }
    }
    let global = plan.global_access();
    for (index, workspace) in found.workspaces.iter().enumerate() {
        let step = &mut report.steps[report.rows.access + index];
        // Compared with what is there now, because the change before it may have been one of the same integration.
        let wanted = [(workspace, asks[index])];
        match onboarding.settle_access(&id, &wanted, global).await {
            Ok(settled) => {
                for settled in settled {
                    let agreed = losses.as_ref();
                    let mut new = settled.losses().into_iter();
                    let new = new.find(|loss| agreed.is_some_and(|agreed| !agreed.contains(loss)));
                    if let Some(loss) = new {
                        let error = Error::Operational(format!(
                            "somebody else changed the integration in the meantime, so this step would now also {loss}, \
                             and nobody agreed to that; it changed nothing"
                        ));
                        step.end(Err(Undone::surely(error)), is_stopped);
                        continue;
                    }
                    step.change(onboarding, &id, settled, is_stopped).await;
                }
            }
            Err(error) => {
                step.end(Err(Undone::surely(error)), is_stopped);
            }
        }
    }
    for (index, workspace) in found.workspaces.iter().enumerate() {
        if !report.steps[report.rows.access + index].outcome.is_there() {
            continue;
        }
        let now = onboarding.provider(workspace, &slug, Some(&id)).await;
        let was_there = matches!(found.uses[index], Ok(Use::Works(_)));
        let step = &mut report.steps[report.rows.providers + index];
        let (outcome, detail) = match now {
            Ok(Use::Works(own)) => {
                let detail = format!("slug {own}");
                report.provider.get_or_insert(own);
                let outcome = if was_there {
                    Outcome::AlreadyThere
                } else {
                    Outcome::Done
                };
                (outcome, detail)
            }
            Ok(found) => {
                if matches!(found, Use::Missing) {
                    report.without_provider.push(index);
                }
                let outcome = match found {
                    Use::Unclear => Outcome::NotKnown,
                    _ => Outcome::Failed,
                };
                (outcome, about(&found, &slug))
            }
            Err(_) if is_stopped() => continue,
            Err(error) => (Outcome::NotKnown, error.to_string()),
        };
        step.outcome = outcome;
        step.detail = Some(detail);
    }
}

impl Step {
    /// Says what came of the step, and whether it is done.
    fn end(&mut self, result: Result<(), Undone>, is_stopped: &impl Fn() -> bool) -> bool {
        match result {
            Ok(()) => self.outcome = Outcome::Done,
            Err(undone) => self.undone(&undone, is_stopped()),
        }
        self.outcome.is_there()
    }

    async fn change(
        &mut self,
        onboarding: &Onboarding<'_>,
        id: &str,
        settled: Settled,
        is_stopped: &impl Fn() -> bool,
    ) -> bool {
        let Some(changes) = settled.changes() else {
            self.outcome = Outcome::AlreadyThere;
            return true;
        };
        self.detail = Some(changes.clone());
        let made = onboarding.change(id, settled).await;
        let made = made.map(|besides| {
            if let Some(besides) = besides {
                self.detail = Some(format!("{changes}; {besides}"));
            }
        });
        self.end(made, is_stopped)
    }
}

/// Shows the report, and says what is there and what to do next.
fn conclude(
    output: &Output,
    plan: &Plan,
    commands: &Commands,
    report: &Report,
    result: Result<(), Error>,
) -> Result<(), Error> {
    let next = Next { commands, plan };
    let shown = steps::show(output, &report.steps);
    // Also if nobody could read the report.
    if let Some(count) = steps::unfinished(&report.steps) {
        let error = Error::Operational(format!("{count}. {}", next.finish(report)));
        return Err(match result {
            Err(Error::Interrupted(signal, _)) => Error::Interrupted(signal, Some(Box::new(error))),
            _ => error,
        });
    }
    shown?;
    result?;
    let provider = report.provider.as_deref().unwrap_or_default();
    let id = match &report.integration {
        Subject::There(integration) => &*integration.id,
        Subject::New(new) => &*new.slug,
    };
    output.status(&match plan.models.first() {
        Some(model) => format!(
            "to try a model, type `{}`. That needs an API key of the workspace in the registered tenant, and each \
             request can be billed",
            commands.line(
                "airs gateway inference chat",
                &[
                    quoted("Name three rivers in Peru."),
                    flag("--model", &format!("@{provider}/{model}"))
                ]
            )
        ),
        None => format!(
            "`{}` shows the models that the workspaces can use now",
            next.list_models(id)
        ),
    });
    Ok(())
}

/// Writes the commands that go on from here.
struct Next<'a> {
    commands: &'a Commands,
    plan: &'a Plan,
}

impl Next<'_> {
    fn list_models(&self, id: &str) -> String {
        self.commands
            .line("airs gateway integrations list-models", &[quoted(id)])
    }

    /// The end of the workflow, which is the same for every integration.
    fn workflow(&self, mut more: Vec<String>, global: Option<bool>, has_force: bool) -> String {
        more.extend(
            self.plan
                .workspaces
                .iter()
                .map(|id| flag("--bind-workspace", id)),
        );
        more.extend(self.plan.models.iter().map(|slug| flag("--model", slug)));
        if self.plan.keeps_others {
            more.push("--keep-catalog-models".into());
        }
        more.extend(global.map(|global| flag("--global-access", &global.to_string())));
        if has_force {
            more.push("--force".into());
        }
        self.commands.line(&format!("workflows {NAME}"), &more)
    }

    /// The workflow for an integration that is there, by its ID or slug.
    fn go_on(&self, integration: &str, global: Option<bool>, has_force: bool) -> String {
        let more = vec![flag("--existing-integration", integration)];
        self.workflow(more, global, has_force)
    }

    /// The same for the integration of this run, with the global access that it was to get.
    fn rest(&self, integration: &str) -> String {
        self.go_on(integration, self.plan.global_access(), self.plan.has_force)
    }

    /// The same workflow again, as it was typed.
    fn again(&self, new: &New) -> String {
        let mut more = vec![
            flag("--ai-provider", &new.ai_provider),
            flag("--integration-name", &new.name),
            flag("--slug", &new.slug),
        ];
        let description = new.description.iter();
        more.extend(description.map(|text| flag("--description", text)));
        let address = new.address.iter();
        more.extend(address.map(|address| flag("--base-url", &address.whole)));
        if new.skips_allowlist {
            more.push("--skip-egress-allowlist".into());
        }
        more.extend(new.key.path().map(|path| flag("--key-file", path)));
        self.workflow(more, self.plan.global, self.plan.has_force)
    }

    /// How to add models that the integration does not have, after a look whether the names are right.
    fn add_models(&self, id: &str, missing: &[String]) -> String {
        let models = missing.iter();
        let models = models.map(|slug| json!({"slug": slug, "enabled": true, "is_custom": true}));
        let file = json!({"models": models.collect::<Vec<_>>()}).to_string();
        let add = [quoted(id), "--file -".into()];
        format!(
            "`{}` shows which it has. If the AI provider has such a model all the same, add it as a custom one with \
             `printf %s {} | {}`",
            self.list_models(id),
            quoted(&file),
            self.commands
                .line("airs gateway integrations set-models", &add)
        )
    }

    /// What is there after a run that did not do everything, and the commands that finish it.
    fn finish(&self, report: &Report) -> String {
        let outcome = |row: usize| report.steps[row].outcome;
        match &report.integration {
            Subject::New(new) => self.finish_new(new, report),
            Subject::There(integration) if !outcome(report.rows.integration).is_there() => {
                let id = &integration.id;
                format!(
                    "The integration {id} is there, but not all about it is certain. Look at it with `{}`, and then \
                     go on with `{}`",
                    self.commands
                        .line("airs gateway integrations get", &[quoted(id)]),
                    self.rest(id)
                )
            }
            Subject::There(integration) => self.finish_existing(report, integration),
        }
    }

    fn finish_new(&self, new: &New, report: &Report) -> String {
        let allowlist = report.rows.allowlist.map(|row| report.steps[row].outcome);
        let mut message = match (allowlist, new.domain()) {
            (Some(Outcome::NotKnown), Some(domain)) => format!(
                "{domain} may be on the egress allowlist, and the workflow looks for it when you start it again. "
            ),
            (Some(Outcome::Done), Some(domain)) => {
                format!("{domain} is on the egress allowlist now and stays there. ")
            }
            (Some(Outcome::Failed | Outcome::NotTried), _) => {
                "The egress allowlist comes first, so nothing was made. ".into()
            }
            _ => String::new(),
        };
        let again = self.again(new);
        if report.steps[report.rows.integration].outcome == Outcome::NotKnown {
            message.push_str(&format!(
                "The integration may be there. Look with `{}`. If it is there, go on with `{}`. If not, type `{again}`",
                self.commands.line("airs gateway integrations get", &[quoted(&new.slug)]),
                self.rest(&new.slug)
            ));
        } else {
            message.push_str(&format!(
                "There is no new integration. When the cause is gone, type `{again}`"
            ));
        }
        if new.key.path().is_none() {
            message.push_str(", which asks for the key on the terminal");
        }
        message
    }

    fn finish_existing(&self, report: &Report, integration: &Integration) -> String {
        let id = &integration.id;
        let there = format!("The integration {id} is there");
        let rows = &report.rows;
        if !report.missing.is_empty() {
            return format!(
                "{there}. {}. Then go on with `{}`",
                self.add_models(id, &report.missing),
                self.rest(id)
            );
        }
        let before = &report.steps[..rows.providers];
        if !before.iter().all(|step| step.outcome.is_there()) {
            return format!(
                "{there}, and what is done stays. Finish the rest with `{}`",
                self.rest(id)
            );
        }
        let mut parts = Vec::new();
        let steps = report.steps[rows.providers..].iter();
        for (index, step) in steps.enumerate() {
            if step.outcome.is_there() {
                continue;
            }
            let workspace = flag("--workspace", &self.plan.workspaces[index]);
            let look = self.commands.line(
                "airs gateway providers list",
                std::slice::from_ref(&workspace),
            );
            let make = [
                workspace,
                flag("--name", &integration.name),
                flag("--slug", &integration.slug),
                flag("--integration", id),
            ];
            let make = self.commands.line("airs gateway providers create", &make);
            parts.push(if report.without_provider.contains(&index) {
                format!("Make the provider with `{make}`")
            } else if step.outcome == Outcome::Failed {
                format!("Look at the providers with `{look}`")
            } else {
                format!("Look for the provider with `{look}`, and if there is none, make it with `{make}`")
            });
        }
        format!(
            "{there}, and the workspaces may use it, for which each needs a provider. {}",
            parts.join(". ")
        )
    }
}

impl KeyFrom {
    /// The file, if a command can name it.
    fn path(&self) -> Option<&str> {
        let Self::File(path) = self else {
            return None;
        };
        let path = Path::to_str(path)?;
        (terminal::escape(path) == path).then_some(path)
    }
}
